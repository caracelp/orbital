//! Personas de una fuente (081, research R3): `"Apellido, Nombre"` o institucional.

/// Un autor, editor o traductor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Persona {
    /// `"Apellido, Nombre"`. `particula` es «de la», «van der»…, en minúscula, delante del apellido.
    Individual {
        apellido: String,
        nombre: String,
        particula: String,
    },
    /// Sin coma o entre `{…}`: «Organización Mundial de la Salud».
    Institucional(String),
}

impl Persona {
    /// Lee el texto de una propiedad: `"Apellido, Nombre"`, `"{Nombre institucional}"` o un nombre
    /// sin coma (institucional). Una partícula en minúscula al principio del apellido se separa:
    /// `"de la Fuente, Juan"`.
    pub fn leer(texto: &str) -> Option<Persona> {
        let t = texto.trim();
        if t.is_empty() {
            return None;
        }
        if let Some(dentro) = t.strip_prefix('{').and_then(|r| r.strip_suffix('}')) {
            return Some(Persona::Institucional(dentro.trim().to_owned()));
        }
        let Some((apellido, nombre)) = t.split_once(',') else {
            return Some(Persona::Institucional(t.to_owned()));
        };
        let (particula, apellido) = separar_particula(apellido.trim());
        Some(Persona::Individual {
            apellido: apellido.to_owned(),
            nombre: nombre.trim().to_owned(),
            particula: particula.to_owned(),
        })
    }

    /// El texto de la propiedad, la inversa de [`Persona::leer`].
    pub fn escribir(&self) -> String {
        match self {
            Persona::Institucional(n) if n.contains(',') => format!("{{{n}}}"),
            Persona::Institucional(n) => n.clone(),
            Persona::Individual {
                apellido,
                nombre,
                particula,
            } => {
                let ap = con_particula(particula, apellido);
                if nombre.is_empty() {
                    format!("{ap},")
                } else {
                    format!("{ap}, {nombre}")
                }
            }
        }
    }

    /// El apellido con su partícula («de la Fuente») o el nombre institucional.
    pub fn apellido_completo(&self) -> String {
        match self {
            Persona::Institucional(n) => n.clone(),
            Persona::Individual {
                apellido,
                particula,
                ..
            } => con_particula(particula, apellido),
        }
    }

    /// «Jorge Luis Borges», «Juan de la Fuente».
    pub fn directo(&self) -> String {
        match self {
            Persona::Institucional(n) => n.clone(),
            Persona::Individual {
                apellido,
                nombre,
                particula,
            } => {
                let ap = con_particula(particula, apellido);
                if nombre.is_empty() {
                    ap
                } else {
                    format!("{nombre} {ap}")
                }
            }
        }
    }

    /// Iniciales del nombre. `separador` va entre ellas: APA usa «J. L.» (`". "` con punto
    /// final) y Vancouver «JL» (`""` sin punto). Los nombres con guion conservan el guion:
    /// «Jean-Paul» → «J.-P.» / «J-P».
    pub fn iniciales(&self, con_punto: bool) -> String {
        let Persona::Individual { nombre, .. } = self else {
            return String::new();
        };
        let mut salida = String::new();
        for (i, palabra) in nombre.split_whitespace().enumerate() {
            if i > 0 && con_punto {
                salida.push(' ');
            }
            for (j, parte) in palabra.split('-').enumerate() {
                let Some(c) = parte.chars().next() else {
                    continue;
                };
                if j > 0 {
                    salida.push('-');
                }
                salida.extend(c.to_uppercase());
                if con_punto {
                    salida.push('.');
                }
            }
        }
        salida
    }
}

fn con_particula(particula: &str, apellido: &str) -> String {
    if particula.is_empty() {
        apellido.to_owned()
    } else {
        format!("{particula} {apellido}")
    }
}

/// Separa las palabras iniciales en minúscula («de la», «van der») del resto del apellido.
fn separar_particula(apellido: &str) -> (&str, &str) {
    let mut fin = 0;
    for palabra in apellido.split(' ') {
        let resto = &apellido[fin..];
        if palabra.chars().next().is_some_and(char::is_lowercase) && resto.len() > palabra.len() {
            fin += palabra.len() + 1;
        } else {
            break;
        }
    }
    if fin == 0 {
        ("", apellido)
    } else {
        (apellido[..fin - 1].trim_end(), &apellido[fin..])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lee_individual_institucional_y_particula() {
        assert_eq!(
            Persona::leer("Borges, Jorge Luis"),
            Some(Persona::Individual {
                apellido: "Borges".into(),
                nombre: "Jorge Luis".into(),
                particula: String::new()
            })
        );
        assert_eq!(
            Persona::leer("Organización Mundial de la Salud"),
            Some(Persona::Institucional(
                "Organización Mundial de la Salud".into()
            ))
        );
        assert_eq!(
            Persona::leer("{Pérez, Gómez y Asociados}"),
            Some(Persona::Institucional("Pérez, Gómez y Asociados".into()))
        );
        let p = Persona::leer("de la Fuente, Juan").unwrap();
        assert_eq!(p.apellido_completo(), "de la Fuente");
        assert_eq!(p.directo(), "Juan de la Fuente");
        assert_eq!(p.escribir(), "de la Fuente, Juan");
        assert_eq!(Persona::leer("  "), None);
    }

    #[test]
    fn iniciales() {
        let p = Persona::leer("Borges, Jorge Luis").unwrap();
        assert_eq!(p.iniciales(true), "J. L.");
        assert_eq!(p.iniciales(false), "JL");
        let q = Persona::leer("Sartre, Jean-Paul").unwrap();
        assert_eq!(q.iniciales(true), "J.-P.");
        assert_eq!(q.iniciales(false), "J-P");
        assert_eq!(
            Persona::leer("Lida, Clara E.").unwrap().iniciales(true),
            "C. E."
        );
    }
}
