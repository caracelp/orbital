//! Genera una bóveda de prueba para Garden → Medios (082).
//!
//! Uso: `cargo run -p orbital-garden --example generar-medios -- <destino> <obras> [notas comunes]`
//!
//! Crea `raw/` y `wiki/` con `<obras>` obras de los cinco tipos (datos inventados), 50 listas
//! (o menos, si hay pocas obras), portadas sintéticas para tres de cada cuatro obras (PNG de un
//! par de colores, en tres tamaños, generadas aquí: sin imágenes de terceros), una nota común de
//! control y `[notas comunes]` notas comunes más (por defecto, ninguna). Es determinista.
//! Rechaza destinos no vacíos, enlaces simbólicos y todo destino dentro de `~/Documentos`.

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const MEDIOS: [(&str, &str); 5] = [
    ("pelicula", "peliculas"),
    ("serie", "series"),
    ("cancion", "canciones"),
    ("videojuego", "videojuegos"),
    ("libro", "libros"),
];
const PRIMERAS: [&str; 16] = [
    "El jardín",
    "La sombra",
    "Los viajes",
    "La noche",
    "El faro",
    "Las olas",
    "El río",
    "La ciudad",
    "El silencio",
    "La tormenta",
    "El archivo",
    "La isla",
    "El reloj",
    "La máquina",
    "El ñandú",
    "Ábaco",
];
const SEGUNDAS: [&str; 12] = [
    "de cristal",
    "del norte",
    "sin nombre",
    "de los espejos",
    "de papel",
    "del último verano",
    "de humo",
    "de la luna",
    "en llamas",
    "del sur",
    "de invierno",
    "de medianoche",
];
const CREADORES: [&str; 12] = [
    "Ana Ferreyra",
    "Bruno Salas",
    "Carla Núñez",
    "Diego Ortiz",
    "Elena Paz",
    "Félix Ramos",
    "Gala Ibáñez",
    "Hugo Lema",
    "Inés Vidal",
    "Julián Rey",
    "Lucía Sosa",
    "Mateo Quiroga",
];
const GENEROS: [&str; 10] = [
    "terror",
    "drama",
    "comedia",
    "ciencia ficción",
    "misterio",
    "aventura",
    "romance",
    "documental",
    "fantasía",
    "historia",
];
const ESTADOS: [&str; 5] = [
    "pendiente",
    "en-curso",
    "terminada",
    "abandonada",
    "en-pausa",
];

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (Some(dest), Some(n)) = (
        args.first(),
        args.get(1).and_then(|s| s.parse::<usize>().ok()),
    ) else {
        eprintln!("Uso: generar-medios <destino> <obras> [notas comunes]");
        return ExitCode::FAILURE;
    };
    let comunes = args
        .get(2)
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or(0);
    let dest = PathBuf::from(dest);
    if let Ok(m) = fs::symlink_metadata(&dest)
        && m.file_type().is_symlink()
    {
        eprintln!("«{}» es un enlace simbólico.", dest.display());
        return ExitCode::FAILURE;
    }
    if protegida(&dest) {
        eprintln!("Me niego a escribir dentro de una carpeta protegida.");
        return ExitCode::FAILURE;
    }
    if dest.exists()
        && fs::read_dir(&dest)
            .map(|mut d| d.next().is_some())
            .unwrap_or(true)
    {
        eprintln!("«{}» ya existe y no está vacía.", dest.display());
        return ExitCode::FAILURE;
    }
    match generar(&dest, n, comunes) {
        Ok(()) => {
            println!(
                "Bóveda con {n} obras y {comunes} notas comunes creada en {}",
                dest.display()
            );
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("Error: {e}");
            ExitCode::FAILURE
        }
    }
}

fn protegida(dest: &Path) -> bool {
    let abs = if dest.is_absolute() {
        dest.to_path_buf()
    } else {
        std::env::current_dir().unwrap_or_default().join(dest)
    };
    let mut protegidas: Vec<PathBuf> = std::env::var_os("HOME")
        .map(|h| vec![PathBuf::from(h).join("Documentos")])
        .unwrap_or_default();
    if let Some(extra) = std::env::var_os("ORBITAL_BOVEDAS_PROTEGIDAS") {
        protegidas.extend(std::env::split_paths(&extra));
    }
    protegidas.iter().any(|p| abs.starts_with(p))
}

/// Generador congruencial: datos repetibles sin crates.
struct Azar(u64);
impl Azar {
    fn n(&mut self, max: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((self.0 >> 33) as usize) % max.max(1)
    }
}

fn generar(dest: &Path, n: usize, comunes: usize) -> std::io::Result<()> {
    let medios = dest.join("wiki/garden/medios");
    let portadas = medios.join("portadas");
    fs::create_dir_all(dest.join("raw"))?;
    fs::create_dir_all(&portadas)?;
    for (_, carpeta) in MEDIOS {
        fs::create_dir_all(medios.join(carpeta))?;
    }
    fs::write(
        dest.join("wiki/Nota de control.md"),
        "---\ntype: nota\ntitle: Nota de control\n---\n# Nota de control\n\nNo es una obra.\n",
    )?;
    if comunes > 0 {
        fs::create_dir_all(dest.join("wiki/notas"))?;
    }
    for i in 0..comunes {
        fs::write(
            dest.join(format!("wiki/notas/Nota {i:05}.md")),
            format!(
                "---\ntype: nota\ntitle: Nota {i}\ntags: [prueba]\n---\n# Nota {i}\n\nTexto de prueba con [[Nota {:05}]].\n",
                (i * 7 + 3) % comunes.max(1)
            ),
        )?;
    }
    let mut az = Azar(82);
    let mut nombres: Vec<String> = Vec::with_capacity(n);
    for i in 0..n {
        let (medio, carpeta) = MEDIOS[i % 5];
        let titulo = format!(
            "{} {} {}",
            PRIMERAS[az.n(PRIMERAS.len())],
            SEGUNDAS[az.n(SEGUNDAS.len())],
            i + 1
        );
        let anio = 1900 + az.n(126) as u16;
        let mut t = String::with_capacity(600);
        t.push_str("---\ntype: obra\n");
        let _ = writeln!(t, "medio: {medio}\ntitle: {titulo}\nanio: {anio}");
        let _ = writeln!(t, "creador:\n  - {}", CREADORES[az.n(CREADORES.len())]);
        let g1 = GENEROS[az.n(GENEROS.len())];
        let g2 = GENEROS[az.n(GENEROS.len())];
        if g1 == g2 {
            let _ = writeln!(t, "generos: [{g1}]");
        } else {
            let _ = writeln!(t, "generos: [{g1}, {g2}]");
        }
        match medio {
            "pelicula" => {
                let _ = writeln!(t, "duracion: {}", 70 + az.n(110));
            }
            "serie" => {
                let _ = writeln!(
                    t,
                    "temporadas: {}\nepisodios: {}",
                    1 + az.n(8),
                    6 + az.n(80)
                );
            }
            "cancion" => {
                let _ = writeln!(
                    t,
                    "album: Álbum {}\nduracion: \"{}:{:02}\"",
                    az.n(300),
                    2 + az.n(5),
                    az.n(60)
                );
            }
            "videojuego" => {
                let _ = writeln!(t, "plataformas: [PC]\nhoras: {}", az.n(200));
            }
            _ => {
                let _ = writeln!(
                    t,
                    "paginas: {}\neditorial: Editorial {}",
                    80 + az.n(900),
                    az.n(40)
                );
            }
        }
        if i % 4 != 3 {
            let nombre = format!("obra-{i:05}.png");
            let (w, h) = match i % 3 {
                0 => (150, 225),
                1 => (600, 900),
                _ => (1200, 1800),
            };
            let (w, h) = if medio == "cancion" { (w, w) } else { (w, h) };
            let a = [
                (i * 37 % 200) as u8 + 40,
                (i * 91 % 160) as u8 + 30,
                (i * 53 % 180) as u8 + 50,
            ];
            let b = [a[2] / 2, a[0] / 2, a[1] / 2];
            fs::write(portadas.join(&nombre), png_dos_colores(w, h, a, b))?;
            let _ = writeln!(t, "portada: \"[[portadas/{nombre}]]\"");
        }
        let _ = writeln!(t, "estado: {}", ESTADOS[az.n(ESTADOS.len())]);
        if az.n(10) < 8 {
            let m = 1 + az.n(10);
            let _ = writeln!(
                t,
                "puntuacion: {}",
                if m.is_multiple_of(2) {
                    format!("{}", m / 2)
                } else {
                    format!("{}.5", m / 2)
                }
            );
        }
        if az.n(4) == 0 {
            t.push_str("me-gusta: true\n");
        }
        let regs = az.n(3);
        if regs > 0 {
            t.push_str("registros:\n");
            let mut anio_r = 2026 - az.n(3) as u16;
            for _ in 0..regs {
                let _ = writeln!(t, "  - {anio_r}-{:02}-{:02}", 1 + az.n(12), 1 + az.n(28));
                anio_r -= 1 + az.n(2) as u16;
            }
        }
        let _ = writeln!(
            t,
            "agregada: {}-{:02}-{:02}",
            2020 + az.n(7),
            1 + az.n(12),
            1 + az.n(28)
        );
        t.push_str("---\n");
        if az.n(3) == 0 {
            t.push_str("Una reseña breve de prueba.\n");
        }
        let archivo = format!("{titulo} ({anio})");
        fs::write(medios.join(carpeta).join(format!("{archivo}.md")), t)?;
        nombres.push(archivo);
    }
    let listas = dest.join("wiki/garden/listas");
    fs::create_dir_all(&listas)?;
    for l in 0..50.min(n / 5) {
        let numerada = l % 2 == 0;
        let mut t = format!(
            "---\ntype: lista-medios\ntitle: Lista {l}\nnumerada: {numerada}\nagregada: 2026-12-20\n---\nDescripción de la lista {l}.\n\n"
        );
        for k in 0..(5 + az.n(15)) {
            let obra = &nombres[az.n(nombres.len())];
            if numerada {
                let _ = write!(t, "{}. ", k + 1);
            } else {
                t.push_str("- ");
            }
            let _ = writeln!(
                t,
                "[[{obra}]]{}",
                if k % 3 == 0 { " — comentario" } else { "" }
            );
        }
        fs::write(listas.join(format!("Lista {l}.md")), t)?;
    }
    Ok(())
}

// --- PNG mínimo: dos franjas de color, comprimidas con Huffman fijo de deflate ---

fn crc32(datos: &[u8]) -> u32 {
    let mut c = 0xFFFF_FFFFu32;
    for &b in datos {
        c ^= u32::from(b);
        for _ in 0..8 {
            c = if c & 1 != 0 {
                0xEDB8_8320 ^ (c >> 1)
            } else {
                c >> 1
            };
        }
    }
    !c
}

struct Bits {
    out: Vec<u8>,
    acc: u32,
    n: u32,
}
impl Bits {
    fn poner(&mut self, valor: u32, bits: u32) {
        self.acc |= valor << self.n;
        self.n += bits;
        while self.n >= 8 {
            self.out.push(self.acc as u8);
            self.acc >>= 8;
            self.n -= 8;
        }
    }
    /// Un código de Huffman va del bit más significativo al menos.
    fn codigo(&mut self, codigo: u32, bits: u32) {
        let mut r = 0;
        for i in 0..bits {
            r |= ((codigo >> i) & 1) << (bits - 1 - i);
        }
        self.poner(r, bits);
    }
    fn literal(&mut self, l: u8) {
        if l < 144 {
            self.codigo(0x30 + u32::from(l), 8);
        } else {
            self.codigo(0x190 + u32::from(l) - 144, 9);
        }
    }
}

fn png_dos_colores(w: usize, h: usize, a: [u8; 3], b: [u8; 3]) -> Vec<u8> {
    let mut crudo_adler = (1u32, 0u32);
    let mut bits = Bits {
        out: vec![0x78, 0x01],
        acc: 0,
        n: 0,
    };
    bits.poner(1, 1); // último bloque
    bits.poner(1, 2); // Huffman fijo
    let mut adler = |byte: u8| {
        crudo_adler.0 = (crudo_adler.0 + u32::from(byte)) % 65521;
        crudo_adler.1 = (crudo_adler.1 + crudo_adler.0) % 65521;
    };
    for y in 0..h {
        let c = if y < h * 2 / 3 { a } else { b };
        bits.literal(0);
        adler(0);
        for &x in &c {
            bits.literal(x);
        }
        for _ in 0..w {
            for &x in &c {
                adler(x);
            }
        }
        // El resto de la fila: copias de distancia 3.
        let mut resto = (w - 1) * 3;
        while resto > 0 {
            let largo = if resto > 258 && resto - 258 < 3 {
                resto - 3
            } else {
                resto.min(258)
            };
            if largo < 3 {
                for k in 0..largo {
                    bits.literal(c[k % 3]);
                }
                break;
            }
            codigo_largo(&mut bits, largo as u32);
            bits.codigo(2, 5); // distancia 3
            resto -= largo;
        }
    }
    bits.codigo(0, 7); // fin de bloque
    if bits.n > 0 {
        bits.out.push(bits.acc as u8);
    }
    let (s1, s2) = crudo_adler;
    bits.out.extend_from_slice(&((s2 << 16) | s1).to_be_bytes());
    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut trozo = |tipo: &[u8; 4], datos: &[u8]| {
        png.extend_from_slice(&(datos.len() as u32).to_be_bytes());
        let mut c = tipo.to_vec();
        c.extend_from_slice(datos);
        png.extend_from_slice(&c);
        png.extend_from_slice(&crc32(&c).to_be_bytes());
    };
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&(w as u32).to_be_bytes());
    ihdr.extend_from_slice(&(h as u32).to_be_bytes());
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
    trozo(b"IHDR", &ihdr);
    trozo(b"IDAT", &bits.out);
    trozo(b"IEND", &[]);
    png
}

/// Código de largo de deflate (3..=258) con sus bits extra.
fn codigo_largo(bits: &mut Bits, largo: u32) {
    const BASES: [(u32, u32); 29] = [
        (3, 0),
        (4, 0),
        (5, 0),
        (6, 0),
        (7, 0),
        (8, 0),
        (9, 0),
        (10, 0),
        (11, 1),
        (13, 1),
        (15, 1),
        (17, 1),
        (19, 2),
        (23, 2),
        (27, 2),
        (31, 2),
        (35, 3),
        (43, 3),
        (51, 3),
        (59, 3),
        (67, 4),
        (83, 4),
        (99, 4),
        (115, 4),
        (131, 5),
        (163, 5),
        (195, 5),
        (227, 5),
        (258, 0),
    ];
    let i = if largo == 258 {
        28
    } else {
        BASES
            .iter()
            .rposition(|(b, _)| *b <= largo)
            .unwrap_or(0)
            .min(27)
    };
    let simbolo = 257 + i as u32;
    if simbolo < 280 {
        bits.codigo(simbolo - 256, 7);
    } else {
        bits.codigo(0xC0 + simbolo - 280, 8);
    }
    let (base, extra) = BASES[i];
    if extra > 0 {
        bits.poner(largo - base, extra);
    }
}
