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
#[ignore = "T022: Chicago todavía no está"]
fn casos_chicago() {
    comprobar(Estilo::ChicagoAutorFecha, "chicago");
}

#[test]
#[ignore = "T023: MLA todavía no está"]
fn casos_mla() {
    comprobar(Estilo::Mla9, "mla");
}

#[test]
#[ignore = "T024: Vancouver todavía no está"]
fn casos_vancouver() {
    comprobar(Estilo::Vancouver, "vancouver");
}
