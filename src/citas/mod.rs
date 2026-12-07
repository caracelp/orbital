//! Citas y bibliografía en la vista formateada (081). Corre en el hilo del análisis, junto a los
//! bloques generados: arma el catálogo de fuentes (una vez por cambio de fuentes), formatea las
//! citas de la nota y pone la bibliografía en su bloque o al final. Una nota sin citas ni bloque
//! de bibliografía no pide el catálogo (FR-031).

pub mod sugerir;

use std::collections::HashMap;
use std::sync::{Arc, Mutex, RwLock};

use orbital_citas::estilos::Estilo;
use orbital_citas::procesar::{Procesado, ResultadoCita, procesar};
use orbital_citas::texto::{Texto, Tramo};
use orbital_citas::{Catalogo, TituloBibliografia, opciones_bloque};
use orbital_vault::citas::Cita;
use orbital_vault::props::{PropEntry, PropValue};
use orbital_vault::render::{Block, BlockKind, GeneratedKind, Inline, RenderDoc};

/// Prefijo de los enlaces de una cita formateada: `orbital-cita:clave1;clave2`.
pub const URL_CITA: &str = "orbital-cita:";
/// Marca (en `Inline::Styled::raw_spec`) de una entrada de la bibliografía: la vista le da
/// sangría francesa.
pub const ENTRADA: &str = "\u{0}bibliografia";
/// Prefijo de una cita con alguna clave que no está en el catálogo.
pub const URL_CITA_FALTA: &str = "orbital-cita-falta:";

static ESTILO: RwLock<Estilo> = RwLock::new(Estilo::Apa7);

/// El estilo de las notas sin `csl:` (Preferencias).
pub fn estilo_por_defecto() -> Estilo {
    ESTILO.read().map(|e| *e).unwrap_or_default()
}

pub fn set_estilo_por_defecto(estilo: Estilo) {
    if let Ok(mut e) = ESTILO.write() {
        *e = estilo;
    }
}

static CATALOGO: Mutex<Option<(u64, Arc<Catalogo>)>> = Mutex::new(None);

/// El catálogo, solo si ya está armado para este índice (para el hilo de GTK).
pub fn catalogo_listo(index: &orbital_vault::SearchIndex) -> Option<Arc<Catalogo>> {
    let guardado = CATALOGO.lock().unwrap_or_else(|e| e.into_inner());
    guardado
        .as_ref()
        .filter(|(g, _)| *g == index.generacion_fuentes())
        .map(|(_, c)| Arc::clone(c))
}

/// El catálogo de la bóveda; se arma de nuevo solo si cambió alguna fuente.
pub fn catalogo(index: &orbital_vault::SearchIndex) -> Arc<Catalogo> {
    let generacion = index.generacion_fuentes();
    let mut guardado = CATALOGO.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((g, c)) = guardado.as_ref()
        && *g == generacion
    {
        return Arc::clone(c);
    }
    let nuevo = Arc::new(Catalogo::desde_indice(index, generacion));
    *guardado = Some((generacion, Arc::clone(&nuevo)));
    nuevo
}

/// Lo que la vista necesita además del documento: el texto de cada entrada para el tooltip de
/// las citas, por clave.
#[derive(Debug, Default, Clone)]
pub struct Aplicado {
    pub entradas: HashMap<String, String>,
}

/// El estilo de la nota: `csl:` del frontmatter o el de Preferencias. Devuelve también el nombre
/// desconocido, si lo hay, para avisar.
pub fn estilo_de_nota(yaml: &[PropEntry]) -> (Estilo, Option<String>) {
    let csl = yaml
        .iter()
        .find(|e| e.key == "csl")
        .and_then(|e| e.value.as_text());
    match csl {
        None => (estilo_por_defecto(), None),
        Some(n) => match Estilo::desde_nombre(n) {
            Some(e) => (e, None),
            None => (estilo_por_defecto(), Some(n.to_owned())),
        },
    }
}

fn sin_bibliografia(yaml: &[PropEntry]) -> bool {
    yaml.iter().any(|e| {
        e.key == "suppress-bibliography"
            && match &e.value {
                PropValue::Bool(b) => *b,
                PropValue::Text(t) => t == "true",
                _ => false,
            }
    })
}

/// Formatea las citas de `doc` y pone la bibliografía. `hashes` (uno por bloque de primer nivel)
/// se actualiza para los bloques que cambian, y crece si la bibliografía va al final. Devuelve
/// `None` si la nota no tiene citas ni bloque de bibliografía (no depende de las fuentes).
pub fn aplicar(
    doc: &mut RenderDoc,
    hashes: &mut Vec<u64>,
    index: Option<&orbital_vault::SearchIndex>,
    yaml: &[PropEntry],
) -> Option<Aplicado> {
    let mut citas: Vec<Cita> = Vec::new();
    visitar(&mut doc.blocks, &mut |inls| juntar(inls, &mut citas));
    let hay_bloque = doc.blocks.iter().any(
        |b| matches!(&b.kind, BlockKind::Generated(g) if g.kind == GeneratedKind::Bibliografia),
    );
    if citas.is_empty() && !hay_bloque {
        return None;
    }
    let Some(index) = index else {
        // Sin índice (sin bóveda) no hay fuentes: el bloque no muestra nada.
        for b in &mut doc.blocks {
            if matches!(&b.kind, BlockKind::Generated(g) if g.kind == GeneratedKind::Bibliografia) {
                b.kind = BlockKind::Group(Vec::new());
            }
        }
        // La nota depende del índice: se vuelve a dibujar cuando llegue.
        return Some(Aplicado::default());
    };
    let catalogo = catalogo(index);
    let (estilo, desconocido) = estilo_de_nota(yaml);
    let refs: Vec<&Cita> = citas.iter().collect();
    let procesado = procesar(&refs, &catalogo, estilo);

    // Las citas, en el mismo orden en que se juntaron.
    let mut resultados = procesado.citas.iter();
    for (n, block) in doc.blocks.iter_mut().enumerate() {
        let mut cambiado = false;
        visitar(std::slice::from_mut(block), &mut |inls| {
            cambiado |= reemplazar(inls, &mut resultados);
        });
        if cambiado && let Some(h) = hashes.get_mut(n) {
            *h = orbital_vault::write::hash(format!("{:?}", block.kind).as_bytes());
        }
    }

    // La bibliografía: en el primer bloque, o al final.
    let mut puesta = false;
    for (n, block) in doc.blocks.iter_mut().enumerate() {
        let BlockKind::Generated(g) = &block.kind else {
            continue;
        };
        if g.kind != GeneratedKind::Bibliografia {
            continue;
        }
        block.kind = if puesta {
            aviso("Ya hay una bibliografía en esta nota.")
        } else {
            puesta = true;
            let titulo = opciones_bloque(&g.raw);
            bibliografia(&procesado, titulo, desconocido.as_deref())
        };
        if let Some(h) = hashes.get_mut(n) {
            *h = orbital_vault::write::hash(format!("{:?}", block.kind).as_bytes());
        }
    }
    if !puesta && !procesado.bibliografia.is_empty() && !sin_bibliografia(yaml) {
        let (line, fin) = doc
            .blocks
            .last()
            .map_or((0, 0), |b| (b.line + 1, b.source.end));
        let kind = bibliografia(
            &procesado,
            TituloBibliografia::DelEstilo,
            desconocido.as_deref(),
        );
        hashes.push(orbital_vault::write::hash(format!("{kind:?}").as_bytes()));
        doc.blocks.push(Block {
            kind,
            source: fin..fin,
            line,
            id: None,
        });
    }

    let entradas = procesado
        .bibliografia
        .iter()
        .map(|e| (e.clave.clone(), e.texto.a_plano()))
        .collect();
    Some(Aplicado { entradas })
}

fn aviso(texto: &str) -> BlockKind {
    BlockKind::Paragraph(vec![Inline::Emph(vec![Inline::Text(texto.to_owned())])])
}

fn bibliografia(
    p: &Procesado,
    titulo: TituloBibliografia,
    estilo_desconocido: Option<&str>,
) -> BlockKind {
    let mut bloques = Vec::new();
    let bloque = |kind| Block {
        kind,
        source: 0..0,
        line: 0,
        id: None,
    };
    if let Some(n) = estilo_desconocido {
        bloques.push(bloque(aviso(&format!(
            "Estilo de citas «{n}» desconocido; se usa {}.",
            estilo_por_defecto().etiqueta()
        ))));
    }
    let titulo = match titulo {
        TituloBibliografia::DelEstilo => Some(p.titulo.to_owned()),
        TituloBibliografia::Propio(t) => Some(t),
        TituloBibliografia::Ninguno => None,
    };
    if let Some(t) = titulo {
        bloques.push(bloque(BlockKind::Heading {
            level: 2,
            inlines: vec![Inline::Text(t)],
        }));
    }
    for e in &p.bibliografia {
        let mut inls = Vec::new();
        if let Some(n) = e.numero {
            inls.push(Inline::Text(format!("{n}. ")));
        }
        inls.extend(a_inlines(&e.texto));
        bloques.push(bloque(BlockKind::Paragraph(vec![Inline::Styled {
            raw_spec: ENTRADA.to_owned(),
            fg: None,
            bg: None,
            children: inls,
        }])));
    }
    BlockKind::Group(bloques)
}

/// El texto de un estilo como inlines de la vista: cursiva y enlaces.
pub fn a_inlines(t: &Texto) -> Vec<Inline> {
    t.0.iter()
        .map(|tramo| match tramo {
            Tramo::Texto(s) => Inline::Text(s.clone()),
            Tramo::Cursiva(s) => Inline::Emph(vec![Inline::Text(s.clone())]),
            Tramo::Enlace { texto, url } => Inline::Link {
                url: url.clone(),
                children: vec![Inline::Text(texto.clone())],
            },
        })
        .collect()
}

/// Recorre todas las listas de inlines de los bloques (y de las notas incrustadas).
fn visitar(blocks: &mut [Block], f: &mut impl FnMut(&mut Vec<Inline>)) {
    for b in blocks {
        match &mut b.kind {
            BlockKind::Paragraph(inls)
            | BlockKind::Heading { inlines: inls, .. }
            | BlockKind::FootnoteDefinition { inlines: inls, .. } => f(inls),
            BlockKind::List { items, .. } => {
                for it in items {
                    visitar(&mut it.blocks, f);
                }
            }
            BlockKind::Table { header, rows, .. } => {
                for c in header {
                    f(c);
                }
                for r in rows {
                    for c in r {
                        f(c);
                    }
                }
            }
            BlockKind::Quote(body)
            | BlockKind::Callout { body, .. }
            | BlockKind::Seccion { body, .. }
            | BlockKind::Group(body) => visitar(body, f),
            BlockKind::Flashcard(fc) => {
                visitar(&mut fc.question, f);
                visitar(&mut fc.answer, f);
            }
            BlockKind::Spoiler(sp) => visitar(&mut sp.body, f),
            BlockKind::Transclusion(t) => {
                if let orbital_vault::render::Embed::Note { blocks, .. } = &mut t.content {
                    visitar(blocks, f);
                }
            }
            _ => {}
        }
    }
}

fn juntar(inls: &[Inline], out: &mut Vec<Cita>) {
    for i in inls {
        match i {
            Inline::Cita(c) => out.push((**c).clone()),
            Inline::Strong(c)
            | Inline::Emph(c)
            | Inline::Strike(c)
            | Inline::Spoiler(c)
            | Inline::Styled { children: c, .. } => juntar(c, out),
            _ => {}
        }
    }
}

/// Cambia cada `Inline::Cita` por su resultado. Devuelve si cambió algo.
fn reemplazar<'a>(
    inls: &mut [Inline],
    resultados: &mut impl Iterator<Item = &'a ResultadoCita>,
) -> bool {
    let mut cambiado = false;
    for i in inls.iter_mut() {
        match i {
            Inline::Cita(c) => {
                let Some(r) = resultados.next() else {
                    continue;
                };
                *i = match r {
                    ResultadoCita::Formateada(t) => {
                        let claves: Vec<&str> =
                            c.items.iter().map(|it| it.clave.as_str()).collect();
                        Inline::Link {
                            url: format!("{URL_CITA}{}", claves.join(";")),
                            children: a_inlines(t),
                        }
                    }
                    // Una cita narrativa sin fuente queda como texto: puede ser una mención
                    // (`@usuario`) y no una cita.
                    ResultadoCita::NoEncontrada { texto, .. } if c.narrativa => {
                        Inline::Text(texto.clone())
                    }
                    ResultadoCita::NoEncontrada { texto, claves } => Inline::Link {
                        url: format!("{URL_CITA_FALTA}{}", claves.join(";")),
                        children: vec![Inline::Strike(vec![Inline::Text(texto.clone())])],
                    },
                };
                cambiado = true;
            }
            Inline::Strong(c)
            | Inline::Emph(c)
            | Inline::Strike(c)
            | Inline::Spoiler(c)
            | Inline::Styled { children: c, .. } => cambiado |= reemplazar(c, resultados),
            _ => {}
        }
    }
    cambiado
}

/// El tooltip de una cita: las entradas de sus fuentes, o qué clave falta.
pub fn tooltip(url: &str, entradas: &HashMap<String, String>) -> Option<String> {
    if let Some(claves) = url.strip_prefix(URL_CITA_FALTA) {
        let lista: Vec<String> = claves.split(';').map(|c| format!("«{c}»")).collect();
        return Some(if lista.len() == 1 {
            format!("No hay ninguna fuente con la clave {}", lista[0])
        } else {
            format!("No hay ninguna fuente con las claves {}", lista.join(", "))
        });
    }
    let claves = url.strip_prefix(URL_CITA)?;
    let textos: Vec<&str> = claves
        .split(';')
        .filter_map(|c| entradas.get(c).map(String::as_str))
        .collect();
    (!textos.is_empty()).then(|| textos.join("\n\n"))
}

#[cfg(test)]
mod tests_aplicar;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tooltip_de_cita_y_de_falta() {
        let mut e = HashMap::new();
        e.insert("a".to_owned(), "Entrada A".to_owned());
        assert_eq!(tooltip("orbital-cita:a", &e).as_deref(), Some("Entrada A"));
        assert_eq!(
            tooltip("orbital-cita-falta:x", &e).as_deref(),
            Some("No hay ninguna fuente con la clave «x»")
        );
        assert_eq!(tooltip("https://x", &e), None);
    }
}
