//! SC-001 (081): los 40 casos de referencia de `casos.md`, diez fuentes en cuatro estilos.

use orbital_citas::Catalogo;
use orbital_citas::estilos::Estilo;
use orbital_citas::procesar::{ResultadoCita, procesar};
use orbital_vault::RelPath;
use orbital_vault::props::PropValue;

const CASOS: &str = include_str!("casos.md");
const PERSONAS: [&str; 3] = ["author", "editor", "translator"];

type Nota = (RelPath, Vec<(String, PropValue)>);

fn fuentes() -> Vec<Nota> {
    let seccion = CASOS
        .split("## fuentes")
        .nth(1)
        .expect("sección de fuentes")
        .split("\n## ")
        .next()
        .unwrap();
    let mut out = Vec::new();
    for bloque in seccion.split("\n\n").filter(|b| !b.trim().is_empty()) {
        let mut valores: Vec<(String, PropValue)> =
            vec![("type".into(), PropValue::Text("fuente".into()))];
        for linea in bloque.lines() {
            let (k, v) = linea.split_once(": ").expect("campo: valor");
            if PERSONAS.contains(&k) {
                let p = PropValue::Text(v.into());
                match valores.iter_mut().find(|(c, _)| c == k) {
                    Some((_, PropValue::List(l))) => l.push(p),
                    _ => valores.push((k.into(), PropValue::List(vec![p]))),
                }
            } else {
                valores.push((k.into(), PropValue::Text(v.into())));
            }
        }
        let clave = valores
            .iter()
            .find(|(k, _)| k == "citekey")
            .and_then(|(_, v)| v.as_text())
            .expect("citekey")
            .to_owned();
        out.push((RelPath::new(&format!("wiki/{clave}.md")).unwrap(), valores));
    }
    out
}

fn comprobar(estilo: Estilo, seccion: &str) {
    let notas = fuentes();
    let catalogo = Catalogo::desde_notas(notas.iter().map(|(r, v)| (r, v.as_slice())), 0);
    assert_eq!(catalogo.len(), 10);
    let filas = CASOS
        .split(&format!("\n## {seccion}\n"))
        .nth(1)
        .expect("sección del estilo")
        .split("\n## ")
        .next()
        .unwrap();
    let mut fallas = Vec::new();
    let mut total = 0;
    for fila in filas.lines().filter(|l| l.contains(" | ")) {
        let partes: Vec<&str> = fila.splitn(4, " | ").collect();
        let [clave, escrita, cita_esperada, entrada_esperada] = partes[..] else {
            panic!("fila mal formada: {fila}");
        };
        total += 1;
        let citas = orbital_vault::citas::buscar(escrita);
        assert_eq!(citas.len(), 1, "{escrita}");
        let p = procesar(&[&citas[0].1], &catalogo, estilo);
        let cita = match &p.citas[0] {
            ResultadoCita::Formateada(t) => t.a_markdown(),
            otro => format!("{otro:?}"),
        };
        let entrada = p
            .bibliografia
            .first()
            .map(|e| e.texto.a_markdown())
            .unwrap_or_default();
        if cita != cita_esperada {
            fallas.push(format!(
                "{clave} cita\n  esperada: {cita_esperada}\n  obtenida: {cita}"
            ));
        }
        if entrada != entrada_esperada {
            fallas.push(format!(
                "{clave} entrada\n  esperada: {entrada_esperada}\n  obtenida: {entrada}"
            ));
        }
    }
    assert_eq!(total, 10, "{seccion}: tiene que haber diez casos");
    assert!(
        fallas.is_empty(),
        "{seccion}: {} diferencias\n{}",
        fallas.len(),
        fallas.join("\n")
    );
}

#[test]
fn casos_apa() {
    comprobar(Estilo::Apa7, "apa");
}

#[test]

fn casos_chicago() {
    comprobar(Estilo::ChicagoAutorFecha, "chicago");
}

#[test]

fn casos_mla() {
    comprobar(Estilo::Mla9, "mla");
}

#[test]

fn casos_vancouver() {
    comprobar(Estilo::Vancouver, "vancouver");
}

/// Cita varias fuentes en una nota y devuelve las citas y la bibliografía en Markdown.
fn nota(estilo: Estilo, texto: &str) -> (Vec<String>, Vec<String>) {
    let mut notas = fuentes();
    // Dos «Pérez, Ana» de 2020 para la desambiguación, y una con siete autores.
    let extra = |clave: &str, titulo: &str, autores: &[&str]| {
        let mut v: Vec<(String, PropValue)> = vec![
            ("type".into(), PropValue::Text("fuente".into())),
            ("citekey".into(), PropValue::Text(clave.into())),
            ("csl-type".into(), PropValue::Text("book".into())),
            ("title".into(), PropValue::Text(titulo.into())),
            ("issued".into(), PropValue::Text("2020".into())),
            ("publisher".into(), PropValue::Text("Ediciones".into())),
        ];
        v.push((
            "author".into(),
            PropValue::List(
                autores
                    .iter()
                    .map(|a| PropValue::Text((*a).into()))
                    .collect(),
            ),
        ));
        (RelPath::new(&format!("wiki/{clave}.md")).unwrap(), v)
    };
    notas.push(extra("perezb", "Zeta", &["Pérez, Ana"]));
    notas.push(extra("pereza", "Alfa", &["Pérez, Ana"]));
    notas.push(extra(
        "muchos",
        "Muchos",
        &[
            "Uno, A",
            "Dos, B",
            "Tres, C",
            "Cuatro, D",
            "Cinco, E",
            "Seis, F",
            "Siete, G",
        ],
    ));
    let catalogo = Catalogo::desde_notas(notas.iter().map(|(r, v)| (r, v.as_slice())), 0);
    let citas: Vec<_> = orbital_vault::citas::buscar(texto)
        .into_iter()
        .map(|(_, c)| c)
        .collect();
    let refs: Vec<_> = citas.iter().collect();
    let p = procesar(&refs, &catalogo, estilo);
    let citas = p
        .citas
        .iter()
        .map(|c| match c {
            ResultadoCita::Formateada(t) => t.a_markdown(),
            ResultadoCita::NoEncontrada { texto, .. } => format!("??{texto}"),
        })
        .collect();
    let bib = p
        .bibliografia
        .iter()
        .map(|e| match e.numero {
            Some(n) => format!("{n}. {}", e.texto.a_markdown()),
            None => e.texto.a_markdown(),
        })
        .collect();
    (citas, bib)
}

#[test]
fn desambiguacion_mismo_autor_y_anio() {
    let (c, b) = nota(Estilo::Apa7, "[@perezb] y [@pereza]");
    assert_eq!(c, ["(Pérez, 2020b)", "(Pérez, 2020a)"]);
    assert!(b[0].starts_with("Pérez, A. (2020a). *Alfa*"), "{b:?}");
    assert!(b[1].starts_with("Pérez, A. (2020b). *Zeta*"), "{b:?}");
}

#[test]
fn grupos_narrativas_y_no_encontradas() {
    let texto = "[@perez2020; @kafka1985] @kafka1985 [@nada]";
    let (c, _) = nota(Estilo::Apa7, texto);
    assert_eq!(
        c,
        [
            "(Kafka, 1985; Pérez et al., 2020)",
            "Kafka (1985)",
            "??[@nada]"
        ]
    );
    let (c, b) = nota(Estilo::Vancouver, texto);
    assert_eq!(c, ["[1,2]", "Kafka [2]", "??[@nada]"]);
    assert!(b[0].starts_with("1. Pérez A"), "{b:?}");
    let (c, _) = nota(Estilo::ChicagoAutorFecha, "@kafka1985");
    assert_eq!(c, ["Kafka (1985)"]);
    let (c, _) = nota(Estilo::Mla9, "@kafka1985");
    assert_eq!(c, ["Kafka"]);
    let (c, _) = nota(
        Estilo::Vancouver,
        "[@kafka1985] [@perez2020] [@lida2010] [@kafka1985; @perez2020; @lida2010; @oms2022]",
    );
    assert_eq!(c[3], "[1-4]");
}

#[test]
fn muchos_autores() {
    let (c, b) = nota(Estilo::Apa7, "[@muchos]");
    assert_eq!(c, ["(Uno et al., 2020)"]);
    assert!(
        b[0].starts_with(
            "Uno, A., Dos, B., Tres, C., Cuatro, D., Cinco, E., Seis, F. y Siete, G. (2020)"
        ),
        "{b:?}"
    );
    let (_, b) = nota(Estilo::Mla9, "[@muchos]");
    assert!(b[0].starts_with("Uno, A, et al."), "{b:?}");
    let (_, b) = nota(Estilo::Vancouver, "[@muchos]");
    assert!(
        b[0].starts_with("1. Uno A, Dos B, Tres C, Cuatro D, Cinco E, Seis F, et al."),
        "{b:?}"
    );
    let (c, _) = nota(Estilo::ChicagoAutorFecha, "[@muchos, p. 4]");
    assert_eq!(c, ["(Uno et al. 2020, 4)"]);
}

#[test]
fn prefijo_sufijo_y_sin_autor() {
    let (c, _) = nota(
        Estilo::Apa7,
        "[véase @perez2020, cap. 2] [-@kafka1985, pp. 3-5]",
    );
    assert_eq!(c, ["(véase Pérez et al., 2020, cap. 2)", "(1985, pp. 3–5)"]);
    let (c, _) = nota(Estilo::Vancouver, "[véase @perez2020, cap. 2]");
    assert_eq!(c, ["[véase 1, cap. 2]"]);
}
