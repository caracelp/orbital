//! Una fuente (081, data-model.md): se arma desde las propiedades de una nota `type: fuente`.

use orbital_vault::RelPath;
use orbital_vault::props::PropValue;

use crate::fecha::Fecha;
use crate::persona::Persona;

/// Los tipos de CSL que Orbital formatea (data-model.md, «Tipos de fuente»).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TipoFuente {
    Libro,
    Capitulo,
    ArticuloRevista,
    ArticuloDiario,
    ArticuloMagazine,
    Ponencia,
    Tesis,
    Informe,
    PaginaWeb,
    Manuscrito,
}

impl TipoFuente {
    pub const TODOS: [TipoFuente; 10] = [
        TipoFuente::Libro,
        TipoFuente::Capitulo,
        TipoFuente::ArticuloRevista,
        TipoFuente::ArticuloDiario,
        TipoFuente::ArticuloMagazine,
        TipoFuente::Ponencia,
        TipoFuente::Tesis,
        TipoFuente::Informe,
        TipoFuente::PaginaWeb,
        TipoFuente::Manuscrito,
    ];

    pub fn desde_csl(csl: &str) -> Option<TipoFuente> {
        Some(match csl.trim() {
            "book" => TipoFuente::Libro,
            "chapter" => TipoFuente::Capitulo,
            "article-journal" | "article" => TipoFuente::ArticuloRevista,
            "article-newspaper" => TipoFuente::ArticuloDiario,
            "article-magazine" => TipoFuente::ArticuloMagazine,
            "paper-conference" => TipoFuente::Ponencia,
            "thesis" => TipoFuente::Tesis,
            "report" => TipoFuente::Informe,
            "webpage" | "post-weblog" => TipoFuente::PaginaWeb,
            "manuscript" => TipoFuente::Manuscrito,
            _ => return None,
        })
    }

    pub fn csl(self) -> &'static str {
        match self {
            TipoFuente::Libro => "book",
            TipoFuente::Capitulo => "chapter",
            TipoFuente::ArticuloRevista => "article-journal",
            TipoFuente::ArticuloDiario => "article-newspaper",
            TipoFuente::ArticuloMagazine => "article-magazine",
            TipoFuente::Ponencia => "paper-conference",
            TipoFuente::Tesis => "thesis",
            TipoFuente::Informe => "report",
            TipoFuente::PaginaWeb => "webpage",
            TipoFuente::Manuscrito => "manuscript",
        }
    }

    /// La etiqueta de la interfaz.
    pub fn etiqueta(self) -> &'static str {
        match self {
            TipoFuente::Libro => "Libro",
            TipoFuente::Capitulo => "Capítulo de libro",
            TipoFuente::ArticuloRevista => "Artículo de revista",
            TipoFuente::ArticuloDiario => "Artículo de diario",
            TipoFuente::ArticuloMagazine => "Artículo de revista general",
            TipoFuente::Ponencia => "Ponencia",
            TipoFuente::Tesis => "Tesis",
            TipoFuente::Informe => "Informe",
            TipoFuente::PaginaWeb => "Página web",
            TipoFuente::Manuscrito => "Manuscrito u otro",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Problema {
    /// Sin `citekey`: no se puede citar, pero la Biblioteca la lista.
    SinClave,
    /// Sin título y sin autor.
    Incompleta,
    /// `csl-type` falta o no es uno conocido (se usó `book` o `article-journal`).
    TipoDesconocido(String),
    /// Otra nota tiene la misma `citekey`.
    ClaveRepetida,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fuente {
    /// La `citekey`; vacía si falta (con [`Problema::SinClave`]).
    pub clave: String,
    pub ruta: RelPath,
    pub tipo: TipoFuente,
    pub autores: Vec<Persona>,
    pub editores: Vec<Persona>,
    pub traductores: Vec<Persona>,
    pub fecha: Option<Fecha>,
    pub accedido: Option<Fecha>,
    pub titulo: Option<String>,
    pub contenedor: Option<String>,
    pub coleccion: Option<String>,
    pub editorial: Option<String>,
    pub lugar: Option<String>,
    pub edicion: Option<String>,
    pub volumen: Option<String>,
    pub numero: Option<String>,
    pub numero_informe: Option<String>,
    pub paginas: Option<String>,
    pub genero: Option<String>,
    pub doi: Option<String>,
    pub url: Option<String>,
    pub isbn: Option<String>,
    pub issn: Option<String>,
    pub problemas: Vec<Problema>,
}

/// Si las propiedades son las de una nota de fuente (`type: fuente` o el alias `tipo`).
pub fn es_fuente(valores: &[(String, PropValue)]) -> bool {
    let tipo = valores
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("type"))
        .or_else(|| valores.iter().find(|(k, _)| k.eq_ignore_ascii_case("tipo")));
    tipo.and_then(|(_, v)| texto(v))
        .is_some_and(|t| t.trim().eq_ignore_ascii_case("fuente"))
}

/// El texto de un valor escalar (números y fechas incluidos).
fn texto(v: &PropValue) -> Option<String> {
    match v {
        PropValue::Text(s)
        | PropValue::Number(s)
        | PropValue::Date(s)
        | PropValue::DateTime(s)
        | PropValue::Link(s) => {
            let t = s.trim();
            (!t.is_empty()).then(|| t.to_owned())
        }
        PropValue::Bool(b) => Some(b.to_string()),
        PropValue::List(l) => l.first().and_then(texto),
        PropValue::Null | PropValue::Map(_) => None,
    }
}

fn personas(v: &PropValue) -> Vec<Persona> {
    match v {
        PropValue::List(l) => l
            .iter()
            .filter_map(|p| texto(p).and_then(|t| Persona::leer(&t)))
            .collect(),
        otro => texto(otro)
            .and_then(|t| Persona::leer(&t))
            .into_iter()
            .collect(),
    }
}

impl Fuente {
    pub fn desde_valores(ruta: RelPath, valores: &[(String, PropValue)]) -> Fuente {
        let campo = |nombre: &str| -> Option<&PropValue> {
            valores
                .iter()
                .find(|(k, _)| k == nombre)
                .or_else(|| valores.iter().find(|(k, _)| k.eq_ignore_ascii_case(nombre)))
                .map(|(_, v)| v)
        };
        let txt = |nombre: &str| campo(nombre).and_then(texto);
        let pers = |nombre: &str| campo(nombre).map(personas).unwrap_or_default();

        let mut problemas = Vec::new();
        let clave = txt("citekey").unwrap_or_default();
        if clave.is_empty() {
            problemas.push(Problema::SinClave);
        }
        let editorial = txt("publisher");
        let csl = txt("csl-type");
        let tipo = match csl.as_deref().and_then(TipoFuente::desde_csl) {
            Some(t) => t,
            None => {
                problemas.push(Problema::TipoDesconocido(csl.unwrap_or_default()));
                if editorial.is_some() {
                    TipoFuente::Libro
                } else {
                    TipoFuente::ArticuloRevista
                }
            }
        };
        let autores = pers("author");
        let titulo = txt("title");
        if titulo.is_none() && autores.is_empty() {
            problemas.push(Problema::Incompleta);
        }
        let doi = txt("DOI").map(|d| {
            d.trim_start_matches("https://doi.org/")
                .trim_start_matches("http://dx.doi.org/")
                .trim_start_matches("doi:")
                .to_owned()
        });
        Fuente {
            clave,
            ruta,
            tipo,
            autores,
            editores: pers("editor"),
            traductores: pers("translator"),
            fecha: txt("issued").and_then(|t| Fecha::leer(&t)),
            accedido: txt("accessed").and_then(|t| Fecha::leer(&t)),
            titulo,
            contenedor: txt("container-title"),
            coleccion: txt("collection-title"),
            editorial,
            lugar: txt("publisher-place"),
            edicion: txt("edition"),
            volumen: txt("volume"),
            numero: txt("issue"),
            numero_informe: txt("number"),
            paginas: txt("page"),
            genero: txt("genre"),
            doi,
            url: txt("URL"),
            isbn: txt("ISBN"),
            issn: txt("ISSN"),
            problemas,
        }
    }

    /// Los responsables principales: los autores o, si no hay, los editores.
    pub fn responsables(&self) -> (&[Persona], bool) {
        if self.autores.is_empty() {
            (&self.editores, !self.editores.is_empty())
        } else {
            (&self.autores, false)
        }
    }

    pub fn anio(&self) -> Option<i32> {
        self.fecha.as_ref().and_then(Fecha::anio)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(k: &str, t: &str) -> (String, PropValue) {
        (k.into(), PropValue::Text(t.into()))
    }

    #[test]
    fn lee_una_fuente() {
        let valores = vec![
            v("type", "fuente"),
            v("citekey", "perez2020"),
            v("csl-type", "article-journal"),
            v("title", "La entropía"),
            (
                "author".into(),
                PropValue::List(vec![
                    PropValue::Text("Pérez, Ana".into()),
                    PropValue::Text("Gómez, Luis".into()),
                ]),
            ),
            ("issued".into(), PropValue::Number("2020".into())),
            ("volume".into(), PropValue::Number("12".into())),
            v("doi", "https://doi.org/10.1234/rf"),
        ];
        assert!(es_fuente(&valores));
        let f = Fuente::desde_valores(RelPath::new("wiki/perez.md").unwrap(), &valores);
        assert_eq!(f.clave, "perez2020");
        assert_eq!(f.tipo, TipoFuente::ArticuloRevista);
        assert_eq!(f.autores.len(), 2);
        assert_eq!(f.anio(), Some(2020));
        assert_eq!(f.volumen.as_deref(), Some("12"));
        assert_eq!(f.doi.as_deref(), Some("10.1234/rf"));
        assert!(f.problemas.is_empty());
    }

    #[test]
    fn problemas_y_tipo_por_defecto() {
        let f = Fuente::desde_valores(
            RelPath::new("wiki/x.md").unwrap(),
            &[v("tipo", "Fuente"), v("publisher", "Losada")],
        );
        assert_eq!(f.tipo, TipoFuente::Libro);
        assert!(f.problemas.contains(&Problema::SinClave));
        assert!(f.problemas.contains(&Problema::Incompleta));
        assert!(
            f.problemas
                .contains(&Problema::TipoDesconocido(String::new()))
        );
        assert!(!es_fuente(&[v("type", "nota")]));
    }
}
