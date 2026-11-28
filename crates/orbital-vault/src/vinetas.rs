//! Viñetas jerárquicas y formato contextual para listas en Lectura (075).
//!
//! Inspirado en *Better Bullets*: analiza la profundidad real de subárbol de cada ítem (hoja,
//! padre, abuelo), numera automáticamente los hijos inmediatos de un padre terminado en `:`, y
//! aplica reglas contextuales (`Nota:`, `Término | Definición`, `!`, `ej. `, paréntesis, comillas
//! y años de 4 dígitos) sin tocar nunca el Markdown en disco.

use crate::render::{BlockKind, ListItem};

/// Profundidad de subárbol de un ítem de lista:
/// - `0`: hoja (sin sublistas).
/// - `1`: padre (tiene sublistas cuyas entradas son hojas).
/// - `2`: abuelo (tiene sublistas que a su vez contienen sublistas).
pub fn profundidad_sublista(item: &ListItem) -> u8 {
    let mut max_prof = 0u8;
    for b in &item.blocks {
        if let BlockKind::List { items, .. } = &b.kind {
            let mut sub_max = 0u8;
            for hijo in items {
                sub_max = sub_max.max(profundidad_sublista(hijo));
                if sub_max >= 1 {
                    break;
                }
            }
            max_prof = max_prof.max((sub_max + 1).min(2));
        }
    }
    max_prof
}

/// Símbolo de viñeta para listas sin numerar según profundidad de subárbol.
pub fn simbolo_jerarquico(profundidad: u8) -> &'static str {
    match profundidad {
        2.. => "⇒",
        1 => "→",
        _ => "•",
    }
}

/// Si un ítem padre termina en `:`, sus hijos inmediatos se numeran (`1.`, `2.`, …).
pub fn padre_numera_hijos(texto_plano: &str) -> bool {
    let t = texto_plano.trim_end();
    t.ends_with(':') && !t.ends_with("::")
}

/// Regla contextual detectada a nivel de línea de un ítem de lista.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReglaLinea {
    /// `Nota: ...` / `Note: ...` (viñeta `*`, prefijo acentuado, resto en cursiva).
    Nota { prefijo: String, resto: String },
    /// `Término | Definición` (término en negrita acentuada, definición en cursiva).
    Definicion { termino: String, definicion: String },
    /// Termina con `!` (negrita acentuada; el `!` de control se oculta al leer).
    Importante { texto: String },
    /// Empieza con `ej. ` / `ex. ` (prefijo tenue + ejemplo en cursiva).
    Ejemplo { prefijo: String, resto: String },
    /// Línea normal (se aplican solo micro-reglas de paréntesis, comillas y años).
    Normal,
}

/// Analiza el texto plano de la primera línea de un ítem de lista para detectar reglas contextuales.
pub fn analizar_regla_linea(texto: &str) -> ReglaLinea {
    let t = texto.trim();
    if t.is_empty() {
        return ReglaLinea::Normal;
    }
    // 1. Nota: / Note:
    for pref in ["Nota:", "nota:", "Note:", "note:"] {
        if let Some(resto) = t.strip_prefix(pref) {
            return ReglaLinea::Nota {
                prefijo: pref.to_owned(),
                resto: resto.trim_start().to_owned(),
            };
        }
    }
    // 2. Ejemplo: ej. / ex.
    for pref in ["ej. ", "Ej. ", "ex. ", "Ex. "] {
        if let Some(resto) = t.strip_prefix(pref) {
            return ReglaLinea::Ejemplo {
                prefijo: pref.trim_end().to_owned(),
                resto: resto.to_owned(),
            };
        }
    }
    // 3. Definición: `Término | Definición` (fuera de `[[...]]`)
    if let Some(pos) = buscar_pipe_fuera_de_enlaces(t) {
        let term = t[..pos].trim();
        let def = t[pos + 1..].trim();
        if !term.is_empty() && !def.is_empty() {
            return ReglaLinea::Definicion {
                termino: term.to_owned(),
                definicion: def.to_owned(),
            };
        }
    }
    // 4. Línea importante terminada en `!` único (no `!!` ni URL).
    if t.ends_with('!') && !t.ends_with("!!") && t.len() > 1 {
        let sin = t[..t.len() - 1].trim_end();
        if !sin.is_empty() {
            return ReglaLinea::Importante {
                texto: sin.to_owned(),
            };
        }
    }
    ReglaLinea::Normal
}

/// Estilo de un micro-segmento dentro de una línea de lista.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EstiloSegmento {
    Normal,
    Cursiva,
    Subrayado,
}

/// Aplica las micro-reglas de *Better Bullets* sobre texto plano:
/// - `(paréntesis)` → cursiva
/// - `"comillas"` y `“comillas”` → cursiva
/// - Años de 4 dígitos (`1000`–`2999`) → subrayado
pub fn segmentar_micro_reglas(texto: &str) -> Vec<(EstiloSegmento, String)> {
    let mut out: Vec<(EstiloSegmento, String)> = Vec::new();
    let bytes = texto.as_bytes();
    let mut i = 0usize;
    let mut normal_ini = 0usize;

    let empujar_normal = |out: &mut Vec<(EstiloSegmento, String)>, desde: usize, hasta: usize| {
        if hasta > desde {
            out.push((EstiloSegmento::Normal, texto[desde..hasta].to_owned()));
        }
    };

    while i < bytes.len() {
        let resto = &texto[i..];
        let Some(ch) = resto.chars().next() else {
            break;
        };
        // (paréntesis)
        if ch == '('
            && let Some(cierre) = resto[1..].find(')')
            && cierre > 0
        {
            empujar_normal(&mut out, normal_ini, i);
            let fin = i + 1 + cierre + 1;
            out.push((EstiloSegmento::Cursiva, texto[i..fin].to_owned()));
            i = fin;
            normal_ini = i;
            continue;
        }
        // "comillas rectas"
        if ch == '"'
            && let Some(cierre) = resto[1..].find('"')
            && cierre > 0
        {
            empujar_normal(&mut out, normal_ini, i);
            let fin = i + 1 + cierre + 1;
            out.push((EstiloSegmento::Cursiva, texto[i..fin].to_owned()));
            i = fin;
            normal_ini = i;
            continue;
        }
        // “comillas tipográficas”
        if ch == '“'
            && let Some(cierre) = resto[ch.len_utf8()..].find('”')
            && cierre > 0
        {
            empujar_normal(&mut out, normal_ini, i);
            let fin = i + ch.len_utf8() + cierre + '”'.len_utf8();
            out.push((EstiloSegmento::Cursiva, texto[i..fin].to_owned()));
            i = fin;
            normal_ini = i;
            continue;
        }
        // Año de 4 dígitos aislado (1000..=2999)
        if ch.is_ascii_digit()
            && i + 4 <= bytes.len()
            && bytes[i..i + 4].iter().all(u8::is_ascii_digit)
        {
            let prev_ok = i == 0
                || texto[..i]
                    .chars()
                    .next_back()
                    .is_none_or(|c| !c.is_alphanumeric());
            let next_ok = i + 4 == bytes.len()
                || texto[i + 4..]
                    .chars()
                    .next()
                    .is_none_or(|c| !c.is_alphanumeric());
            let anio: u32 = texto[i..i + 4].parse().unwrap_or(0);
            if prev_ok && next_ok && (1000..=2999).contains(&anio) {
                empujar_normal(&mut out, normal_ini, i);
                out.push((EstiloSegmento::Subrayado, texto[i..i + 4].to_owned()));
                i += 4;
                normal_ini = i;
                continue;
            }
        }
        i += ch.len_utf8();
    }
    empujar_normal(&mut out, normal_ini, bytes.len());
    out
}

fn buscar_pipe_fuera_de_enlaces(s: &str) -> Option<usize> {
    let mut corchetes = 0usize;
    for (idx, c) in s.char_indices() {
        match c {
            '[' => corchetes += 1,
            ']' => corchetes = corchetes.saturating_sub(1),
            '|' if corchetes == 0 => return Some(idx),
            _ => {}
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::render_markdown;

    #[test]
    fn jerarquia_abuelo_padre_hoja_y_colon_numera() {
        let doc = render_markdown("- Abuelo:\n  - Padre:\n    - Hoja\n");
        let BlockKind::List { items, .. } = &doc.blocks[0].kind else {
            panic!("esperaba lista");
        };
        assert_eq!(profundidad_sublista(&items[0]), 2);
        assert_eq!(simbolo_jerarquico(2), "⇒");
        assert!(padre_numera_hijos("Abuelo:"));
        assert!(!padre_numera_hijos("campo::"));
    }

    #[test]
    fn reglas_contextuales_y_micro_reglas() {
        assert_eq!(
            analizar_regla_linea("Nota: revisar fuentes"),
            ReglaLinea::Nota {
                prefijo: "Nota:".into(),
                resto: "revisar fuentes".into()
            }
        );
        assert_eq!(
            analizar_regla_linea("Entropía | Medida de desorden"),
            ReglaLinea::Definicion {
                termino: "Entropía".into(),
                definicion: "Medida de desorden".into()
            }
        );
        assert_eq!(
            analizar_regla_linea("Clave fundamental!"),
            ReglaLinea::Importante {
                texto: "Clave fundamental".into()
            }
        );
        assert_eq!(
            analizar_regla_linea("ej. agua hirviendo"),
            ReglaLinea::Ejemplo {
                prefijo: "ej.".into(),
                resto: "agua hirviendo".into()
            }
        );

        let segs = segmentar_micro_reglas("En 1745 (Europa) dijo \"hola\"");
        assert!(segs.contains(&(EstiloSegmento::Subrayado, "1745".into())));
        assert!(segs.contains(&(EstiloSegmento::Cursiva, "(Europa)".into())));
        assert!(segs.contains(&(EstiloSegmento::Cursiva, "\"hola\"".into())));
    }
}
