//! Citas de Orbital (081): fuentes, estilos de cita y bibliografía (APA 7, Chicago autor-fecha,
//! MLA 9 y Vancouver, con términos en español), y lectura y escritura de BibTeX y CSL-JSON.
//! Sin GTK.

pub mod bibtex;
pub mod catalogo;
pub mod clave;
pub mod csl_json;
pub mod estilos;
pub mod fecha;
pub mod fuente;
pub mod importar;
pub mod orden;
pub mod paginas;
pub mod persona;
pub mod procesar;
pub mod registro;
pub mod texto;
pub use catalogo::Catalogo;
