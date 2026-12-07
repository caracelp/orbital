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

/// Notas de fuente con propiedades como las que deja el índice.
fn notas(
    n: usize,
) -> Vec<(
    orbital_vault::RelPath,
    Vec<(String, orbital_vault::props::PropValue)>,
)> {
    use orbital_vault::props::PropValue::{List, Text};
    let tipos = ["book", "chapter", "article-journal", "webpage", "thesis"];
    (0..n)
        .map(|i| {
            let ruta = orbital_vault::RelPath::new(&format!("wiki/fuentes/f{i}.md")).unwrap();
            let v = vec![
                ("type".into(), Text("fuente".into())),
                ("citekey".into(), Text(format!("autor{i}"))),
                ("csl-type".into(), Text(tipos[i % tipos.len()].into())),
                (
                    "title".into(),
                    Text(format!("Un título de prueba número {i}")),
                ),
                (
                    "author".into(),
                    List(vec![
                        Text(format!("Apellido{}, Nombre", i % 97)),
                        Text("Gómez, Luis".into()),
                    ]),
                ),
                ("issued".into(), Text(format!("{}", 1950 + i % 70))),
                ("container-title".into(), Text("Revista de Física".into())),
                ("publisher".into(), Text("Editorial".into())),
                ("page".into(), Text("45-67".into())),
            ];
            (ruta, v)
        })
        .collect()
}

#[divan::bench]
fn catalogo_2000(bencher: divan::Bencher) {
    let n = notas(2000);
    bencher.bench_local(|| {
        orbital_citas::Catalogo::desde_notas(n.iter().map(|(r, v)| (r, v.as_slice())), 0)
    });
}

/// SC-002, la parte del motor: una nota con 500 citas a 200 fuentes, en los cuatro estilos.
#[divan::bench(args = orbital_citas::estilos::Estilo::TODOS)]
fn procesar_500_citas(bencher: divan::Bencher, estilo: orbital_citas::estilos::Estilo) {
    let n = notas(2000);
    let cat = orbital_citas::Catalogo::desde_notas(n.iter().map(|(r, v)| (r, v.as_slice())), 0);
    let texto: String = (0..500)
        .map(|i| {
            format!(
                "Texto [@autor{}, p. {i}] y @autor{}. ",
                i % 200,
                (i * 7) % 200
            )
        })
        .collect();
    let citas: Vec<_> = orbital_vault::citas::buscar(&texto)
        .into_iter()
        .map(|(_, c)| c)
        .collect();
    let refs: Vec<_> = citas.iter().collect();
    bencher.bench_local(|| orbital_citas::procesar::procesar(&refs, &cat, estilo));
}

#[divan::bench]
fn buscar_citas_500(bencher: divan::Bencher) {
    let texto: String = (0..500)
        .map(|i| {
            format!(
                "Texto [@autor{}, p. {i}] y @autor{}. ",
                i % 200,
                (i * 7) % 200
            )
        })
        .collect();
    bencher.bench_local(|| orbital_vault::citas::buscar(divan::black_box(&texto)));
}
