//! Escribir obras: el texto de una nota nueva, su nombre y carpeta, el nombre de la portada y la
//! traducción de un campo de la ficha a su clave del contrato (§2 y §3).

use orbital_vault::RelPath;
use orbital_vault::props::PropValue;
use orbital_vault::props::emit::{self, LineEnding};

use crate::fecha::Fecha;
use crate::obra::{Estado, IdsExternos, Medio, Propios, Puntuacion};

/// Los datos de una obra que se carga a mano en la ficha.
#[derive(Clone, Debug, PartialEq)]
pub struct ObraNueva {
    pub medio: Medio,
    pub titulo: String,
    pub titulo_original: Option<String>,
    pub anio: Option<u16>,
    pub creador: Vec<String>,
    pub generos: Vec<String>,
    /// Ruta de la portada ya copiada a la bóveda (se escribe como enlace por nombre).
    pub portada: Option<RelPath>,
    pub estado: Option<Estado>,
    pub puntuacion: Option<Puntuacion>,
    pub me_gusta: bool,
    pub registros: Vec<Fecha>,
    pub agregada: Option<Fecha>,
    pub progreso: Option<String>,
    pub tags: Vec<String>,
    pub propios: Propios,
    pub ids: IdsExternos,
}

impl ObraNueva {
    pub fn vacia(medio: Medio) -> Self {
        let propios = propios_vacios(&medio);
        ObraNueva {
            medio,
            titulo: String::new(),
            titulo_original: None,
            anio: None,
            creador: Vec::new(),
            generos: Vec::new(),
            portada: None,
            estado: None,
            puntuacion: None,
            me_gusta: false,
            registros: Vec::new(),
            agregada: None,
            progreso: None,
            tags: Vec::new(),
            propios,
            ids: IdsExternos::default(),
        }
    }
}

/// Los campos propios vacíos de un tipo.
pub fn propios_vacios(medio: &Medio) -> Propios {
    match medio {
        Medio::Pelicula => Propios::Pelicula { duracion_min: None },
        Medio::Serie => Propios::Serie {
            temporadas: None,
            episodios: None,
            en_emision: false,
        },
        Medio::Cancion => Propios::Cancion {
            album: None,
            duracion: None,
        },
        Medio::Videojuego => Propios::Videojuego {
            plataformas: Vec::new(),
            horas: None,
        },
        Medio::Libro => Propios::Libro {
            paginas: None,
            editorial: None,
            fuente: None,
        },
        Medio::Otro(_) => Propios::Ninguno,
    }
}

fn texto(s: &str) -> PropValue {
    PropValue::Text(s.to_owned())
}

fn lista(v: &[String]) -> PropValue {
    PropValue::List(v.iter().map(|s| texto(s)).collect())
}

fn numero(n: impl ToString) -> PropValue {
    PropValue::Number(n.to_string())
}

/// El valor de `portada`: un wikilink con la ruta desde la carpeta de medios (`portadas/x.jpg`)
/// si cuelga de ella, o con la ruta entera.
pub fn enlace_portada(portada: &RelPath, carpeta_medios: &str) -> PropValue {
    let p = portada.as_str();
    let corta = p
        .strip_prefix(carpeta_medios)
        .and_then(|r| r.strip_prefix('/'))
        .unwrap_or(p);
    PropValue::Link(format!("[[{corta}]]"))
}

/// Horas como número YAML (`12`, `12.5`).
pub fn texto_horas(h: f32) -> String {
    if h.fract() == 0.0 {
        format!("{h:.0}")
    } else {
        let s = format!("{h:.2}");
        s.trim_end_matches('0').trim_end_matches('.').to_owned()
    }
}

/// El texto de la nota nueva: frontmatter en el orden del contrato (sin los vacíos) y la reseña
/// como cuerpo.
pub fn texto_nota(o: &ObraNueva, resena: &str, carpeta_medios: &str) -> String {
    let mut e: Vec<(&str, PropValue)> = Vec::with_capacity(24);
    e.push(("type", texto("obra")));
    e.push(("medio", texto(o.medio.clave())));
    e.push(("title", texto(o.titulo.trim())));
    if let Some(t) = o
        .titulo_original
        .as_deref()
        .filter(|t| !t.trim().is_empty())
    {
        e.push(("titulo-original", texto(t.trim())));
    }
    if let Some(a) = o.anio {
        e.push(("anio", numero(a)));
    }
    if !o.creador.is_empty() {
        e.push(("creador", lista(&o.creador)));
    }
    if !o.generos.is_empty() {
        let g: Vec<String> = o.generos.iter().map(|g| g.to_lowercase()).collect();
        e.push(("generos", lista(&g)));
    }
    match &o.propios {
        Propios::Pelicula { duracion_min } => {
            if let Some(d) = duracion_min {
                e.push(("duracion", numero(d)));
            }
        }
        Propios::Serie {
            temporadas,
            episodios,
            en_emision,
        } => {
            if let Some(t) = temporadas {
                e.push(("temporadas", numero(t)));
            }
            if let Some(n) = episodios {
                e.push(("episodios", numero(n)));
            }
            if *en_emision {
                e.push(("en-emision", PropValue::Bool(true)));
            }
        }
        Propios::Cancion { album, duracion } => {
            if let Some(a) = album {
                e.push(("album", texto(a)));
            }
            if let Some(d) = duracion {
                e.push(("duracion", texto(d)));
            }
        }
        Propios::Videojuego { plataformas, horas } => {
            if !plataformas.is_empty() {
                e.push((
                    "plataformas",
                    PropValue::List(plataformas.iter().map(|p| texto(p)).collect()),
                ));
            }
            if let Some(h) = horas {
                e.push(("horas", PropValue::Number(texto_horas(*h))));
            }
        }
        Propios::Libro {
            paginas,
            editorial,
            fuente,
        } => {
            if let Some(p) = paginas {
                e.push(("paginas", numero(p)));
            }
            if let Some(ed) = editorial {
                e.push(("editorial", texto(ed)));
            }
            if let Some(f) = fuente {
                e.push(("fuente", texto(f)));
            }
        }
        Propios::Ninguno => {}
    }
    if let Some(p) = &o.portada {
        e.push(("portada", enlace_portada(p, carpeta_medios)));
    }
    if let Some(s) = o.estado {
        e.push(("estado", texto(s.clave())));
    }
    if let Some(p) = o.puntuacion {
        e.push(("puntuacion", PropValue::Number(p.texto())));
    }
    if o.me_gusta {
        e.push(("me-gusta", PropValue::Bool(true)));
    }
    if !o.registros.is_empty() {
        e.push(("registros", valor_registros(&o.registros)));
    }
    if let Some(a) = o.agregada {
        e.push(("agregada", PropValue::Date(a.to_string())));
    }
    if let Some(p) = o.progreso.as_deref().filter(|p| !p.trim().is_empty()) {
        e.push(("progreso", texto(p.trim())));
    }
    let ids = [
        ("id-openlibrary", &o.ids.openlibrary),
        ("id-musicbrainz", &o.ids.musicbrainz),
        ("id-tmdb", &o.ids.tmdb),
        ("id-igdb", &o.ids.igdb),
        ("isbn", &o.ids.isbn),
    ];
    for (k, v) in ids {
        if let Some(v) = v {
            e.push((k, texto(v)));
        }
    }
    if !o.tags.is_empty() {
        e.push(("tags", lista(&o.tags)));
    }
    let mut out = String::with_capacity(512 + resena.len());
    out.push_str("---\n");
    out.push_str(&emit::document(&e, LineEnding::Lf));
    out.push_str("---\n");
    let r = resena.trim();
    if !r.is_empty() {
        out.push_str(r);
        out.push('\n');
    }
    out
}

/// `registros` en el orden del contrato: del más nuevo al más viejo, sin repetir.
pub fn valor_registros(registros: &[Fecha]) -> PropValue {
    let mut r = registros.to_vec();
    r.sort_unstable_by(|a, b| b.cmp(a));
    r.dedup();
    PropValue::List(
        r.into_iter()
            .map(|f| PropValue::Date(f.to_string()))
            .collect(),
    )
}

/// Limpia un título para nombre de archivo, como en toda nota nueva: sin barras, dos puntos ni
/// otros caracteres que no pueden ir en un nombre o en un enlace.
pub fn limpiar(titulo: &str) -> String {
    let mut out = String::with_capacity(titulo.len());
    for c in titulo.chars() {
        match c {
            '/' | '\\' | '|' => out.push('-'),
            ':' => out.push_str(" -"),
            '*' | '?' | '"' | '<' | '>' | '#' | '^' | '[' | ']' => {}
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    let unido = out.split_whitespace().collect::<Vec<_>>().join(" ");
    let t = unido.trim_start_matches('.').trim().to_owned();
    if t.is_empty() {
        "Sin título".to_owned()
    } else {
        t
    }
}

/// El nombre de la nota (sin `.md`): `Título (Año)`; si ya existe una nota con ese nombre,
/// `Título (Año, película)`; si aún choca, `Título (Año, película) 2`, `3`… `existe` recibe el
/// nombre sin extensión.
pub fn nombre_archivo(o: &ObraNueva, existe: impl Fn(&str) -> bool) -> String {
    let t = limpiar(&o.titulo);
    let base = match o.anio {
        Some(a) => format!("{t} ({a})"),
        None => t.clone(),
    };
    if !existe(&base) {
        return base;
    }
    let tipo = o.medio.nombre();
    let con_tipo = match o.anio {
        Some(a) => format!("{t} ({a}, {tipo})"),
        None => format!("{t} ({tipo})"),
    };
    if !existe(&con_tipo) {
        return con_tipo;
    }
    (2..)
        .map(|n| format!("{con_tipo} {n}"))
        .find(|c| !existe(c))
        .expect("siempre hay un número libre")
}

/// La carpeta donde se crea la obra: `<garden.medios>/<tipo>`.
pub fn carpeta(medio: &Medio, carpeta_medios: &str) -> Option<RelPath> {
    RelPath::new(&format!(
        "{}/{}",
        carpeta_medios.trim_matches('/'),
        medio.carpeta()
    ))
    .ok()
}

/// La carpeta de las portadas: `<garden.medios>/portadas`.
pub fn carpeta_portadas(carpeta_medios: &str) -> Option<RelPath> {
    RelPath::new(&format!("{}/portadas", carpeta_medios.trim_matches('/'))).ok()
}

/// `nosferatu-1922.jpg`: título en minúscula y sin tildes, con guiones; único con `-2`, `-3`…
pub fn nombre_portada(
    titulo: &str,
    anio: Option<u16>,
    ext: &str,
    existe: impl Fn(&str) -> bool,
) -> String {
    let mut slug = String::with_capacity(titulo.len());
    for c in orbital_vault::fold(titulo).chars() {
        if c.is_ascii_alphanumeric() {
            slug.push(c);
        } else if !slug.ends_with('-') && !slug.is_empty() {
            slug.push('-');
        }
    }
    let mut slug = slug.trim_end_matches('-').to_owned();
    if slug.is_empty() {
        slug.push_str("portada");
    }
    if let Some(a) = anio {
        slug.push('-');
        slug.push_str(&a.to_string());
    }
    let ext = ext.trim_start_matches('.').to_ascii_lowercase();
    let primero = format!("{slug}.{ext}");
    if !existe(&primero) {
        return primero;
    }
    (2..)
        .map(|n| format!("{slug}-{n}.{ext}"))
        .find(|c| !existe(c))
        .expect("siempre hay un número libre")
}

/// Un campo que se edita desde la ficha.
#[derive(Clone, Debug, PartialEq)]
pub enum Campo {
    Titulo(String),
    TituloOriginal(Option<String>),
    Anio(Option<u16>),
    Creador(Vec<String>),
    Generos(Vec<String>),
    Estado(Option<Estado>),
    Puntuacion(Option<Puntuacion>),
    MeGusta(bool),
    Registros(Vec<Fecha>),
    Progreso(Option<String>),
    /// Un campo propio del tipo o un identificador: clave del contrato y texto (vacío = quitar).
    Texto(&'static str, Option<String>),
    /// Un campo numérico propio del tipo (duración, temporadas…).
    Numero(&'static str, Option<String>),
    /// Un booleano propio (`en-emision`): falso = quitar.
    Booleano(&'static str, bool),
    /// Una lista propia (`plataformas`).
    Lista(&'static str, Vec<String>),
    Portada(Option<PropValue>),
}

/// La clave del contrato y el valor a escribir (`None` = quitar la clave).
pub fn cambio(campo: Campo) -> (&'static str, Option<PropValue>) {
    let no_vacia = |v: Option<String>| v.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty());
    let lista_o_nada = |v: Vec<String>| {
        let v: Vec<String> = v
            .into_iter()
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
            .collect();
        (!v.is_empty()).then(|| lista(&v))
    };
    match campo {
        Campo::Titulo(t) => ("title", Some(texto(t.trim()))),
        Campo::TituloOriginal(t) => ("titulo-original", no_vacia(t).map(PropValue::Text)),
        Campo::Anio(a) => ("anio", a.map(numero)),
        Campo::Creador(c) => ("creador", lista_o_nada(c)),
        Campo::Generos(g) => (
            "generos",
            lista_o_nada(g.into_iter().map(|g| g.to_lowercase()).collect()),
        ),
        Campo::Estado(e) => ("estado", e.map(|e| texto(e.clave()))),
        Campo::Puntuacion(p) => ("puntuacion", p.map(|p| PropValue::Number(p.texto()))),
        Campo::MeGusta(b) => ("me-gusta", b.then_some(PropValue::Bool(true))),
        Campo::Registros(r) => ("registros", (!r.is_empty()).then(|| valor_registros(&r))),
        Campo::Progreso(p) => ("progreso", no_vacia(p).map(PropValue::Text)),
        Campo::Texto(k, v) => (k, no_vacia(v).map(PropValue::Text)),
        Campo::Numero(k, v) => (
            k,
            no_vacia(v).map(|s| {
                let s = s.replace(',', ".");
                if orbital_vault::props::yaml::is_number(&s) {
                    PropValue::Number(s)
                } else {
                    PropValue::Text(s)
                }
            }),
        ),
        Campo::Booleano(k, b) => (k, b.then_some(PropValue::Bool(true))),
        Campo::Lista(k, v) => (k, lista_o_nada(v)),
        Campo::Portada(p) => ("portada", p),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nosferatu() -> ObraNueva {
        let mut o = ObraNueva::vacia(Medio::Pelicula);
        o.titulo = "Nosferatu".into();
        o.titulo_original = Some("Nosferatu, eine Symphonie des Grauens".into());
        o.anio = Some(1922);
        o.creador = vec!["F. W. Murnau".into()];
        o.generos = vec!["Terror".into(), "expresionismo".into()];
        o.propios = Propios::Pelicula {
            duracion_min: Some(94),
        };
        o.portada = RelPath::new("wiki/garden/medios/portadas/nosferatu-1922.jpg").ok();
        o.estado = Some(Estado::Terminada);
        o.puntuacion = Puntuacion::leer("4.5");
        o.me_gusta = true;
        o.registros = vec![
            Fecha::leer("2024-10-30").unwrap(),
            Fecha::leer("2026-10-31").unwrap(),
        ];
        o.agregada = Fecha::leer("2024-10-30");
        o.tags = vec!["cine-mudo".into()];
        o
    }

    #[test]
    fn texto_de_nota_nueva_en_el_orden_del_contrato() {
        let t = texto_nota(
            &nosferatu(),
            "La sombra en la escalera…\n",
            "wiki/garden/medios",
        );
        let esperado = "---
type: obra
medio: pelicula
title: Nosferatu
titulo-original: \"Nosferatu, eine Symphonie des Grauens\"
anio: 1922
creador: [F. W. Murnau]
generos: [terror, expresionismo]
duracion: 94
portada: \"[[portadas/nosferatu-1922.jpg]]\"
estado: terminada
puntuacion: 4.5
me-gusta: true
registros: [2026-10-31, 2024-10-30]
agregada: 2024-10-30
tags: [cine-mudo]
---
La sombra en la escalera…
";
        assert_eq!(t, esperado);
        // YAML válido, releído por orbital-vault con los tipos correctos.
        let r = orbital_vault::props::markdown::locate(&t).unwrap();
        let entries = orbital_vault::props::yaml::parse_block(&t[r]).unwrap();
        let valores: Vec<(String, PropValue)> =
            entries.into_iter().map(|e| (e.key, e.value)).collect();
        let obra = crate::Obra::desde_valores(RelPath::new("x.md").unwrap(), &valores, |_, d| {
            RelPath::new(&format!("wiki/garden/medios/{d}")).ok()
        });
        assert!(obra.problemas.ninguno(), "{:?}", obra.problemas);
        assert_eq!(obra.puntuacion, Puntuacion::leer("4.5"));
        assert_eq!(obra.registros.len(), 2);
        assert_eq!(obra.anio, Some(1922));
    }

    #[test]
    fn omite_los_vacios() {
        let mut o = ObraNueva::vacia(Medio::Libro);
        o.titulo = "Drácula".into();
        assert_eq!(
            texto_nota(&o, "", "wiki/garden/medios"),
            "---\ntype: obra\nmedio: libro\ntitle: Drácula\n---\n"
        );
    }

    #[test]
    fn nombres_de_archivo() {
        let mut o = ObraNueva::vacia(Medio::Pelicula);
        o.titulo = "Drácula".into();
        o.anio = Some(1897);
        assert_eq!(nombre_archivo(&o, |_| false), "Drácula (1897)");
        assert_eq!(
            nombre_archivo(&o, |n| n == "Drácula (1897)"),
            "Drácula (1897, película)"
        );
        assert_eq!(
            nombre_archivo(&o, |n| n == "Drácula (1897)"
                || n == "Drácula (1897, película)"),
            "Drácula (1897, película) 2"
        );
        o.anio = None;
        o.titulo = "Batman: El caballero/de la noche?".into();
        assert_eq!(
            nombre_archivo(&o, |_| false),
            "Batman - El caballero-de la noche"
        );
        o.titulo = "  ...  ".into();
        assert_eq!(nombre_archivo(&o, |_| false), "Sin título");
        o.titulo = "Ñandú".into();
        assert_eq!(nombre_archivo(&o, |n| n == "Ñandú"), "Ñandú (película)");
    }

    #[test]
    fn carpetas_y_portadas() {
        assert_eq!(
            carpeta(&Medio::Libro, "wiki/garden/medios")
                .unwrap()
                .as_str(),
            "wiki/garden/medios/libros"
        );
        assert_eq!(
            nombre_portada("Nosferatu", Some(1922), "JPG", |_| false),
            "nosferatu-1922.jpg"
        );
        assert_eq!(
            nombre_portada("El año: Ñu", None, "png", |n| n == "el-ano-nu.png"),
            "el-ano-nu-2.png"
        );
        assert_eq!(nombre_portada("¿?", None, "jpg", |_| false), "portada.jpg");
        let p = RelPath::new("wiki/garden/medios/portadas/a.jpg").unwrap();
        assert_eq!(
            enlace_portada(&p, "wiki/garden/medios"),
            PropValue::Link("[[portadas/a.jpg]]".into())
        );
        let p = RelPath::new("otra/a.jpg").unwrap();
        assert_eq!(
            enlace_portada(&p, "wiki/garden/medios"),
            PropValue::Link("[[otra/a.jpg]]".into())
        );
    }

    #[test]
    fn cambios_por_campo() {
        assert_eq!(cambio(Campo::MeGusta(false)), ("me-gusta", None));
        assert_eq!(
            cambio(Campo::MeGusta(true)),
            ("me-gusta", Some(PropValue::Bool(true)))
        );
        assert_eq!(
            cambio(Campo::Puntuacion(Puntuacion::leer("3.5"))),
            ("puntuacion", Some(PropValue::Number("3.5".into())))
        );
        assert_eq!(cambio(Campo::Puntuacion(None)), ("puntuacion", None));
        assert_eq!(
            cambio(Campo::Estado(Some(Estado::EnPausa))),
            ("estado", Some(PropValue::Text("en-pausa".into())))
        );
        assert_eq!(cambio(Campo::Generos(vec![" ".into()])), ("generos", None));
        assert_eq!(
            cambio(Campo::Numero("duracion", Some("94".into()))),
            ("duracion", Some(PropValue::Number("94".into())))
        );
        assert_eq!(
            cambio(Campo::Numero("duracion", Some("3:20".into()))),
            ("duracion", Some(PropValue::Text("3:20".into())))
        );
        assert_eq!(
            cambio(Campo::Texto("isbn", Some("".into()))),
            ("isbn", None)
        );
        let r = cambio(Campo::Registros(vec![
            Fecha::leer("2024-01-01").unwrap(),
            Fecha::leer("2026-01-01").unwrap(),
            Fecha::leer("2024-01-01").unwrap(),
        ]));
        assert_eq!(
            r.1,
            Some(PropValue::List(vec![
                PropValue::Date("2026-01-01".into()),
                PropValue::Date("2024-01-01".into())
            ]))
        );
        assert_eq!(texto_horas(12.0), "12");
        assert_eq!(texto_horas(12.5), "12.5");
    }
}
