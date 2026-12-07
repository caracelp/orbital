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
