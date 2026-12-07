//! El catálogo de fuentes de la bóveda (081, research R6): se arma desde el índice cuando una
//! nota lo necesita, y es inmutable (un cambio arma uno nuevo).

use std::collections::HashMap;
use std::sync::Arc;

use orbital_vault::RelPath;
use orbital_vault::props::PropValue;
use orbital_vault::search::SearchIndex;

use crate::fuente::{Fuente, Problema, es_fuente};

#[derive(Debug, Default)]
pub struct Catalogo {
    /// Por clave: la fuente que gana si la clave se repite.
    fuentes: HashMap<String, Arc<Fuente>>,
    /// Todas las notas de fuente, también las sin clave y las repetidas, ordenadas por ruta.
    pub todas: Vec<Arc<Fuente>>,
    /// Claves repetidas y las rutas que las tienen (la primera es la que gana).
    pub repetidas: Vec<(String, Vec<RelPath>)>,
    /// La generación del índice con que se armó.
    pub generacion: u64,
}

impl Catalogo {
    pub fn desde_indice(indice: &SearchIndex, generacion: u64) -> Catalogo {
        Self::desde_notas(
            indice
                .docs()
                .map(|(ruta, doc)| (ruta, doc.values.as_slice())),
            generacion,
        )
    }

    /// Desde pares (ruta, propiedades); para el índice y para las pruebas.
    pub fn desde_notas<'a>(
        notas: impl Iterator<Item = (&'a RelPath, &'a [(String, PropValue)])>,
        generacion: u64,
    ) -> Catalogo {
        let mut todas: Vec<Fuente> = notas
            .filter(|(_, valores)| es_fuente(valores))
            .map(|(ruta, valores)| Fuente::desde_valores(ruta.clone(), valores))
            .collect();
        // Gana la ruta más corta y, a igualdad, la primera en orden alfabético.
        todas.sort_by(|a, b| {
            let (ra, rb) = (a.ruta.as_str(), b.ruta.as_str());
            ra.len().cmp(&rb.len()).then_with(|| ra.cmp(rb))
        });
        let mut por_clave: HashMap<String, usize> = HashMap::with_capacity(todas.len());
        let mut repetidas: Vec<(String, Vec<RelPath>)> = Vec::new();
        for i in 0..todas.len() {
            if todas[i].clave.is_empty() {
                continue;
            }
            match por_clave.get(&todas[i].clave) {
                None => {
                    por_clave.insert(todas[i].clave.clone(), i);
                }
                Some(&primera) => {
                    let clave = todas[i].clave.clone();
                    let ruta = todas[i].ruta.clone();
                    match repetidas.iter_mut().find(|(c, _)| *c == clave) {
                        Some((_, rutas)) => rutas.push(ruta),
                        None => repetidas.push((clave, vec![todas[primera].ruta.clone(), ruta])),
                    }
                    todas[i].problemas.push(Problema::ClaveRepetida);
                    if !todas[primera].problemas.contains(&Problema::ClaveRepetida) {
                        todas[primera].problemas.push(Problema::ClaveRepetida);
                    }
                }
            }
        }
        let todas: Vec<Arc<Fuente>> = todas.into_iter().map(Arc::new).collect();
        let fuentes = por_clave
            .into_iter()
            .map(|(clave, i)| (clave, Arc::clone(&todas[i])))
            .collect();
        let mut todas = todas;
        todas.sort_by(|a, b| a.ruta.as_str().cmp(b.ruta.as_str()));
        Catalogo {
            fuentes,
            todas,
            repetidas,
            generacion,
        }
    }

    pub fn get(&self, clave: &str) -> Option<&Arc<Fuente>> {
        self.fuentes.get(clave)
    }

    /// Cuántas fuentes se pueden citar (con clave, sin contar las repetidas).
    pub fn len(&self) -> usize {
        self.fuentes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.fuentes.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nota(clave: &str) -> Vec<(String, PropValue)> {
        vec![
            ("type".into(), PropValue::Text("fuente".into())),
            ("citekey".into(), PropValue::Text(clave.into())),
            ("csl-type".into(), PropValue::Text("book".into())),
            ("title".into(), PropValue::Text(format!("Título {clave}"))),
        ]
    }

    #[test]
    fn repetidas_gana_la_ruta_mas_corta() {
        let notas = vec![
            (RelPath::new("wiki/fuentes/largo/a.md").unwrap(), nota("a")),
            (RelPath::new("wiki/b.md").unwrap(), nota("a")),
            (RelPath::new("wiki/c.md").unwrap(), nota("c")),
            (
                RelPath::new("wiki/no.md").unwrap(),
                vec![("type".into(), PropValue::Text("nota".into()))],
            ),
        ];
        let cat = Catalogo::desde_notas(notas.iter().map(|(r, v)| (r, v.as_slice())), 7);
        assert_eq!(cat.len(), 2);
        assert_eq!(cat.todas.len(), 3);
        assert_eq!(cat.get("a").unwrap().ruta.as_str(), "wiki/b.md");
        assert_eq!(cat.repetidas.len(), 1);
        assert_eq!(cat.repetidas[0].1[0].as_str(), "wiki/b.md");
        assert!(
            cat.get("a")
                .unwrap()
                .problemas
                .contains(&Problema::ClaveRepetida)
        );
        assert_eq!(cat.generacion, 7);
    }
}
