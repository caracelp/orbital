//! Detección determinista de recursos literarios en español (020a).
//!
//! Reglas de alta precisión con explicación y línea exacta del verso para saltar desde el panel.

use std::collections::HashMap;

use crate::silabas::MetricaVerso;

/// Categoría de recurso literario detectado.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TipoRecurso {
    Anafora,
    Epifora,
    Aliteracion,
    Polisindeton,
    Asindeton,
    Paralelismo,
    Encabalgamiento,
    Simil,
    Antitesis,
    Oximoron,
    PreguntaRetorica,
    Exclamacion,
}

impl TipoRecurso {
    pub fn nombre(self) -> &'static str {
        match self {
            Self::Anafora => "Anáfora",
            Self::Epifora => "Epífora",
            Self::Aliteracion => "Aliteración",
            Self::Polisindeton => "Polisíndeton",
            Self::Asindeton => "Asíndeton",
            Self::Paralelismo => "Paralelismo",
            Self::Encabalgamiento => "Encabalgamiento",
            Self::Simil => "Símil",
            Self::Antitesis => "Antítesis",
            Self::Oximoron => "Oxímoron",
            Self::PreguntaRetorica => "Pregunta retórica",
            Self::Exclamacion => "Exclamación",
        }
    }
}

/// Un recurso literario encontrado en el bloque.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecursoDetectado {
    pub tipo: TipoRecurso,
    /// Número de línea dentro del bloque (1-based) donde empieza el recurso.
    pub linea_bloque: usize,
    /// Descripción breve del hallazgo.
    pub detalle: String,
}

/// Verso mínimo que recibe el detector de recursos.
pub struct VersoEntrada<'a> {
    pub linea_bloque: usize,
    pub texto: &'a str,
    pub metrica: &'a MetricaVerso,
    pub estrofa_idx: usize,
}

/// Pares clásicos de antónimos poéticos para detectar antítesis y oxímoron.
const PARES_ANTONIMOS: &[(&str, &str)] = &[
    ("luz", "sombra"),
    ("luz", "oscuridad"),
    ("luz", "tiniebla"),
    ("luz", "tinieblas"),
    ("luz", "noche"),
    ("día", "noche"),
    ("sol", "luna"),
    ("sol", "sombra"),
    ("vida", "muerte"),
    ("vivo", "muerto"),
    ("vivir", "morir"),
    ("fuego", "hielo"),
    ("fuego", "agua"),
    ("fuego", "nieve"),
    ("fuego", "frío"),
    ("calor", "frío"),
    ("ardor", "hielo"),
    ("cielo", "tierra"),
    ("cielo", "infierno"),
    ("cielo", "abismo"),
    ("silencio", "ruido"),
    ("silencio", "voz"),
    ("silencio", "grito"),
    ("silencio", "sonido"),
    ("callar", "gritar"),
    ("amor", "odio"),
    ("amar", "odiar"),
    ("calma", "tormenta"),
    ("paz", "guerra"),
    ("verdad", "mentira"),
    ("sueño", "desvelo"),
    ("sueño", "vigilia"),
    ("risa", "llanto"),
    ("reír", "llorar"),
    ("alegría", "tristeza"),
    ("alegría", "dolor"),
    ("placer", "dolor"),
    ("principio", "fin"),
    ("inicio", "final"),
    ("nacer", "morir"),
    ("subir", "bajar"),
    ("alto", "bajo"),
    ("blanco", "negro"),
    ("claro", "oscuro"),
    ("clara", "oscura"),
    ("dulce", "amargo"),
    ("dulce", "amarga"),
    ("lleno", "vacío"),
    ("todo", "nada"),
    ("siempre", "nunca"),
    ("ayer", "mañana"),
    ("cerca", "lejos"),
    ("abrir", "cerrar"),
    ("libre", "preso"),
    ("libertad", "prisión"),
    ("memoria", "olvido"),
    ("recordar", "olvidar"),
    ("ganar", "perder"),
    ("fuerte", "débil"),
    ("eterno", "efímero"),
];

/// Analiza los versos de un bloque y devuelve todos los recursos literarios detectados.
pub fn detectar_recursos(versos: &[VersoEntrada<'_>]) -> Vec<RecursoDetectado> {
    let mut out = Vec::new();
    if versos.is_empty() {
        return out;
    }

    // 1. Anáfora y epífora en versos consecutivos de la misma estrofa.
    let mut i = 0usize;
    while i + 1 < versos.len() {
        if versos[i].estrofa_idx == versos[i + 1].estrofa_idx {
            let p_a = versos[i]
                .metrica
                .palabras
                .first()
                .map(|p| p.texto.to_lowercase());
            let p_b = versos[i + 1]
                .metrica
                .palabras
                .first()
                .map(|p| p.texto.to_lowercase());
            if let (Some(a), Some(b)) = (p_a, p_b)
                && a == b
                && a.chars().count() >= 2
            {
                let mut fin = i + 1;
                while fin + 1 < versos.len()
                    && versos[fin + 1].estrofa_idx == versos[i].estrofa_idx
                    && versos[fin + 1]
                        .metrica
                        .palabras
                        .first()
                        .is_some_and(|p| p.texto.to_lowercase() == a)
                {
                    fin += 1;
                }
                let cant = fin - i + 1;
                out.push(RecursoDetectado {
                    tipo: TipoRecurso::Anafora,
                    linea_bloque: versos[i].linea_bloque,
                    detalle: format!("«{a}…» se repite al inicio de {cant} versos seguidos"),
                });
                i = fin + 1;
                continue;
            }
        }
        i += 1;
    }

    let mut j = 0usize;
    while j + 1 < versos.len() {
        if versos[j].estrofa_idx == versos[j + 1].estrofa_idx {
            let u_a = versos[j]
                .metrica
                .palabras
                .last()
                .map(|p| p.texto.to_lowercase());
            let u_b = versos[j + 1]
                .metrica
                .palabras
                .last()
                .map(|p| p.texto.to_lowercase());
            if let (Some(a), Some(b)) = (u_a, u_b)
                && a == b
                && a.chars().count() >= 3
            {
                let mut fin = j + 1;
                while fin + 1 < versos.len()
                    && versos[fin + 1].estrofa_idx == versos[j].estrofa_idx
                    && versos[fin + 1]
                        .metrica
                        .palabras
                        .last()
                        .is_some_and(|p| p.texto.to_lowercase() == a)
                {
                    fin += 1;
                }
                let cant = fin - j + 1;
                out.push(RecursoDetectado {
                    tipo: TipoRecurso::Epifora,
                    linea_bloque: versos[j].linea_bloque,
                    detalle: format!("«…{a}» se repite al final de {cant} versos seguidos"),
                });
                j = fin + 1;
                continue;
            }
        }
        j += 1;
    }

    // 2. Recursos verso por verso y entre pares consecutivos.
    for (idx, v) in versos.iter().enumerate() {
        let palabras_min: Vec<String> = v
            .metrica
            .palabras
            .iter()
            .map(|p| p.texto.to_lowercase())
            .collect();

        // Aliteración: ≥4 inicios de sílaba o ≥4 palabras con la misma consonante inicial en el verso.
        if palabras_min.len() >= 4 {
            let mut iniciales: HashMap<char, usize> = HashMap::new();
            for p in &palabras_min {
                if let Some(c) = p.chars().next()
                    && !crate::silabas::es_vocal(c)
                    && c != 'h'
                {
                    let norm = match c {
                        'v' => 'b',
                        'z' => 's',
                        other => other,
                    };
                    *iniciales.entry(norm).or_insert(0) += 1;
                }
            }
            if let Some((&ch, &cant)) = iniciales.iter().max_by_key(|&(_, &c)| c)
                && cant >= 4
            {
                out.push(RecursoDetectado {
                    tipo: TipoRecurso::Aliteracion,
                    linea_bloque: v.linea_bloque,
                    detalle: format!("Repetición sonora de «{ch}» ({cant} palabras en el verso)"),
                });
            }
        }

        // Polisíndeton: ≥3 conjunciones coordinantes (`y`, `ni`, `o`) en un mismo verso.
        let conj_y = palabras_min.iter().filter(|w| w.as_str() == "y").count();
        let conj_ni = palabras_min.iter().filter(|w| w.as_str() == "ni").count();
        let conj_o = palabras_min.iter().filter(|w| w.as_str() == "o").count();
        if conj_y >= 3 || conj_ni >= 3 || conj_o >= 3 {
            let cual = if conj_y >= 3 {
                "y"
            } else if conj_ni >= 3 {
                "ni"
            } else {
                "o"
            };
            out.push(RecursoDetectado {
                tipo: TipoRecurso::Polisindeton,
                linea_bloque: v.linea_bloque,
                detalle: format!("Acumulación expresiva de la conjunción «{cual}»"),
            });
        } else if v.texto.matches(',').count() >= 3 && conj_y == 0 && conj_ni == 0 && conj_o == 0 {
            out.push(RecursoDetectado {
                tipo: TipoRecurso::Asindeton,
                linea_bloque: v.linea_bloque,
                detalle: "Enumeración rápida sin conjunciones".into(),
            });
        }

        // Símil / comparación explícita.
        for par in palabras_min.windows(2) {
            let es_simil = (par[0] == "como"
                && matches!(
                    par[1].as_str(),
                    "un" | "una" | "el" | "la" | "los" | "las" | "mi" | "tu" | "su"
                ))
                || (par[0] == "igual" && par[1] == "que")
                || (par[0] == "semejante" && par[1] == "a")
                || (par[0] == "parece" && matches!(par[1].as_str(), "un" | "una" | "el" | "la"));
            if es_simil {
                out.push(RecursoDetectado {
                    tipo: TipoRecurso::Simil,
                    linea_bloque: v.linea_bloque,
                    detalle: format!("Comparación explícita («{} {}…»)", par[0], par[1]),
                });
                break;
            }
        }
        if palabras_min.iter().any(|w| w == "cual") {
            out.push(RecursoDetectado {
                tipo: TipoRecurso::Simil,
                linea_bloque: v.linea_bloque,
                detalle: "Comparación poética con «cual»".into(),
            });
        }

        // Antítesis y oxímoron en el mismo verso.
        for &(a, b) in PARES_ANTONIMOS {
            let pos_a = palabras_min.iter().position(|w| w == a);
            let pos_b = palabras_min.iter().position(|w| w == b);
            if let (Some(pa), Some(pb)) = (pos_a, pos_b) {
                if pa.abs_diff(pb) == 1 {
                    out.push(RecursoDetectado {
                        tipo: TipoRecurso::Oximoron,
                        linea_bloque: v.linea_bloque,
                        detalle: format!("Contradicción contigua: «{a}» / «{b}»"),
                    });
                } else {
                    out.push(RecursoDetectado {
                        tipo: TipoRecurso::Antitesis,
                        linea_bloque: v.linea_bloque,
                        detalle: format!("Contraste entre «{a}» y «{b}»"),
                    });
                }
                break;
            }
        }

        // Pregunta retórica y exclamación.
        if v.texto.contains('?') {
            out.push(RecursoDetectado {
                tipo: TipoRecurso::PreguntaRetorica,
                linea_bloque: v.linea_bloque,
                detalle: "Interrogación en el verso".into(),
            });
        }
        if v.texto.contains('!') {
            out.push(RecursoDetectado {
                tipo: TipoRecurso::Exclamacion,
                linea_bloque: v.linea_bloque,
                detalle: "Exclamación o apóstrofe en el verso".into(),
            });
        }

        // Encabalgamiento: verso que termina en conector/proclítico sin pausa final.
        if idx + 1 < versos.len() && versos[idx + 1].estrofa_idx == v.estrofa_idx {
            let sin_pausa_final = !v
                .texto
                .trim_end()
                .ends_with(['.', ',', ';', ':', '!', '?', '…']);
            if sin_pausa_final
                && let Some(ultima) = palabras_min.last()
                && matches!(
                    ultima.as_str(),
                    "el" | "la"
                        | "los"
                        | "las"
                        | "un"
                        | "una"
                        | "de"
                        | "del"
                        | "en"
                        | "con"
                        | "por"
                        | "para"
                        | "sin"
                        | "y"
                        | "que"
                        | "mi"
                        | "tu"
                        | "su"
                )
            {
                out.push(RecursoDetectado {
                    tipo: TipoRecurso::Encabalgamiento,
                    linea_bloque: v.linea_bloque,
                    detalle: format!("La frase salta al verso siguiente tras «{ultima}»"),
                });
            }

            // Paralelismo: dos versos seguidos que comparten ≥2 palabras funcionales en las mismas posiciones.
            let sig_min: Vec<String> = versos[idx + 1]
                .metrica
                .palabras
                .iter()
                .map(|p| p.texto.to_lowercase())
                .collect();
            if palabras_min.len() >= 4
                && palabras_min.len().abs_diff(sig_min.len()) <= 1
                && palabras_min != sig_min
            {
                let iguales = palabras_min
                    .iter()
                    .zip(&sig_min)
                    .filter(|(a, b)| a == b)
                    .count();
                if iguales >= 2 && iguales < palabras_min.len() {
                    out.push(RecursoDetectado {
                        tipo: TipoRecurso::Paralelismo,
                        linea_bloque: v.linea_bloque,
                        detalle: "Estructura sintáctica repetida entre versos contiguos".into(),
                    });
                }
            }
        }
    }

    out
}
