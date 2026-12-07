//! Benchmarks de la 081: catálogo, formato de una nota con muchas citas y lectura de BibTeX.

fn main() {
    divan::main();
}

#[divan::bench]
fn leer_bibtex_1000(bencher: divan::Bencher) {
    let text: String = (0..1000).map(|i| format!("@article{{fuente{i}, title={{La entropía en sistemas abiertos}}, author={{García, Ana and Juan de la Fuente and {{{{Universidad de la República}}}}}}, year=2023, month=mar, journal={{Revista de Física}}, pages={{45--67}}, doi={{10.1234/prueba}}}}\n")).collect();
    assert_eq!(orbital_citas::bibtex::leer(&text).registros.len(), 1000);
    bencher.bench_local(|| orbital_citas::bibtex::leer(divan::black_box(&text)));
}

#[divan::bench]
fn analizar_1000_con_catalogo_2000(bencher: divan::Bencher) {
    use orbital_citas::{
        Catalogo,
        importar::{Formato, analizar},
    };
    use orbital_vault::{RelPath, props::PropValue};
    let notes: Vec<_> = (0..2000)
        .map(|i| {
            (
                RelPath::new(&format!("wiki/fuente{i}.md")).unwrap(),
                vec![
                    ("type".into(), PropValue::Text("fuente".into())),
                    ("citekey".into(), PropValue::Text(format!("fuente{i}"))),
                    ("csl-type".into(), PropValue::Text("book".into())),
                    ("title".into(), PropValue::Text(format!("Título {i}"))),
                    ("DOI".into(), PropValue::Text(format!("10.1234/ABC{i}"))),
                ],
            )
        })
        .collect();
    let cat = Catalogo::desde_notas(notes.iter().map(|(r, v)| (r, v.as_slice())), 1);
    let text: String = (0..1000).map(|i| match i%3 {
        0 => format!("@book{{fuente{i},title={{Existente por clave}}}}\n"),
        1 => format!("@book{{otra{i},title={{Existente por DOI}},doi={{10.1234/abc{i}}}}}\n"),
        _ => format!("@book{{otra{i},title={{Nueva}},author={{García, Ana}},year=2023,doi={{10.5678/nueva{i}}}}}\n"),
    }).collect();
    let check = analizar(&text, Formato::BibTex, &cat);
    assert_eq!(check.nuevas.len(), 333);
    assert_eq!(check.presentes.len(), 667);
    assert!(check.problemas.is_empty());
    bencher.bench_local(|| {
        analizar(
            divan::black_box(&text),
            Formato::BibTex,
            divan::black_box(&cat),
        )
    });
}
