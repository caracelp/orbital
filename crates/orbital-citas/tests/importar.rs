use orbital_citas::{
    Catalogo, bibtex, csl_json,
    fecha::Fecha,
    fuente::Fuente,
    importar::{Formato, analizar, detectar, nombre_archivo, texto_nota},
    registro::{Registro, Valor},
};
use orbital_vault::{
    RelPath,
    props::{PropValue, yaml::parse_block},
};

fn record(title: &str) -> Registro {
    Registro {
        clave: "prueba".into(),
        tipo: "book".into(),
        campos: vec![("title".into(), Valor::Texto(title.into()))],
    }
}
fn values(note: &str) -> Vec<(String, PropValue)> {
    parse_block(
        note.strip_prefix("---\n")
            .unwrap()
            .split("\n---\n")
            .next()
            .unwrap(),
    )
    .unwrap()
    .into_iter()
    .map(|p| (p.key, p.value))
    .collect()
}

#[test]
fn zotero_bibtex_nota_fuente() {
    let read = bibtex::leer(include_str!("zotero.bib"));
    assert_eq!(read.registros.len(), 30);
    for r in read.registros {
        let props = values(&texto_nota(&r));
        let mut direct = vec![
            ("type".into(), PropValue::Text("fuente".into())),
            ("citekey".into(), PropValue::Text(r.clave.clone())),
            ("csl-type".into(), PropValue::Text(r.tipo.clone())),
        ];
        for (name, value) in &r.campos {
            let v = match value {
                Valor::Texto(t) => PropValue::Text(t.clone()),
                Valor::Fecha(f) => PropValue::Text(f.escribir()),
                Valor::Personas(ps) => {
                    PropValue::List(ps.iter().map(|p| PropValue::Text(p.escribir())).collect())
                }
            };
            assert_eq!(
                props.iter().find(|(n, _)| n == name).map(|(_, v)| v),
                Some(&v),
                "{}: {name}",
                r.clave
            );
            direct.push((name.clone(), v));
        }
        let path = RelPath::new("wiki/prueba.md").unwrap();
        assert_eq!(
            Fuente::desde_valores(path.clone(), &props),
            Fuente::desde_valores(path, &direct)
        );
    }
}

#[test]
fn escape_yaml_con_parser_real() {
    for text in [
        "",
        "normal",
        "áéíóú ñ",
        "a:b",
        "a: b",
        "a#b",
        "#",
        "'simple'",
        "\"doble\"",
        "[lista]",
        "{mapa}",
        "*alias",
        "&ancla",
        "!tag",
        "|bloque",
        ">plegado",
        "%directiva",
        "@clave",
        "`código`",
        "- lista",
        "? clave",
        "---",
        "...",
        "null",
        "NULL",
        "~",
        "true",
        "False",
        "2023",
        "-2.5",
        "1e3",
        "0xFF",
        "2023-03-05",
        "2023-03-05T12:00:00Z",
        " a ",
        "línea\nsiguiente\r\n\t\\fin",
        "control\u{1}",
    ] {
        let p = values(&texto_nota(&record(text)));
        assert_eq!(
            p.iter().find(|(n, _)| n == "title").unwrap().1,
            PropValue::Text(text.into()),
            "{text:?}"
        );
    }
}

#[test]
fn orden_resumen_y_campos_descartados() {
    let mut r = record("Título");
    for name in [
        "custom",
        "abstract",
        "file",
        "keywords",
        "annote",
        "mendeley-tags",
        "entrysubtype",
        "DOI",
        "publisher",
        "language",
    ] {
        r.campos.push((
            name.into(),
            Valor::Texto(
                if name == "abstract" {
                    "Primera línea.\n\nSegunda línea."
                } else {
                    "Dato"
                }
                .into(),
            ),
        ));
    }
    r.campos.push((
        "issued".into(),
        Valor::Fecha(Fecha::leer("en prensa").unwrap()),
    ));
    // Ningún dato entrante puede reemplazar los encabezados de la nota.
    r.campos.push(("type".into(), Valor::Texto("otra".into())));
    let note = texto_nota(&r);
    let p = values(&note);
    assert_eq!(
        p.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>(),
        vec![
            "type",
            "citekey",
            "csl-type",
            "title",
            "issued",
            "publisher",
            "DOI",
            "language",
            "custom"
        ]
    );
    assert!(note.ends_with("\n## Resumen\n\nPrimera línea.\n\nSegunda línea.\n"));
    assert_eq!(p[0].1, PropValue::Text("fuente".into()));
}

#[test]
fn detecta_formatos() {
    assert_eq!(detectar("REFS.BIB", "[]"), Formato::BibTex);
    assert_eq!(detectar("refs.JSON", ""), Formato::CslJson);
    assert_eq!(
        detectar("sin-extension", "\u{feff} \n []"),
        Formato::CslJson
    );
    assert_eq!(detectar("sin-extension", "@book{x}"), Formato::BibTex);
}

#[test]
fn duplicados_clave_doi_y_archivo() {
    let mut existing = record("Existente");
    existing.clave = "existente".into();
    existing
        .campos
        .push(("DOI".into(), Valor::Texto("10.1234/ABC".into())));
    let path = RelPath::new("wiki/existente.md").unwrap();
    let props = values(&texto_nota(&existing));
    let cat = Catalogo::desde_notas(std::iter::once((&path, props.as_slice())), 1);
    for format in [Formato::BibTex, Formato::CslJson] {
        let mut by_key = record("Misma clave");
        by_key.clave = "existente".into();
        let mut by_doi = record("Mismo DOI");
        by_doi
            .campos
            .push(("DOI".into(), Valor::Texto("10.1234/abc".into())));
        let mut new = record("Nueva");
        new.clave = "nueva".into();
        let records = vec![by_key, by_doi, new.clone(), new.clone(), new];
        let text = match format {
            Formato::BibTex => bibtex::escribir(&records),
            Formato::CslJson => csl_json::escribir(&records),
        };
        let result = analizar(&text, format, &cat);
        assert_eq!(result.nuevas.len(), 1);
        assert_eq!(result.presentes.len(), 2);
        assert!(result.presentes.iter().all(|(_, r)| r == &path));
        assert_eq!(result.problemas.len(), 2);
        assert!(result.problemas[0].linea > 1);
        assert!(result.problemas[1].linea > result.problemas[0].linea);
        assert_eq!(result.problemas[0].clave.as_deref(), Some("nueva"));
    }
    let broken = analizar(
        include_str!("zotero.bib"),
        Formato::BibTex,
        &Catalogo::default(),
    );
    assert_eq!(broken.nuevas.len(), 30);
    assert_eq!(broken.problemas.len(), 1);
}

#[test]
fn nombres_sin_rutas_y_colisiones() {
    assert_eq!(
        nombre_archivo(&record(" /\\:*?\"<>|Título. "), |_| false),
        "Título.md"
    );
    assert_eq!(
        nombre_archivo(&record(&"ñ".repeat(100)), |_| false),
        format!("{}.md", "ñ".repeat(80))
    );
    assert_eq!(nombre_archivo(&record(" / "), |_| false), "prueba.md");
    assert_eq!(
        nombre_archivo(&record("Texto"), |n| ["Texto.md", "Texto (2).md"]
            .contains(&n)),
        "Texto (3).md"
    );
    let mut r = record("");
    r.clave = "../../".into();
    assert_eq!(nombre_archivo(&r, |_| false), "fuente.md");
}
