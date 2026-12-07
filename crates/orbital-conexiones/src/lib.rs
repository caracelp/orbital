//! Conexiones de Orbital (080): notas y secciones parecidas, sin GTK.
//!
//! [`Motor`] arma un índice léxico ([`lexico`]) desde el índice de búsqueda de la 004 y responde
//! «parecidas a esta nota o sección» y «buscar por significado». Todo bloquea: la app lo llama
//! desde otro hilo.

pub mod lexico;
pub mod raices;
pub mod unidades;

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use orbital_vault::RelPath;
use orbital_vault::fold::fold;
use orbital_vault::search::{Doc, SearchIndex};

use lexico::{Candidatos, Lexico};
pub use unidades::Tipo;

/// Opciones del motor.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Opciones {
    /// Carpetas excluidas (en cualquier nivel), como en ` ```indice ` (036).
    pub excluir: Vec<String>,
}

/// Qué se compara: la nota entera o la unidad que contiene una línea.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Alcance {
    Nota,
    Seccion { linea: u32 },
}

/// Relación ya escrita de la nota activa hacia la sugerida.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Estado {
    Ninguno,
    Enlazada,
    /// Conexión con tipo (049): la clave del tipo.
    Conectada(String),
}

/// Una nota o sección parecida.
#[derive(Clone, Debug, PartialEq)]
pub struct Sugerencia {
    pub ruta: RelPath,
    pub tipo: Tipo,
    pub lineas: (u32, u32),
    /// Título de la nota.
    pub titulo: String,
    /// Encabezado de la sección, si la unidad es una sección.
    pub seccion: Option<String>,
    pub extracto: String,
    /// Combinado, de 0 a 1.
    pub puntaje: f32,
    pub lexico: f32,
    pub modelo: f32,
    pub estado: Estado,
}

/// Por qué no hay sugerencias.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SinSugerencias {
    /// La nota no está indexada (excluida, nueva o no es una nota).
    NoIndexada,
    /// Tiene muy pocos términos para comparar.
    MuyCorta,
}

struct Nota {
    ruta: RelPath,
    nombre: String,
    titulo: String,
    html: bool,
    unidades: Vec<u32>,
    outlinks: Vec<String>,
    relaciones: Vec<(String, String)>,
}

/// Índice de conexiones de una bóveda.
pub struct Motor {
    raiz: PathBuf,
    opciones: Opciones,
    lexico: Lexico,
    notas: Vec<Option<Nota>>,
    por_ruta: HashMap<RelPath, u32>,
    libres: Vec<u32>,
}

fn es_html(ruta: &RelPath) -> bool {
    let n = ruta.file_name();
    n.ends_with(".html") || n.ends_with(".htm")
}

fn titulo_de(ruta: &RelPath, doc: &Doc) -> String {
    doc.title.clone().unwrap_or_else(|| {
        let n = ruta.file_name();
        n.rsplit_once('.').map_or(n, |(s, _)| s).to_owned()
    })
}

impl Motor {
    /// Arma el índice desde el de la 004 (una pasada por las notas `.md` y `.html`).
    pub fn construir(indice: &SearchIndex, raiz: &Path, opciones: Opciones) -> Motor {
        let mut m = Motor {
            raiz: raiz.to_owned(),
            opciones,
            lexico: Lexico::default(),
            notas: Vec::new(),
            por_ruta: HashMap::new(),
            libres: Vec::new(),
        };
        let mut docs: Vec<_> = indice.docs().collect();
        // Orden fijo: los ids (y los empates) no dependen del orden del HashMap.
        docs.sort_unstable_by(|a, b| a.0.cmp(b.0));
        for (ruta, doc) in docs {
            m.insertar(ruta, doc, false);
        }
        m.lexico.recalcular_normas();
        m
    }

    fn excluida(&self, ruta: &RelPath) -> bool {
        let n = ruta.file_name();
        if !(n.ends_with(".md") || es_html(ruta)) {
            return true;
        }
        let carpetas: Vec<&str> = ruta.as_str().split('/').collect();
        let carpetas = &carpetas[..carpetas.len() - 1];
        carpetas.iter().any(|c| c.starts_with('.'))
            || self.opciones.excluir.iter().any(|e| {
                let e = fold(e.trim().trim_matches('/'));
                !e.is_empty()
                    && (carpetas.iter().any(|c| fold(c) == e)
                        || fold(ruta.as_str()).starts_with(&format!("{e}/")))
            })
    }

    fn insertar(&mut self, ruta: &RelPath, doc: &Doc, norma_ya: bool) {
        if self.excluida(ruta) {
            return;
        }
        let html = es_html(ruta);
        let (nota, hojas) = unidades::unidades(doc, html);
        let id_nota = match self.libres.pop() {
            Some(i) => i,
            None => {
                self.notas.push(None);
                (self.notas.len() - 1) as u32
            }
        };
        let mut ids = Vec::with_capacity(hojas.len() + 1);
        if nota.largo >= unidades::MIN_TERMINOS {
            let sin_hojas = hojas.is_empty();
            ids.push(self.lexico.insertar(id_nota, nota, sin_hojas, norma_ya));
            for h in hojas {
                ids.push(self.lexico.insertar(id_nota, h, true, norma_ya));
            }
        }
        self.notas[id_nota as usize] = Some(Nota {
            ruta: ruta.clone(),
            nombre: doc.name.clone(),
            titulo: titulo_de(ruta, doc),
            html,
            unidades: ids,
            outlinks: doc.outlinks.clone(),
            relaciones: doc.relaciones.clone(),
        });
        self.por_ruta.insert(ruta.clone(), id_nota);
    }

    fn quitar(&mut self, ruta: &RelPath) {
        let Some(id) = self.por_ruta.remove(ruta) else {
            return;
        };
        if let Some(n) = self.notas[id as usize].take() {
            for u in n.unidades {
                self.lexico.quitar(u);
            }
        }
        self.libres.push(id);
    }

    /// Una nota cambió (`Some`) o se borró (`None`).
    pub fn actualizar_nota(&mut self, ruta: &RelPath, doc: Option<&Doc>) {
        self.quitar(ruta);
        if let Some(doc) = doc {
            self.insertar(ruta, doc, true);
        }
    }

    pub fn renombrar(&mut self, viejo: &RelPath, nuevo: &RelPath) {
        if let Some(id) = self.por_ruta.remove(viejo) {
            if let Some(n) = self.notas[id as usize].as_mut() {
                n.ruta = nuevo.clone();
            }
            self.por_ruta.insert(nuevo.clone(), id);
        }
    }

    pub fn opciones(&self) -> &Opciones {
        &self.opciones
    }

    pub fn cantidad_notas(&self) -> usize {
        self.por_ruta.len()
    }

    /// Las parecidas a la nota (o a la sección de `linea`), la mejor unidad por nota.
    pub fn parecidas(
        &self,
        ruta: &RelPath,
        alcance: Alcance,
        cantidad: usize,
    ) -> Result<Vec<Sugerencia>, SinSugerencias> {
        let id_nota = *self.por_ruta.get(ruta).ok_or(SinSugerencias::NoIndexada)?;
        let nota = self.notas[id_nota as usize]
            .as_ref()
            .ok_or(SinSugerencias::NoIndexada)?;
        let Some(&id_unidad_nota) = nota.unidades.first() else {
            return Err(SinSugerencias::MuyCorta);
        };
        let (consulta, cand) = match alcance {
            Alcance::Nota => (id_unidad_nota, Candidatos::Notas),
            Alcance::Seccion { linea } => {
                let hoja = nota
                    .unidades
                    .iter()
                    .copied()
                    .filter(|&u| self.lexico.unidad(u).is_some_and(|d| d.hoja))
                    .find(|&u| {
                        let (a, b) = self.lexico.unidad(u).map_or((0, 0), |d| d.lineas);
                        (a..=b).contains(&linea)
                    })
                    .unwrap_or(id_unidad_nota);
                (hoja, Candidatos::Hojas)
            }
        };
        let crudos = self.lexico.parecidas(consulta, cand, id_nota);
        Ok(self.armar(crudos, Some(nota), cantidad))
    }

    /// Búsqueda por frase (BM25 sobre las hojas), la mejor unidad por nota. El puntaje es
    /// relativo al mejor resultado.
    pub fn buscar(&self, frase: &str, cantidad: usize) -> Vec<Sugerencia> {
        let terminos: Vec<String> = raices::terminos(&fold(frase)).collect();
        let mut crudos = self.lexico.buscar(&terminos);
        let max = crudos.iter().map(|&(_, s)| s).fold(0f32, f32::max);
        if max > 0.0 {
            for c in &mut crudos {
                c.1 /= max;
            }
        }
        self.armar(crudos, None, cantidad)
    }

    fn armar(
        &self,
        mut crudos: Vec<(u32, f32)>,
        activa: Option<&Nota>,
        cantidad: usize,
    ) -> Vec<Sugerencia> {
        // La mejor unidad de cada nota; empates por ruta para que el orden sea estable.
        crudos.sort_unstable_by(|a, b| b.1.total_cmp(&a.1));
        let mut vistas = std::collections::HashSet::new();
        let mut elegidos = Vec::with_capacity(cantidad);
        for (u, s) in crudos {
            let Some(d) = self.lexico.unidad(u) else {
                continue;
            };
            if vistas.insert(d.nota) {
                elegidos.push((u, s));
                if elegidos.len() == cantidad {
                    break;
                }
            }
        }
        let mut out: Vec<Sugerencia> = elegidos
            .into_iter()
            .filter_map(|(u, s)| {
                let d = self.lexico.unidad(u)?;
                let n = self.notas[d.nota as usize].as_ref()?;
                let estado = activa.map_or(Estado::Ninguno, |a| {
                    a.relaciones
                        .iter()
                        .find(|(_, destino)| *destino == n.nombre)
                        .map(|(tipo, _)| Estado::Conectada(tipo.clone()))
                        .unwrap_or_else(|| {
                            if a.outlinks.binary_search(&n.nombre).is_ok() {
                                Estado::Enlazada
                            } else {
                                Estado::Ninguno
                            }
                        })
                });
                let (seccion, extracto) = extracto(&self.raiz, n, d.tipo, d.lineas);
                Some(Sugerencia {
                    ruta: n.ruta.clone(),
                    tipo: d.tipo,
                    lineas: d.lineas,
                    titulo: n.titulo.clone(),
                    seccion,
                    extracto,
                    puntaje: s,
                    lexico: s,
                    modelo: 0.0,
                    estado,
                })
            })
            .collect();
        out.sort_by(|a, b| {
            b.puntaje
                .total_cmp(&a.puntaje)
                .then_with(|| a.ruta.cmp(&b.ruta))
        });
        out
    }
}

/// Largo del extracto, en caracteres.
pub const LARGO_EXTRACTO: usize = 160;

/// Encabezado (si es una sección) y extracto de una unidad, leídos del archivo.
fn extracto(
    raiz: &Path,
    n: &Nota,
    tipo: Tipo,
    (desde, hasta): (u32, u32),
) -> (Option<String>, String) {
    let Ok(texto) = std::fs::read_to_string(n.ruta.to_path(raiz)) else {
        return (None, String::new());
    };
    if n.html {
        let t = orbital_vault::html_text::html_text(&texto);
        return (
            None,
            recortar(&t.split_whitespace().collect::<Vec<_>>().join(" ")),
        );
    }
    let mut seccion = None;
    let mut partes = Vec::new();
    let mut largo = 0;
    let mut cerca = false;
    let mut front = false;
    for (i, l) in texto.lines().enumerate() {
        let num = (i + 1) as u32;
        let t = l.trim();
        if num == 1 && t == "---" {
            front = true;
            continue;
        }
        if front {
            front = !(t == "---" || t == "...");
            continue;
        }
        if t.starts_with("```") || t.starts_with("~~~") {
            cerca = !cerca;
            continue;
        }
        if num < desde || num > hasta || cerca || t.is_empty() || t.starts_with("<!--") {
            continue;
        }
        if t.starts_with('#') {
            if num == desde && matches!(tipo, Tipo::Seccion { .. }) {
                seccion = Some(t.trim_start_matches('#').trim().to_owned());
            }
            continue;
        }
        let limpio = t.trim_start_matches(['>', '-', '*', '+', ' ']);
        largo += limpio.len() + 1;
        partes.push(limpio);
        if largo > LARGO_EXTRACTO * 4 {
            break;
        }
    }
    (seccion, recortar(&partes.join(" ")))
}

fn recortar(t: &str) -> String {
    let limpio: String = t
        .chars()
        .filter(|c| !matches!(c, '*' | '_' | '`'))
        .collect();
    match limpio.char_indices().nth(LARGO_EXTRACTO) {
        Some((i, _)) => format!("{}…", limpio[..i].trim_end()),
        None => limpio,
    }
}
