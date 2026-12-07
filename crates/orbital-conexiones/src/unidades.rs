//! Una nota en unidades comparables (080, `data-model.md`).
//!
//! Siempre hay una unidad `Nota` con todo el texto indexable. Si la nota tiene encabezados o es
//! larga, hay además unidades «hoja» (secciones y trozos), que no se superponen: cada encabezado
//! hasta el siguiente de cualquier nivel, y lo que pasa de [`PALABRAS_TROZO`] palabras se parte
//! en trozos. Las notas `.html` solo tienen la unidad `Nota` (sus encabezados se cuentan sobre el
//! HTML, no sobre el texto visible).

use std::collections::HashMap;

use orbital_vault::search::Doc;

use crate::raices;

/// Palabras por trozo de una sección larga.
pub const PALABRAS_TROZO: usize = 300;
/// Unidades con menos términos útiles que esto no se comparan.
pub const MIN_TERMINOS: u32 = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tipo {
    Nota,
    Seccion { nivel: u8 },
    Trozo,
}

/// Una unidad recién armada, con sus términos contados.
#[derive(Clone, Debug)]
pub struct UnidadNueva {
    pub tipo: Tipo,
    /// Primera y última línea (base 1, inclusive) en el archivo.
    pub lineas: (u32, u32),
    /// Huella xxh3 del texto plegado de la unidad.
    pub huella: u64,
    /// Raíz → apariciones.
    pub terminos: HashMap<String, u32>,
    /// Total de apariciones de términos útiles.
    pub largo: u32,
}

struct Segmento {
    tipo: Tipo,
    desde: u32,
    hasta: u32,
    terminos: HashMap<String, u32>,
    largo: u32,
    texto: String,
}

impl Segmento {
    fn nuevo(tipo: Tipo, desde: u32) -> Self {
        Self {
            tipo,
            desde,
            hasta: desde,
            terminos: HashMap::new(),
            largo: 0,
            texto: String::new(),
        }
    }

    fn cerrar(self) -> Option<UnidadNueva> {
        (self.largo >= MIN_TERMINOS).then(|| UnidadNueva {
            tipo: self.tipo,
            lineas: (self.desde, self.hasta),
            huella: xxhash_rust::xxh3::xxh3_64(self.texto.as_bytes()),
            terminos: self.terminos,
            largo: self.largo,
        })
    }
}

/// Las líneas de `doc.folded`, base 1.
fn lineas(doc: &Doc) -> impl Iterator<Item = (u32, &str)> {
    let t = doc.folded.as_str();
    let n = doc.line_starts.len();
    (0..n).map(move |i| {
        let ini = doc.line_starts[i] as usize;
        let fin = doc.line_starts.get(i + 1).map_or(t.len(), |&f| f as usize);
        ((i + 1) as u32, t[ini..fin].trim_end_matches(['\n', '\r']))
    })
}

/// Qué líneas cuentan: fuera quedan el frontmatter, los bloques de código, los bloques `$$` y
/// los comentarios HTML de una línea (marcadores de partes).
fn indexables(doc: &Doc) -> Vec<bool> {
    let mut out = Vec::with_capacity(doc.line_starts.len());
    let mut en_front = false;
    let mut cerca: Option<&str> = None;
    let mut en_formula = false;
    for (n, l) in lineas(doc) {
        let t = l.trim();
        if n == 1 && t == "---" {
            en_front = true;
            out.push(false);
            continue;
        }
        if en_front {
            if t == "---" || t == "..." {
                en_front = false;
            }
            out.push(false);
            continue;
        }
        if let Some(c) = cerca {
            if t.starts_with(c) {
                cerca = None;
            }
            out.push(false);
            continue;
        }
        if t.starts_with("```") {
            cerca = Some("```");
            out.push(false);
            continue;
        }
        if t.starts_with("~~~") {
            cerca = Some("~~~");
            out.push(false);
            continue;
        }
        if en_formula {
            if t.ends_with("$$") {
                en_formula = false;
            }
            out.push(false);
            continue;
        }
        if let Some(resto) = t.strip_prefix("$$") {
            en_formula = !resto.contains("$$");
            out.push(false);
            continue;
        }
        out.push(!(t.starts_with("<!--") && t.ends_with("-->")));
    }
    out
}

/// Arma las unidades de una nota. La primera es siempre la `Nota` (aunque tenga pocos
/// términos: su `largo` lo dice); las demás son hojas con al menos [`MIN_TERMINOS`].
pub fn unidades(doc: &Doc, es_html: bool) -> (UnidadNueva, Vec<UnidadNueva>) {
    let marcas = indexables(doc);
    let encabezados: HashMap<u32, u8> = if es_html {
        HashMap::new()
    } else {
        doc.headings.iter().copied().collect()
    };

    let total_lineas = doc.line_starts.len() as u32;
    let mut nota = Segmento::nuevo(Tipo::Nota, 1);
    nota.hasta = total_lineas.max(1);
    let mut hojas = Vec::new();
    let mut actual = Segmento::nuevo(Tipo::Trozo, 1);
    let mut palabras_trozo = 0usize;

    for (n, l) in lineas(doc) {
        if let Some(&nivel) = encabezados.get(&n) {
            let previo =
                std::mem::replace(&mut actual, Segmento::nuevo(Tipo::Seccion { nivel }, n));
            hojas.extend(previo.cerrar());
            palabras_trozo = 0;
        } else if palabras_trozo >= PALABRAS_TROZO
            && (l.trim().is_empty() || palabras_trozo >= PALABRAS_TROZO * 3 / 2)
        {
            let previo = std::mem::replace(&mut actual, Segmento::nuevo(Tipo::Trozo, n));
            hojas.extend(previo.cerrar());
            palabras_trozo = 0;
        }
        actual.hasta = n;
        if !marcas[(n - 1) as usize] {
            continue;
        }
        for t in raices::terminos(l) {
            *actual.terminos.entry(t.clone()).or_default() += 1;
            *nota.terminos.entry(t).or_default() += 1;
            actual.largo += 1;
            nota.largo += 1;
        }
        palabras_trozo += raices::palabras(l).count();
        actual.texto.push_str(l);
        actual.texto.push('\n');
        nota.texto.push_str(l);
        nota.texto.push('\n');
    }
    hojas.extend(actual.cerrar());

    let huella = xxhash_rust::xxh3::xxh3_64(nota.texto.as_bytes());
    let nota = UnidadNueva {
        tipo: Tipo::Nota,
        lineas: (nota.desde, nota.hasta),
        huella,
        terminos: nota.terminos,
        largo: nota.largo,
    };
    // Una sola hoja que abarca toda la nota no agrega nada: la nota es su propia hoja.
    if hojas.len() == 1 && hojas[0].terminos == nota.terminos {
        hojas.clear();
    }
    (nota, hojas)
}

#[cfg(test)]
mod tests {
    use super::*;
    use orbital_vault::{RelPath, SearchIndex};

    fn doc(texto: &str) -> Doc {
        let dir = std::env::temp_dir().join(format!(
            "orbital-080-unidades-{}-{}",
            std::process::id(),
            xxhash_rust::xxh3::xxh3_64(texto.as_bytes())
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("n.md"), texto).unwrap();
        let vault = orbital_vault::open(&dir).unwrap();
        let idx = SearchIndex::build(&vault);
        let d = idx.doc(&RelPath::new("n.md").unwrap()).unwrap().clone();
        let _ = std::fs::remove_dir_all(&dir);
        d
    }

    #[test]
    fn secciones_y_saltos() {
        let d = doc(concat!(
            "---\ntags: [biologia]\n---\n",
            "# Fotosíntesis\n",
            "Las plantas convierten la luz solar en energía química en las hojas verdes.\n",
            "```rust\nfn fotosintesis() {}\n```\n",
            "## Respiración\n",
            "Las células consumen oxígeno y liberan dióxido de carbono durante la respiración celular.\n",
            "$$\nE = mc^2\n$$\n",
        ));
        let (nota, hojas) = unidades(&d, false);
        assert_eq!(nota.tipo, Tipo::Nota);
        assert!(!nota.terminos.contains_key("tag"), "frontmatter afuera");
        assert!(!nota.terminos.contains_key("fn"), "código afuera");
        assert!(!nota.terminos.contains_key("mc"), "fórmula afuera");
        assert_eq!(hojas.len(), 2);
        assert_eq!(hojas[0].tipo, Tipo::Seccion { nivel: 1 });
        assert_eq!(hojas[0].lineas, (4, 8));
        assert_eq!(hojas[1].tipo, Tipo::Seccion { nivel: 2 });
        assert!(hojas[1].terminos.contains_key("oxigen"));
        assert!(!hojas[1].terminos.contains_key("plant"));
    }

    #[test]
    fn nota_corta_sin_hojas() {
        let d = doc("Una nota breve sobre gatos y perros que juegan juntos en el patio.\n");
        let (nota, hojas) = unidades(&d, false);
        assert!(nota.largo >= MIN_TERMINOS);
        assert!(hojas.is_empty());
    }

    #[test]
    fn seccion_larga_en_trozos() {
        let parrafo = "palabra distinta cada renglon gato perro casa arbol sol luna ".repeat(10);
        let mut texto = String::from("# Larga\n");
        for _ in 0..12 {
            texto.push_str(&parrafo);
            texto.push_str("\n\n");
        }
        let (_, hojas) = unidades(&doc(&texto), false);
        assert!(hojas.len() >= 3, "{}", hojas.len());
        assert_eq!(hojas[0].tipo, Tipo::Seccion { nivel: 1 });
        assert!(hojas[1..].iter().all(|h| h.tipo == Tipo::Trozo));
    }
}
