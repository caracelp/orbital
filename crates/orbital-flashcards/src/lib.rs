//! Motor offline de Flashcards y Repaso Espaciado (SRS) para Orbital (`024`).
//!
//! 100 % Rust puro, cero dependencias externas:
//! - Algoritmos **FSRS-5** y **SM-2**.
//! - Parser extendido de `:::flashcard` (`basica`, `doble`, `escribir`, `feynman`, pistas `???`),
//!   **Cloze** `{{c1::…}}` y sintaxis rápida ` :: ` / ` ::: `.
//! - Persistencia atómica en `.orbital/flashcards.yaml` sin ensuciar el Markdown de las notas.
//! - **Topo-SRS por prerrequisitos** del grafo, **Planificador de Examen**, **Interleaving** y
//!   estadísticas completas (heatmap, racha, pronóstico 30 días, retención).

pub mod almacen;
pub mod estadisticas;
pub mod fsrs;
pub mod generador;
pub mod intercambio;
pub mod mazos;
pub mod oclusion;
pub mod parser;

#[cfg(test)]
mod tests;

pub use almacen::{AlmacenSrs, ClavesRapidas, MigracionAlmacen};
pub use estadisticas::{DistribucionMadurez, EstadisticasEstudio, calcular_estadisticas};
pub use fsrs::{
    AlgoritmoSrs, Calificacion, ConfigSrs, EstadoTarjeta, ProgramacionTarjeta, RegistroRepaso,
    calificar, dia_actual_unix, formatear_intervalo, retrievability_fsrs, vista_previa_intervalos,
};
pub use generador::{OrigenPropuesta, PropuestaTarjeta, proponer_desde_nota};
pub use intercambio::{
    TarjetaImportada, exportar_tsv_anki, formatear_resumen_diario, importar_apkg_bytes,
    importar_csv_tsv, leer_notas_sqlite_anki, tarjetas_importadas_a_markdown,
};
pub use mazos::{
    AgrupacionMazo, EstadoExamen, ObjetivoExamen, PrerrequisitoNota, ResumenMazo,
    construir_cola_estudio, construir_mazos, evaluar_examen, intercalar_por_nota,
    tarjeta_pertenece_a_mazo, tarjetas_prerrequisito_refuerzo,
};
pub use oclusion::{CajaOclusion, DatosOclusion, serializar_bloque_oclusion};
pub use parser::{
    ResultadoEscritura, SEPARADOR_CLAVE, SegmentoDiff, Tarjeta, TipoTarjeta, clave_renombrada,
    clave_tarjeta, comparar_respuesta_escrita, extraer_tarjetas_nota,
    recomendar_calificacion_feynman,
};
