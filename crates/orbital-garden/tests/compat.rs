//! SC-007: una Base y una consulta sobre las obras dan lo mismo que la colección de Garden.

use orbital_garden::{Coleccion, Consulta, Medio, Orden};
use orbital_vault::{RelPath, SearchIndex};

fn boveda() -> (std::path::PathBuf, orbital_vault::Vault) {
    let root = std::env::temp_dir().join(format!("orbital-garden-compat-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let dir = root.join("wiki/garden/medios");
    std::fs::create_dir_all(dir.join("libros")).unwrap();
    std::fs::create_dir_all(dir.join("peliculas")).unwrap();
    std::fs::create_dir_all(root.join("raw")).unwrap();
    let obra = |sub: &str, n: &str, extra: &str| {
        std::fs::write(
            dir.join(sub).join(format!("{n}.md")),
            format!(
                "---\ntype: obra\nmedio: {}\ntitle: {n}\n{extra}---\n",
                &sub[..sub.len() - 1]
            ),
        )
        .unwrap();
    };
    obra("libros", "Drácula", "anio: 1897\npuntuacion: 4.5\n");
    obra("libros", "Frankenstein", "anio: 1818\npuntuacion: 5\n");
    obra("libros", "Carmilla", "anio: 1872\n");
    obra(
        "peliculas",
        "Nosferatu",
        "anio: 1922\npuntuacion: 4\nme-gusta: true\n",
    );
    obra("peliculas", "Metropolis", "anio: 1927\npuntuacion: 3\n");
    obra(
        "peliculas",
        "Häxan",
        "anio: 1922\npuntuacion: 4.5\nme-gusta: true\n",
    );
    std::fs::write(
        root.join("wiki/otra.md"),
        "---\nmedio: libro\n---\nNo es obra.\n",
    )
    .unwrap();
    let vault = orbital_vault::open(&root).unwrap();
    (root, vault)
}

fn titulos(c: &Coleccion, q: &Consulta) -> Vec<String> {
    let mut v = Vec::new();
    c.consultar(q, &mut v);
    v.iter()
        .map(|i| c.obras[*i as usize].titulo.to_string())
        .collect()
}

#[test]
fn base_y_consulta_coinciden_con_la_coleccion() {
    let (root, vault) = boveda();
    let idx = SearchIndex::build(&vault);
    let col = Coleccion::desde_indice(&idx, &vault);
    let nombre = |p: &RelPath| {
        p.file_name()
            .strip_suffix(".md")
            .unwrap_or(p.file_name())
            .to_owned()
    };

    // Base: libros por puntuación descendente.
    let def = orbital_vault::bases::parse(
        "format_version: 1\nview: table\nfilters: [{property: type, value: obra}, {property: medio, value: libro}]\nsort: {property: puntuacion, descending: true}\n",
    )
    .unwrap();
    let base = orbital_vault::bases::BaseIndex::build(&vault).query(&def);
    let de_base: Vec<String> = base.rows.iter().map(|r| nombre(&r.path)).collect();
    let q = Consulta {
        medio: Some(Medio::Libro),
        orden: Orden::Puntuacion,
        descendente: true,
        ..Consulta::default()
    };
    assert_eq!(de_base, titulos(&col, &q));

    // Consulta: películas que me gustan.
    let c = orbital_vault::consulta::parse(
        "[type:obra] [medio:pelicula] [me-gusta:true]\nvista: tabla\ncolumnas: title, anio, puntuacion\norden: title asc\n",
    )
    .unwrap();
    let r = orbital_vault::consulta::ejecutar(&idx, Some(&root), &c);
    let mut de_consulta: Vec<String> = r.filas.iter().map(|f| nombre(&f.path)).collect();
    de_consulta.sort();
    let q = Consulta {
        medio: Some(Medio::Pelicula),
        solo_me_gusta: true,
        orden: Orden::Titulo,
        ..Consulta::default()
    };
    let mut de_garden = titulos(&col, &q);
    de_garden.sort();
    assert_eq!(de_consulta, de_garden);
    assert_eq!(de_garden, ["Häxan", "Nosferatu"]);
    let _ = std::fs::remove_dir_all(root);
}
