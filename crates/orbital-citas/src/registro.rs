//! Registro neutro de una fuente (081): lo que producen y consumen BibTeX y CSL-JSON, y lo que
//! `importar` convierte en una nota. Los nombres de los campos son las variables de CSL
//! (research R3); los que no tienen equivalente en CSL conservan su nombre de origen.

use crate::fecha::Fecha;
use crate::persona::Persona;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Registro {
    /// La `citekey`.
    pub clave: String,
    /// Un tipo de CSL (`book`, `chapter`, `article-journal`…).
    pub tipo: String,
    /// En el orden en que se leyeron. Sin repetidos.
    pub campos: Vec<(String, Valor)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Valor {
    Texto(String),
    Personas(Vec<Persona>),
    Fecha(Fecha),
}

impl Registro {
    pub fn campo(&self, nombre: &str) -> Option<&Valor> {
        self.campos
            .iter()
            .find(|(n, _)| n == nombre)
            .map(|(_, v)| v)
    }

    pub fn texto(&self, nombre: &str) -> Option<&str> {
        match self.campo(nombre)? {
            Valor::Texto(t) => Some(t),
            _ => None,
        }
    }
}

/// Un problema al leer un archivo: no corta la lectura del resto.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProblemaLectura {
    /// Línea (desde 1) donde empieza la entrada con problemas.
    pub linea: usize,
    /// La clave, si se llegó a leer.
    pub clave: Option<String>,
    pub mensaje: String,
}

/// El resultado de leer un archivo entero.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Lectura {
    pub registros: Vec<Registro>,
    pub problemas: Vec<ProblemaLectura>,
}
