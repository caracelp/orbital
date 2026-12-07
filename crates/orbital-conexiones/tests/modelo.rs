//! Modelo de significado (080, US5) con el modelo real. Necesitan el modelo preparado:
//!
//!     cargo run -p orbital-conexiones --release --example preparar-modelo -- <bajado> <dir>
//!     ORBITAL_MODELO_DIR=<dir> cargo test -p orbital-conexiones --release --test modelo -- --ignored
//!
//! `referencia-blink.bin` tiene 200 textos con su vector de `model2vec-rs` 0.6 (generados fuera
//! del repo): `largo (u32 LE) | texto | 256 × f32 LE`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use orbital_conexiones::modelo::{DIM, Modelo};
use orbital_conexiones::{Alcance, Motor, Opciones};
use orbital_vault::{RelPath, SearchIndex};

fn dir_modelo() -> PathBuf {
    PathBuf::from(std::env::var_os("ORBITAL_MODELO_DIR").expect("falta ORBITAL_MODELO_DIR"))
}

fn referencia() -> Vec<(String, Vec<f32>)> {
    let b = std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/referencia-blink.bin"))
        .unwrap();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let n = u32::from_le_bytes(b[i..i + 4].try_into().unwrap()) as usize;
        let t = String::from_utf8(b[i + 4..i + 4 + n].to_vec()).unwrap();
        i += 4 + n;
        let v = b[i..i + DIM * 4]
            .as_chunks::<4>()
            .0
            .iter()
            .map(|c| f32::from_le_bytes(*c))
            .collect();
        i += DIM * 4;
        out.push((t, v));
    }
    out
}

#[test]
#[ignore = "necesita el modelo preparado (ORBITAL_MODELO_DIR)"]
fn equivalencia_referencia() {
    let m = Modelo::cargar(&dir_modelo()).unwrap();
    let r = referencia();
    assert_eq!(r.len(), 200);
    let mut fallas = Vec::new();
    let mut peor = 1f32;
    for (t, esperado) in &r {
        let norma = esperado.iter().map(|x| x * x).sum::<f32>().sqrt();
        match m.codificar_f32(t) {
            None => {
                if norma > 1e-6 {
                    fallas.push(format!("{t:?}: sin vector y la referencia tiene"));
                }
            }
            Some(v) => {
                let cos = v.iter().zip(esperado).map(|(a, b)| a * b).sum::<f32>() / norma;
                peor = peor.min(cos);
                if cos < 0.999 {
                    fallas.push(format!("{t:?}: coseno {cos:.5}"));
                }
            }
        }
    }
    println!("peor coseno: {peor:.6}");
    assert!(fallas.is_empty(), "{}", fallas.join("\n"));
}

fn boveda() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/boveda-tematica")
}

fn motor_con_modelo() -> Motor {
    let raiz = boveda();
    let vault = orbital_vault::open(&raiz).unwrap();
    let indice = SearchIndex::build(&vault);
    let mut motor = Motor::construir(&indice, &raiz, Opciones::default());
    let modelo = Arc::new(Modelo::cargar(&dir_modelo()).unwrap());
    let pendientes = motor.pendientes_modelo();
    let c = orbital_conexiones::calcular(
        &modelo,
        &raiz,
        &pendientes,
        &HashMap::new(),
        &mut |_, _| {},
        &AtomicBool::new(false),
    )
    .unwrap();
    motor.instalar_modelo(modelo, c);
    assert!(motor.pendientes_modelo().is_empty());
    motor
}

fn carpeta(r: &RelPath) -> &str {
    r.as_str().split_once('/').map_or("", |(c, _)| c)
}

/// SC-005: las consultas de sinónimos (y las que ya andaban) encuentran lo esperado entre las 5
/// primeras con el modelo.
#[test]
#[ignore = "necesita el modelo preparado (ORBITAL_MODELO_DIR)"]
fn sc005_consultas_con_modelo() {
    let m = motor_con_modelo();
    let tsv = std::fs::read_to_string(boveda().join("consultas.tsv")).unwrap();
    let (mut bien, mut total, mut fallas) = (0, 0, Vec::new());
    for l in tsv.lines().filter(|l| !l.starts_with('#')) {
        let c: Vec<&str> = l.split('\t').collect();
        let s = m.buscar(c[0], 5);
        total += 1;
        if s.iter()
            .any(|x| x.ruta.as_str() == c[1] || carpeta(&x.ruta) == c[1])
        {
            bien += 1;
        } else {
            fallas.push(format!(
                "{}: {:?}",
                c[0],
                s.iter()
                    .map(|x| format!("{} ({:.2}/{:.2})", x.ruta.as_str(), x.lexico, x.modelo))
                    .collect::<Vec<_>>()
            ));
        }
    }
    println!("{bien}/{total}\n{}", fallas.join("\n"));
    assert!(
        bien * 10 >= total * 8,
        "{bien}/{total}\n{}",
        fallas.join("\n")
    );
}

/// SC-004 se sigue cumpliendo con el modelo.
#[test]
#[ignore = "necesita el modelo preparado (ORBITAL_MODELO_DIR)"]
fn sc004_con_modelo() {
    let m = motor_con_modelo();
    let mut fallas = Vec::new();
    for g in std::fs::read_dir(boveda()).unwrap().flatten() {
        if !g.path().is_dir() {
            continue;
        }
        for n in std::fs::read_dir(g.path()).unwrap().flatten() {
            let r = RelPath::from_path(n.path().strip_prefix(boveda()).unwrap()).unwrap();
            let s = m.parecidas(&r, Alcance::Nota, 5).unwrap();
            let mismos = s.iter().filter(|x| carpeta(&x.ruta) == carpeta(&r)).count();
            if mismos < 4 {
                fallas.push(format!("{}: {mismos}/5", r.as_str()));
            }
        }
    }
    assert!(fallas.is_empty(), "{}", fallas.join("\n"));
}

/// Medición (no es prueba de comportamiento): cargar el modelo y calcular los vectores de toda la
/// bóveda de `ORBITAL_BENCH_BOVEDA`, en frío y desde la caché.
#[test]
#[ignore = "medición: necesita ORBITAL_MODELO_DIR y ORBITAL_BENCH_BOVEDA"]
fn medir_activar_modelo() {
    use std::time::Instant;
    let raiz = PathBuf::from(std::env::var_os("ORBITAL_BENCH_BOVEDA").unwrap());
    let vault = orbital_vault::open(&raiz).unwrap();
    let indice = SearchIndex::build(&vault);
    let mut motor = Motor::construir(&indice, &raiz, Opciones::default());
    let t = Instant::now();
    let modelo = Arc::new(Modelo::cargar(&dir_modelo()).unwrap());
    let carga = t.elapsed();
    let pendientes = motor.pendientes_modelo();
    let t = Instant::now();
    let c = orbital_conexiones::calcular(
        &modelo,
        &raiz,
        &pendientes,
        &HashMap::new(),
        &mut |_, _| {},
        &AtomicBool::new(false),
    )
    .unwrap();
    let frio = t.elapsed();
    motor.instalar_modelo(modelo.clone(), c);
    let guardados = motor.vectores_para_cache();
    let t = Instant::now();
    let c = orbital_conexiones::calcular(
        &modelo,
        &raiz,
        &pendientes,
        &guardados,
        &mut |_, _| {},
        &AtomicBool::new(false),
    )
    .unwrap();
    let caliente = t.elapsed();
    let r = RelPath::new(
        motor
            .pendientes_modelo()
            .first()
            .map_or("wiki/index.md", |p| p.ruta.as_str()),
    )
    .unwrap();
    let t = Instant::now();
    let n = 20;
    let primera = indice.docs().next().unwrap().0.clone();
    for _ in 0..n {
        let _ = motor.parecidas(&primera, Alcance::Nota, 20);
    }
    let consulta = t.elapsed() / n;
    let t = Instant::now();
    for _ in 0..n {
        let _ = motor.buscar("estudiar para el examen de biología", 20);
    }
    let busqueda = t.elapsed() / n;
    let _ = r;
    println!(
        "unidades {}: carga {carga:?}, vectores en frío {frio:?}, desde caché {caliente:?}, parecidas {consulta:?}, buscar {busqueda:?}",
        c.len()
    );
}
