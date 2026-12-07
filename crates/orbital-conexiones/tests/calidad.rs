//! Calidad del motor léxico sobre la bóveda temática (080, SC-004 y US2/US3).
//!
//! `tests/boveda-tematica/` tiene una carpeta por grupo temático: el grupo esperado de una nota
//! es su carpeta. `consultas.tsv` trae frases con su carpeta o nota esperada; las marcadas
//! `solo_con_modelo` no se piden al motor léxico.

use std::path::{Path, PathBuf};

use orbital_conexiones::{Alcance, Motor, Opciones, SinSugerencias, Tipo};
use orbital_vault::{RelPath, SearchIndex};

fn boveda() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/boveda-tematica")
}

fn motor() -> Motor {
    let raiz = boveda();
    let vault = orbital_vault::open(&raiz).unwrap();
    let indice = SearchIndex::build(&vault);
    Motor::construir(&indice, &raiz, Opciones::default())
}

fn carpeta(r: &RelPath) -> &str {
    r.as_str().split_once('/').map_or("", |(c, _)| c)
}

fn rutas() -> Vec<RelPath> {
    let raiz = boveda();
    let mut out = Vec::new();
    for g in std::fs::read_dir(&raiz).unwrap().flatten() {
        if !g.path().is_dir() {
            continue;
        }
        for n in std::fs::read_dir(g.path()).unwrap().flatten() {
            out.push(RelPath::from_path(n.path().strip_prefix(&raiz).unwrap()).unwrap());
        }
    }
    out.sort();
    out
}

#[test]
fn sc004_cuatro_de_cinco_del_mismo_grupo() {
    let m = motor();
    let mut fallas = Vec::new();
    for r in rutas() {
        let s = m.parecidas(&r, Alcance::Nota, 5).unwrap();
        assert!(s.iter().all(|x| x.ruta != r), "{r:?} se sugiere a sí misma");
        let mismos = s.iter().filter(|x| carpeta(&x.ruta) == carpeta(&r)).count();
        if mismos < 4 {
            fallas.push(format!(
                "{}: {mismos}/5 → {:?}",
                r.as_str(),
                s.iter().map(|x| x.ruta.as_str()).collect::<Vec<_>>()
            ));
        }
    }
    assert!(fallas.is_empty(), "{}", fallas.join("\n"));
}

#[test]
fn puntajes_ordenados_y_extractos() {
    let m = motor();
    let r = RelPath::new("calculo/Derivadas.md").unwrap();
    let s = m.parecidas(&r, Alcance::Nota, 20).unwrap();
    assert!(s.windows(2).all(|w| w[0].puntaje >= w[1].puntaje));
    assert!(s.iter().all(|x| (0.0..=1.0).contains(&x.puntaje)));
    assert_eq!(carpeta(&s[0].ruta), "calculo");
    assert!(!s[0].extracto.is_empty());
    assert!(s[0].extracto.chars().count() <= orbital_conexiones::LARGO_EXTRACTO + 1);
}

#[test]
fn seccion_cambia_segun_el_cursor() {
    let m = motor();
    let r = RelPath::new("apuntes mixtos.md").unwrap();
    // Línea 8: sección «Límites»; línea 12: «Receta del domingo».
    let limites = m.parecidas(&r, Alcance::Seccion { linea: 8 }, 5).unwrap();
    let receta = m.parecidas(&r, Alcance::Seccion { linea: 12 }, 5).unwrap();
    assert_eq!(carpeta(&limites[0].ruta), "calculo", "{limites:?}");
    assert_eq!(carpeta(&receta[0].ruta), "cocina", "{receta:?}");
}

#[test]
fn seccion_sugerida_trae_su_encabezado() {
    let m = motor();
    let r = RelPath::new("cocina/Cocina 1.md").unwrap();
    let s = m.parecidas(&r, Alcance::Seccion { linea: 3 }, 30).unwrap();
    let mixto = s
        .iter()
        .find(|x| x.ruta.as_str() == "apuntes mixtos.md")
        .expect("la receta de los apuntes mixtos se parece a la cocina");
    assert_eq!(mixto.tipo, Tipo::Seccion { nivel: 2 });
    assert_eq!(mixto.seccion.as_deref(), Some("Receta del domingo"));
}

#[test]
fn notas_html_participan() {
    let m = motor();
    let r = RelPath::new("cocina/Pizza al molde.html").unwrap();
    let s = m.parecidas(&r, Alcance::Nota, 5).unwrap();
    // La receta de los apuntes mixtos (en la raíz) también es de cocina.
    let cocina = s
        .iter()
        .filter(|x| carpeta(&x.ruta) == "cocina" || x.ruta.as_str() == "apuntes mixtos.md")
        .count();
    assert!(cocina >= 4, "{s:?}");
}

#[test]
fn consultas_por_frase() {
    let m = motor();
    let tsv = std::fs::read_to_string(boveda().join("consultas.tsv")).unwrap();
    let mut fallas = Vec::new();
    for l in tsv.lines().filter(|l| !l.starts_with('#')) {
        let c: Vec<&str> = l.split('\t').collect();
        if c[2] == "1" {
            continue;
        }
        let s = m.buscar(c[0], 5);
        let ok = s
            .iter()
            .any(|x| x.ruta.as_str() == c[1] || carpeta(&x.ruta) == c[1]);
        if !ok {
            fallas.push(format!(
                "{}: {:?}",
                c[0],
                s.iter().map(|x| x.ruta.as_str()).collect::<Vec<_>>()
            ));
        }
    }
    assert!(fallas.is_empty(), "{}", fallas.join("\n"));
}

#[test]
fn actualizar_es_como_construir_de_cero() {
    let raiz = boveda();
    let vault = orbital_vault::open(&raiz).unwrap();
    let indice = SearchIndex::build(&vault);
    let mut m = Motor::construir(&indice, &raiz, Opciones::default());
    let r = RelPath::new("calculo/Derivadas.md").unwrap();
    let antes = m.parecidas(&r, Alcance::Nota, 10).unwrap();
    // Borrar y volver a agregar todas las notas de cocina, y la consultada.
    for p in rutas().into_iter().filter(|p| carpeta(p) == "cocina") {
        m.actualizar_nota(&p, None);
        m.actualizar_nota(&p, indice.doc(&p));
    }
    m.actualizar_nota(&r, None);
    assert_eq!(
        m.parecidas(&r, Alcance::Nota, 10),
        Err(SinSugerencias::NoIndexada)
    );
    m.actualizar_nota(&r, indice.doc(&r));
    let despues = m.parecidas(&r, Alcance::Nota, 10).unwrap();
    let rutas_antes: Vec<_> = antes.iter().map(|x| &x.ruta).collect();
    let rutas_despues: Vec<_> = despues.iter().map(|x| &x.ruta).collect();
    assert_eq!(rutas_antes, rutas_despues);
}

#[test]
fn carpetas_excluidas_y_renombre() {
    let raiz = boveda();
    let vault = orbital_vault::open(&raiz).unwrap();
    let indice = SearchIndex::build(&vault);
    let mut m = Motor::construir(
        &indice,
        &raiz,
        Opciones {
            excluir: vec!["Cocina".into()],
        },
    );
    let r = RelPath::new("apuntes mixtos.md").unwrap();
    let s = m.parecidas(&r, Alcance::Seccion { linea: 12 }, 10).unwrap();
    assert!(s.iter().all(|x| carpeta(&x.ruta) != "cocina"));
    let nueva = RelPath::new("calculo/Derivadas renombrada.md").unwrap();
    m.renombrar(&RelPath::new("calculo/Derivadas.md").unwrap(), &nueva);
    let s = m
        .parecidas(
            &RelPath::new("calculo/Cálculo 1.md").unwrap(),
            Alcance::Nota,
            20,
        )
        .unwrap();
    assert!(s.iter().any(|x| x.ruta == nueva));
}
