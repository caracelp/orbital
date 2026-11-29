//! Generador inteligente offline de flashcards a partir de una nota Markdown (0 IA, < 1 ms).
//!
//! Detecta automáticamente candidatos en:
//! 1. Definiciones en negrita (`**Término**: explicación` o `- **Término** — explicación`).
//! 2. Listas tipo `Término | Definición`.
//! 3. Callouts académicos (`> [!definition]`, `> [!theorem]`, `> [!important]`, `> [!tip]`).
//! 4. Resaltados `==texto clave==` (propuestos como tarjetas **Cloze** `{{c1::…}}`).
//! 5. Filas de tablas Markdown de 2 columnas.

use std::collections::HashSet;

use crate::parser::{TipoTarjeta, extraer_tarjetas_nota};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OrigenPropuesta {
    Definicion,
    Callout,
    ResaltadoCloze,
    Tabla,
}

impl OrigenPropuesta {
    pub fn etiqueta(self) -> &'static str {
        match self {
            Self::Definicion => "Definición",
            Self::Callout => "Callout",
            Self::ResaltadoCloze => "Resaltado (Cloze)",
            Self::Tabla => "Tabla",
        }
    }
}

/// Tarjeta candidata propuesta a partir de una nota existente.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PropuestaTarjeta {
    pub origen: OrigenPropuesta,
    pub tipo: TipoTarjeta,
    pub anverso: String,
    pub reverso: String,
    /// Bloque Markdown listo para insertar al final de la nota.
    pub markdown: String,
}

fn normalizar_clave(s: &str) -> String {
    s.trim()
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric() || c.is_whitespace())
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn id_propuesta(n: usize, texto: &str) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in texto.as_bytes() {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("gen-{}-{:04x}", n + 1, h & 0xffff)
}

/// Escanea una nota Markdown y devuelve propuestas de flashcards sin duplicar tarjetas existentes.
pub fn proponer_desde_nota(ruta_nota: &str, md: &str) -> Vec<PropuestaTarjeta> {
    let existentes = extraer_tarjetas_nota(ruta_nota, md);
    let mut vistas: HashSet<String> = existentes
        .into_iter()
        .map(|t| normalizar_clave(&t.anverso))
        .collect();

    let mut out = Vec::new();
    let lineas: Vec<&str> = md.lines().collect();
    let mut i = 0usize;
    let mut en_fm = md.starts_with("---\n") || md.starts_with("---\r\n");
    let mut en_codigo: Option<char> = None;
    let mut en_tarjeta = false;

    let mut agregar =
        |origen: OrigenPropuesta, tipo: TipoTarjeta, anverso: String, reverso: String| {
            let clave = normalizar_clave(&anverso);
            if clave.len() < 4 || !vistas.insert(clave) {
                return;
            }
            let id = id_propuesta(out.len(), &anverso);
            let markdown = if tipo == TipoTarjeta::Cloze {
                format!(":::cloze id={id}\n{anverso}\n:::")
            } else {
                format!(":::flashcard id={id}\n{anverso}\n---\n{reverso}\n:::")
            };
            out.push(PropuestaTarjeta {
                origen,
                tipo,
                anverso,
                reverso,
                markdown,
            });
        };

    while i < lineas.len() {
        let l = lineas[i];
        let trim = l.trim();

        if en_fm {
            if i > 0 && (trim == "---" || trim == "...") {
                en_fm = false;
            }
            i += 1;
            continue;
        }
        if let Some(m) = en_codigo {
            if trim.starts_with(m)
                && trim.chars().take_while(|&c| c == m).count() >= 3
                && trim.trim_matches(m).trim().is_empty()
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
        if trim.starts_with(":::flashcard")
            || trim.starts_with(":::cloze")
            || trim.starts_with(":::oclusion")
        {
            en_tarjeta = true;
            i += 1;
            continue;
        }
        if en_tarjeta {
            if trim == ":::" {
                en_tarjeta = false;
            }
            i += 1;
            continue;
        }

        // 1. Callouts académicos (`> [!definition]`, `> [!theorem]`, `> [!important]`, `> [!tip]`).
        if let Some(after_gt) = trim.strip_prefix('>')
            && let Some(after_open) = after_gt.trim_start().strip_prefix("[!")
            && let Some(cierre) = after_open.find(']')
        {
            let tipo_co = after_open[..cierre]
                .split('|')
                .next()
                .unwrap_or("")
                .trim()
                .to_ascii_lowercase();
            if matches!(
                tipo_co.as_str(),
                "definition" | "definicion" | "definición" | "theorem" | "teorema" | "important"
            ) {
                let titulo = after_open[cierre + 1..]
                    .trim_start_matches(['+', '-', ' '])
                    .trim();
                let mut cuerpo_lineas = Vec::new();
                let mut j = i + 1;
                while j < lineas.len() {
                    if let Some(c) = lineas[j].trim().strip_prefix('>') {
                        cuerpo_lineas.push(c.trim());
                        j += 1;
                    } else {
                        break;
                    }
                }
                let cuerpo = cuerpo_lineas.join("\n").trim().to_owned();
                if !titulo.is_empty() && cuerpo.len() >= 8 {
                    let anv = format!("¿Qué establece «{titulo}»?");
                    agregar(OrigenPropuesta::Callout, TipoTarjeta::Basica, anv, cuerpo);
                }
                i = j;
                continue;
            }
        }

        // 2. Resaltados `==...==` -> propuesta Cloze.
        if trim.contains("==") && !trim.starts_with('#') {
            let mut cloze = String::new();
            let mut resto = trim
                .strip_prefix("- ")
                .or_else(|| trim.strip_prefix("* "))
                .unwrap_or(trim);
            let mut n_h = 0usize;
            while let Some(a) = resto.find("==") {
                let after = &resto[a + 2..];
                if let Some(b) = after.find("==") {
                    let marcado = after[..b].trim();
                    if marcado.len() >= 2 && marcado.len() <= 80 {
                        n_h += 1;
                        cloze.push_str(&resto[..a]);
                        cloze.push_str(&format!("{{{{c{n_h}::{marcado}}}}}"));
                        resto = &after[b + 2..];
                        continue;
                    }
                }
                break;
            }
            if n_h > 0 {
                cloze.push_str(resto);
                agregar(
                    OrigenPropuesta::ResaltadoCloze,
                    TipoTarjeta::Cloze,
                    cloze,
                    "Resaltado convertido a hueco Cloze".into(),
                );
            }
        }

        // 3. Definiciones en negrita (`- **Término**: explicación` o `**Término** — explicación`).
        let sin_vineta = trim
            .strip_prefix("- ")
            .or_else(|| trim.strip_prefix("* "))
            .unwrap_or(trim);
        if let Some(after_bold) = sin_vineta.strip_prefix("**")
            && let Some(fin_bold) = after_bold.find("**")
        {
            let term = after_bold[..fin_bold].trim().trim_end_matches(':');
            let cola = after_bold[fin_bold + 2..].trim();
            let def = cola
                .strip_prefix(':')
                .or_else(|| cola.strip_prefix('—'))
                .or_else(|| cola.strip_prefix('-'))
                .map(str::trim)
                .unwrap_or("");
            if term.len() >= 2 && term.len() <= 70 && def.len() >= 8 {
                let anv = format!("¿Qué es **{term}**?");
                agregar(
                    OrigenPropuesta::Definicion,
                    TipoTarjeta::Basica,
                    anv,
                    def.to_owned(),
                );
            }
        }

        // 4. Listas `Término | Definición`.
        if (trim.starts_with("- ") || trim.starts_with("* "))
            && !trim.contains("[[")
            && let Some((izq, der)) = sin_vineta.split_once(" | ")
        {
            let term = izq.trim();
            let def = der.trim();
            if term.len() >= 2 && term.len() <= 60 && def.len() >= 5 {
                let anv = format!("¿Qué significa «{term}»?");
                agregar(
                    OrigenPropuesta::Definicion,
                    TipoTarjeta::Basica,
                    anv,
                    def.to_owned(),
                );
            }
        }

        // 5. Filas de tablas Markdown de 2 columnas (`| Concepto | Valor |`).
        if trim.starts_with('|') && trim.ends_with('|') {
            let celdas: Vec<&str> = trim.trim_matches('|').split('|').map(str::trim).collect();
            let es_sep = celdas
                .iter()
                .all(|c| !c.is_empty() && c.chars().all(|ch| matches!(ch, '-' | ':' | ' ')));
            // Evitar la fila de cabecera mirando si la siguiente línea es el separador `|---|---|`.
            let es_cabecera = lineas.get(i + 1).is_some_and(|next| {
                let nt = next.trim();
                nt.starts_with('|')
                    && nt
                        .trim_matches('|')
                        .chars()
                        .all(|ch| matches!(ch, '-' | ':' | '|' | ' '))
            });
            if !es_sep
                && !es_cabecera
                && celdas.len() == 2
                && celdas[0].len() >= 2
                && celdas[1].len() >= 2
            {
                let anv = celdas[0].to_owned();
                let rev = celdas[1].to_owned();
                agregar(OrigenPropuesta::Tabla, TipoTarjeta::Basica, anv, rev);
            }
        }

        i += 1;
    }

    out
}
