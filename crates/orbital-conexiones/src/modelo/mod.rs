//! Modelo de significado opcional (080, US5): `blink-multilingual-64M-int8`, embeddings
//! estáticos de 250 000 × 256 `i8`. El vector de un texto es la media de las filas de sus tokens
//! (sin `[UNK]`), normalizada a L2 y guardada en `i8`.
//!
//! En disco (`$XDG_DATA_HOME/orbital/modelos/<CARPETA>/`): `tabla.i8` (la tabla tal cual, 64 MB),
//! `vocab.bin` (ver [`vocab`]) y `version` (con [`ID`]). [`preparar`] los escribe a partir de los
//! archivos descargados.

mod unicode;
pub mod vocab;
pub mod wordpiece;

use std::io;
use std::path::Path;

pub use wordpiece::Tokenizador;

/// Identidad del modelo: cambiarla invalida la caché de vectores.
pub const ID: &str = "blink-multilingual-64M-int8@be9afd08";
/// Carpeta del modelo dentro de `$XDG_DATA_HOME/orbital/modelos/`.
pub const CARPETA: &str = "blink-multilingual-64M-int8";
pub const DIM: usize = 256;
pub const FILAS: usize = 250_000;

/// Vector de una unidad, normalizado y cuantizado.
pub type Vector = [i8; DIM];

fn invalido(msg: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg.into())
}

/// La tabla de `model.safetensors`: comprueba que tenga un único tensor `embeddings` `I8` de
/// 250 000 × 256 y devuelve sus bytes.
pub fn tabla_de_safetensors(bytes: &[u8]) -> io::Result<&[u8]> {
    let n = bytes
        .get(..8)
        .map(|b| u64::from_le_bytes(b.try_into().unwrap_or([0; 8])) as usize)
        .ok_or_else(|| invalido("safetensors truncado"))?;
    let cabecera = bytes
        .get(8..8 + n)
        .ok_or_else(|| invalido("safetensors truncado"))?;
    let j: serde_json::Value =
        serde_json::from_slice(cabecera).map_err(|e| invalido(e.to_string()))?;
    let e = &j["embeddings"];
    let forma_ok = e["dtype"] == "I8" && e["shape"] == serde_json::json!([FILAS, DIM]);
    let (Some(a), Some(z)) = (e["data_offsets"][0].as_u64(), e["data_offsets"][1].as_u64()) else {
        return Err(invalido("safetensors sin embeddings"));
    };
    let (a, z) = (8 + n + a as usize, 8 + n + z as usize);
    if !forma_ok || z - a != FILAS * DIM {
        return Err(invalido("tabla con otra forma"));
    }
    bytes
        .get(a..z)
        .ok_or_else(|| invalido("safetensors truncado"))
}

/// Escribe `tabla.i8`, `vocab.bin` y `version` en `destino` a partir de `model.safetensors` y
/// `tokenizer.json` (ya verificados).
pub fn preparar(safetensors: &[u8], tokenizer_json: &[u8], destino: &Path) -> io::Result<()> {
    let tabla = tabla_de_safetensors(safetensors)?;
    let vocab = vocab::convertir(tokenizer_json)?;
    std::fs::create_dir_all(destino)?;
    std::fs::write(destino.join("tabla.i8"), tabla)?;
    std::fs::write(destino.join("vocab.bin"), vocab)?;
    // `version` al final: sin él, la carpeta no cuenta como presente.
    std::fs::write(destino.join("version"), ID)
}

/// El modelo está bajado y preparado en `dir`.
pub fn presente(dir: &Path) -> bool {
    std::fs::read_to_string(dir.join("version")).is_ok_and(|v| v.trim() == ID)
}

pub struct Modelo {
    tok: Tokenizador,
    /// Bytes de `i8` tal como están en el archivo.
    tabla: Vec<u8>,
}

impl Modelo {
    /// Carga el modelo preparado en `dir` (unos 70 MB en memoria).
    pub fn cargar(dir: &Path) -> io::Result<Self> {
        if !presente(dir) {
            return Err(io::Error::new(io::ErrorKind::NotFound, "modelo ausente"));
        }
        let tok = vocab::cargar(&std::fs::read(dir.join("vocab.bin"))?)?;
        let tabla = std::fs::read(dir.join("tabla.i8"))?;
        if tabla.len() != FILAS * DIM {
            return Err(invalido("tabla.i8 con otro tamaño"));
        }
        Ok(Self { tok, tabla })
    }

    /// Modelo armado en memoria (pruebas).
    #[cfg(test)]
    pub fn de_partes(tok: Tokenizador, tabla: Vec<i8>) -> Self {
        Self {
            tok,
            tabla: tabla.into_iter().map(|x| x as u8).collect(),
        }
    }

    /// El vector de `texto` en `f32`, normalizado; `None` si no tiene ningún token conocido.
    pub fn codificar_f32(&self, texto: &str) -> Option<[f32; DIM]> {
        let mut ids = Vec::new();
        self.tok.ids(texto, &mut ids);
        let unk = self.tok.unk();
        let mut suma = [0i32; DIM];
        let mut n = 0u32;
        for id in ids {
            let id = id as usize;
            if id as u32 == unk {
                continue;
            }
            let Some(fila) = self.tabla.get(id * DIM..(id + 1) * DIM) else {
                continue;
            };
            for (s, &x) in suma.iter_mut().zip(fila) {
                *s += i32::from(x as i8);
            }
            n += 1;
        }
        if n == 0 {
            return None;
        }
        // La media y la normalización: dividir por `n` no cambia la dirección.
        let mut v = [0f32; DIM];
        for (v, &s) in v.iter_mut().zip(&suma) {
            *v = s as f32;
        }
        let norma = v.iter().map(|x| x * x).sum::<f32>().sqrt();
        if norma == 0.0 {
            return None;
        }
        for x in &mut v {
            *x /= norma;
        }
        Some(v)
    }

    /// El vector de `texto`, cuantizado a `i8`.
    pub fn codificar(&self, texto: &str) -> Option<Vector> {
        let v = self.codificar_f32(texto)?;
        let mut q = [0i8; DIM];
        for (q, x) in q.iter_mut().zip(v) {
            *q = (x * 127.0).round().clamp(-127.0, 127.0) as i8;
        }
        Some(q)
    }
}

/// Coseno entre dos vectores cuantizados.
pub fn coseno(a: &Vector, b: &Vector) -> f32 {
    let (mut ab, mut aa, mut bb) = (0i32, 0i32, 0i32);
    for (&x, &y) in a.iter().zip(b) {
        let (x, y) = (i32::from(x), i32::from(y));
        ab += x * y;
        aa += x * x;
        bb += y * y;
    }
    if aa == 0 || bb == 0 {
        return 0.0;
    }
    ab as f32 / ((aa as f32).sqrt() * (bb as f32).sqrt())
}

#[cfg(test)]
mod tests {
    use super::wordpiece::Clase;
    use super::*;

    fn modelo() -> Modelo {
        let tok = Tokenizador::new(
            [
                ("[UNK]", 1, Clase::Agregado),
                ("perro", 2, Clase::Inicio),
                ("can", 3, Clase::Inicio),
                ("sopa", 4, Clase::Inicio),
            ],
            1,
        );
        let mut tabla = vec![0i8; 5 * DIM];
        tabla[2 * DIM] = 100; // perro: eje 0
        tabla[3 * DIM] = 90; // can: casi igual a perro
        tabla[3 * DIM + 1] = 10;
        tabla[4 * DIM + 2] = 100; // sopa: otro eje
        Modelo::de_partes(tok, tabla)
    }

    #[test]
    fn codifica_media_sin_unk() {
        let m = modelo();
        assert!(m.codificar("xyz qq").is_none(), "solo [UNK]");
        let perro = m.codificar("perro desconocida").unwrap();
        assert_eq!(perro[0], 127);
        let can = m.codificar("can").unwrap();
        let sopa = m.codificar("sopa").unwrap();
        assert!(coseno(&perro, &can) > 0.99);
        assert!(coseno(&perro, &sopa).abs() < 0.01);
        // La media de dos tokens queda entre los dos.
        let mezcla = m.codificar("perro sopa").unwrap();
        assert!((coseno(&mezcla, &perro) - std::f32::consts::FRAC_1_SQRT_2).abs() < 0.01);
    }

    #[test]
    fn safetensors_con_otra_forma_se_rechaza() {
        let cab = br#"{"embeddings":{"dtype":"F32","shape":[2,2],"data_offsets":[0,16]}}"#;
        let mut b = (cab.len() as u64).to_le_bytes().to_vec();
        b.extend_from_slice(cab);
        b.extend_from_slice(&[0; 16]);
        assert!(tabla_de_safetensors(&b).is_err());
        assert!(tabla_de_safetensors(&b[..4]).is_err());
    }
}
