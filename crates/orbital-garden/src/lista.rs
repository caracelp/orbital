//! Listas personales de Medios (contrato §4): una nota `type: lista-medios` cuya primera lista
//! Markdown son las obras, en orden, como wikilinks con un comentario opcional (` — …`).
//!
//! La lista se encuentra con el analizador Markdown (no con expresiones regulares) y se reescribe
//! solo su rango: lo demás del archivo queda igual byte a byte.

use std::ops::Range;

use orbital_vault::RelPath;
use pulldown_cmark::{Event, Parser, Tag, TagEnd};

/// Separador del comentario de una entrada.
pub const SEPARADOR: &str = " — ";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EntradaLista {
    /// El texto del wikilink (sin `[[ ]]`), tal cual.
    pub destino: Box<str>,
    /// La obra en la colección; `None` = no encontrada.
    pub obra: Option<u32>,
    pub comentario: Option<Box<str>>,
}

impl EntradaLista {
    pub fn nueva(destino: &str, comentario: Option<&str>) -> Self {
        EntradaLista {
            destino: destino.into(),
            obra: None,
            comentario: comentario
                .map(str::trim)
                .filter(|c| !c.is_empty())
                .map(Box::from),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lista {
    pub ruta: RelPath,
    pub titulo: Box<str>,
    pub descripcion: Option<Box<str>>,
    pub numerada: bool,
    pub entradas: Vec<EntradaLista>,
    /// Bytes de la lista Markdown en el texto (vacío al final del cuerpo si no tiene).
    pub rango_lista: Range<usize>,
}

/// Dónde empieza el cuerpo (después del frontmatter).
pub fn inicio_cuerpo(texto: &str) -> usize {
    match orbital_vault::props::markdown::locate(texto) {
        Some(r) => {
            let resto = &texto[r.end..];
            r.end + resto.find('\n').map_or(resto.len(), |i| i + 1)
        }
        None => 0,
    }
}

/// Si las propiedades son las de una lista de medios.
pub fn es_lista(valores: &[(String, orbital_vault::props::PropValue)]) -> bool {
    crate::obra::tipo_de(valores).is_some_and(|t| t.eq_ignore_ascii_case("lista-medios"))
}

impl Lista {
    /// Analiza el texto completo de la nota. `titulo` y `numerada` vienen de las propiedades.
    pub fn analizar(ruta: RelPath, titulo: &str, numerada: bool, texto: &str) -> Lista {
        let cuerpo0 = inicio_cuerpo(texto);
        let cuerpo = &texto[cuerpo0..];
        let mut descripcion: Option<Box<str>> = None;
        let mut rango_lista: Option<Range<usize>> = None;
        let mut entradas = Vec::new();
        let mut profundidad = 0usize;
        let mut parrafo: Option<Range<usize>> = None;
        for (ev, r) in Parser::new(cuerpo).into_offset_iter() {
            match ev {
                Event::Start(Tag::List(_)) => {
                    if profundidad == 0 && rango_lista.is_none() {
                        rango_lista = Some(r.clone());
                    }
                    profundidad += 1;
                }
                Event::End(TagEnd::List(_)) => {
                    profundidad = profundidad.saturating_sub(1);
                    if profundidad == 0 && rango_lista.is_some() {
                        break;
                    }
                }
                Event::Start(Tag::Item) if profundidad == 1 => {
                    if let Some(e) = entrada_de(&cuerpo[r.clone()]) {
                        entradas.push(e);
                    }
                }
                Event::Start(Tag::Paragraph) if profundidad == 0 && descripcion.is_none() => {
                    parrafo = Some(r);
                }
                Event::End(TagEnd::Paragraph) if profundidad == 0 => {
                    if let Some(p) = parrafo.take() {
                        let t = cuerpo[p].trim();
                        if !t.is_empty() && !t.starts_with('#') {
                            descripcion = Some(t.into());
                        }
                    }
                }
                _ => {}
            }
        }
        let rango_lista = match rango_lista {
            Some(r) => {
                // El analizador incluye las líneas en blanco de después: la lista termina en el
                // salto de línea de su último renglón con texto.
                let fin = r.end.min(cuerpo.len());
                let tramo = &cuerpo[r.start..fin];
                let mut fin_real = r.start + tramo.trim_end().len();
                if cuerpo[fin_real..].starts_with("\r\n") {
                    fin_real += 2;
                } else if cuerpo[fin_real..].starts_with('\n') {
                    fin_real += 1;
                }
                (cuerpo0 + r.start)..(cuerpo0 + fin_real)
            }
            None => texto.len()..texto.len(),
        };
        Lista {
            ruta,
            titulo: titulo.into(),
            descripcion,
            numerada,
            entradas,
            rango_lista,
        }
    }

    /// El texto con la lista reemplazada por `entradas` (numerada o con viñetas). Solo cambia
    /// `rango_lista`; si la nota no tenía lista, se agrega al final.
    pub fn reescribir(&self, texto: &str, entradas: &[EntradaLista], numerada: bool) -> String {
        let mut nueva = String::with_capacity(entradas.len() * 48);
        for (i, e) in entradas.iter().enumerate() {
            if numerada {
                nueva.push_str(&format!("{}. ", i + 1));
            } else {
                nueva.push_str("- ");
            }
            nueva.push_str("[[");
            nueva.push_str(&e.destino);
            nueva.push_str("]]");
            if let Some(c) = &e.comentario {
                nueva.push_str(SEPARADOR);
                nueva.push_str(c);
            }
            nueva.push('\n');
        }
        let r = self.rango_lista.clone();
        let mut out = String::with_capacity(texto.len() + nueva.len());
        out.push_str(&texto[..r.start]);
        if r.start == r.end && r.start == texto.len() {
            // Sin lista: al final, separada por una línea en blanco.
            if !out.is_empty() && !out.ends_with("\n\n") {
                if !out.ends_with('\n') {
                    out.push('\n');
                }
                if inicio_cuerpo(texto) != texto.len() {
                    out.push('\n');
                }
            }
            out.push_str(&nueva);
            return out;
        }
        // El rango original puede no terminar en salto de línea (fin del archivo).
        if !texto[r.clone()].ends_with('\n') && nueva.ends_with('\n') {
            nueva.pop();
        }
        out.push_str(&nueva);
        out.push_str(&texto[r.end..]);
        out
    }
}

/// Una entrada: el primer wikilink del elemento y el comentario después de ` — `.
fn entrada_de(item: &str) -> Option<EntradaLista> {
    let primera = item.lines().next().unwrap_or("");
    let a = primera.find("[[")?;
    let resto = &primera[a + 2..];
    let b = resto.find("]]")?;
    let destino = resto[..b].trim();
    if destino.is_empty() {
        return None;
    }
    let despues = &resto[b + 2..];
    let comentario = despues
        .trim_start()
        .strip_prefix('—')
        .or_else(|| despues.trim_start().strip_prefix("--"))
        .or_else(|| despues.trim_start().strip_prefix('-'))
        .map(str::trim);
    Some(EntradaLista::nueva(destino, comentario))
}

/// El texto de una lista nueva.
pub fn texto_lista_nueva(titulo: &str, descripcion: &str, numerada: bool, hoy: &str) -> String {
    use orbital_vault::props::PropValue;
    use orbital_vault::props::emit::{self, LineEnding};
    let mut e = vec![
        ("type", PropValue::Text("lista-medios".into())),
        ("title", PropValue::Text(titulo.trim().to_owned())),
        ("numerada", PropValue::Bool(numerada)),
    ];
    if !hoy.is_empty() {
        e.push(("agregada", PropValue::Date(hoy.to_owned())));
    }
    let mut out = format!("---\n{}---\n", emit::document(&e, LineEnding::Lf));
    let d = descripcion.trim();
    if !d.is_empty() {
        out.push_str(d);
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const TERROR: &str = "---
type: lista-medios
title: Terror de los 20
numerada: true
---
Lo mejor del expresionismo y alrededores.

1. [[Nosferatu (1922)]] — la escena de la escalera
2. [[El gabinete del doctor Caligari (1920)]]
3. [[Häxan (1922)]] — documental y pesadilla

## Pendientes de sumar

Algo más que no es la lista.
";

    fn lista() -> Lista {
        Lista::analizar(
            RelPath::new("wiki/garden/listas/Terror de los 20.md").unwrap(),
            "Terror de los 20",
            true,
            TERROR,
        )
    }

    #[test]
    fn analiza_entradas_y_descripcion() {
        let l = lista();
        assert_eq!(
            l.descripcion.as_deref(),
            Some("Lo mejor del expresionismo y alrededores.")
        );
        assert_eq!(l.entradas.len(), 3);
        assert_eq!(&*l.entradas[0].destino, "Nosferatu (1922)");
        assert_eq!(
            l.entradas[0].comentario.as_deref(),
            Some("la escena de la escalera")
        );
        assert_eq!(l.entradas[1].comentario, None);
        assert!(TERROR[l.rango_lista.clone()].starts_with("1. [[Nosferatu"));
        assert!(TERROR[l.rango_lista.clone()].ends_with("pesadilla\n"));
    }

    #[test]
    fn reescribe_solo_la_lista() {
        let l = lista();
        let mut e = l.entradas.clone();
        let cuarta = e.remove(2);
        e.insert(0, cuarta);
        let t = l.reescribir(TERROR, &e, true);
        let r = &l.rango_lista;
        assert_eq!(&t[..r.start], &TERROR[..r.start]);
        assert!(t.ends_with(&TERROR[r.end..]));
        assert!(t.contains(
            "1. [[Häxan (1922)]] — documental y pesadilla\n2. [[Nosferatu (1922)]] — la escena de la escalera\n3. [[El gabinete"
        ));
        // Ida y vuelta: sin cambios, el texto queda igual.
        assert_eq!(l.reescribir(TERROR, &l.entradas, true), TERROR);
        // Con viñetas.
        let v = l.reescribir(TERROR, &l.entradas, false);
        assert!(v.contains("- [[Nosferatu (1922)]] — la escena"));
        let l2 = Lista::analizar(l.ruta.clone(), "x", false, &v);
        assert_eq!(l2.entradas, l.entradas);
    }

    #[test]
    fn lista_vacia_y_nueva() {
        let t = texto_lista_nueva("Para releer", "Este verano.", false, "2026-12-20");
        assert!(t.starts_with("---\ntype: lista-medios\ntitle: Para releer\nnumerada: false\n"));
        let l = Lista::analizar(RelPath::new("l.md").unwrap(), "Para releer", false, &t);
        assert!(l.entradas.is_empty());
        assert_eq!(l.descripcion.as_deref(), Some("Este verano."));
        let e = vec![EntradaLista::nueva("Drácula (1897)", None)];
        let t2 = l.reescribir(&t, &e, false);
        assert!(
            t2.ends_with("Este verano.\n\n- [[Drácula (1897)]]\n"),
            "{t2}"
        );
        let l3 = Lista::analizar(l.ruta.clone(), "", false, &t2);
        assert_eq!(l3.entradas.len(), 1);
        // Sin cuerpo.
        let solo = "---\ntype: lista-medios\n---\n";
        let l4 = Lista::analizar(RelPath::new("l.md").unwrap(), "", false, solo);
        let t4 = l4.reescribir(solo, &e, true);
        assert_eq!(t4, "---\ntype: lista-medios\n---\n1. [[Drácula (1897)]]\n");
    }

    #[test]
    fn ultimo_elemento_sin_salto_final() {
        let t = "---\ntype: lista-medios\n---\n- [[A]]\n- [[B]]";
        let l = Lista::analizar(RelPath::new("l.md").unwrap(), "", false, t);
        assert_eq!(l.entradas.len(), 2);
        assert_eq!(l.reescribir(t, &l.entradas, false), t);
    }
}
