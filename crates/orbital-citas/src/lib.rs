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
/// El orden alfabético español vive en `orbital-vault` (082); se reexporta para no tocar sus usos.
pub use orbital_vault::orden;
pub mod paginas;
pub mod persona;
pub mod procesar;
pub mod registro;
pub mod texto;
pub use catalogo::Catalogo;

/// El encabezado del bloque ` ```bibliografia ` (081, contracts/formato.md).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TituloBibliografia {
    /// El del estilo: «Referencias», «Obras citadas», «Bibliografía».
    DelEstilo,
    Propio(String),
    /// `titulo: no`.
    Ninguno,
}

/// Lee el cuerpo del bloque: `titulo: …` (o `title:`). El resto se ignora.
pub fn opciones_bloque(cuerpo: &str) -> TituloBibliografia {
    for linea in cuerpo.lines() {
        let Some((k, v)) = linea.split_once(':') else {
            continue;
        };
        if !matches!(k.trim(), "titulo" | "título" | "title") {
            continue;
        }
        let v = v.trim().trim_matches(['"', '\'']).trim();
        return match v {
            "" => TituloBibliografia::DelEstilo,
            "no" | "false" | "ninguno" => TituloBibliografia::Ninguno,
            t => TituloBibliografia::Propio(t.to_owned()),
        };
    }
    TituloBibliografia::DelEstilo
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opciones_del_bloque() {
        assert_eq!(opciones_bloque(""), TituloBibliografia::DelEstilo);
        assert_eq!(
            opciones_bloque("titulo: Bibliografía consultada\n"),
            TituloBibliografia::Propio("Bibliografía consultada".into())
        );
        assert_eq!(opciones_bloque("titulo: no"), TituloBibliografia::Ninguno);
        assert_eq!(
            opciones_bloque("title: \"Fuentes\""),
            TituloBibliografia::Propio("Fuentes".into())
        );
    }
}
