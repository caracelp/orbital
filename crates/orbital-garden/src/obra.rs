//! Una obra del registro de medios: leerla de las propiedades de su nota (contrato §2).
//!
//! Leer nunca toca el archivo: lo que no se entiende se marca en [`Problemas`] y se conserva.

use std::num::NonZeroU8;

use orbital_vault::RelPath;
use orbital_vault::props::PropValue;

use crate::fecha::Fecha;

/// El tipo de obra (`medio`). `Otro` conserva el valor escrito.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Medio {
    Pelicula,
    Serie,
    Cancion,
    Videojuego,
    Libro,
    Otro(Box<str>),
}

impl Medio {
    /// Los cinco tipos conocidos, en el orden de las pastillas.
    pub const TODOS: [Medio; 5] = [
        Medio::Pelicula,
        Medio::Serie,
        Medio::Cancion,
        Medio::Videojuego,
        Medio::Libro,
    ];

    pub fn leer(texto: &str) -> Medio {
        match orbital_vault::fold(texto.trim()).as_str() {
            "pelicula" => Medio::Pelicula,
            "serie" => Medio::Serie,
            "cancion" => Medio::Cancion,
            "videojuego" => Medio::Videojuego,
            "libro" => Medio::Libro,
            _ => Medio::Otro(texto.trim().into()),
        }
    }

    /// El valor de `medio` en el archivo.
    pub fn clave(&self) -> &str {
        match self {
            Medio::Pelicula => "pelicula",
            Medio::Serie => "serie",
            Medio::Cancion => "cancion",
            Medio::Videojuego => "videojuego",
            Medio::Libro => "libro",
            Medio::Otro(t) => t,
        }
    }

    /// Para la interfaz, en singular («película»).
    pub fn nombre(&self) -> &str {
        match self {
            Medio::Pelicula => "película",
            Medio::Serie => "serie",
            Medio::Cancion => "canción",
            Medio::Videojuego => "videojuego",
            Medio::Libro => "libro",
            Medio::Otro(_) => "otro",
        }
    }

    /// En plural y con mayúscula, para las pastillas («Películas»).
    pub fn plural(&self) -> &'static str {
        match self {
            Medio::Pelicula => "Películas",
            Medio::Serie => "Series",
            Medio::Cancion => "Canciones",
            Medio::Videojuego => "Videojuegos",
            Medio::Libro => "Libros",
            Medio::Otro(_) => "Otros",
        }
    }

    /// La subcarpeta de `garden.medios` donde se crean (contrato §1).
    pub fn carpeta(&self) -> &'static str {
        match self {
            Medio::Pelicula => "peliculas",
            Medio::Serie => "series",
            Medio::Cancion => "canciones",
            Medio::Videojuego => "videojuegos",
            Medio::Libro => "libros",
            Medio::Otro(_) => "otros",
        }
    }

    /// Quién la hizo, según el tipo (la clave en disco es siempre `creador`).
    pub fn etiqueta_creador(&self) -> &'static str {
        match self {
            Medio::Pelicula => "Dirección",
            Medio::Serie => "Creación",
            Medio::Cancion => "Artista",
            Medio::Videojuego => "Estudio",
            Medio::Libro => "Autoría",
            Medio::Otro(_) => "Autoría",
        }
    }

    /// El participio del estado «terminada» para este tipo (FR-014).
    pub fn terminada(&self) -> &'static str {
        match self {
            Medio::Pelicula | Medio::Serie => "vista",
            Medio::Cancion => "escuchada",
            Medio::Videojuego => "jugado",
            Medio::Libro => "leído",
            Medio::Otro(_) => "terminada",
        }
    }

    /// El verbo de «Registrar hoy» en primera persona («la vi hoy»).
    pub fn verbo_registro(&self) -> &'static str {
        match self {
            Medio::Pelicula | Medio::Serie => "La vi hoy",
            Medio::Cancion => "La escuché hoy",
            Medio::Videojuego => "Lo jugué hoy",
            Medio::Libro => "Lo leí hoy",
            Medio::Otro(_) => "Registrar hoy",
        }
    }

    /// Las canciones usan portada cuadrada.
    pub fn portada_cuadrada(&self) -> bool {
        matches!(self, Medio::Cancion)
    }

    /// Índice estable de 0 a 5 (5 = otro), para filtros y tonos.
    pub fn indice(&self) -> u8 {
        match self {
            Medio::Pelicula => 0,
            Medio::Serie => 1,
            Medio::Cancion => 2,
            Medio::Videojuego => 3,
            Medio::Libro => 4,
            Medio::Otro(_) => 5,
        }
    }
}

/// Estado de una obra (FR-014).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Estado {
    Pendiente,
    EnCurso,
    Terminada,
    Abandonada,
    EnPausa,
}

impl Estado {
    pub const TODOS: [Estado; 5] = [
        Estado::Pendiente,
        Estado::EnCurso,
        Estado::Terminada,
        Estado::Abandonada,
        Estado::EnPausa,
    ];

    pub fn leer(texto: &str) -> Option<Estado> {
        Some(match orbital_vault::fold(texto.trim()).as_str() {
            "pendiente" => Estado::Pendiente,
            "en-curso" | "en curso" => Estado::EnCurso,
            "terminada" | "terminado" => Estado::Terminada,
            "abandonada" | "abandonado" => Estado::Abandonada,
            "en-pausa" | "en pausa" => Estado::EnPausa,
            _ => return None,
        })
    }

    pub fn clave(self) -> &'static str {
        match self {
            Estado::Pendiente => "pendiente",
            Estado::EnCurso => "en-curso",
            Estado::Terminada => "terminada",
            Estado::Abandonada => "abandonada",
            Estado::EnPausa => "en-pausa",
        }
    }

    /// Para la interfaz, con el verbo del tipo en «terminada» («Vista», «Leído»).
    pub fn nombre(self, medio: &Medio) -> String {
        match self {
            Estado::Pendiente => "Pendiente".into(),
            Estado::EnCurso => "En curso".into(),
            Estado::Terminada => {
                let t = medio.terminada();
                let mut c = t.chars();
                c.next()
                    .map(|p| p.to_uppercase().chain(c).collect())
                    .unwrap_or_default()
            }
            Estado::Abandonada => "Abandonada".into(),
            Estado::EnPausa => "En pausa".into(),
        }
    }

    pub fn bit(self) -> u8 {
        1 << (self as u8)
    }
}

/// Medias estrellas: de 1 (0,5) a 10 (5). Sin puntuar es `None` en [`Obra`], no cero.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Puntuacion(NonZeroU8);

impl Puntuacion {
    /// Desde medias estrellas (1..=10).
    pub fn desde_medias(m: u8) -> Option<Self> {
        (1..=10)
            .contains(&m)
            .then(|| Puntuacion(NonZeroU8::new(m).expect("1..=10")))
    }

    /// `0.5`…`5` en pasos de `0.5`; cualquier otra cosa es `None`.
    pub fn leer(texto: &str) -> Option<Self> {
        let t = texto.trim().replace(',', ".");
        let v: f64 = t.parse().ok()?;
        let medias = v * 2.0;
        if medias.fract() != 0.0 {
            return None;
        }
        Self::desde_medias(u8::try_from(medias as i64).ok()?)
    }

    pub fn medias(self) -> u8 {
        self.0.get()
    }

    /// En estrellas (`4.5`).
    pub fn estrellas(self) -> f32 {
        f32::from(self.medias()) / 2.0
    }

    /// El texto del archivo: `4`, `4.5`.
    pub fn texto(self) -> String {
        let m = self.medias();
        if m.is_multiple_of(2) {
            (m / 2).to_string()
        } else {
            format!("{}.5", m / 2)
        }
    }

    /// En palabras, para el lector de pantalla: «tres estrellas y media», «media estrella».
    pub fn en_palabras(self) -> String {
        const N: [&str; 6] = ["", "una", "dos", "tres", "cuatro", "cinco"];
        let (enteras, media) = (usize::from(self.medias() / 2), self.medias() % 2 == 1);
        match (enteras, media) {
            (0, _) => "media estrella".to_owned(),
            (1, false) => "una estrella".to_owned(),
            (1, true) => "una estrella y media".to_owned(),
            (n, false) => format!("{} estrellas", N[n]),
            (n, true) => format!("{} estrellas y media", N[n]),
        }
    }
}

/// Texto de una puntuación opcional para el lector de pantalla.
pub fn puntuacion_en_palabras(p: Option<Puntuacion>) -> String {
    p.map_or_else(|| "sin puntuar".to_owned(), Puntuacion::en_palabras)
}

/// Campos propios de cada tipo (contrato §2, «Propiedades por tipo»).
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Propios {
    Pelicula {
        duracion_min: Option<u16>,
    },
    Serie {
        temporadas: Option<u16>,
        episodios: Option<u16>,
        en_emision: bool,
    },
    Cancion {
        album: Option<Box<str>>,
        duracion: Option<Box<str>>,
    },
    Videojuego {
        plataformas: Vec<Box<str>>,
        horas: Option<f32>,
    },
    Libro {
        paginas: Option<u16>,
        editorial: Option<Box<str>>,
        fuente: Option<Box<str>>,
    },
    #[default]
    Ninguno,
}

/// Identificadores de catálogos externos, reservados para la búsqueda en línea (FR-017).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct IdsExternos {
    pub openlibrary: Option<Box<str>>,
    pub musicbrainz: Option<Box<str>>,
    pub tmdb: Option<Box<str>>,
    pub igdb: Option<Box<str>>,
    pub isbn: Option<Box<str>>,
}

/// Lo que no se entendió al leer la obra (se conserva en el archivo).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Problemas(pub u8);

impl Problemas {
    pub const PUNTUACION_INVALIDA: u8 = 1;
    pub const MEDIO_DESCONOCIDO: u8 = 1 << 1;
    pub const FECHA_INVALIDA: u8 = 1 << 2;
    pub const ESTADO_INVALIDO: u8 = 1 << 3;
    pub const ANIO_INVALIDO: u8 = 1 << 4;
    pub const SIN_TITULO: u8 = 1 << 5;

    pub fn tiene(self, p: u8) -> bool {
        self.0 & p != 0
    }

    pub fn ninguno(self) -> bool {
        self.0 == 0
    }
}

/// Una obra leída de su nota.
#[derive(Clone, Debug, PartialEq)]
pub struct Obra {
    pub ruta: RelPath,
    pub medio: Medio,
    pub titulo: Box<str>,
    pub titulo_original: Option<Box<str>>,
    pub anio: Option<u16>,
    pub creador: Vec<Box<str>>,
    /// En minúscula.
    pub generos: Vec<Box<str>>,
    /// Ya resuelta; `None` si no tiene o no existe.
    pub portada: Option<RelPath>,
    /// El valor escrito, aunque no se haya podido resolver.
    pub portada_escrita: Option<Box<str>>,
    pub estado: Option<Estado>,
    pub puntuacion: Option<Puntuacion>,
    /// El valor de `puntuacion` si no es válido (se muestra y no se borra).
    pub puntuacion_invalida: Option<Box<str>>,
    pub me_gusta: bool,
    /// Del más nuevo al más viejo, sin repetir.
    pub registros: Vec<Fecha>,
    pub agregada: Option<Fecha>,
    pub progreso: Option<Box<str>>,
    pub tags: Vec<Box<str>>,
    pub propios: Propios,
    pub ids: IdsExternos,
    pub problemas: Problemas,
    /// Título plegado para el orden español.
    pub clave_orden: Box<str>,
    /// Título, original y creador plegados (sin tildes ni mayúsculas), para buscar.
    pub plegado: Box<str>,
}

/// El texto de un valor escalar (números, fechas y enlaces incluidos).
/// `str::trim` con un atajo para lo común (empieza y termina en un carácter ASCII visible).
fn recortar(s: &str) -> &str {
    let b = s.as_bytes();
    if b.first().is_some_and(u8::is_ascii_graphic) && b.last().is_some_and(u8::is_ascii_graphic) {
        s
    } else {
        s.trim()
    }
}

pub(crate) fn texto(v: &PropValue) -> Option<&str> {
    match v {
        PropValue::Text(s)
        | PropValue::Number(s)
        | PropValue::Date(s)
        | PropValue::DateTime(s)
        | PropValue::Link(s) => {
            let t = recortar(s);
            (!t.is_empty()).then_some(t)
        }
        PropValue::List(l) if l.len() == 1 => texto(&l[0]),
        _ => None,
    }
}

fn textos(v: &PropValue) -> Vec<Box<str>> {
    match v {
        PropValue::List(l) => l.iter().filter_map(texto).map(Box::from).collect(),
        otro => texto(otro)
            .map(|t| {
                t.split(',')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(Box::from)
                    .collect()
            })
            .unwrap_or_default(),
    }
}

fn booleano(v: &PropValue) -> bool {
    match v {
        PropValue::Bool(b) => *b,
        otro => texto(otro).is_some_and(|t| matches!(t, "true" | "sí" | "si" | "yes")),
    }
}

fn entero(v: &PropValue) -> Option<u16> {
    texto(v)?.parse().ok()
}

/// Las claves que lee [`Obra::desde_valores`], en minúscula y en orden de bytes (se buscan por
/// bisección).
const CLAVES: [&str; 29] = [
    "agregada",
    "album",
    "anio",
    "creador",
    "duracion",
    "editorial",
    "en-emision",
    "episodios",
    "estado",
    "fuente",
    "generos",
    "horas",
    "id-igdb",
    "id-musicbrainz",
    "id-openlibrary",
    "id-tmdb",
    "isbn",
    "me-gusta",
    "medio",
    "paginas",
    "plataformas",
    "portada",
    "progreso",
    "puntuacion",
    "registros",
    "tags",
    "temporadas",
    "title",
    "titulo-original",
];

/// La posición de cada clave en [`CLAVES`].
mod k {
    pub const AGREGADA: usize = 0;
    pub const ALBUM: usize = 1;
    pub const ANIO: usize = 2;
    pub const CREADOR: usize = 3;
    pub const DURACION: usize = 4;
    pub const EDITORIAL: usize = 5;
    pub const EN_EMISION: usize = 6;
    pub const EPISODIOS: usize = 7;
    pub const ESTADO: usize = 8;
    pub const FUENTE: usize = 9;
    pub const GENEROS: usize = 10;
    pub const HORAS: usize = 11;
    pub const ID_IGDB: usize = 12;
    pub const ID_MUSICBRAINZ: usize = 13;
    pub const ID_OPENLIBRARY: usize = 14;
    pub const ID_TMDB: usize = 15;
    pub const ISBN: usize = 16;
    pub const ME_GUSTA: usize = 17;
    pub const MEDIO: usize = 18;
    pub const PAGINAS: usize = 19;
    pub const PLATAFORMAS: usize = 20;
    pub const PORTADA: usize = 21;
    pub const PROGRESO: usize = 22;
    pub const PUNTUACION: usize = 23;
    pub const REGISTROS: usize = 24;
    pub const TAGS: usize = 25;
    pub const TEMPORADAS: usize = 26;
    pub const TITLE: usize = 27;
    pub const TITULO_ORIGINAL: usize = 28;
}

/// La posición de una clave (ya en minúscula) en [`CLAVES`].
fn indice_de_clave(k: &str) -> Option<usize> {
    CLAVES.binary_search(&k).ok()
}

/// Quita `[[`, `]]`, `!` y el alias de un enlace escrito.
pub fn destino_de_enlace(t: &str) -> &str {
    let t = t.trim().trim_start_matches('!');
    let t = t
        .strip_prefix("[[")
        .and_then(|r| r.strip_suffix("]]"))
        .unwrap_or(t);
    t.split('|').next().unwrap_or(t).trim()
}

/// Si las propiedades son las de una obra (`type: obra` o el alias `tipo`).
pub fn es_obra(valores: &[(String, PropValue)]) -> bool {
    tipo_de(valores).is_some_and(|t| t.eq_ignore_ascii_case("obra"))
}

/// El tipo de nota (`type`, o `tipo` si no hay `type`).
pub fn tipo_de(valores: &[(String, PropValue)]) -> Option<&str> {
    valores
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("type"))
        .or_else(|| valores.iter().find(|(k, _)| k.eq_ignore_ascii_case("tipo")))
        .and_then(|(_, v)| texto(v))
}

impl Obra {
    /// Lee una obra de sus propiedades. `resolver_portada(ruta de la nota, destino escrito)`
    /// resuelve la portada con la regla de `![[…]]`.
    pub fn desde_valores(
        ruta: RelPath,
        valores: &[(String, PropValue)],
        resolver_portada: impl Fn(&RelPath, &str) -> Option<RelPath>,
    ) -> Obra {
        let mut problemas = 0u8;
        // Una sola pasada por las propiedades (la primera de cada clave, sin distinguir
        // mayúsculas): 2000 obras × 29 búsquedas lineales pesaban en la colección.
        let mut tabla: [Option<&PropValue>; CLAVES.len()] = [None; CLAVES.len()];
        for (k, v) in valores {
            let n = if k.bytes().any(|b| b.is_ascii_uppercase()) {
                indice_de_clave(&k.to_ascii_lowercase())
            } else {
                indice_de_clave(k)
            };
            if let Some(n) = n {
                tabla[n].get_or_insert(v);
            }
        }
        let get = |clave: usize| tabla[clave];
        let get_texto = |clave: usize| get(clave).and_then(texto).map(Box::<str>::from);
        let medio = match get(k::MEDIO).and_then(texto) {
            Some(t) => Medio::leer(t),
            None => Medio::Otro("".into()),
        };
        if matches!(medio, Medio::Otro(_)) {
            problemas |= Problemas::MEDIO_DESCONOCIDO;
        }
        let titulo: Box<str> = match get_texto(k::TITLE) {
            Some(t) => t,
            None => {
                problemas |= Problemas::SIN_TITULO;
                let nombre = ruta.file_name();
                nombre.rsplit_once('.').map_or(nombre, |(s, _)| s).into()
            }
        };
        let anio = match get(k::ANIO).and_then(texto) {
            None => None,
            Some(t) => match t.parse::<u16>() {
                Ok(a) if (1..=9999).contains(&a) => Some(a),
                _ => {
                    problemas |= Problemas::ANIO_INVALIDO;
                    None
                }
            },
        };
        let estado = match get(k::ESTADO).and_then(texto) {
            None => None,
            Some(t) => {
                let e = Estado::leer(t);
                if e.is_none() {
                    problemas |= Problemas::ESTADO_INVALIDO;
                }
                e
            }
        };
        let (puntuacion, puntuacion_invalida) = match get(k::PUNTUACION) {
            None | Some(PropValue::Null) => (None, None),
            Some(v) => match texto(v).and_then(Puntuacion::leer) {
                Some(p) => (Some(p), None),
                None => {
                    problemas |= Problemas::PUNTUACION_INVALIDA;
                    (None, Some(texto(v).unwrap_or("?").into()))
                }
            },
        };
        let fecha = |v: &PropValue, problemas: &mut u8| -> Option<Fecha> {
            let f = texto(v).and_then(Fecha::leer);
            if f.is_none() && texto(v).is_some() {
                *problemas |= Problemas::FECHA_INVALIDA;
            }
            f
        };
        let mut registros: Vec<Fecha> = match get(k::REGISTROS) {
            Some(PropValue::List(l)) => l.iter().filter_map(|v| fecha(v, &mut problemas)).collect(),
            Some(v) => fecha(v, &mut problemas).into_iter().collect(),
            None => Vec::new(),
        };
        registros.sort_unstable_by(|a, b| b.cmp(a));
        registros.dedup();
        let agregada = get(k::AGREGADA).and_then(|v| fecha(v, &mut problemas));
        let portada_escrita = get_texto(k::PORTADA);
        let portada = portada_escrita
            .as_deref()
            .map(destino_de_enlace)
            .filter(|d| !d.is_empty())
            .and_then(|d| resolver_portada(&ruta, d));
        let propios = match medio {
            Medio::Pelicula => Propios::Pelicula {
                duracion_min: get(k::DURACION).and_then(entero),
            },
            Medio::Serie => Propios::Serie {
                temporadas: get(k::TEMPORADAS).and_then(entero),
                episodios: get(k::EPISODIOS).and_then(entero),
                en_emision: get(k::EN_EMISION).is_some_and(booleano),
            },
            Medio::Cancion => Propios::Cancion {
                album: get_texto(k::ALBUM),
                duracion: get_texto(k::DURACION),
            },
            Medio::Videojuego => Propios::Videojuego {
                plataformas: get(k::PLATAFORMAS).map(textos).unwrap_or_default(),
                horas: get(k::HORAS)
                    .and_then(texto)
                    .and_then(|t| t.replace(',', ".").parse().ok()),
            },
            Medio::Libro => Propios::Libro {
                paginas: get(k::PAGINAS).and_then(entero),
                editorial: get_texto(k::EDITORIAL),
                fuente: get_texto(k::FUENTE),
            },
            Medio::Otro(_) => Propios::Ninguno,
        };
        let creador = get(k::CREADOR).map(textos).unwrap_or_default();
        let titulo_original = get_texto(k::TITULO_ORIGINAL);
        let mut plegado = orbital_vault::fold(&titulo);
        if let Some(o) = &titulo_original {
            plegado.push('\n');
            plegado.push_str(&orbital_vault::fold(o));
        }
        for c in &creador {
            plegado.push('\n');
            plegado.push_str(&orbital_vault::fold(c));
        }
        Obra {
            clave_orden: orbital_vault::orden::clave(&titulo).into(),
            plegado: plegado.into(),
            ruta,
            medio,
            titulo,
            titulo_original,
            anio,
            creador,
            generos: get(k::GENEROS)
                .map(textos)
                .unwrap_or_default()
                .into_iter()
                .map(|g| g.to_lowercase().into())
                .collect(),
            portada,
            portada_escrita,
            estado,
            puntuacion,
            puntuacion_invalida,
            me_gusta: get(k::ME_GUSTA).is_some_and(booleano),
            registros,
            agregada,
            progreso: get_texto(k::PROGRESO),
            tags: get(k::TAGS).map(textos).unwrap_or_default(),
            propios,
            ids: IdsExternos {
                openlibrary: get_texto(k::ID_OPENLIBRARY),
                musicbrainz: get_texto(k::ID_MUSICBRAINZ),
                tmdb: get_texto(k::ID_TMDB),
                igdb: get_texto(k::ID_IGDB),
                isbn: get_texto(k::ISBN),
            },
            problemas: Problemas(problemas),
        }
    }

    /// Nombre accesible de la celda: «Nosferatu, 1922, película, cuatro estrellas y media, me
    /// gusta».
    pub fn descripcion_accesible(&self) -> String {
        let mut s = String::with_capacity(96);
        s.push_str(&self.titulo);
        if let Some(a) = self.anio {
            s.push_str(", ");
            s.push_str(&a.to_string());
        }
        s.push_str(", ");
        s.push_str(self.medio.nombre());
        s.push_str(", ");
        s.push_str(&puntuacion_en_palabras(self.puntuacion));
        if self.me_gusta {
            s.push_str(", me gusta");
        }
        s
    }

    /// Dos letras para el bloque de color de las obras sin portada.
    pub fn iniciales(&self) -> String {
        let palabras: Vec<&str> = self
            .titulo
            .split_whitespace()
            .filter(|p| p.chars().next().is_some_and(char::is_alphanumeric))
            .collect();
        let mut out = String::new();
        match palabras.as_slice() {
            [] => out.push('?'),
            [una] => out.extend(una.chars().take(2)),
            [a, b, ..] => {
                out.extend(a.chars().next());
                out.extend(b.chars().next());
            }
        }
        out.to_uppercase()
    }

    /// Uno de los seis tonos del bloque de color, derivado del título (estable).
    pub fn tono(&self) -> usize {
        let h = self.clave_orden.bytes().fold(2166136261u32, |h, b| {
            (h ^ u32::from(b)).wrapping_mul(16777619)
        });
        (h % 6) as usize
    }

    /// Fecha que ordena por «Último registro»: el registro más nuevo o, sin registros, el alta.
    pub fn ultima_fecha(&self) -> Option<Fecha> {
        self.registros.first().copied().or(self.agregada)
    }

    /// La obra está en `raw/`: se muestra pero no se edita.
    pub fn solo_lectura(&self) -> bool {
        self.ruta.first_component() == "raw"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn claves_en_su_lugar() {
        for (i, k) in CLAVES.iter().enumerate() {
            assert_eq!(indice_de_clave(k), Some(i), "{k}");
        }
        assert_eq!(indice_de_clave("otra"), None);
    }

    fn v(k: &str, v: PropValue) -> (String, PropValue) {
        (k.to_owned(), v)
    }
    fn t(s: &str) -> PropValue {
        PropValue::Text(s.to_owned())
    }
    fn n(s: &str) -> PropValue {
        PropValue::Number(s.to_owned())
    }
    fn ruta(s: &str) -> RelPath {
        RelPath::new(s).unwrap()
    }
    fn sin_portada(_: &RelPath, _: &str) -> Option<RelPath> {
        None
    }

    fn nosferatu() -> Vec<(String, PropValue)> {
        vec![
            v("type", t("obra")),
            v("medio", t("pelicula")),
            v("title", t("Nosferatu")),
            v(
                "titulo-original",
                t("Nosferatu, eine Symphonie des Grauens"),
            ),
            v("anio", n("1922")),
            v("creador", PropValue::List(vec![t("F. W. Murnau")])),
            v(
                "generos",
                PropValue::List(vec![t("Terror"), t("expresionismo")]),
            ),
            v("duracion", n("94")),
            v(
                "portada",
                PropValue::Link("[[portadas/nosferatu-1922.jpg]]".into()),
            ),
            v("estado", t("terminada")),
            v("puntuacion", n("4.5")),
            v("me-gusta", PropValue::Bool(true)),
            v(
                "registros",
                PropValue::List(vec![
                    PropValue::Date("2024-10-30".into()),
                    PropValue::Date("2026-10-31".into()),
                    PropValue::Date("2024-10-30".into()),
                ]),
            ),
            v("agregada", PropValue::Date("2024-10-30".into())),
            v("tags", PropValue::List(vec![t("cine-mudo")])),
            v("id-tmdb", t("movie/653")),
        ]
    }

    #[test]
    fn todas_las_claves() {
        let o = Obra::desde_valores(
            ruta("wiki/garden/medios/peliculas/Nosferatu (1922).md"),
            &nosferatu(),
            |desde, destino| {
                assert_eq!(destino, "portadas/nosferatu-1922.jpg");
                assert!(desde.as_str().ends_with(".md"));
                Some(ruta("wiki/garden/medios/portadas/nosferatu-1922.jpg"))
            },
        );
        assert!(o.problemas.ninguno(), "{:?}", o.problemas);
        assert_eq!(o.medio, Medio::Pelicula);
        assert_eq!(&*o.titulo, "Nosferatu");
        assert_eq!(o.anio, Some(1922));
        assert_eq!(o.creador, vec![Box::from("F. W. Murnau")]);
        assert_eq!(
            o.generos,
            vec![Box::from("terror"), Box::from("expresionismo")]
        );
        assert_eq!(
            o.propios,
            Propios::Pelicula {
                duracion_min: Some(94)
            }
        );
        assert!(o.portada.is_some());
        assert_eq!(o.estado, Some(Estado::Terminada));
        assert_eq!(o.puntuacion, Puntuacion::desde_medias(9));
        assert!(o.me_gusta);
        assert_eq!(
            o.registros,
            vec![
                Fecha::leer("2026-10-31").unwrap(),
                Fecha::leer("2024-10-30").unwrap()
            ]
        );
        assert_eq!(o.ids.tmdb.as_deref(), Some("movie/653"));
        assert!(o.plegado.contains("murnau"));
        assert!(o.plegado.contains("symphonie"));
        assert_eq!(
            o.descripcion_accesible(),
            "Nosferatu, 1922, película, cuatro estrellas y media, me gusta"
        );
        assert_eq!(o.iniciales(), "NO");
        assert!(o.tono() < 6);
    }

    #[test]
    fn alias_y_valores_equivalentes() {
        let valores = vec![
            v("tipo", t("obra")),
            v("Medio", t("Película")),
            v("title", t("El gabinete del doctor Caligari")),
            v("anio", t("1920")),
            v("creador", t("Robert Wiene")),
            v("generos", t("terror, Expresionismo")),
            v("me-gusta", t("true")),
            v("puntuacion", t("4")),
        ];
        assert!(es_obra(&valores));
        let o = Obra::desde_valores(ruta("a.md"), &valores, sin_portada);
        assert!(o.problemas.ninguno());
        assert_eq!(o.medio, Medio::Pelicula);
        assert_eq!(o.anio, Some(1920));
        assert_eq!(o.creador.len(), 1);
        assert_eq!(
            o.generos,
            vec![Box::from("terror"), Box::from("expresionismo")]
        );
        assert!(o.me_gusta);
        assert_eq!(o.puntuacion.map(Puntuacion::texto).as_deref(), Some("4"));
        assert_eq!(o.iniciales(), "EG");
    }

    #[test]
    fn valores_invalidos_se_marcan_sin_perderse() {
        for malo in ["7", "3.7", "mucho", "0"] {
            let valores = vec![
                v("type", t("obra")),
                v("medio", t("libro")),
                v("title", t("X")),
                v("puntuacion", n(malo)),
            ];
            let o = Obra::desde_valores(ruta("x.md"), &valores, sin_portada);
            assert_eq!(o.puntuacion, None, "{malo}");
            assert!(o.problemas.tiene(Problemas::PUNTUACION_INVALIDA), "{malo}");
            assert_eq!(o.puntuacion_invalida.as_deref(), Some(malo));
        }
        let valores = vec![
            v("type", t("obra")),
            v("medio", t("podcast")),
            v("anio", t("hace mucho")),
            v("estado", t("olvidada")),
            v("registros", PropValue::List(vec![t("ayer")])),
        ];
        let o = Obra::desde_valores(ruta("wiki/Radio.md"), &valores, sin_portada);
        assert_eq!(o.medio, Medio::Otro("podcast".into()));
        assert_eq!(o.medio.clave(), "podcast");
        assert_eq!(&*o.titulo, "Radio");
        assert!(!o.me_gusta, "me-gusta ausente es falso");
        for p in [
            Problemas::MEDIO_DESCONOCIDO,
            Problemas::ANIO_INVALIDO,
            Problemas::ESTADO_INVALIDO,
            Problemas::FECHA_INVALIDA,
            Problemas::SIN_TITULO,
        ] {
            assert!(o.problemas.tiene(p), "{p}");
        }
    }

    #[test]
    fn portada_que_no_existe() {
        let o = Obra::desde_valores(ruta("a.md"), &nosferatu(), sin_portada);
        assert_eq!(o.portada, None);
        assert_eq!(
            o.portada_escrita.as_deref(),
            Some("[[portadas/nosferatu-1922.jpg]]")
        );
    }

    #[test]
    fn puntuaciones() {
        assert_eq!(
            Puntuacion::leer("0.5").unwrap().en_palabras(),
            "media estrella"
        );
        assert_eq!(
            Puntuacion::leer("3,5").unwrap().en_palabras(),
            "tres estrellas y media"
        );
        assert_eq!(Puntuacion::leer("5").unwrap().texto(), "5");
        assert_eq!(Puntuacion::leer("1").unwrap().en_palabras(), "una estrella");
        assert_eq!(puntuacion_en_palabras(None), "sin puntuar");
        assert_eq!(Puntuacion::leer("5.5"), None);
    }

    #[test]
    fn estados_con_el_verbo_del_tipo() {
        assert_eq!(Estado::Terminada.nombre(&Medio::Libro), "Leído");
        assert_eq!(Estado::Terminada.nombre(&Medio::Pelicula), "Vista");
        assert_eq!(Estado::leer("en-curso"), Some(Estado::EnCurso));
        assert_eq!(Estado::EnPausa.clave(), "en-pausa");
    }
}
