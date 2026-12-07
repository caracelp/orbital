//! Preparación de importaciones y notas de fuente; no escribe en disco.
use std::collections::HashMap;

use orbital_vault::{RelPath, props::emit};

use crate::{
    Catalogo, bibtex, csl_json,
    registro::{ProblemaLectura, Registro, Valor},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Formato {
    BibTex,
    CslJson,
}

/// La extensión conocida manda; sin ella, se inspecciona el primer carácter significativo.
pub fn detectar(nombre_archivo: &str, texto: &str) -> Formato {
    match nombre_archivo
        .rsplit('.')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "bib" | "bibtex" => Formato::BibTex,
        "json" => Formato::CslJson,
        _ if texto
            .trim_start_matches('\u{feff}')
            .trim_start()
            .starts_with('[') =>
        {
            Formato::CslJson
        }
        _ => Formato::BibTex,
    }
}

#[derive(Debug, Default)]
pub struct Importacion {
    pub nuevas: Vec<Registro>,
    pub presentes: Vec<(Registro, RelPath)>,
    pub problemas: Vec<ProblemaLectura>,
}

pub fn analizar(texto: &str, formato: Formato, catalogo: &Catalogo) -> Importacion {
    let lectura = match formato {
        Formato::BibTex => bibtex::leer(texto),
        Formato::CslJson => csl_json::leer(texto),
    };
    // Un recorrido del catálogo: evita buscar en las 2000 fuentes por cada registro entrante.
    let mut por_doi = HashMap::new();
    for fuente in &catalogo.todas {
        if let Some(doi) = fuente.doi.as_deref().filter(|d| !d.trim().is_empty()) {
            por_doi
                .entry(doi.trim().to_ascii_lowercase())
                .or_insert(&fuente.ruta);
        }
    }
    let mut vistas = HashMap::new();
    let mut out = Importacion {
        problemas: lectura.problemas,
        ..Importacion::default()
    };
    for registro in lectura.registros {
        let count = vistas.entry(registro.clave.clone()).or_insert(0);
        *count += 1;
        if *count > 1 {
            out.problemas.push(ProblemaLectura {
                linea: duplicate_line(texto, formato, &registro.clave, *count - 1),
                clave: Some(registro.clave),
                mensaje: "Clave repetida dentro del archivo".into(),
            });
            continue;
        }
        let ruta = catalogo.get(&registro.clave).map(|f| &f.ruta).or_else(|| {
            registro
                .texto("DOI")
                .and_then(|d| por_doi.get(&d.trim().to_ascii_lowercase()).copied())
        });
        if let Some(ruta) = ruta {
            out.presentes.push((registro, ruta.clone()));
        } else {
            out.nuevas.push(registro);
        }
    }
    out
}

fn duplicate_line(text: &str, format: Formato, key: &str, occurrence: usize) -> usize {
    // Se consulta solo ante duplicados; no agrega un recorrido al camino habitual.
    match format {
        Formato::BibTex => text
            .match_indices('@')
            .filter_map(|(i, _)| {
                let rest = &text[i + 1..];
                let open = rest.find(['{', '('])?;
                if !rest[..open].trim().chars().all(char::is_alphabetic) {
                    return None;
                }
                let name = rest[open + 1..].split(',').next()?.trim();
                (name == key).then(|| text[..i].bytes().filter(|b| *b == b'\n').count() + 1)
            })
            .nth(occurrence)
            .unwrap_or(1),
        Formato::CslJson => {
            let quoted = serde_json::to_string(key).expect("Clave serializable");
            text.match_indices("\"id\"")
                .filter_map(|(i, _)| {
                    let rest = text[i + 4..].trim_start().strip_prefix(':')?.trim_start();
                    rest.starts_with(&quoted)
                        .then(|| text[..i].bytes().filter(|b| *b == b'\n').count() + 1)
                })
                .nth(occurrence)
                .unwrap_or(1)
        }
    }
}

const ORDER: &[&str] = &[
    "title",
    "author",
    "editor",
    "translator",
    "issued",
    "accessed",
    "container-title",
    "collection-title",
    "publisher",
    "publisher-place",
    "edition",
    "volume",
    "issue",
    "number",
    "page",
    "genre",
    "DOI",
    "URL",
    "ISBN",
    "ISSN",
    "language",
];
const OMIT: &[&str] = &[
    "file",
    "abstract",
    "keywords",
    "annote",
    "mendeley-tags",
    "entrysubtype",
    "type",
    "citekey",
    "csl-type",
];

/// Texto seguro de YAML. Reutiliza el emisor de propiedades y también protege signos internos.
fn yaml_text(text: &str) -> String {
    if text.contains([':', '#', '\'', '"']) {
        serde_json::to_string(text).expect("Texto serializable")
    } else {
        emit::scalar(text)
    }
}

pub fn texto_nota(registro: &Registro) -> String {
    let mut out = format!(
        "---\ntype: fuente\ncitekey: {}\ncsl-type: {}\n",
        yaml_text(&registro.clave),
        yaml_text(&registro.tipo)
    );
    let fields = ORDER
        .iter()
        .filter_map(|n| registro.campos.iter().find(|(k, _)| k == n))
        .chain(
            registro
                .campos
                .iter()
                .filter(|(n, _)| !ORDER.contains(&n.as_str())),
        );
    for (name, value) in fields {
        if OMIT.iter().any(|n| name.eq_ignore_ascii_case(n)) {
            continue;
        }
        out.push_str(&yaml_text(name));
        out.push(':');
        match value {
            Valor::Personas(ps) if ps.is_empty() => out.push_str(" []\n"),
            Valor::Personas(ps) => {
                out.push('\n');
                for p in ps {
                    out.push_str("  - ");
                    out.push_str(&yaml_text(&p.escribir()));
                    out.push('\n');
                }
            }
            Valor::Texto(t) => {
                out.push(' ');
                out.push_str(&yaml_text(t));
                out.push('\n');
            }
            Valor::Fecha(d) => {
                out.push(' ');
                out.push_str(&yaml_text(&d.escribir()));
                out.push('\n');
            }
        }
    }
    out.push_str("---\n");
    if let Some(abstract_text) = registro.texto("abstract").filter(|t| !t.trim().is_empty()) {
        out.push_str("\n## Resumen\n\n");
        out.push_str(abstract_text);
        out.push('\n');
    }
    out
}

pub fn nombre_archivo(registro: &Registro, existe: impl Fn(&str) -> bool) -> String {
    let clean = |s: &str| -> String {
        s.chars()
            .filter(|c| !c.is_control() && !"/\\:*?\"<>|".contains(*c))
            .collect::<String>()
            .trim_matches([' ', '.'])
            .chars()
            .take(80)
            .collect()
    };
    let title = registro.texto("title").map(clean).filter(|s| !s.is_empty());
    let mut base = title.unwrap_or_else(|| clean(&registro.clave));
    if base.is_empty() {
        base = "fuente".into();
    }
    let mut file = format!("{base}.md");
    let mut n = 2;
    while existe(&file) {
        file = format!("{base} ({n}).md");
        n += 1;
    }
    file
}
