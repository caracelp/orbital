//! Autocompletado de citas (081, T028–T029): cuándo se sugiere y qué fuentes.

use orbital_citas::Catalogo;
use orbital_vault::fold::fold;

/// Carácter válido dentro de una clave mientras se escribe.
fn es_clave(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '-' | ':' | '.' | '/' | '+' | '#')
}

/// Si el cursor está escribiendo una clave de cita, el prefijo escrito y su inicio (en bytes de
/// `antes`, el texto del renglón hasta el cursor). Se activa con `[@`, `[-@`, `; @` o `; -@`
/// dentro de un grupo abierto, o con `@` a principio de palabra. No en un correo, en código ni
/// en la dirección de un enlace.
pub fn consulta(antes: &str) -> Option<(&str, usize)> {
    let arroba = antes.rfind('@')?;
    let prefijo = &antes[arroba + 1..];
    if !prefijo.chars().all(es_clave) {
        return None;
    }
    let previo = antes[..arroba]
        .strip_suffix('-')
        .unwrap_or(&antes[..arroba]);
    let valido = match previo.chars().next_back() {
        None => true,
        Some('[') => true,
        Some(c) if c.is_whitespace() => {
            // `; @` dentro de un grupo, o una palabra nueva (narrativa).
            true
        }
        _ => false,
    };
    if !valido {
        return None;
    }
    // Código: un acento grave sin cerrar antes del `@`.
    if antes[..arroba].matches('`').count() % 2 == 1 {
        return None;
    }
    // La dirección de un enlace sin cerrar: `](…`.
    if antes[..arroba]
        .rfind("](")
        .is_some_and(|i| !antes[i..arroba].contains(')'))
    {
        return None;
    }
    // Una narrativa necesita al menos una letra: un `@` suelto no abre sugerencias.
    let en_grupo = previo.ends_with('[')
        || antes[..arroba]
            .rfind('[')
            .is_some_and(|i| !antes[i..arroba].contains(']') && previo.trim_end().ends_with(';'));
    if !en_grupo && prefijo.is_empty() {
        return None;
    }
    Some((prefijo, arroba + 1))
}

/// Una sugerencia: la clave y «Autor (año). Título».
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sugerencia {
    pub clave: String,
    pub detalle: String,
}

/// Las fuentes que coinciden con `prefijo`: primero las ya citadas en la nota, después las que
/// empiezan con el prefijo, las que lo contienen en la clave, en el autor y en el título.
pub fn sugerencias(
    cat: &Catalogo,
    prefijo: &str,
    citadas: &[&str],
    limite: usize,
) -> Vec<Sugerencia> {
    let q = fold(prefijo);
    let mut puntuadas: Vec<(u8, &str, &orbital_citas::fuente::Fuente)> = Vec::new();
    for f in &cat.todas {
        if f.clave.is_empty() {
            continue;
        }
        let clave = fold(&f.clave);
        let rango = if q.is_empty() || clave.starts_with(&q) {
            1
        } else if clave.contains(&q) {
            2
        } else if f
            .responsables()
            .0
            .iter()
            .any(|p| fold(&p.apellido_completo()).contains(&q))
        {
            3
        } else if f.titulo.as_deref().is_some_and(|t| fold(t).contains(&q)) {
            4
        } else {
            continue;
        };
        let rango = if citadas.contains(&f.clave.as_str()) {
            0
        } else {
            rango
        };
        puntuadas.push((rango, &f.clave, f));
    }
    puntuadas.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(b.1)));
    puntuadas
        .into_iter()
        .take(limite)
        .map(|(_, clave, f)| Sugerencia {
            clave: clave.to_owned(),
            detalle: detalle(f),
        })
        .collect()
}

fn detalle(f: &orbital_citas::fuente::Fuente) -> String {
    let (resp, _) = f.responsables();
    let autor = match resp {
        [] => String::new(),
        [p] => p.apellido_completo(),
        [a, b] => format!("{} y {}", a.apellido_completo(), b.apellido_completo()),
        [a, ..] => format!("{} et al.", a.apellido_completo()),
    };
    let anio = f.anio().map_or("s. f.".to_owned(), |a| a.to_string());
    let titulo = f.titulo.as_deref().unwrap_or("Sin título");
    if autor.is_empty() {
        format!("{titulo} ({anio})")
    } else {
        format!("{autor} ({anio}). {titulo}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cuando_se_sugiere() {
        assert_eq!(consulta("Texto [@cal"), Some(("cal", 8)));
        assert_eq!(consulta("Texto [@"), Some(("", 8)));
        assert_eq!(consulta("[-@ca"), Some(("ca", 3)));
        assert_eq!(consulta("[@a, p. 3; @b"), Some(("b", 12)));
        assert_eq!(consulta("[@a; -@b"), Some(("b", 7)));
        assert_eq!(consulta("Según @cal"), Some(("cal", 8)));
        assert_eq!(consulta("@cal"), Some(("cal", 1)));
        // Un `@` suelto fuera de un grupo no abre nada.
        assert_eq!(consulta("Según @"), None);
        // Correo, código y dirección de enlace.
        assert_eq!(consulta("escribí a ana@cal"), None);
        assert_eq!(consulta("`[@cal"), None);
        assert_eq!(consulta("[x](http://a/@cal"), None);
        assert_eq!(consulta("[@cal ver"), None);
    }

    #[test]
    fn orden_de_las_sugerencias() {
        use orbital_vault::RelPath;
        use orbital_vault::props::PropValue::{List, Text};
        let notas: Vec<(RelPath, Vec<(String, orbital_vault::props::PropValue)>)> = [
            ("callen1985", "Callen, Herbert", "Thermodynamics"),
            ("abad2001", "Abad, Luis", "Termodinámica básica"),
            ("zeta2010", "Calderón, Ana", "Otra cosa"),
            ("bcal2000", "Ruiz, Ana", "Nada"),
        ]
        .iter()
        .map(|(k, a, t)| {
            (
                RelPath::new(&format!("f/{k}.md")).unwrap(),
                vec![
                    ("type".into(), Text("fuente".into())),
                    ("citekey".into(), Text((*k).into())),
                    ("csl-type".into(), Text("book".into())),
                    ("title".into(), Text((*t).into())),
                    ("author".into(), List(vec![Text((*a).into())])),
                    ("issued".into(), Text("2000".into())),
                ],
            )
        })
        .collect();
        let cat = Catalogo::desde_notas(notas.iter().map(|(r, v)| (r, v.as_slice())), 0);
        let claves = |q: &str, citadas: &[&str]| -> Vec<String> {
            sugerencias(&cat, q, citadas, 10)
                .into_iter()
                .map(|s| s.clave)
                .collect()
        };
        assert_eq!(claves("cal", &[]), ["callen1985", "bcal2000", "zeta2010"]);
        assert_eq!(claves("term", &[]), ["abad2001"]);
        assert_eq!(claves("cal", &["zeta2010"])[0], "zeta2010");
        assert_eq!(
            sugerencias(&cat, "callen", &[], 1)[0].detalle,
            "Callen (2000). Thermodynamics"
        );
    }
}

#[cfg(test)]
mod medir {
    /// SC-004 (la parte del filtro): 2000 fuentes, una tecla. `--ignored --nocapture`.
    #[test]
    #[ignore = "medición"]
    fn medir_sugerencias_2000() {
        use orbital_vault::RelPath;
        use orbital_vault::props::PropValue::{List, Text};
        let notas: Vec<_> = (0..2000)
            .map(|i| {
                (
                    RelPath::new(&format!("f/{i}.md")).unwrap(),
                    vec![
                        ("type".into(), Text("fuente".into())),
                        ("citekey".into(), Text(format!("autor{i}"))),
                        ("csl-type".into(), Text("book".into())),
                        ("title".into(), Text(format!("Termodinámica número {i}"))),
                        (
                            "author".into(),
                            List(vec![Text(format!("Apellido{}, Nombre", i % 97))]),
                        ),
                        ("issued".into(), Text("2000".into())),
                    ],
                )
            })
            .collect::<Vec<(RelPath, Vec<(String, orbital_vault::props::PropValue)>)>>();
        let cat =
            orbital_citas::Catalogo::desde_notas(notas.iter().map(|(r, v)| (r, v.as_slice())), 0);
        for q in ["", "a", "autor19", "term", "zzz"] {
            let t = std::time::Instant::now();
            let n = super::sugerencias(&cat, q, &[], 8).len();
            println!("«{q}»: {n} en {:.2} ms", t.elapsed().as_secs_f64() * 1000.0);
        }
    }
}
