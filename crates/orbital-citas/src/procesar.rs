//! Procesar las citas de una nota (081): resolver cada clave en el catálogo, numerar (Vancouver),
//! desambiguar el mismo autor y año («2020a»), ordenar los grupos y armar la bibliografía.

use std::collections::HashMap;

use orbital_vault::citas::Cita;

use crate::Catalogo;
use crate::estilos::{Estilo, Resuelto};
use crate::fuente::Fuente;
use crate::orden;
use crate::texto::Texto;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResultadoCita {
    Formateada(Texto),
    /// Alguna clave no está en el catálogo: se muestra el texto original, marcado.
    NoEncontrada {
        texto: String,
        claves: Vec<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entrada {
    pub clave: String,
    /// El número de Vancouver.
    pub numero: Option<usize>,
    pub texto: Texto,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Procesado {
    /// Una por cita, en el orden en que llegaron.
    pub citas: Vec<ResultadoCita>,
    pub bibliografia: Vec<Entrada>,
    pub titulo: &'static str,
}

/// Procesa las citas de una nota, en el orden en que aparecen.
pub fn procesar(citas: &[&Cita], catalogo: &Catalogo, estilo: Estilo) -> Procesado {
    // 1. Fuentes citadas, en orden de aparición (el número de Vancouver).
    let mut citadas: Vec<&Fuente> = Vec::new();
    let mut numero: HashMap<&str, usize> = HashMap::new();
    for cita in citas {
        for item in &cita.items {
            if let Some(f) = catalogo.get(&item.clave)
                && !numero.contains_key(f.clave.as_str())
            {
                citadas.push(f);
                numero.insert(f.clave.as_str(), citadas.len());
            }
        }
    }

    // 2. Desambiguación: mismo autor y año → «a», «b»… por el orden del título.
    let mut letra: HashMap<&str, char> = HashMap::new();
    if estilo.autor_fecha() {
        let mut grupos: HashMap<(String, Option<i32>), Vec<&Fuente>> = HashMap::new();
        for f in &citadas {
            let anio = f.anio();
            grupos.entry((clave_autores(f), anio)).or_default().push(f);
        }
        for (_, mut fuentes) in grupos {
            if fuentes.len() < 2 {
                continue;
            }
            fuentes.sort_by(|a, b| {
                orden::comparar(
                    a.titulo.as_deref().unwrap_or(""),
                    b.titulo.as_deref().unwrap_or(""),
                )
            });
            for (i, f) in fuentes.iter().enumerate() {
                letra.insert(f.clave.as_str(), (b'a' + (i as u8).min(25)) as char);
            }
        }
    }

    // 3. Las citas.
    let resultados = citas
        .iter()
        .map(|cita| {
            let faltan: Vec<String> = cita
                .items
                .iter()
                .filter(|i| catalogo.get(&i.clave).is_none())
                .map(|i| i.clave.clone())
                .collect();
            if !faltan.is_empty() {
                return ResultadoCita::NoEncontrada {
                    texto: cita.texto.clone(),
                    claves: faltan,
                };
            }
            let mut items: Vec<Resuelto> = cita
                .items
                .iter()
                .map(|item| {
                    let fuente = catalogo.get(&item.clave).expect("comprobado arriba");
                    Resuelto {
                        item,
                        fuente,
                        numero: numero[fuente.clave.as_str()],
                        letra: letra.get(fuente.clave.as_str()).copied(),
                    }
                })
                .collect();
            if !cita.narrativa && items.len() > 1 {
                match estilo {
                    Estilo::Apa7 | Estilo::ChicagoAutorFecha => items.sort_by(|a, b| {
                        orden_bibliografia(a.fuente, b.fuente).then_with(|| a.letra.cmp(&b.letra))
                    }),
                    Estilo::Vancouver => items.sort_by_key(|r| r.numero),
                    Estilo::Mla9 => {}
                }
            }
            ResultadoCita::Formateada(estilo.cita(&items, cita.narrativa))
        })
        .collect();

    // 4. La bibliografía.
    if !estilo.numerico() {
        citadas.sort_by(|a, b| {
            orden_bibliografia(a, b).then_with(|| {
                letra
                    .get(a.clave.as_str())
                    .cmp(&letra.get(b.clave.as_str()))
            })
        });
    }
    let bibliografia = citadas
        .iter()
        .map(|f| Entrada {
            clave: f.clave.clone(),
            numero: estilo.numerico().then(|| numero[f.clave.as_str()]),
            texto: estilo.entrada(f, letra.get(f.clave.as_str()).copied()),
        })
        .collect();

    Procesado {
        citas: resultados,
        bibliografia,
        titulo: estilo.titulo_bibliografia(),
    }
}

/// Los apellidos de los responsables (o el título si no hay), para agrupar y ordenar.
fn clave_autores(f: &Fuente) -> String {
    let (resp, _) = f.responsables();
    if resp.is_empty() {
        return orden::clave(f.titulo.as_deref().unwrap_or(""));
    }
    let mut s = String::new();
    for p in resp {
        s.push_str(&orden::clave(&p.apellido_completo()));
        s.push('\u{1}');
        if let crate::persona::Persona::Individual { nombre, .. } = p {
            s.push_str(&orden::clave(nombre));
        }
        s.push('\u{2}');
    }
    s
}

/// Orden alfabético de la bibliografía: autores, año (sin fecha primero) y título.
fn orden_bibliografia(a: &Fuente, b: &Fuente) -> std::cmp::Ordering {
    clave_autores(a)
        .cmp(&clave_autores(b))
        .then_with(|| a.anio().cmp(&b.anio()))
        .then_with(|| {
            orden::comparar(
                a.titulo.as_deref().unwrap_or(""),
                b.titulo.as_deref().unwrap_or(""),
            )
        })
}
