//! Caché de vectores del modelo (080, R5): `vectores.bin` en
//! `$XDG_CACHE_HOME/orbital/conexiones/<xxh3 de la raíz de la bóveda>/`.
//!
//! ```text
//! "ORBCONX1" | largo del id del modelo (u32 LE) | id | cantidad (u32 LE)
//! registros: huella (u64 LE) | vector (256 × i8)
//! ```
//!
//! Es un dato derivado: si la cabecera no coincide o el archivo está corrupto, se descarta entero.

use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};

use crate::modelo::{DIM, Vector};

const MAGIA: &[u8; 8] = b"ORBCONX1";
const REGISTRO: usize = 8 + DIM;

/// Carpeta de la caché de una bóveda.
pub fn carpeta(cache_home: &Path, raiz_boveda: &Path) -> PathBuf {
    let h = xxhash_rust::xxh3::xxh3_64(raiz_boveda.as_os_str().as_encoded_bytes());
    cache_home
        .join("orbital")
        .join("conexiones")
        .join(format!("{h:016x}"))
}

/// Los vectores guardados para `id_modelo`, por huella. Vacío si no hay archivo o no sirve.
pub fn leer(archivo: &Path, id_modelo: &str) -> HashMap<u64, Vector> {
    std::fs::read(archivo)
        .ok()
        .and_then(|b| decodificar(&b, id_modelo))
        .unwrap_or_default()
}

fn decodificar(b: &[u8], id_modelo: &str) -> Option<HashMap<u64, Vector>> {
    if b.get(..8)? != MAGIA {
        return None;
    }
    let largo = u32::from_le_bytes(b.get(8..12)?.try_into().ok()?) as usize;
    if b.get(12..12 + largo)? != id_modelo.as_bytes() {
        return None;
    }
    let i = 12 + largo;
    let n = u32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?) as usize;
    let datos = b.get(i + 4..)?;
    if datos.len() != n.checked_mul(REGISTRO)? {
        return None;
    }
    let mut out = HashMap::with_capacity(n);
    for r in datos.as_chunks::<REGISTRO>().0 {
        let huella = u64::from_le_bytes(r[..8].try_into().ok()?);
        let mut v = [0i8; DIM];
        for (v, &x) in v.iter_mut().zip(&r[8..]) {
            *v = x as i8;
        }
        out.insert(huella, v);
    }
    Some(out)
}

/// Escribe los vectores de forma atómica (archivo temporal y renombrado).
pub fn escribir<'a>(
    archivo: &Path,
    id_modelo: &str,
    vectores: impl ExactSizeIterator<Item = (u64, &'a Vector)>,
) -> io::Result<()> {
    let n = vectores.len();
    let mut b = Vec::with_capacity(16 + id_modelo.len() + n * REGISTRO);
    b.extend_from_slice(MAGIA);
    b.extend_from_slice(&(id_modelo.len() as u32).to_le_bytes());
    b.extend_from_slice(id_modelo.as_bytes());
    b.extend_from_slice(&(n as u32).to_le_bytes());
    for (huella, v) in vectores {
        b.extend_from_slice(&huella.to_le_bytes());
        b.extend(v.iter().map(|&x| x as u8));
    }
    if let Some(dir) = archivo.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = archivo.with_extension("bin.tmp");
    std::fs::write(&tmp, &b)?;
    std::fs::rename(&tmp, archivo)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(nombre: &str) -> PathBuf {
        let d =
            std::env::temp_dir().join(format!("orbital-080-cache-{nombre}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d.join("vectores.bin")
    }

    #[test]
    fn ida_y_vuelta_y_otro_modelo() {
        let a = tmp("ida");
        let v1 = [3i8; DIM];
        let mut v2 = [0i8; DIM];
        v2[0] = -127;
        escribir(&a, "m@1", [(1u64, &v1), (u64::MAX, &v2)].into_iter()).unwrap();
        let l = leer(&a, "m@1");
        assert_eq!(l.len(), 2);
        assert_eq!(l[&1], v1);
        assert_eq!(l[&u64::MAX], v2);
        // Otro modelo: no sirve.
        assert!(leer(&a, "m@2").is_empty());
        let _ = std::fs::remove_dir_all(a.parent().unwrap());
    }

    #[test]
    fn corrupto_se_descarta() {
        let a = tmp("corrupto");
        let v = [1i8; DIM];
        escribir(&a, "m@1", [(7u64, &v)].into_iter()).unwrap();
        let bien = std::fs::read(&a).unwrap();
        // Truncado.
        std::fs::write(&a, &bien[..bien.len() - 1]).unwrap();
        assert!(leer(&a, "m@1").is_empty());
        // Cantidad que no coincide.
        let mut mal = bien.clone();
        let i = 12 + 3;
        mal[i] = 9;
        std::fs::write(&a, &mal).unwrap();
        assert!(leer(&a, "m@1").is_empty());
        // Otra cabecera, o nada.
        std::fs::write(&a, b"basura").unwrap();
        assert!(leer(&a, "m@1").is_empty());
        assert!(leer(&a.with_extension("no"), "m@1").is_empty());
        let _ = std::fs::remove_dir_all(a.parent().unwrap());
    }

    #[test]
    fn carpeta_por_boveda() {
        let c = Path::new("/c");
        assert_ne!(
            carpeta(c, Path::new("/a/Bóveda")),
            carpeta(c, Path::new("/a/Otra"))
        );
        assert!(carpeta(c, Path::new("/x")).starts_with("/c/orbital/conexiones"));
    }
}
