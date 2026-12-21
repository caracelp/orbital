//! Mediciones del núcleo de Garden (082): armar la colección de 2000 obras desde el índice,
//! consultarla y armar el Diario. Presupuestos: `coleccion_2000` < 10 ms, `consultar_2000`
//! < 3 ms por combinación.
//!
//! `cargo bench -p orbital-garden`

use std::fmt::Write as _;
use std::path::PathBuf;
use std::sync::OnceLock;

use orbital_garden::{Coleccion, Consulta, Estado, Medio, Orden, Puntuacion};
use orbital_vault::{SearchIndex, Vault};

fn main() {
    divan::main();
}

const N: usize = 2000;
const MEDIOS: [&str; 5] = ["pelicula", "serie", "cancion", "videojuego", "libro"];
const GENEROS: [&str; 6] = [
    "terror", "drama", "comedia", "misterio", "aventura", "romance",
];

struct Datos {
    vault: Vault,
    indice: SearchIndex,
    coleccion: Coleccion,
    _dir: PathBuf,
}

fn datos() -> &'static Datos {
    static D: OnceLock<Datos> = OnceLock::new();
    D.get_or_init(|| {
        let dir = std::env::temp_dir().join(format!("orbital-bench-garden-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let medios = dir.join("wiki/garden/medios");
        std::fs::create_dir_all(medios.join("portadas")).unwrap();
        std::fs::create_dir_all(dir.join("raw")).unwrap();
        for i in 0..N {
            let m = MEDIOS[i % 5];
            let mut t = String::new();
            let _ = write!(
                t,
                "---\ntype: obra\nmedio: {m}\ntitle: Obra número {i} del jardín\nanio: {}\ncreador:\n  - Autora {}\ngeneros: [{}, {}]\nportada: \"[[portadas/obra-{i}.png]]\"\nestado: {}\n",
                1900 + i % 126,
                i % 40,
                GENEROS[i % 6],
                GENEROS[(i / 6) % 6],
                ["pendiente", "terminada", "en-curso"][i % 3]
            );
            if i % 5 != 0 {
                let _ = writeln!(t, "puntuacion: {}", (i % 10 + 1) as f32 / 2.0);
            }
            if i % 4 == 0 {
                t.push_str("me-gusta: true\n");
            }
            let _ = write!(
                t,
                "registros:\n  - 2026-{:02}-{:02}\n  - 2024-01-01\nagregada: 2023-05-05\n---\nReseña.\n",
                i % 12 + 1,
                i % 28 + 1
            );
            std::fs::write(medios.join(format!("Obra {i}.md")), t).unwrap();
            if i % 2 == 0 {
                std::fs::write(medios.join(format!("portadas/obra-{i}.png")), b"x").unwrap();
            }
        }
        let vault = orbital_vault::open(&dir).unwrap();
        let indice = SearchIndex::build(&vault);
        let coleccion = Coleccion::desde_indice(&indice, &vault);
        assert_eq!(coleccion.obras.len(), N);
        Datos {
            vault,
            indice,
            coleccion,
            _dir: dir,
        }
    })
}

#[divan::bench]
fn coleccion_2000(b: divan::Bencher) {
    let d = datos();
    b.bench(|| Coleccion::desde_indice(&d.indice, &d.vault));
}

fn consultas() -> Vec<Consulta> {
    vec![
        Consulta::default(),
        Consulta {
            medio: Some(Medio::Libro),
            puntuacion_min: Puntuacion::leer("4"),
            solo_me_gusta: true,
            orden: Orden::Puntuacion,
            descendente: true,
            ..Consulta::default()
        },
        Consulta {
            orden: Orden::Titulo,
            ..Consulta::default()
        },
        Consulta {
            orden: Orden::Anio,
            estados: Estado::Terminada.bit(),
            generos: vec!["terror".into()],
            ..Consulta::default()
        },
        Consulta {
            texto: "jardin 1".into(),
            orden: Orden::Registro,
            descendente: true,
            ..Consulta::default()
        },
    ]
}

#[divan::bench(args = [0, 1, 2, 3, 4])]
fn consultar_2000(b: divan::Bencher, cual: usize) {
    let d = datos();
    let q = &consultas()[cual];
    let mut salida = Vec::with_capacity(N);
    b.bench_local(|| {
        d.coleccion.consultar(q, &mut salida);
        salida.len()
    });
}

#[divan::bench]
fn diario_2000(b: divan::Bencher) {
    let d = datos();
    b.bench(|| d.coleccion.diario(None, None).len());
}
