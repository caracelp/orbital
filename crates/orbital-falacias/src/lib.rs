//! Motor offline de detección de falacias y lógica argumentativa para Orbital (`022`).
//!
//! 100 % Rust puro, cero dependencias externas, diseñado para ejecutarse en < 5 ms incluso en
//! procesadores Intel Celeron N5100 sin AVX2.
//!
//! Combina:
//! - Catálogo de 23 falacias organizado en la taxonomía de 3 ejes de **MAFALDA** (*Lógica y
//!   causalidad*, *Credibilidad y ataques*, *Emoción y retórica*) con patrones en español
//!   inspirados en **FallacyES**.
//! - Detección de 2 señales + penalización por atenuadores (*hedges*) + circularidad léxica real
//!   (*petitio principii*) + reconocimiento de citas Markdown (`> ...`).
//! - Análisis de estructura argumentativa (**Toulmin**), verificación de **lógica proposicional**
//!   (*Modus Ponens*, *Modus Tollens*, *Silogismo hipotético*, *Silogismo disyuntivo*,
//!   *Afirmación del consecuente*, *Negación del antecedente*, *Contradicción*) y puntaje de
//!   solidez (`0..=100`).

pub mod catalogo;
pub mod detector;
pub mod logica;
pub mod markdown;

#[cfg(test)]
mod tests;

use std::collections::HashSet;

pub use catalogo::{CATALOGO, EjeFalacia, InfoFalacia, buscar_catalogo, info_por_id};
pub use detector::{Confianza, HallazgoFalacia};
pub use logica::{
    EsquemaLogico, OracionAnalizada, PuntajeSolidez, ResumenToulmin, RolArgumentativo, TipoEsquema,
};
pub use markdown::{
    BloqueArgumento, Oracion, es_lenguaje_argumento, extraer_bloques_argumento, extraer_oraciones,
};

/// Resultado completo del análisis de un documento o bloque argumentativo.
#[derive(Clone, Debug)]
pub struct AnalisisArgumentativo {
    pub oraciones: Vec<OracionAnalizada>,
    pub toulmin: ResumenToulmin,
    pub esquemas: Vec<EsquemaLogico>,
    pub hallazgos: Vec<HallazgoFalacia>,
    pub solidez: PuntajeSolidez,
}

impl AnalisisArgumentativo {
    /// Cantidad de esquemas deductivos válidos detectados.
    pub fn esquemas_validos(&self) -> usize {
        self.esquemas.iter().filter(|e| e.tipo.es_valido()).count()
    }

    /// Filtra hallazgos según un umbral mínimo de confianza.
    pub fn hallazgos_con_confianza(&self, minima: Confianza) -> Vec<&HallazgoFalacia> {
        self.hallazgos
            .iter()
            .filter(|h| h.confianza >= minima)
            .collect()
    }
}

/// Analiza una nota Markdown completa (saltando frontmatter, código, LaTeX, poemas, etc.).
pub fn analizar_documento(texto: &str, descartados: &HashSet<String>) -> AnalisisArgumentativo {
    let oraciones_raw = extraer_oraciones(texto, false);
    analizar_oraciones(oraciones_raw, descartados)
}

/// Analiza el cuerpo de un bloque dedicado ```` ```argumento ```` / ```` ```logica ```` / ```` ```debate ````.
pub fn analizar_bloque_argumento(
    cuerpo: &str,
    descartados: &HashSet<String>,
) -> AnalisisArgumentativo {
    let oraciones_raw = extraer_oraciones(cuerpo, true);
    analizar_oraciones(oraciones_raw, descartados)
}

fn analizar_oraciones(
    oraciones_raw: Vec<Oracion>,
    descartados: &HashSet<String>,
) -> AnalisisArgumentativo {
    let total = oraciones_raw.len();
    let oraciones: Vec<OracionAnalizada> = oraciones_raw
        .into_iter()
        .enumerate()
        .map(|(i, o)| {
            let rol = logica::clasificar_rol(&o, i, total);
            OracionAnalizada { oracion: o, rol }
        })
        .collect();

    let esquemas = logica::analizar_esquemas_logicos(&oraciones);
    let hallazgos = detector::detectar_falacias(&oraciones, &esquemas, descartados);

    let altas = hallazgos
        .iter()
        .filter(|h| !h.en_cita && h.confianza == Confianza::Alta)
        .count();
    let medias = hallazgos
        .iter()
        .filter(|h| !h.en_cita && h.confianza == Confianza::Media)
        .count();

    let (toulmin, solidez) =
        logica::calcular_toulmin_y_solidez(&oraciones, &esquemas, altas, medias);

    AnalisisArgumentativo {
        oraciones,
        toulmin,
        esquemas,
        hallazgos,
        solidez,
    }
}
