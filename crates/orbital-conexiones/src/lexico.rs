//! Índice léxico (080, R3): TF-IDF para comparar unidades y BM25 para buscar por frase.
//!
//! La frecuencia documental (`df`) se cuenta sobre las unidades `Nota`. La norma de cada unidad
//! se calcula al insertarla con los `idf` de ese momento (al construir todo, después de contar
//! `df`): una actualización suelta no recalcula las normas de las demás, que cambian muy poco.

use std::collections::HashMap;

use crate::unidades::{Tipo, UnidadNueva};

/// Términos de más peso con los que se compara una unidad.
pub const TERMINOS_CONSULTA: usize = 64;
const K1: f32 = 1.2;
const B: f32 = 0.75;

/// Unidad indexada.
#[derive(Clone, Debug)]
pub struct Unidad {
    pub nota: u32,
    pub tipo: Tipo,
    pub lineas: (u32, u32),
    pub huella: u64,
    /// Se compara en el alcance Sección (las secciones y trozos, o la nota si no tiene).
    pub hoja: bool,
    pub largo: u32,
    norma: f32,
    /// `(id de término, apariciones)`, ordenado por id.
    terminos: Vec<(u32, u32)>,
}

#[derive(Default)]
pub struct Lexico {
    vocab: HashMap<String, u32>,
    df: Vec<u32>,
    postings: Vec<Vec<(u32, u32)>>,
    unidades: Vec<Option<Unidad>>,
    libres: Vec<u32>,
    notas: u32,
    hojas: u32,
    largo_hojas: u64,
}

/// Filtro de candidatos de una comparación.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Candidatos {
    Notas,
    Hojas,
}

impl Lexico {
    pub fn unidad(&self, id: u32) -> Option<&Unidad> {
        self.unidades.get(id as usize)?.as_ref()
    }

    /// Las unidades vivas con su id.
    pub fn vivas(&self) -> impl Iterator<Item = (u32, &Unidad)> {
        self.unidades
            .iter()
            .enumerate()
            .filter_map(|(i, u)| u.as_ref().map(|u| (i as u32, u)))
    }

    /// Un id más que el mayor id de unidad usado.
    pub fn tope_ids(&self) -> usize {
        self.unidades.len()
    }

    /// La unidad `id` es candidata de una comparación.
    pub fn es_candidata(&self, id: u32, cand: Candidatos, excluir_nota: u32) -> bool {
        self.unidad(id).is_some_and(|d| {
            d.nota != excluir_nota
                && match cand {
                    Candidatos::Notas => d.tipo == Tipo::Nota,
                    Candidatos::Hojas => d.hoja,
                }
        })
    }

    pub fn unidades_vivas(&self) -> usize {
        self.unidades.len() - self.libres.len()
    }

    fn idf(&self, termino: u32) -> f32 {
        let n = self.notas.max(1) as f32;
        let df = self.df[termino as usize] as f32;
        (1.0 + (n - df + 0.5) / (df + 0.5)).ln()
    }

    fn peso(&self, termino: u32, tf: u32) -> f32 {
        (1.0 + (tf as f32).ln()) * self.idf(termino)
    }

    fn norma(&self, terminos: &[(u32, u32)]) -> f32 {
        terminos
            .iter()
            .map(|&(t, tf)| self.peso(t, tf).powi(2))
            .sum::<f32>()
            .sqrt()
    }

    fn id_termino(&mut self, t: String) -> u32 {
        let n = self.vocab.len() as u32;
        let id = *self.vocab.entry(t).or_insert(n);
        if id == n {
            self.df.push(0);
            self.postings.push(Vec::new());
        }
        id
    }

    /// Inserta una unidad y devuelve su id. Con `norma_ya` la norma se calcula al momento; si no,
    /// queda para [`Lexico::recalcular_normas`].
    pub fn insertar(&mut self, nota: u32, u: UnidadNueva, hoja: bool, norma_ya: bool) -> u32 {
        let mut terminos: Vec<(u32, u32)> = u
            .terminos
            .into_iter()
            .map(|(t, tf)| (self.id_termino(t), tf))
            .collect();
        terminos.sort_unstable_by_key(|&(t, _)| t);
        let id = match self.libres.pop() {
            Some(id) => id,
            None => {
                self.unidades.push(None);
                (self.unidades.len() - 1) as u32
            }
        };
        if u.tipo == Tipo::Nota {
            self.notas += 1;
            for &(t, _) in &terminos {
                self.df[t as usize] += 1;
            }
        }
        if hoja {
            self.hojas += 1;
            self.largo_hojas += u64::from(u.largo);
        }
        for &(t, tf) in &terminos {
            self.postings[t as usize].push((id, tf));
        }
        let norma = if norma_ya { self.norma(&terminos) } else { 0.0 };
        self.unidades[id as usize] = Some(Unidad {
            nota,
            tipo: u.tipo,
            lineas: u.lineas,
            huella: u.huella,
            hoja,
            largo: u.largo,
            norma,
            terminos,
        });
        id
    }

    pub fn quitar(&mut self, id: u32) {
        let Some(u) = self.unidades.get_mut(id as usize).and_then(Option::take) else {
            return;
        };
        if u.tipo == Tipo::Nota {
            self.notas -= 1;
        }
        if u.hoja {
            self.hojas -= 1;
            self.largo_hojas -= u64::from(u.largo);
        }
        for &(t, _) in &u.terminos {
            if u.tipo == Tipo::Nota {
                self.df[t as usize] -= 1;
            }
            self.postings[t as usize].retain(|&(x, _)| x != id);
        }
        self.libres.push(id);
    }

    pub fn recalcular_normas(&mut self) {
        let normas: Vec<f32> = self
            .unidades
            .iter()
            .map(|u| u.as_ref().map_or(0.0, |u| self.norma(&u.terminos)))
            .collect();
        for (u, n) in self.unidades.iter_mut().zip(normas) {
            if let Some(u) = u {
                u.norma = n;
            }
        }
    }

    /// Coseno TF-IDF de la unidad `id` contra los candidatos (sin las unidades de `excluir_nota`).
    /// Devuelve `(id, coseno)` sin ordenar.
    pub fn parecidas(&self, id: u32, cand: Candidatos, excluir_nota: u32) -> Vec<(u32, f32)> {
        let Some(q) = self.unidad(id) else {
            return Vec::new();
        };
        let mut pesos: Vec<(u32, f32)> = q
            .terminos
            .iter()
            .map(|&(t, tf)| (t, self.peso(t, tf)))
            .filter(|&(_, w)| w > 0.0)
            .collect();
        pesos.sort_unstable_by(|a, b| b.1.total_cmp(&a.1));
        pesos.truncate(TERMINOS_CONSULTA);
        let norma_q = pesos.iter().map(|(_, w)| w * w).sum::<f32>().sqrt();
        if norma_q == 0.0 {
            return Vec::new();
        }
        let mut acc = vec![0f32; self.unidades.len()];
        for &(t, wq) in &pesos {
            for &(u, tf) in &self.postings[t as usize] {
                acc[u as usize] += wq * self.peso(t, tf);
            }
        }
        acc.into_iter()
            .enumerate()
            .filter(|&(_, s)| s > 0.0)
            .filter_map(|(u, s)| {
                let d = self.unidades[u].as_ref()?;
                let vale = d.nota != excluir_nota
                    && match cand {
                        Candidatos::Notas => d.tipo == Tipo::Nota,
                        Candidatos::Hojas => d.hoja,
                    };
                (vale && d.norma > 0.0).then(|| (u as u32, (s / (norma_q * d.norma)).min(1.0)))
            })
            .collect()
    }

    /// BM25 de una frase (ya en raíces) contra las hojas. `(id, puntaje)` sin ordenar.
    pub fn buscar(&self, terminos: &[String]) -> Vec<(u32, f32)> {
        let medio = if self.hojas == 0 {
            1.0
        } else {
            self.largo_hojas as f32 / self.hojas as f32
        };
        let mut acc: HashMap<u32, f32> = HashMap::new();
        let mut vistos = Vec::new();
        for t in terminos {
            let Some(&id) = self.vocab.get(t) else {
                continue;
            };
            if vistos.contains(&id) {
                continue;
            }
            vistos.push(id);
            let idf = self.idf(id);
            for &(u, tf) in &self.postings[id as usize] {
                let Some(d) = self.unidad(u) else { continue };
                if !d.hoja {
                    continue;
                }
                let tf = tf as f32;
                let s = idf * tf * (K1 + 1.0) / (tf + K1 * (1.0 - B + B * d.largo as f32 / medio));
                *acc.entry(u).or_default() += s;
            }
        }
        acc.into_iter().collect()
    }
}
