//! Mediciones de la 080 (SC-001, SC-002). Necesita una bóveda generada:
//! `cargo run --release -p orbital-vault --example generar-boveda -- /tmp/boveda5000 5000`
//! y `ORBITAL_BENCH_BOVEDA=/tmp/boveda5000 cargo bench -p orbital-conexiones`.

use std::path::PathBuf;
use std::sync::OnceLock;

use orbital_conexiones::{Alcance, Motor, Opciones};
use orbital_vault::{RelPath, SearchIndex};

fn main() {
    divan::main();
}

struct Datos {
    raiz: PathBuf,
    indice: SearchIndex,
    motor: Motor,
    nota: RelPath,
}

fn datos() -> &'static Datos {
    static D: OnceLock<Datos> = OnceLock::new();
    D.get_or_init(|| {
        let raiz = PathBuf::from(
            std::env::var("ORBITAL_BENCH_BOVEDA")
                .expect("falta ORBITAL_BENCH_BOVEDA (ver el comentario)"),
        );
        let vault = orbital_vault::open(&raiz).unwrap();
        let indice = SearchIndex::build(&vault);
        let motor = Motor::construir(&indice, &raiz, Opciones::default());
        let nota = indice
            .docs()
            .map(|(r, _)| r.clone())
            .filter(|r| r.file_name().starts_with("nota-"))
            .min()
            .unwrap();
        eprintln!("{} notas indexadas", motor.cantidad_notas());
        Datos {
            raiz,
            indice,
            motor,
            nota,
        }
    })
}

#[divan::bench(sample_count = 10)]
fn construir() -> Motor {
    let d = datos();
    Motor::construir(&d.indice, &d.raiz, Opciones::default())
}

#[divan::bench]
fn parecidas_nota() -> usize {
    let d = datos();
    d.motor
        .parecidas(&d.nota, Alcance::Nota, 20)
        .map_or(0, |s| s.len())
}

#[divan::bench]
fn parecidas_seccion() -> usize {
    let d = datos();
    d.motor
        .parecidas(&d.nota, Alcance::Seccion { linea: 3 }, 20)
        .map_or(0, |s| s.len())
}

#[divan::bench]
fn buscar_frase() -> usize {
    datos()
        .motor
        .buscar("historia de la musica y biologia", 20)
        .len()
}
