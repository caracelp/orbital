//! Parser extendido de tarjetas de estudio sobre Markdown (100 % compatible con `:::flashcard`).
//!
//! Soporta:
//! - Bloques `:::flashcard id=fc-001 [tipo=basica|doble|escribir|feynman] [mazo=...]`:
//!   - Pista opcional separada por `???` antes de `---`.
//!   - `tipo=doble` (o `reverso=si`): genera A→B y B→A con mismo `grupo_hermanas`.
//!   - `tipo=escribir`: habilita caja de texto con diff carácter por carácter.
//!   - `tipo=feynman` (o ítems `- [ ]` en el reverso): extrae `puntos_clave` para autoevaluación.
//! - **Cloze** `{{c1::respuesta}}` y `{{c1::respuesta::pista}}` (dentro de `:::flashcard`,
//!   `:::cloze` o párrafos normales).
//! - **Sintaxis rápida en línea**: `¿Pregunta? :: Respuesta` y `Término ::: Definición` (doble),
//!   sin colisionar con campos de metadatos `clave:: valor` de Orbital.

use crate::oclusion::{CajaOclusion, DatosOclusion, parsear_linea_caja};

/// Tipo de interacción de la tarjeta en sesión de repaso.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TipoTarjeta {
    Basica,
    Invertida,
    Cloze,
    Escribir,
    Feynman,
    Oclusion,
}

impl TipoTarjeta {
    pub fn etiqueta(self) -> &'static str {
        match self {
            Self::Basica => "Básica",
            Self::Invertida => "Bidireccional",
            Self::Cloze => "Hueco (Cloze)",
            Self::Escribir => "Escribir",
            Self::Feynman => "Feynman",
            Self::Oclusion => "Oclusión de imagen",
        }
    }
}

/// Tarjeta lista para estudiar, extraída de una nota Markdown de la bóveda.
#[derive(Clone, Debug, PartialEq)]
pub struct Tarjeta {
    /// Clave única en la bóveda: `<ruta de la nota>//<id en la nota>` (ej. `wiki/a.md//fc-001`,
    /// `wiki/a.md//fc-001#b`, `wiki/a.md//auto-…#c2`). Es la clave del almacén SRS: los ids de
    /// la nota (`fc-001`) se repiten entre notas y solos no alcanzan. Ver [`clave_tarjeta`].
    pub id: String,
    /// Grupo de hermanas (para enterrar hermanas hasta mañana en Cloze o bidireccionales), con la
    /// misma forma que `id`: dos notas con `fc-001` no se entierran entre sí.
    pub grupo_hermanas: String,
    pub tipo: TipoTarjeta,
    pub anverso: String,
    pub reverso: String,
    pub pista: Option<String>,
    /// Puntos clave (`- [ ] ...`) detectados en el reverso para modo Feynman / checklist.
    pub puntos_clave: Vec<String>,
    /// Datos de cajas normalizadas si la tarjeta es de tipo `Oclusion` (`024b`).
    pub oclusion: Option<DatosOclusion>,
    /// Ruta relativa de la nota madre en la bóveda (ej. `wiki/algebra.md`).
    pub ruta_nota: String,
    /// Carpeta padre de la nota (ej. `wiki/matematica`).
    pub carpeta: String,
    /// Mazo explícito (`mazo=...`) si se indicó en la apertura.
    pub mazo_explicito: Option<String>,
    /// Etiquetas heredadas de la nota + propias de la tarjeta (sin `#`).
    pub etiquetas: Vec<String>,
    /// Línea 1-based en la nota madre.
    pub linea: usize,
    /// Contexto cercano de la nota (encabezado + extracto) para el panel «Contexto vivo» (`C`).
    pub contexto: String,
}

/// Separador entre la ruta de la nota y el id de la tarjeta en [`Tarjeta::id`]. Una ruta de la
/// bóveda nunca tiene `//` (no admite componentes vacíos), así que la primera aparición separa
/// sin ambigüedad aunque el nombre del archivo o el id tengan `#` o `/`.
pub const SEPARADOR_CLAVE: &str = "//";

/// Clave de una tarjeta en la bóveda: `<ruta de la nota>//<id en la nota>`.
pub fn clave_tarjeta(ruta_nota: &str, id_en_nota: &str) -> String {
    let mut k = String::with_capacity(ruta_nota.len() + SEPARADOR_CLAVE.len() + id_en_nota.len());
    k.push_str(ruta_nota);
    k.push_str(SEPARADOR_CLAVE);
    k.push_str(id_en_nota);
    k
}

/// La clave (o ruta) `clave` después de que la nota o carpeta `desde` pasó a `hasta`; `None` si
/// no está adentro. Después de `desde` tiene que venir `/` (`//id` de una nota o `/…` de una
/// carpeta): otra nota cuyo nombre empiece igual (`a.md` y `a.mdx`) no cuenta.
pub fn clave_renombrada(clave: &str, desde: &str, hasta: &str) -> Option<String> {
    if desde.is_empty() {
        return None;
    }
    let resto = clave.strip_prefix(desde)?;
    if resto.is_empty() {
        return Some(hasta.to_owned());
    }
    resto.starts_with('/').then(|| format!("{hasta}{resto}"))
}

impl Tarjeta {
    /// El id tal como se escribe en la nota (`fc-001`, `fc-001#b`), sin la ruta.
    pub fn id_local(&self) -> &str {
        self.id
            .split_once(SEPARADOR_CLAVE)
            .map_or(self.id.as_str(), |(_, id)| id)
    }

    /// La nota o carpeta `desde` pasó a `hasta`: la tarjeta, si es de ahí, toma la ruta nueva
    /// (clave, hermanas, nota y carpeta). Devuelve si cambió.
    pub fn renombrar_ruta(&mut self, desde: &str, hasta: &str) -> bool {
        let Some(ruta) = clave_renombrada(&self.ruta_nota, desde, hasta) else {
            return false;
        };
        if let Some(id) = clave_renombrada(&self.id, desde, hasta) {
            self.id = id;
        }
        if let Some(g) = clave_renombrada(&self.grupo_hermanas, desde, hasta) {
            self.grupo_hermanas = g;
        }
        self.carpeta = carpeta_de(&ruta);
        self.ruta_nota = ruta;
        true
    }
}

/// Segmento de comparación carácter por carácter para `tipo=escribir`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SegmentoDiff {
    Igual(String),
    Sobra(String),
    Falta(String),
}

/// Resultado de comparar la respuesta escrita con la esperada.
#[derive(Clone, Debug, PartialEq)]
pub struct ResultadoEscritura {
    pub exacta: bool,
    pub similitud: f32,
    pub segmentos: Vec<SegmentoDiff>,
}

/// Hash FNV-1a 64 bits determinista para generar IDs estables sin dependencias externas.
fn fnv1a_hex(s: &str) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.as_bytes() {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:012x}")
}

/// Carpeta de una ruta relativa (`wiki/mate/induccion.md` -> `wiki/mate`).
fn carpeta_de(ruta: &str) -> String {
    ruta.rsplit_once('/')
        .map_or_else(|| "Raíz".to_owned(), |(dir, _)| dir.to_owned())
}

/// Extrae etiquetas `#tag/subtag` sencillas de un texto (fuera de código).
fn extraer_etiquetas_simples(texto: &str) -> Vec<String> {
    let mut tags = Vec::new();
    let bytes = texto.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'#'
            && (i == 0 || bytes[i - 1].is_ascii_whitespace())
            && i + 1 < bytes.len()
            && (bytes[i + 1].is_ascii_alphabetic() || bytes[i + 1] >= 0x80)
        {
            let ini = i + 1;
            let mut fin = ini;
            while fin < bytes.len()
                && !bytes[fin].is_ascii_whitespace()
                && !matches!(bytes[fin], b',' | b'.' | b';' | b':' | b')' | b']')
            {
                fin += 1;
            }
            if fin > ini
                && let Some(t) = texto.get(ini..fin)
            {
                let tl = t.to_lowercase();
                if !tags.contains(&tl) {
                    tags.push(tl);
                }
            }
            i = fin;
            continue;
        }
        i += 1;
    }
    tags
}

/// Extrae ítems `- [ ] ...` o `- [x] ...` del reverso como puntos clave de checklist Feynman.
fn extraer_puntos_clave(reverso: &str) -> Vec<String> {
    reverso
        .lines()
        .filter_map(|l| {
            let t = l.trim_start();
            let resto = t
                .strip_prefix("- [ ] ")
                .or_else(|| t.strip_prefix("- [x] "))
                .or_else(|| t.strip_prefix("- [X] "))
                .or_else(|| t.strip_prefix("* [ ] "))?;
            let limpio = resto.trim();
            (!limpio.is_empty()).then(|| limpio.to_owned())
        })
        .collect()
}

/// Atributos parseados del renglón de apertura `:::flashcard` / `:::cloze` / `:::oclusion`.
#[derive(Default)]
struct AtributosApertura {
    id: Option<String>,
    tipo: Option<String>,
    mazo: Option<String>,
    imagen: Option<String>,
    tags: Vec<String>,
    es_cloze_bloque: bool,
    es_oclusion_bloque: bool,
}

fn parsear_apertura(renglon: &str) -> Option<AtributosApertura> {
    let trim = renglon.trim();
    let (resto, es_cloze_bloque, es_oclusion_bloque) =
        if let Some(r) = trim.strip_prefix(":::flashcard") {
            (r, false, false)
        } else if let Some(r) = trim.strip_prefix(":::cloze") {
            (r, true, false)
        } else {
            let r = trim
                .strip_prefix(":::oclusion")
                .or_else(|| trim.strip_prefix(":::oclusión"))
                .or_else(|| trim.strip_prefix(":::occlusion"))?;
            (r, false, true)
        };
    if !resto.is_empty() && !resto.starts_with(char::is_whitespace) {
        return None;
    }
    let mut atr = AtributosApertura {
        es_cloze_bloque,
        es_oclusion_bloque,
        ..Default::default()
    };
    // Parsear pares `clave=valor` soportando comillas simples/dobles.
    let mut s = resto.trim();
    while !s.is_empty() {
        let Some(eq) = s.find('=') else { break };
        let clave = s[..eq].trim().to_ascii_lowercase();
        let after = s[eq + 1..].trim_start();
        let (valor, siguiente) =
            if let Some(q) = after.chars().next().filter(|&c| c == '"' || c == '\'') {
                let inner = &after[q.len_utf8()..];
                if let Some(cierre) = inner.find(q) {
                    (
                        &inner[..cierre],
                        inner[cierre + q.len_utf8()..].trim_start(),
                    )
                } else {
                    (inner, "")
                }
            } else {
                let fin = after.find(char::is_whitespace).unwrap_or(after.len());
                (&after[..fin], after[fin..].trim_start())
            };
        if !valor.is_empty() {
            match clave.as_str() {
                "id" => atr.id = Some(valor.to_owned()),
                "tipo" | "type" => atr.tipo = Some(valor.to_ascii_lowercase()),
                "reverso" | "doble" if matches!(valor, "si" | "sí" | "true" | "1") => {
                    atr.tipo = Some("doble".to_owned());
                }
                "mazo" | "deck" => atr.mazo = Some(valor.to_owned()),
                "imagen" | "image" | "img" => atr.imagen = Some(valor.to_owned()),
                "tags" | "etiquetas" => {
                    for t in valor.split(',') {
                        let tl = t.trim().trim_start_matches('#').to_lowercase();
                        if !tl.is_empty() && !atr.tags.contains(&tl) {
                            atr.tags.push(tl);
                        }
                    }
                }
                _ => {}
            }
        }
        s = siguiente;
    }
    Some(atr)
}

/// Un hueco Cloze `{{cN::respuesta}}` o `{{cN::respuesta::pista}}`.
#[derive(Clone, Debug)]
struct HuecoCloze {
    inicio: usize,
    fin: usize,
    indice: u32,
    respuesta: String,
    pista: Option<String>,
}

fn encontrar_clozes(texto: &str) -> Vec<HuecoCloze> {
    let mut out = Vec::new();
    let mut pos = 0;
    while let Some(rel) = texto[pos..].find("{{c") {
        let ini = pos + rel;
        let resto = &texto[ini + 3..];
        let digitos: String = resto.chars().take_while(|c| c.is_ascii_digit()).collect();
        if digitos.is_empty() {
            pos = ini + 3;
            continue;
        }
        let Ok(indice) = digitos.parse::<u32>() else {
            pos = ini + 3;
            continue;
        };
        let after_num = &resto[digitos.len()..];
        let Some(after_sep) = after_num.strip_prefix("::") else {
            pos = ini + 3;
            continue;
        };
        let Some(fin_rel) = after_sep.find("}}") else {
            break;
        };
        let contenido = &after_sep[..fin_rel];
        let fin = ini + 3 + digitos.len() + 2 + fin_rel + 2;
        let (respuesta, pista) = match contenido.split_once("::") {
            Some((r, p)) => (r.trim().to_owned(), Some(p.trim().to_owned())),
            None => (contenido.trim().to_owned(), None),
        };
        if !respuesta.is_empty() {
            out.push(HuecoCloze {
                inicio: ini,
                fin,
                indice,
                respuesta,
                pista,
            });
        }
        pos = fin;
    }
    out
}

/// Construye `(anverso, reverso)` para el índice Cloze `objetivo`.
fn render_cloze(texto: &str, huecos: &[HuecoCloze], objetivo: u32) -> (String, String) {
    let mut anverso = String::with_capacity(texto.len());
    let mut reverso = String::with_capacity(texto.len());
    let mut cur = 0;
    for h in huecos {
        if h.inicio > cur {
            anverso.push_str(&texto[cur..h.inicio]);
            reverso.push_str(&texto[cur..h.inicio]);
        }
        if h.indice == objetivo {
            match &h.pista {
                Some(p) if !p.is_empty() => anverso.push_str(&format!("[… {p} …]")),
                _ => anverso.push_str("[…]"),
            }
            reverso.push_str(&format!("**{}**", h.respuesta));
        } else {
            anverso.push_str(&h.respuesta);
            reverso.push_str(&h.respuesta);
        }
        cur = h.fin;
    }
    if cur < texto.len() {
        anverso.push_str(&texto[cur..]);
        reverso.push_str(&texto[cur..]);
    }
    (anverso.trim().to_owned(), reverso.trim().to_owned())
}

/// Indica si una línea es un par rápido en línea `Pregunta :: Respuesta` o `A ::: B`, sin
/// confundirlo con metadatos `clave:: valor` ni URLs `https://`.
fn parsear_linea_rapida(linea: &str) -> Option<(String, String, bool)> {
    let trim = linea.trim();
    if trim.is_empty()
        || trim.starts_with('#')
        || trim.starts_with('>')
        || trim.starts_with(":::")
        || trim.starts_with("```")
        || trim.starts_with("http://")
        || trim.starts_with("https://")
    {
        return None;
    }
    // Quitar viñeta de lista `- ` si la hubiera.
    let limpia = trim
        .strip_prefix("- ")
        .or_else(|| trim.strip_prefix("* "))
        .unwrap_or(trim);

    // 1. Bidireccional explícito: `A ::: B` (con espacios alrededor).
    if let Some((izq, der)) = limpia.split_once(" ::: ") {
        let a = izq.trim();
        let b = der.trim();
        if !a.is_empty() && !b.is_empty() {
            return Some((a.to_owned(), b.to_owned(), true));
        }
    }
    // 2. Unidireccional rápido: `Pregunta :: Respuesta` (exigiendo espacio antes de `::` para no
    //    chocar jamás con campos Orbital `clave:: valor` ni `tipo:: [[Nota]]`).
    if let Some((izq, der)) = limpia.split_once(" :: ") {
        let a = izq.trim();
        let b = der.trim();
        if a.len() >= 4 && !b.is_empty() && !a.contains("http") {
            return Some((a.to_owned(), b.to_owned(), false));
        }
    }
    None
}

/// Extrae todas las tarjetas de estudio de una nota Markdown (bloques `:::flashcard`, `:::cloze`,
/// huecos Cloze en párrafos y sintaxis rápida ` :: ` / ` ::: `).
pub fn extraer_tarjetas_nota(ruta_nota: &str, texto: &str) -> Vec<Tarjeta> {
    let mut out = Vec::new();
    let carpeta = carpeta_de(ruta_nota);
    let tags_nota = extraer_etiquetas_simples(texto);

    let lineas: Vec<&str> = texto.lines().collect();
    let mut i = 0usize;
    let mut en_frontmatter = texto.starts_with("---\n") || texto.starts_with("---\r\n");
    let mut en_codigo: Option<char> = None;
    let mut ultimo_encabezado = String::new();

    while i < lineas.len() {
        let linea = lineas[i];
        let trim = linea.trim();
        let num_linea = i + 1;

        if en_frontmatter {
            if i > 0 && (trim == "---" || trim == "...") {
                en_frontmatter = false;
            }
            i += 1;
            continue;
        }

        if let Some(marca) = en_codigo {
            if trim.starts_with(marca)
                && trim.chars().take_while(|&c| c == marca).count() >= 3
                && trim.trim_matches(marca).trim().is_empty()
            {
                en_codigo = None;
            }
            i += 1;
            continue;
        }
        if trim.starts_with("```") || trim.starts_with("~~~") {
            en_codigo = trim.chars().next();
            i += 1;
            continue;
        }
        if trim.starts_with('#') {
            ultimo_encabezado = trim.trim_start_matches('#').trim().to_owned();
            i += 1;
            continue;
        }

        // ── Caso 1: Bloque `:::flashcard` o `:::cloze` ──
        if let Some(atr) = parsear_apertura(linea) {
            let mut j = i + 1;
            let mut sep: Option<usize> = None;
            let mut hint_sep: Option<usize> = None;
            let mut cod_interno: Option<char> = None;
            let mut cierre = None;

            while j < lineas.len() {
                let lt = lineas[j].trim();
                if let Some(m) = cod_interno {
                    if lt.starts_with(m)
                        && lt.chars().take_while(|&c| c == m).count() >= 3
                        && lt.trim_matches(m).trim().is_empty()
                    {
                        cod_interno = None;
                    }
                    j += 1;
                    continue;
                }
                if lt.starts_with("```") || lt.starts_with("~~~") {
                    cod_interno = lt.chars().next();
                    j += 1;
                    continue;
                }
                if lt == ":::" {
                    cierre = Some(j);
                    break;
                }
                if sep.is_none() && hint_sep.is_none() && lt == "???" {
                    hint_sep = Some(j);
                } else if sep.is_none() && lt == "---" {
                    sep = Some(j);
                }
                j += 1;
            }

            if let Some(fin_idx) = cierre {
                let cuerpo_completo = lineas[i + 1..fin_idx].join("\n");
                let (anverso_raw, pista, reverso_raw) = match (hint_sep, sep) {
                    (Some(h), Some(s)) if h < s => (
                        lineas[i + 1..h].join("\n").trim().to_owned(),
                        Some(lineas[h + 1..s].join("\n").trim().to_owned())
                            .filter(|p| !p.is_empty()),
                        lineas[s + 1..fin_idx].join("\n").trim().to_owned(),
                    ),
                    (_, Some(s)) => (
                        lineas[i + 1..s].join("\n").trim().to_owned(),
                        None,
                        lineas[s + 1..fin_idx].join("\n").trim().to_owned(),
                    ),
                    _ => (cuerpo_completo.trim().to_owned(), None, String::new()),
                };

                // Los ids automáticos no llevan la ruta en el hash: la clave ya la tiene adelante
                // y así sobreviven a renombrar la nota.
                let base_id = clave_tarjeta(
                    ruta_nota,
                    &atr.id.clone().unwrap_or_else(|| {
                        format!(
                            "auto-{}",
                            fnv1a_hex(&format!("{anverso_raw}|{reverso_raw}"))
                        )
                    }),
                );
                let mut etiquetas = tags_nota.clone();
                for t in atr.tags {
                    if !etiquetas.contains(&t) {
                        etiquetas.push(t);
                    }
                }
                let contexto = construir_contexto(&ultimo_encabezado, &lineas, i, fin_idx);

                // ¿Es un bloque de oclusión de imagen (`:::oclusion imagen="..."`)?
                if atr.es_oclusion_bloque {
                    if let Some(imagen) = atr.imagen.clone() {
                        let cajas: Vec<CajaOclusion> = lineas[i + 1..fin_idx]
                            .iter()
                            .enumerate()
                            .filter_map(|(k, l)| parsear_linea_caja(l, (k + 1) as u32))
                            .collect();
                        for (idx_caja, caja) in cajas.iter().enumerate() {
                            let anv =
                                format!("Identificá la región #{} en `{}`", caja.id_caja, imagen);
                            let rev = if caja.etiqueta.is_empty() {
                                format!("Región #{} revelada", caja.id_caja)
                            } else {
                                caja.etiqueta.clone()
                            };
                            out.push(Tarjeta {
                                id: format!("{base_id}#o{}", caja.id_caja),
                                grupo_hermanas: base_id.clone(),
                                tipo: TipoTarjeta::Oclusion,
                                anverso: anv,
                                reverso: rev,
                                pista: None,
                                puntos_clave: Vec::new(),
                                oclusion: Some(DatosOclusion {
                                    imagen: imagen.clone(),
                                    cajas: cajas.clone(),
                                    caja_activa: idx_caja,
                                }),
                                ruta_nota: ruta_nota.to_owned(),
                                carpeta: carpeta.clone(),
                                mazo_explicito: atr.mazo.clone(),
                                etiquetas: etiquetas.clone(),
                                linea: num_linea,
                                contexto: contexto.clone(),
                            });
                        }
                    }
                    i = fin_idx + 1;
                    continue;
                }

                // ¿Contiene huecos Cloze?
                let huecos = encontrar_clozes(&anverso_raw);
                if atr.es_cloze_bloque || !huecos.is_empty() {
                    let mut indices: Vec<u32> = huecos.iter().map(|h| h.indice).collect();
                    indices.sort_unstable();
                    indices.dedup();
                    for idx_c in indices {
                        let (front, mut back) = render_cloze(&anverso_raw, &huecos, idx_c);
                        if !reverso_raw.is_empty() {
                            back.push_str("\n\n");
                            back.push_str(&reverso_raw);
                        }
                        out.push(Tarjeta {
                            id: format!("{base_id}#c{idx_c}"),
                            grupo_hermanas: base_id.clone(),
                            tipo: TipoTarjeta::Cloze,
                            anverso: front,
                            reverso: back,
                            pista: pista.clone(),
                            puntos_clave: Vec::new(),
                            oclusion: None,
                            ruta_nota: ruta_nota.to_owned(),
                            carpeta: carpeta.clone(),
                            mazo_explicito: atr.mazo.clone(),
                            etiquetas: etiquetas.clone(),
                            linea: num_linea,
                            contexto: contexto.clone(),
                        });
                    }
                } else if !anverso_raw.is_empty() {
                    let puntos = extraer_puntos_clave(&reverso_raw);
                    let tipo_str = atr.tipo.as_deref().unwrap_or("");
                    let es_doble = matches!(tipo_str, "doble" | "invertida" | "bidireccional");
                    let tipo = if es_doble {
                        TipoTarjeta::Invertida
                    } else if matches!(tipo_str, "escribir" | "texto" | "type") {
                        TipoTarjeta::Escribir
                    } else if matches!(tipo_str, "feynman" | "checklist") || !puntos.is_empty() {
                        TipoTarjeta::Feynman
                    } else {
                        TipoTarjeta::Basica
                    };

                    out.push(Tarjeta {
                        id: if es_doble {
                            format!("{base_id}#a")
                        } else {
                            base_id.clone()
                        },
                        grupo_hermanas: base_id.clone(),
                        tipo,
                        anverso: anverso_raw.clone(),
                        reverso: reverso_raw.clone(),
                        pista: pista.clone(),
                        puntos_clave: puntos.clone(),
                        oclusion: None,
                        ruta_nota: ruta_nota.to_owned(),
                        carpeta: carpeta.clone(),
                        mazo_explicito: atr.mazo.clone(),
                        etiquetas: etiquetas.clone(),
                        linea: num_linea,
                        contexto: contexto.clone(),
                    });

                    if es_doble && !reverso_raw.is_empty() {
                        out.push(Tarjeta {
                            id: format!("{base_id}#b"),
                            grupo_hermanas: base_id,
                            tipo: TipoTarjeta::Invertida,
                            anverso: reverso_raw,
                            reverso: anverso_raw,
                            pista,
                            puntos_clave: Vec::new(),
                            oclusion: None,
                            ruta_nota: ruta_nota.to_owned(),
                            carpeta: carpeta.clone(),
                            mazo_explicito: atr.mazo,
                            etiquetas,
                            linea: num_linea,
                            contexto,
                        });
                    }
                }
                i = fin_idx + 1;
                continue;
            }
        }

        // ── Caso 2: Cloze en línea suelta (`{{c1::...}}`) ──
        if trim.contains("{{c") {
            let huecos = encontrar_clozes(trim);
            if !huecos.is_empty() {
                let base_id = clave_tarjeta(ruta_nota, &format!("cloze-{}", fnv1a_hex(trim)));
                let contexto = construir_contexto(&ultimo_encabezado, &lineas, i, i);
                let mut indices: Vec<u32> = huecos.iter().map(|h| h.indice).collect();
                indices.sort_unstable();
                indices.dedup();
                for idx_c in indices {
                    let (front, back) = render_cloze(trim, &huecos, idx_c);
                    out.push(Tarjeta {
                        id: format!("{base_id}#c{idx_c}"),
                        grupo_hermanas: base_id.clone(),
                        tipo: TipoTarjeta::Cloze,
                        anverso: front,
                        reverso: back,
                        pista: None,
                        puntos_clave: Vec::new(),
                        oclusion: None,
                        ruta_nota: ruta_nota.to_owned(),
                        carpeta: carpeta.clone(),
                        mazo_explicito: None,
                        etiquetas: tags_nota.clone(),
                        linea: num_linea,
                        contexto: contexto.clone(),
                    });
                }
                i += 1;
                continue;
            }
        }

        // ── Caso 3: Sintaxis rápida en línea `Pregunta :: Respuesta` o `A ::: B` ──
        if let Some((front, back, doble)) = parsear_linea_rapida(linea) {
            let base_id = clave_tarjeta(
                ruta_nota,
                &format!("rap-{}", fnv1a_hex(&format!("{front}|{back}"))),
            );
            let contexto = construir_contexto(&ultimo_encabezado, &lineas, i, i);
            out.push(Tarjeta {
                id: if doble {
                    format!("{base_id}#a")
                } else {
                    base_id.clone()
                },
                grupo_hermanas: base_id.clone(),
                tipo: if doble {
                    TipoTarjeta::Invertida
                } else {
                    TipoTarjeta::Basica
                },
                anverso: front.clone(),
                reverso: back.clone(),
                pista: None,
                puntos_clave: Vec::new(),
                oclusion: None,
                ruta_nota: ruta_nota.to_owned(),
                carpeta: carpeta.clone(),
                mazo_explicito: None,
                etiquetas: tags_nota.clone(),
                linea: num_linea,
                contexto: contexto.clone(),
            });
            if doble {
                out.push(Tarjeta {
                    id: format!("{base_id}#b"),
                    grupo_hermanas: base_id,
                    tipo: TipoTarjeta::Invertida,
                    anverso: back,
                    reverso: front,
                    pista: None,
                    puntos_clave: Vec::new(),
                    oclusion: None,
                    ruta_nota: ruta_nota.to_owned(),
                    carpeta: carpeta.clone(),
                    mazo_explicito: None,
                    etiquetas: tags_nota.clone(),
                    linea: num_linea,
                    contexto,
                });
            }
        }

        i += 1;
    }

    out
}

fn construir_contexto(encabezado: &str, lineas: &[&str], ini: usize, fin: usize) -> String {
    let mut partes = Vec::new();
    if !encabezado.is_empty() {
        partes.push(format!("Sección: {encabezado}"));
    }
    let antes_ini = ini.saturating_sub(2);
    let antes: String = lineas[antes_ini..ini]
        .iter()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty() && !l.starts_with(":::"))
        .collect::<Vec<_>>()
        .join(" ");
    if !antes.is_empty() {
        partes.push(antes);
    }
    let despues_fin = (fin + 3).min(lineas.len());
    if fin + 1 < despues_fin {
        let despues: String = lineas[fin + 1..despues_fin]
            .iter()
            .map(|l| l.trim())
            .filter(|l| !l.is_empty() && !l.starts_with(":::"))
            .collect::<Vec<_>>()
            .join(" ");
        if !despues.is_empty() {
            partes.push(despues);
        }
    }
    let unido = partes.join("\n");
    if unido.chars().count() > 280 {
        let cut: String = unido.chars().take(277).collect();
        format!("{cut}…")
    } else {
        unido
    }
}

/// Compara una respuesta escrita por la usuaria con la respuesta esperada carácter por carácter
/// (LCS ligero en Rust puro, útil para `tipo=escribir`).
pub fn comparar_respuesta_escrita(escrita: &str, esperada: &str) -> ResultadoEscritura {
    let a: Vec<char> = escrita.trim().chars().collect();
    let b: Vec<char> = esperada.trim().chars().collect();
    if a.is_empty() && b.is_empty() {
        return ResultadoEscritura {
            exacta: true,
            similitud: 1.0,
            segmentos: Vec::new(),
        };
    }
    let a_low: Vec<char> = a.iter().flat_map(|c| c.to_lowercase()).collect();
    let b_low: Vec<char> = b.iter().flat_map(|c| c.to_lowercase()).collect();
    let exacta = a_low == b_low;

    // Programación dinámica LCS (acotada a 400 chars para garantizar O(1) ms en Celeron).
    let n = a.len().min(400);
    let m = b.len().min(400);
    let mut dp = vec![vec![0u16; m + 1]; n + 1];
    for i in (0..n).rev() {
        let ca: String = a[i].to_lowercase().collect();
        for j in (0..m).rev() {
            let cb: String = b[j].to_lowercase().collect();
            dp[i][j] = if ca == cb {
                dp[i + 1][j + 1] + 1
            } else {
                dp[i + 1][j].max(dp[i][j + 1])
            };
        }
    }

    let mut segs: Vec<SegmentoDiff> = Vec::new();
    let (mut i, mut j) = (0, 0);
    let push_seg =
        |segs: &mut Vec<SegmentoDiff>, nuevo: SegmentoDiff| match (segs.last_mut(), nuevo) {
            (Some(SegmentoDiff::Igual(s)), SegmentoDiff::Igual(t))
            | (Some(SegmentoDiff::Sobra(s)), SegmentoDiff::Sobra(t))
            | (Some(SegmentoDiff::Falta(s)), SegmentoDiff::Falta(t)) => s.push_str(&t),
            (_, n) => segs.push(n),
        };
    while i < n && j < m {
        let ca: String = a[i].to_lowercase().collect();
        let cb: String = b[j].to_lowercase().collect();
        if ca == cb {
            push_seg(&mut segs, SegmentoDiff::Igual(b[j].to_string()));
            i += 1;
            j += 1;
        } else if dp[i + 1][j] >= dp[i][j + 1] {
            push_seg(&mut segs, SegmentoDiff::Sobra(a[i].to_string()));
            i += 1;
        } else {
            push_seg(&mut segs, SegmentoDiff::Falta(b[j].to_string()));
            j += 1;
        }
    }
    while i < n {
        push_seg(&mut segs, SegmentoDiff::Sobra(a[i].to_string()));
        i += 1;
    }
    while j < m {
        push_seg(&mut segs, SegmentoDiff::Falta(b[j].to_string()));
        j += 1;
    }

    let lcs = dp[0][0] as f32;
    let max_len = n.max(m).max(1) as f32;
    ResultadoEscritura {
        exacta,
        similitud: (lcs / max_len).clamp(0.0, 1.0),
        segmentos: segs,
    }
}

/// Recomienda una calificación según cuántos puntos clave de checklist Feynman se cubrieron.
pub fn recomendar_calificacion_feynman(marcados: usize, total: usize) -> crate::fsrs::Calificacion {
    use crate::fsrs::Calificacion;
    if total == 0 {
        return Calificacion::Bien;
    }
    let ratio = marcados as f32 / total as f32;
    if ratio < 0.45 {
        Calificacion::OtraVez
    } else if ratio < 0.75 {
        Calificacion::Dificil
    } else if ratio < 0.99 {
        Calificacion::Bien
    } else {
        Calificacion::Facil
    }
}
