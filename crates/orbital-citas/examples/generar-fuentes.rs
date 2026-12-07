//! Genera una bóveda temporal de fuentes. Uso: generar-fuentes <carpeta vacía> N.
use orbital_citas::{
    bibtex,
    fecha::Fecha,
    fuente::TipoFuente,
    importar::texto_nota,
    persona::Persona,
    registro::{Registro, Valor},
};
use std::{fs, io, path::Path, process::ExitCode};

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let Some(n) = args
        .get(1)
        .and_then(|n| n.parse::<usize>().ok())
        .filter(|_| args.len() == 2)
    else {
        eprintln!("Uso: generar-fuentes <carpeta vacía> N");
        return ExitCode::FAILURE;
    };
    match generate(Path::new(&args[0]), n) {
        Ok(()) => {
            println!("Bóveda creada: {n} fuentes, 10 referencias y notas de prueba.");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("No se pudo generar la bóveda: {e}");
            ExitCode::FAILURE
        }
    }
}

fn sample(i: usize) -> Registro {
    Registro {
        clave: format!("fuente{i:04}"),
        tipo: TipoFuente::TODOS[i % 10].csl().into(),
        campos: vec![
            (
                "title".into(),
                Valor::Texto(format!("Fuente de prueba {i:04}")),
            ),
            (
                "author".into(),
                Valor::Personas(vec![
                    Persona::leer("de la Fuente, Ana").unwrap(),
                    Persona::Institucional("Universidad de la República".into()),
                ]),
            ),
            (
                "issued".into(),
                Valor::Fecha(Fecha::Partes {
                    anio: 2000 + (i % 25) as i32,
                    mes: Some(3),
                    dia: Some(5),
                }),
            ),
            (
                "container-title".into(),
                Valor::Texto("Colección de estudios".into()),
            ),
            (
                "publisher".into(),
                Valor::Texto("Editorial de prueba".into()),
            ),
            ("publisher-place".into(), Valor::Texto("Montevideo".into())),
            ("page".into(), Valor::Texto("45-67".into())),
            ("DOI".into(), Valor::Texto(format!("10.1234/prueba{i}"))),
        ],
    }
}

fn generate(dest: &Path, n: usize) -> io::Result<()> {
    if fs::symlink_metadata(dest).is_ok_and(|m| m.file_type().is_symlink()) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "el destino no puede ser un enlace simbólico",
        ));
    }
    // Rechazar contenido preexistente también impide seguir enlaces internos fuera del destino.
    if dest.exists() && fs::read_dir(dest)?.next().is_some() {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "la carpeta debe estar vacía",
        ));
    }
    fs::create_dir_all(dest)?;
    let dest = fs::canonicalize(dest)?;
    if let Some(home) = std::env::var_os("HOME") {
        let documents = Path::new(&home).join("Documentos");
        if dest.starts_with(&documents)
            || fs::canonicalize(documents).is_ok_and(|p| dest.starts_with(p))
        {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "no se generan pruebas en Documentos",
            ));
        }
    }
    let wiki = dest.join("wiki");
    let sources = wiki.join("fuentes");
    fs::create_dir_all(&sources)?;
    fs::create_dir_all(dest.join("raw"))?;
    for i in 0..n {
        fs::write(
            sources.join(format!("fuente{i:04}.md")),
            texto_nota(&sample(i)),
        )?;
    }
    let refs = bibtex::leer(include_str!("datos/referencia.bib"));
    assert!(refs.problemas.is_empty());
    for r in &refs.registros {
        fs::write(sources.join(format!("{}.md", r.clave)), texto_nota(r))?;
    }
    fs::write(
        wiki.join("citas.md"),
        r#"---
title: Pruebas de citas
csl: apa
---
# Citas

[@perez2020]
[@perez2020, p. 23]
[véase @perez2020, cap. 2]
[@perez2020; @kafka1985]
[-@perez2020]
@kafka1985
@kafka1985 [p. 23]
\[@perez2020] y \@x
[@{kafka1985}]
[@inexistente]

`[@perez2020]`

```text
[@perez2020]
```

```bibliografia
titulo: Bibliografía de prueba
```
"#,
    )?;
    let keys: Vec<_> = if n == 0 {
        refs.registros.iter().map(|r| r.clave.clone()).collect()
    } else {
        (0..n.min(200)).map(|i| sample(i).clave).collect()
    };
    let mut many = String::from("# Muchas citas\n\n");
    for i in 0..500 {
        many.push_str(&format!("Párrafo {i}: [@{}].\n\n", keys[i % keys.len()]));
    }
    fs::write(wiki.join("muchas-citas.md"), many)?;
    fs::write(
        wiki.join("sin-citas.md"),
        "# Nota sin citas\n\nTexto de prueba sin referencias.\n",
    )?;
    fs::write(
        wiki.join("index.md"),
        "# Bóveda de citas\n\n[[citas]]\n[[muchas-citas]]\n[[sin-citas]]\n",
    )?;
    fs::write(
        wiki.join("log.md"),
        "# Registro\n\nBóveda de prueba generada.\n",
    )?;
    let records: Vec<_> = (0..1000).map(sample).collect();
    fs::write(dest.join("zotero.bib"), bibtex::escribir(&records))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use orbital_vault::props::yaml::parse_block;
    use std::sync::atomic::{AtomicUsize, Ordering};
    static SEQUENCE: AtomicUsize = AtomicUsize::new(0);
    struct Temp(std::path::PathBuf);
    impl Temp {
        fn new() -> Self {
            let p = std::env::temp_dir().join(format!(
                "orbital-citas-generador-{}-{}",
                std::process::id(),
                SEQUENCE.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&p).unwrap();
            Self(p)
        }
    }
    impl Drop for Temp {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).unwrap();
        }
    }
    #[test]
    fn genera_boveda_completa_y_no_la_sobrescribe() {
        let temp = Temp::new();
        generate(&temp.0, 20).unwrap();
        let files: Vec<_> = fs::read_dir(temp.0.join("wiki/fuentes"))
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect();
        assert_eq!(files.len(), 30);
        let mut types = std::collections::HashSet::new();
        for path in files {
            let text = fs::read_to_string(path).unwrap();
            let props = parse_block(
                text.strip_prefix("---\n")
                    .unwrap()
                    .split("\n---\n")
                    .next()
                    .unwrap(),
            )
            .unwrap();
            types.insert(
                props
                    .iter()
                    .find(|p| p.key == "csl-type")
                    .unwrap()
                    .value
                    .as_text()
                    .unwrap()
                    .to_owned(),
            );
        }
        assert_eq!(types.len(), 10);
        assert!(temp.0.join("raw").is_dir());
        let bib = fs::read_to_string(temp.0.join("zotero.bib")).unwrap();
        let read = bibtex::leer(&bib);
        assert_eq!(read.registros.len(), 1000);
        assert!(read.problemas.is_empty());
        let many = fs::read_to_string(temp.0.join("wiki/muchas-citas.md")).unwrap();
        assert_eq!(many.matches("[@").count(), 500);
        let cite = fs::read_to_string(temp.0.join("wiki/citas.md")).unwrap();
        assert!(cite.contains("[@inexistente]"));
        assert!(cite.contains("```text\n[@perez2020]"));
        assert!(generate(&temp.0, 20).is_err());
        assert_eq!(fs::read_to_string(temp.0.join("zotero.bib")).unwrap(), bib);
    }
    #[test]
    fn cero_fuentes_conserva_referencias_y_citas() {
        let temp = Temp::new();
        generate(&temp.0, 0).unwrap();
        assert_eq!(
            fs::read_dir(temp.0.join("wiki/fuentes")).unwrap().count(),
            10
        );
        assert!(
            fs::read_to_string(temp.0.join("wiki/muchas-citas.md"))
                .unwrap()
                .contains("[@kafka1985]")
        );
    }
    #[test]
    fn rechaza_enlaces_al_exterior() {
        let temp = Temp::new();
        let outside = temp.0.join("exterior");
        fs::create_dir(&outside).unwrap();
        let link = temp.0.join("destino");
        std::os::unix::fs::symlink(&outside, &link).unwrap();
        assert!(generate(&link, 20).is_err());
        assert_eq!(fs::read_dir(outside).unwrap().count(), 0);
    }
}
