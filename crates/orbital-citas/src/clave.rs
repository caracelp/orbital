//! Propuesta de claves para fuentes nuevas, sin acceso al disco.
use crate::{
    persona::Persona,
    registro::{Registro, Valor},
};

/// Apellido sin partícula y año; sin autor, primera palabra significativa del título.
/// Ante colisiones agrega a…z, aa…az, ba… (sin un límite de 26 fuentes).
pub fn proponer(registro: &Registro, existe: impl Fn(&str) -> bool) -> String {
    let autor = match registro.campo("author") {
        Some(Valor::Personas(ps)) => ps.first().map(|p| match p {
            Persona::Individual { apellido, .. } => apellido.as_str(),
            Persona::Institucional(t) => t.as_str(),
        }),
        _ => None,
    };
    let normalizar = |s: &str| {
        crate::orden::clave(s)
            .chars()
            .filter(|c| c.is_alphanumeric())
            .collect::<String>()
    };
    let nombre = autor
        .map(normalizar)
        .filter(|s| !s.is_empty())
        .or_else(|| {
            registro
                .texto("title")?
                .split_whitespace()
                .map(normalizar)
                .find(|s| {
                    !s.is_empty()
                        && ![
                            "el", "la", "los", "las", "un", "una", "unos", "unas", "de", "del",
                            "y", "en", "a", "the", "an",
                        ]
                        .contains(&s.as_str())
                })
        })
        .unwrap_or_else(|| "fuente".into());
    let year = match registro.campo("issued") {
        Some(Valor::Fecha(f)) => f.anio().map(|y| y.to_string()).unwrap_or_default(),
        _ => String::new(),
    };
    let base = format!("{nombre}{year}");
    if !existe(&base) {
        return base;
    }
    let mut n = 1usize;
    loop {
        let mut i = n;
        let mut suffix = Vec::new();
        while i > 0 {
            i -= 1;
            suffix.push((b'a' + (i % 26) as u8) as char);
            i /= 26;
        }
        let candidate = format!("{base}{}", suffix.into_iter().rev().collect::<String>());
        if !existe(&candidate) {
            return candidate;
        }
        n += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fecha::Fecha;
    fn registro() -> Registro {
        Registro {
            clave: String::new(),
            tipo: "book".into(),
            campos: vec![
                (
                    "author".into(),
                    Valor::Personas(vec![
                        Persona::leer("Pérez, Ana").unwrap(),
                        Persona::leer("Ruiz, María").unwrap(),
                    ]),
                ),
                ("issued".into(), Valor::Fecha(Fecha::leer("2020").unwrap())),
            ],
        }
    }
    #[test]
    fn apellido_anio_y_colisiones() {
        let r = registro();
        assert_eq!(proponer(&r, |_| false), "perez2020");
        assert_eq!(proponer(&r, |k| k == "perez2020"), "perez2020a");
        assert_eq!(
            proponer(&r, |k| ["perez2020", "perez2020a"].contains(&k)),
            "perez2020b"
        );
        assert_eq!(proponer(&r, |k| k.len() <= 10), "perez2020aa");
    }
    #[test]
    fn sin_autor_sin_fecha_e_institucion() {
        let mut r = registro();
        r.campos = vec![(
            "title".into(),
            Valor::Texto("El árbol del conocimiento".into()),
        )];
        assert_eq!(proponer(&r, |_| false), "arbol");
        r.campos.clear();
        assert_eq!(proponer(&r, |_| false), "fuente");
        r.campos.push((
            "author".into(),
            Valor::Personas(vec![Persona::Institucional("Organización Mundial".into())]),
        ));
        assert_eq!(proponer(&r, |_| false), "organizacionmundial");
        r.campos = vec![
            (
                "author".into(),
                Valor::Personas(vec![Persona::leer("de la Fuente, Juan").unwrap()]),
            ),
            (
                "issued".into(),
                Valor::Fecha(Fecha::Literal("en prensa".into())),
            ),
        ];
        assert_eq!(proponer(&r, |_| false), "fuente");
    }
}
