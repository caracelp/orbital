//! Pruebas de las citas en la vista formateada (081, T019–T021).

use super::*;
use std::fs;

fn boveda(notas: &[(&str, &str)]) -> (std::path::PathBuf, orbital_vault::SearchIndex) {
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let root = std::env::temp_dir().join(format!("orbital-citas-{}-{n}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    for (ruta, texto) in notas {
        let p = root.join(ruta);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, texto).unwrap();
    }
    let vault = orbital_vault::open(&root).unwrap();
    let index = orbital_vault::SearchIndex::build(&vault);
    (root, index)
}

const BORGES: &str = "---\ntype: fuente\ncitekey: borges1944\ncsl-type: book\ntitle: Ficciones\nauthor:\n  - \"Borges, Jorge Luis\"\nissued: 1944\npublisher: Sur\n---\n";

fn texto_de(blocks: &[Block]) -> String {
    let mut s = String::new();
    fn rec(blocks: &[Block], s: &mut String) {
        for b in blocks {
            match &b.kind {
                BlockKind::Paragraph(i) | BlockKind::Heading { inlines: i, .. } => {
                    s.push_str(&orbital_vault::render::plain_text(i));
                    s.push('\n');
                }
                BlockKind::Group(body) => rec(body, s),
                _ => {}
            }
        }
    }
    rec(blocks, &mut s);
    s
}

fn preparar(texto: &str) -> (RenderDoc, Vec<u64>, Vec<PropEntry>) {
    let yaml = orbital_vault::props::markdown::locate(texto)
        .and_then(|r| orbital_vault::props::yaml::parse_block(&texto[r]).ok())
        .unwrap_or_default();
    let p = crate::editor::reader::Prepared::new(texto, &yaml);
    (p.doc, p.hashes, yaml)
}

#[test]
fn cita_y_bibliografia_al_final() {
    let (root, index) = boveda(&[("fuentes/borges.md", BORGES)]);
    let (mut doc, mut hashes, yaml) = preparar("Como dice [@borges1944, p. 12].\n");
    let n = doc.blocks.len();
    let a = aplicar(&mut doc, &mut hashes, Some(&index), &yaml).expect("tiene citas");
    let t = texto_de(&doc.blocks);
    assert!(t.contains("(Borges, 1944, p. 12)"), "{t}");
    assert!(t.contains("Referencias"), "{t}");
    assert!(t.contains("Borges, J. L. (1944). Ficciones. Sur."), "{t}");
    assert_eq!(doc.blocks.len(), n + 1);
    assert_eq!(hashes.len(), doc.blocks.len());
    assert!(a.entradas.contains_key("borges1944"));
    let _ = fs::remove_dir_all(root);
}

#[test]
fn estilo_por_nota_y_bloque_con_titulo() {
    let (root, index) = boveda(&[("fuentes/borges.md", BORGES)]);
    let (mut doc, mut hashes, yaml) = preparar(
        "---\ncsl: vancouver\n---\nTexto [@borges1944].\n\n```bibliografia\ntitulo: Fuentes\n```\n\nFin.\n",
    );
    aplicar(&mut doc, &mut hashes, Some(&index), &yaml).unwrap();
    let t = texto_de(&doc.blocks);
    assert!(t.contains("Texto [1]."), "{t}");
    let fuentes = t.find("Fuentes").expect("título propio");
    assert!(fuentes < t.find("Fin.").unwrap(), "{t}");
    assert!(t.contains("1. Borges JL."), "{t}");
    let _ = fs::remove_dir_all(root);
}

#[test]
fn clave_inexistente_y_mencion() {
    let (root, index) = boveda(&[("fuentes/borges.md", BORGES)]);
    let (mut doc, mut hashes, yaml) = preparar("Ver [@nadie]. Hola @usuario.\n");
    aplicar(&mut doc, &mut hashes, Some(&index), &yaml).unwrap();
    let BlockKind::Paragraph(inls) = &doc.blocks[0].kind else {
        panic!()
    };
    assert!(inls.iter().any(|i| matches!(i,
        Inline::Link { url, children } if url == "orbital-cita-falta:nadie"
            && matches!(children.as_slice(), [Inline::Strike(_)]))));
    // La mención narrativa sin fuente queda como texto.
    assert!(
        !inls
            .iter()
            .any(|i| matches!(i, Inline::Link { url, .. } if url.contains("usuario")))
    );
    assert!(orbital_vault::render::plain_text(inls).contains("@usuario"));
    let _ = fs::remove_dir_all(root);
}

#[test]
fn sin_citas_no_pide_el_catalogo() {
    let (root, index) = boveda(&[("fuentes/borges.md", BORGES)]);
    let (mut doc, mut hashes, yaml) = preparar("Nada que citar, ni `[@x]` en código.\n");
    // Sin citas ni bloque, `aplicar` sale antes de pedir el catálogo (FR-031).
    assert!(aplicar(&mut doc, &mut hashes, Some(&index), &yaml).is_none());
    let _ = fs::remove_dir_all(root);
}

#[test]
fn suppress_bibliography() {
    let (root, index) = boveda(&[("fuentes/borges.md", BORGES)]);
    let (mut doc, mut hashes, yaml) =
        preparar("---\nsuppress-bibliography: true\n---\nTexto [@borges1944].\n");
    let n = doc.blocks.len();
    aplicar(&mut doc, &mut hashes, Some(&index), &yaml).unwrap();
    assert_eq!(doc.blocks.len(), n);
    let _ = fs::remove_dir_all(root);
}
