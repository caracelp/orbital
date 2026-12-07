//! Estilos de cita (081): APA 7, Chicago autor-fecha (17.ª), MLA 9 y Vancouver (NLM), con
//! términos en español. Cada estilo arma la cita en el texto y la entrada de la bibliografía.

mod apa;
mod chicago;
mod mla;
mod vancouver;

use orbital_vault::citas::{ItemCita, Localizador};

use crate::fecha::Fecha;
use crate::fuente::{Fuente, TipoFuente};
use crate::persona::Persona;
use crate::texto::Texto;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Estilo {
    #[default]
    Apa7,
    ChicagoAutorFecha,
    Mla9,
    Vancouver,
}

/// Un ítem de una cita con su fuente encontrada.
#[derive(Debug, Clone, Copy)]
pub struct Resuelto<'a> {
    pub item: &'a ItemCita,
    pub fuente: &'a Fuente,
    /// El número de la fuente en Vancouver (desde 1, por orden de aparición).
    pub numero: usize,
    /// La letra de desambiguación («2020a»), si hace falta.
    pub letra: Option<char>,
}

impl Estilo {
    pub const TODOS: [Estilo; 4] = [
        Estilo::Apa7,
        Estilo::ChicagoAutorFecha,
        Estilo::Mla9,
        Estilo::Vancouver,
    ];

    /// El valor de la propiedad `csl` (los mismos nombres que Pandoc) o de las preferencias.
    pub fn desde_nombre(nombre: &str) -> Option<Estilo> {
        let n = nombre.trim().to_ascii_lowercase();
        let n = n.strip_suffix(".csl").unwrap_or(&n);
        Some(match n {
            "apa" | "apa7" | "apa-7" => Estilo::Apa7,
            "chicago" | "chicago-author-date" => Estilo::ChicagoAutorFecha,
            "mla" | "modern-language-association" => Estilo::Mla9,
            "vancouver" => Estilo::Vancouver,
            _ => return None,
        })
    }

    /// El nombre que se guarda en `csl:` y en las preferencias.
    pub fn nombre(self) -> &'static str {
        match self {
            Estilo::Apa7 => "apa",
            Estilo::ChicagoAutorFecha => "chicago-author-date",
            Estilo::Mla9 => "modern-language-association",
            Estilo::Vancouver => "vancouver",
        }
    }

    /// El nombre de la interfaz.
    pub fn etiqueta(self) -> &'static str {
        match self {
            Estilo::Apa7 => "APA 7",
            Estilo::ChicagoAutorFecha => "Chicago (autor-fecha)",
            Estilo::Mla9 => "MLA 9",
            Estilo::Vancouver => "Vancouver",
        }
    }

    pub fn titulo_bibliografia(self) -> &'static str {
        match self {
            Estilo::Apa7 | Estilo::ChicagoAutorFecha => "Referencias",
            Estilo::Mla9 => "Obras citadas",
            Estilo::Vancouver => "Bibliografía",
        }
    }

    /// Si las citas son números (y la bibliografía va por orden de aparición).
    pub fn numerico(self) -> bool {
        self == Estilo::Vancouver
    }

    /// Si desambigua con letras el mismo autor y año.
    pub fn autor_fecha(self) -> bool {
        matches!(self, Estilo::Apa7 | Estilo::ChicagoAutorFecha)
    }

    /// La cita en el texto: un grupo entre paréntesis o corchetes, o una narrativa.
    pub fn cita(self, items: &[Resuelto], narrativa: bool) -> Texto {
        match self {
            Estilo::Apa7 => apa::cita(items, narrativa),
            Estilo::ChicagoAutorFecha => chicago::cita(items, narrativa),
            Estilo::Mla9 => mla::cita(items, narrativa),
            Estilo::Vancouver => vancouver::cita(items, narrativa),
        }
    }

    /// Una entrada de la bibliografía (sin el número de Vancouver).
    pub fn entrada(self, fuente: &Fuente, letra: Option<char>) -> Texto {
        match self {
            Estilo::Apa7 => apa::entrada(fuente, letra),
            Estilo::ChicagoAutorFecha => chicago::entrada(fuente, letra),
            Estilo::Mla9 => mla::entrada(fuente, letra),
            Estilo::Vancouver => vancouver::entrada(fuente),
        }
    }
}

// ---- Ayudas comunes a los estilos ----

/// «a», «a y b», «a, b y c».
pub(crate) fn unir(partes: &[String], conjuncion: &str) -> String {
    match partes {
        [] => String::new(),
        [a] => a.clone(),
        [inicio @ .., ultimo] => format!("{} {conjuncion} {ultimo}", inicio.join(", ")),
    }
}

/// Agrega un punto si el texto no termina ya en `.`, `?` o `!`.
pub(crate) fn cerrar(t: &mut Texto) {
    if !matches!(t.ultimo(), Some('.' | '?' | '!') | None) {
        t.texto(".");
    }
}

/// Lo mismo, sobre un texto plano.
pub(crate) fn con_punto(s: &str) -> String {
    if s.ends_with(['.', '?', '!']) {
        s.to_owned()
    } else {
        format!("{s}.")
    }
}

/// `2` → «2.ª ed.»; un texto queda tal cual.
pub(crate) fn edicion(e: &str) -> String {
    if !e.is_empty() && e.bytes().all(|b| b.is_ascii_digit()) {
        format!("{e}.ª ed.")
    } else {
        e.to_owned()
    }
}

/// Los apellidos para la cita: «A», «A y B», «A et al.» desde `etal` personas.
pub(crate) fn apellidos_cita(personas: &[Persona], etal: usize) -> String {
    let ap: Vec<String> = personas.iter().map(Persona::apellido_completo).collect();
    if ap.len() >= etal {
        format!("{} et al.", ap[0])
    } else {
        unir(&ap, "y")
    }
}

/// El año para la cita: «2020», «2020a», «s. f.», «s. f.-a», o el texto literal.
pub(crate) fn anio_cita(fecha: Option<&Fecha>, letra: Option<char>) -> String {
    let base = match fecha {
        Some(Fecha::Partes { anio, .. }) => anio.to_string(),
        Some(Fecha::Literal(t)) => t.clone(),
        None => "s. f.".to_owned(),
    };
    match letra {
        None => base,
        Some(l) if fecha.is_none() => format!("{base}-{l}"),
        Some(l) => format!("{base}{l}"),
    }
}

/// Si el título va en cursiva cuando es el de la fuente (obra independiente) y no el de una
/// parte (artículo, capítulo).
pub(crate) fn titulo_en_cursiva(tipo: TipoFuente) -> bool {
    matches!(
        tipo,
        TipoFuente::Libro
            | TipoFuente::Informe
            | TipoFuente::Tesis
            | TipoFuente::PaginaWeb
            | TipoFuente::Manuscrito
    )
}

/// El localizador con su término: «p. 23», «pp. 23–25», «cap. 2». `raya`: el rango con raya.
pub(crate) fn localizador(loc: Localizador, valor: &str, raya: bool) -> String {
    let v = if raya {
        valor.replace('-', "–")
    } else {
        valor.replace('–', "-")
    };
    let plural = v.contains(['–', '-', ',']);
    let termino = match (loc, plural) {
        (Localizador::Pagina, false) => "p.",
        (Localizador::Pagina, true) => "pp.",
        (Localizador::Capitulo, false) => "cap.",
        (Localizador::Capitulo, true) => "caps.",
        (Localizador::Seccion, false) => "sec.",
        (Localizador::Seccion, true) => "secs.",
        (Localizador::Volumen, false) => "vol.",
        (Localizador::Volumen, true) => "vols.",
        (Localizador::Nota, false) => "n.",
        (Localizador::Nota, true) => "nn.",
        (Localizador::Figura, false) => "fig.",
        (Localizador::Figura, true) => "figs.",
        (Localizador::Parte, _) => "parte",
        (Localizador::Libro, _) => "libro",
        (Localizador::Verso, false) => "v.",
        (Localizador::Verso, true) => "vv.",
        (Localizador::Parrafo, false) => "párr.",
        (Localizador::Parrafo, true) => "párrs.",
    };
    format!("{termino} {v}")
}

/// El título corto de una fuente sin autor, para la cita: en cursiva o entre comillas.
pub(crate) fn titulo_cita(t: &mut Texto, f: &Fuente) {
    let titulo = f.titulo.as_deref().unwrap_or("Sin título");
    if titulo_en_cursiva(f.tipo) {
        t.cursiva(titulo);
    } else {
        t.texto(&format!("«{titulo}»"));
    }
}

/// El DOI como enlace, o la URL.
pub(crate) fn doi_o_url(t: &mut Texto, f: &Fuente) -> bool {
    if let Some(doi) = &f.doi {
        let url = format!("https://doi.org/{doi}");
        t.enlace(&url, &url);
        true
    } else if let Some(url) = &f.url {
        t.enlace(url, url);
        true
    } else {
        false
    }
}
