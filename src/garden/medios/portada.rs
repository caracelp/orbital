//! Portadas (082, research R7 y contrato §3): se eligen con el selector de archivos del sistema
//! y se copian a `<garden.medios>/portadas/`, reducidas a 900 px en el lado mayor si son más
//! grandes (o pesan más de 300 KB), sin tocar el original. Todo fuera del hilo de GTK.

use std::path::{Path, PathBuf};

use gtk::{gio, prelude::*};
use orbital_vault::{RelPath, Vault};

/// Lado mayor de una portada copiada.
pub const LADO: i32 = 900;
/// Peso por encima del cual se reduce aunque mida menos.
pub const PESO: u64 = 300 * 1024;

/// Abre el selector de archivos (PNG, JPEG y WebP).
pub async fn elegir(ventana: &gtk::Window) -> Option<PathBuf> {
    let filtro = gtk::FileFilter::new();
    filtro.set_name(Some("Imágenes (PNG, JPEG, WebP)"));
    for m in ["image/png", "image/jpeg", "image/webp"] {
        filtro.add_mime_type(m);
    }
    for p in ["*.png", "*.jpg", "*.jpeg", "*.webp"] {
        filtro.add_pattern(p);
    }
    let filtros = gio::ListStore::new::<gtk::FileFilter>();
    filtros.append(&filtro);
    let d = gtk::FileDialog::builder()
        .title("Elegir la portada")
        .modal(true)
        .filters(&filtros)
        .default_filter(&filtro)
        .build();
    d.open_future(Some(ventana)).await.ok()?.path()
}

/// Lo que hay que hacer con una imagen: copiarla tal cual o reducirla.
#[derive(Debug, PartialEq, Eq)]
pub enum Plan {
    Copiar,
    Reducir { ancho: i32, alto: i32 },
}

/// La regla del contrato §3.
pub fn plan(ancho: i32, alto: i32, peso: u64) -> Plan {
    let mayor = ancho.max(alto);
    if mayor <= LADO && peso <= PESO {
        return Plan::Copiar;
    }
    if mayor <= LADO {
        // Chica pero pesada: se vuelve a guardar al mismo tamaño.
        return Plan::Reducir { ancho, alto };
    }
    let escala = f64::from(LADO) / f64::from(mayor);
    Plan::Reducir {
        ancho: ((f64::from(ancho) * escala).round() as i32).max(1),
        alto: ((f64::from(alto) * escala).round() as i32).max(1),
    }
}

/// Copia (o reduce y guarda) `origen` como portada de la obra. Devuelve la ruta en la bóveda.
/// Para otro hilo.
pub fn copiar(
    vault: &Vault,
    origen: &Path,
    titulo: &str,
    anio: Option<u16>,
) -> Result<RelPath, String> {
    use gtk::gdk_pixbuf::Pixbuf;
    let peso = std::fs::metadata(origen)
        .map_err(|e| format!("No se pudo leer la imagen: {e}"))?
        .len();
    let (ancho, alto) = crate::imagenes::medida_de_archivo(origen)
        .or_else(|| Pixbuf::file_info(origen).map(|(_, w, h)| (w, h)))
        .ok_or_else(|| {
            "No se reconoce la imagen (¿falta el cargador de WebP del sistema?)".to_owned()
        })?;
    let ext_origen = origen
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_else(|| "jpg".to_owned());
    let (bytes, ext) = match plan(ancho, alto, peso) {
        Plan::Copiar => (
            std::fs::read(origen).map_err(|e| format!("No se pudo leer la imagen: {e}"))?,
            if ext_origen == "jpeg" {
                "jpg".to_owned()
            } else {
                ext_origen
            },
        ),
        Plan::Reducir { ancho, alto } => {
            // Se decodifica ya achicada (el cargador de JPEG escala al leer): una foto de
            // 4000×6000 no pasa por 96 MB de píxeles enteros.
            let lado = ancho.max(alto);
            let pb = Pixbuf::from_file_at_scale(origen, lado, lado, true)
                .map_err(|e| format!("No se pudo leer la imagen: {e}"))?;
            let pb = pb.apply_embedded_orientation().unwrap_or(pb);
            // La orientación puede haber girado la imagen: se respeta su proporción final.
            let (w, h) = if (pb.width() > pb.height()) == (ancho > alto) {
                (ancho, alto)
            } else {
                (alto, ancho)
            };
            let pb = if (pb.width(), pb.height()) == (w, h) {
                pb
            } else {
                pb.scale_simple(w, h, gtk::gdk_pixbuf::InterpType::Hyper)
                    .ok_or("No se pudo reducir la imagen")?
            };
            if pb.has_alpha() {
                (
                    pb.save_to_bufferv("png", &[("compression", "9")])
                        .map_err(|e| e.to_string())?,
                    "png".to_owned(),
                )
            } else {
                (
                    pb.save_to_bufferv("jpeg", &[("quality", "85")])
                        .map_err(|e| e.to_string())?,
                    "jpg".to_owned(),
                )
            }
        }
    };
    let carpeta = orbital_garden::escribir::carpeta_portadas(vault.config().carpeta_medios())
        .ok_or("La carpeta de medios no es válida")?;
    let dir = carpeta.to_path(vault.root());
    let nombre =
        orbital_garden::escribir::nombre_portada(titulo, anio, &ext, |n| dir.join(n).exists());
    let rel = carpeta.join(&nombre).map_err(|e| e.to_string())?;
    let ctx = crate::write_ctx::now(Some(vault.config()));
    orbital_vault::write::safe_write(vault.root(), &rel, &bytes, None, &ctx)
        .map_err(|e| e.to_string())?;
    Ok(rel)
}

/// [`copiar`] en otro hilo (una foto de 4000×6000 tarda unos cientos de milisegundos).
pub async fn copiar_en_hilo(
    vault: std::sync::Arc<Vault>,
    origen: PathBuf,
    titulo: String,
    anio: Option<u16>,
) -> Result<RelPath, String> {
    gio::spawn_blocking(move || copiar(&vault, &origen, &titulo, anio))
        .await
        .unwrap_or_else(|_| Err("Falló la copia de la portada".to_owned()))
}

/// Una foto de prueba de `w`×`h` en JPEG (ruido suave, como una foto: no se comprime a casi
/// nada). Para SC-005.
#[cfg(test)]
pub fn foto_de_prueba(ruta: &Path, w: usize, h: usize) {
    use gtk::gdk_pixbuf::{Colorspace, Pixbuf};
    let mut px = vec![0u8; w * h * 3];
    let mut x = 0x2545_f491_u32;
    for (k, p) in px.iter_mut().enumerate() {
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        let fila = (k / (w * 3)) as u32;
        *p = ((fila / 23 + (k as u32 % (w as u32 * 3)) / 37) as u8).wrapping_add((x >> 28) as u8);
    }
    let pb = Pixbuf::from_bytes(
        &gtk::glib::Bytes::from_owned(px),
        Colorspace::Rgb,
        false,
        8,
        w as i32,
        h as i32,
        (w * 3) as i32,
    );
    pb.savev(ruta, "jpeg", &[("quality", "92")]).unwrap();
}

#[cfg(test)]
mod tests {
    use super::*;

    /// SC-005: una foto de 4000×6000 se copia reducida a 600×900 y pesa menos de 300 KB. La
    /// copia corre fuera del hilo de GTK (`copiar_en_hilo`); aquí se mide cuánto tarda. Que la
    /// interfaz no se trabe lo mide la prueba GTK `garden_portada_grande_no_traba`.
    #[test]
    #[ignore = "lento: arma y codifica una imagen de 24 Mpx"]
    fn portada_de_4000_por_6000() {
        use gtk::gdk_pixbuf::Pixbuf;
        let dir = std::env::temp_dir().join(format!("orbital-082-sc005-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("wiki")).unwrap();
        std::fs::create_dir_all(dir.join("raw")).unwrap();
        let origen = dir.join("foto.jpg");
        foto_de_prueba(&origen, 4000, 6000);
        let peso_origen = std::fs::metadata(&origen).unwrap().len();
        let vault = orbital_vault::open(&dir).unwrap();
        let t = std::time::Instant::now();
        let rel = copiar(&vault, &origen, "Una foto grande", Some(2026)).unwrap();
        let tiempo = t.elapsed();
        let copia = rel.to_path(&dir);
        let peso = std::fs::metadata(&copia).unwrap().len();
        let (_, cw, ch) = Pixbuf::file_info(&copia).unwrap();
        eprintln!(
            "SC-005: {} KiB → {} KiB, {cw}×{ch}, {tiempo:?}",
            peso_origen / 1024,
            peso / 1024
        );
        assert_eq!((cw, ch), (600, 900));
        assert!(peso < PESO, "{peso} bytes");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Mediciones (no corre en `cargo test`): reemplaza las portadas sintéticas de una bóveda
    /// generada por `generar-medios` con portadas importadas por [`copiar`], el mismo camino
    /// que la ficha, desde las fotos de `ORBITAL_FUENTES` (se usan en rueda).
    /// `ORBITAL_IMPORTAR=<bóveda> ORBITAL_FUENTES=<carpeta> cargo test importar_portadas -- --ignored`
    #[test]
    #[ignore]
    fn importar_portadas() {
        let (Some(raiz), Some(fuentes)) = (
            std::env::var_os("ORBITAL_IMPORTAR"),
            std::env::var_os("ORBITAL_FUENTES"),
        ) else {
            return;
        };
        let vault = orbital_vault::open(Path::new(&raiz)).expect("bóveda");
        let mut fotos: Vec<PathBuf> = std::fs::read_dir(&fuentes)
            .expect("fuentes")
            .flatten()
            .map(|e| e.path())
            .collect();
        fotos.sort();
        let dir = Path::new(&raiz).join("wiki/garden/medios");
        let portadas = dir.join("portadas");
        let mut n = 0;
        let mut notas: Vec<PathBuf> = std::fs::read_dir(&dir)
            .expect("medios")
            .flatten()
            .filter(|e| e.path() != portadas)
            .flat_map(|e| std::fs::read_dir(e.path()).into_iter().flatten().flatten())
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|e| e == "md"))
            .collect();
        notas.sort();
        let inicio = std::time::Instant::now();
        for nota in notas {
            let texto = std::fs::read_to_string(&nota).unwrap();
            let Some(i) = texto.find("[[portadas/obra-") else {
                continue;
            };
            let fin = i + texto[i..].find("]]").unwrap();
            let vieja = &texto[i + 2..fin];
            let titulo = nota.file_stem().unwrap().to_string_lossy().into_owned();
            let rel = copiar(&vault, &fotos[n % fotos.len()], &titulo, None).expect("copia");
            let nueva = &rel.as_str()[rel.as_str().find("portadas/").unwrap()..];
            let _ = std::fs::remove_file(dir.join(vieja));
            std::fs::write(&nota, texto.replace(vieja, nueva)).unwrap();
            n += 1;
        }
        let pesos: u64 = std::fs::read_dir(&portadas)
            .unwrap()
            .flatten()
            .map(|e| e.metadata().unwrap().len())
            .sum();
        eprintln!(
            "{n} portadas importadas en {:?}; {} KiB en total",
            inicio.elapsed(),
            pesos / 1024
        );
    }

    #[test]
    fn regla_del_contrato() {
        assert_eq!(plan(600, 900, 100_000), Plan::Copiar);
        assert_eq!(
            plan(4000, 6000, 5_000_000),
            Plan::Reducir {
                ancho: 600,
                alto: 900
            }
        );
        assert_eq!(
            plan(1200, 800, 100_000),
            Plan::Reducir {
                ancho: 900,
                alto: 600
            }
        );
        assert_eq!(
            plan(800, 800, 400_000),
            Plan::Reducir {
                ancho: 800,
                alto: 800
            }
        );
    }
}
