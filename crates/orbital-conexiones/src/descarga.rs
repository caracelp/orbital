//! Descarga del modelo de significado (080, R6). Solo se llama cuando la usuaria lo activa en
//! Preferencias: es la única conexión de red de Conexiones. Pide tres archivos públicos de una
//! revisión fija de Hugging Face, sin sesión ni cookies, y no envía nada de la bóveda.
//!
//! Baja a `<destino>.parcial`, verifica el largo y el SHA-256 de cada archivo, prepara el modelo
//! en `<destino>.nuevo` y recién entonces lo pone en `<destino>`. Si se cancela o falla, borra
//! todo lo que haya escrito.
//!
//! Bloquea: la sesión de `soup` se crea y se usa en el hilo que llama.

use std::io::Write;
use std::path::{Path, PathBuf};

use gio::prelude::*;
use sha2::{Digest, Sha256};
use soup::prelude::*;

const REPO: &str = "minishlab/blink-multilingual-64M-int8";
const REVISION: &str = "be9afd08023ccaee679d5a8039c05dc16e3c6d38";

/// Un archivo del modelo con su largo y su SHA-256 conocidos.
pub struct Archivo {
    pub nombre: &'static str,
    pub largo: u64,
    pub sha256: &'static str,
}

pub const ARCHIVOS: [Archivo; 3] = [
    Archivo {
        nombre: "config.json",
        largo: 86,
        sha256: "829feadfefd9a20c0b23995cbc0d946b49c9b52f055580576d9f305facc55280",
    },
    Archivo {
        nombre: "tokenizer.json",
        largo: 11_647_800,
        sha256: "ef35c27d219591f17dede1e0c14f4c5b9ccf5240faad4b1bb24bcbf51470b97d",
    },
    Archivo {
        nombre: "model.safetensors",
        largo: 64_000_088,
        sha256: "728507cfe6788644c6186c18d883c3804468cd14fa317d938a596c12b34df88d",
    },
];

/// Bytes a bajar en total.
pub fn total() -> u64 {
    ARCHIVOS.iter().map(|a| a.largo).sum()
}

pub fn url(nombre: &str) -> String {
    format!("https://huggingface.co/{REPO}/resolve/{REVISION}/{nombre}")
}

#[derive(Debug)]
pub enum Error {
    Cancelada,
    SinRed(String),
    Servidor(u16),
    /// El archivo bajado no es el esperado (largo o SHA-256).
    Verificacion(&'static str),
    Local(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Cancelada => write!(f, "Descarga cancelada"),
            Error::SinRed(e) => write!(f, "No se pudo conectar: {e}"),
            Error::Servidor(c) => write!(f, "El servidor respondió {c}"),
            Error::Verificacion(n) => write!(f, "{n} no coincide con el esperado"),
            Error::Local(e) => write!(f, "No se pudo guardar el modelo: {e}"),
        }
    }
}

fn local(e: impl std::fmt::Display) -> Error {
    Error::Local(e.to_string())
}

/// Comprueba el largo y el SHA-256 de un archivo ya bajado.
pub fn verificar(a: &Archivo, largo: u64, sha: &[u8]) -> Result<(), Error> {
    let hex: String = sha.iter().map(|b| format!("{b:02x}")).collect();
    if largo == a.largo && hex == a.sha256 {
        Ok(())
    } else {
        Err(Error::Verificacion(a.nombre))
    }
}

fn hermana(destino: &Path, ext: &str) -> PathBuf {
    let mut s = destino.as_os_str().to_owned();
    s.push(ext);
    PathBuf::from(s)
}

/// Baja, verifica y prepara el modelo en `destino`. `avance(bytes, total)`; `cancelar` corta en
/// cualquier momento.
pub fn descargar(
    destino: &Path,
    avance: &mut dyn FnMut(u64, u64),
    cancelar: &gio::Cancellable,
) -> Result<(), Error> {
    let parcial = hermana(destino, ".parcial");
    let nuevo = hermana(destino, ".nuevo");
    let r = descargar_en(destino, &parcial, &nuevo, avance, cancelar);
    let _ = std::fs::remove_dir_all(&parcial);
    if r.is_err() {
        let _ = std::fs::remove_dir_all(&nuevo);
    }
    r
}

fn descargar_en(
    destino: &Path,
    parcial: &Path,
    nuevo: &Path,
    avance: &mut dyn FnMut(u64, u64),
    cancelar: &gio::Cancellable,
) -> Result<(), Error> {
    let _ = std::fs::remove_dir_all(parcial);
    let _ = std::fs::remove_dir_all(nuevo);
    std::fs::create_dir_all(parcial).map_err(local)?;
    let sesion = soup::Session::new();
    sesion.set_timeout(60);
    sesion.set_idle_timeout(60);
    sesion.set_user_agent(concat!("Orbital/", env!("CARGO_PKG_VERSION")));
    let total = total();
    let mut hecho = 0u64;
    let mut buf = vec![0u8; 256 * 1024];
    for a in &ARCHIVOS {
        let msg =
            soup::Message::new("GET", &url(a.nombre)).map_err(|e| Error::SinRed(e.to_string()))?;
        let flujo = sesion.send(&msg, Some(cancelar)).map_err(|e| {
            if cancelar.is_cancelled() {
                Error::Cancelada
            } else {
                Error::SinRed(e.message().to_owned())
            }
        })?;
        let estado = msg.status_code();
        if estado != 200 {
            let _ = flujo.close(gio::Cancellable::NONE);
            return Err(Error::Servidor(estado as u16));
        }
        let mut f = std::fs::File::create(parcial.join(a.nombre)).map_err(local)?;
        let mut sha = Sha256::new();
        let mut largo = 0u64;
        loop {
            let n = flujo.read(&mut buf, Some(cancelar)).map_err(|e| {
                if cancelar.is_cancelled() {
                    Error::Cancelada
                } else {
                    Error::SinRed(e.message().to_owned())
                }
            })?;
            if n == 0 {
                break;
            }
            largo += n as u64;
            if largo > a.largo {
                let _ = flujo.close(gio::Cancellable::NONE);
                return Err(Error::Verificacion(a.nombre));
            }
            sha.update(&buf[..n]);
            f.write_all(&buf[..n]).map_err(local)?;
            hecho += n as u64;
            avance(hecho, total);
        }
        let _ = flujo.close(gio::Cancellable::NONE);
        verificar(a, largo, &sha.finalize())?;
    }
    if cancelar.is_cancelled() {
        return Err(Error::Cancelada);
    }
    let leer = |n: &str| std::fs::read(parcial.join(n)).map_err(local);
    crate::modelo::preparar(&leer("model.safetensors")?, &leer("tokenizer.json")?, nuevo)
        .map_err(local)?;
    if destino.exists() {
        std::fs::remove_dir_all(destino).map_err(local)?;
    }
    std::fs::rename(nuevo, destino).map_err(local)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls_de_la_revision_fija() {
        assert_eq!(
            url("config.json"),
            "https://huggingface.co/minishlab/blink-multilingual-64M-int8/resolve/\
             be9afd08023ccaee679d5a8039c05dc16e3c6d38/config.json"
        );
        assert_eq!(total(), 86 + 11_647_800 + 64_000_088);
    }

    #[test]
    fn verifica_largo_y_sha() {
        let a = Archivo {
            nombre: "x",
            largo: 3,
            sha256: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
        };
        let sha = Sha256::digest(b"abc");
        assert!(verificar(&a, 3, &sha).is_ok());
        assert!(verificar(&a, 4, &sha).is_err());
        assert!(verificar(&a, 3, &Sha256::digest(b"abd")).is_err());
    }

    /// Baja el modelo de verdad (red) a una carpeta temporal y lo carga.
    #[test]
    #[ignore = "usa la red"]
    fn descarga_real() {
        let d = std::env::temp_dir().join(format!("orbital-080-descarga-{}", std::process::id()));
        let destino = d.join(crate::modelo::CARPETA);
        let mut ultimo = 0;
        descargar(
            &destino,
            &mut |h, t| {
                assert!(h <= t);
                ultimo = h;
            },
            &gio::Cancellable::new(),
        )
        .unwrap();
        assert_eq!(ultimo, total());
        assert!(crate::modelo::presente(&destino));
        assert!(!hermana(&destino, ".parcial").exists());
        let m = crate::modelo::Modelo::cargar(&destino).unwrap();
        assert!(m.codificar("un perro que ladra").is_some());
        // Cancelada desde el principio: no queda nada nuevo.
        let otro = d.join("otro");
        let c = gio::Cancellable::new();
        c.cancel();
        assert!(matches!(
            descargar(&otro, &mut |_, _| {}, &c),
            Err(Error::Cancelada)
        ));
        assert!(!otro.exists() && !hermana(&otro, ".parcial").exists());
        let _ = std::fs::remove_dir_all(&d);
    }
}
