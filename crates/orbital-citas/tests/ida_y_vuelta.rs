use orbital_citas::{
    bibtex, csl_json,
    persona::Persona,
    registro::{Registro, Valor},
};
fn canonical(mut records: Vec<Registro>) -> Vec<Registro> {
    for r in &mut records {
        r.campos.sort_by(|a, b| a.0.cmp(&b.0));
    }
    records
}
#[test]
fn zotero_better_bibtex() {
    let r = bibtex::leer(include_str!("zotero.bib"));
    assert_eq!(r.problemas.len(), 1, "{:?}", r.problemas);
    assert!(r.problemas[0].linea > 1);
    assert_eq!(r.registros.len(), 30);
    assert_eq!(
        r.registros[0].texto("title"),
        Some("á á í ñ ü ç ß ø æ ł – — &  ")
    );
    assert_eq!(r.registros[0].texto("page"), Some("45-67"));
    let Some(Valor::Personas(p)) = r.registros[0].campo("author") else {
        panic!()
    };
    assert_eq!(p[0].apellido_completo(), "García");
    assert_eq!(p[1].apellido_completo(), "de la Fuente");
    assert!(matches!(&p[2],Persona::Institucional(t) if t=="Ministerio de Salud, Uruguay"));
}
#[test]
fn ida_y_vuelta_bibtex() {
    let a = bibtex::leer(include_str!("zotero.bib"));
    let b = bibtex::leer(&bibtex::escribir(&a.registros));
    assert!(b.problemas.is_empty(), "{:?}", b.problemas);
    assert_eq!(a.registros, b.registros);
}
#[test]
fn ida_y_vuelta_csl_json() {
    let a = csl_json::leer(include_str!("zotero.json"));
    assert!(a.problemas.is_empty(), "{:?}", a.problemas);
    let b = csl_json::leer(&csl_json::escribir(&a.registros));
    assert_eq!(a.registros, b.registros);
    assert!(b.problemas.is_empty());
}
#[test]
fn formatos_equivalentes() {
    let a = bibtex::leer(include_str!("zotero.bib"));
    let b = csl_json::leer(include_str!("zotero.json"));
    assert_eq!(canonical(a.registros), canonical(b.registros));
}
#[test]
fn caracteres_especiales_y_fechas() {
    let r = Registro {
        clave: "escape".into(),
        tipo: "book".into(),
        campos: vec![("title".into(), Valor::Texto("{}\\%&$#_~^ á".into()))],
    };
    assert_eq!(
        bibtex::leer(&bibtex::escribir(std::slice::from_ref(&r))).registros,
        vec![r]
    );
    let r = bibtex::leer(
        "@book{x,year=2023,month=mar,author={Ludwig van Beethoven},title=\"Un {título}\"}",
    );
    assert!(r.problemas.is_empty());
    assert_eq!(
        r.registros[0].campo("issued"),
        Some(&Valor::Fecha(
            orbital_citas::fecha::Fecha::leer("2023-03").unwrap()
        ))
    );
}

#[test]
fn acentos_particulas_y_campos() {
    let r = bibtex::leer(
        r#"@article{x,author={Johannes van der Waals and de la Fuente, Juan and {Research and Development}},title={\`a \^e \v{s} \u{g} \={o} \.{z} \H{o} \r{a} \'\j},number=2,journaltitle="Revista",address={Montevideo},school={Universidad},type={Informe},note={Texto {anidado}}}"#,
    );
    assert!(r.problemas.is_empty(), "{:?}", r.problemas);
    assert_eq!(
        r.registros[0].texto("title"),
        Some("à ê š ğ ō ż ő å j\u{301}")
    );
    assert_eq!(r.registros[0].texto("issue"), Some("2"));
    assert_eq!(r.registros[0].texto("publisher-place"), Some("Montevideo"));
    let Some(Valor::Personas(p)) = r.registros[0].campo("author") else {
        panic!()
    };
    assert_eq!(p[0].apellido_completo(), "van der Waals");
    assert_eq!(
        p[2],
        Persona::Institucional("Research and Development".into())
    );
}
#[test]
fn errores_y_fechas_json() {
    let r = csl_json::leer(
        "[\n{\"id\":\"rota\"},\n{\"id\":\"bien\",\"type\":\"book\",\"issued\":{\"raw\":\"en prensa\"}}]",
    );
    assert_eq!(r.problemas.len(), 1);
    assert_eq!(r.problemas[0].linea, 2);
    assert_eq!(r.registros.len(), 1);
    assert_eq!(
        csl_json::leer(&csl_json::escribir(&r.registros)).registros,
        r.registros
    );
    assert_eq!(
        bibtex::leer("@book{x,title=undefined}\n@book{y,title={Bien}}")
            .registros
            .len(),
        1
    );
}
