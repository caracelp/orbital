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
            let pb =
                Pixbuf::from_file(origen).map_err(|e| format!("No se pudo leer la imagen: {e}"))?;
            let pb = pb.apply_embedded_orientation().unwrap_or(pb);
            // La orientación puede haber girado la imagen: se respeta su proporción final.
            let (w, h) = if (pb.width() > pb.height()) == (ancho > alto) {
                (ancho, alto)
            } else {
                (alto, ancho)
            };
            let pb = pb
                .scale_simple(w, h, gtk::gdk_pixbuf::InterpType::Hyper)
                .ok_or("No se pudo reducir la imagen")?;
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

/// Elige una imagen y la copia como portada. `None` si se canceló; `Err` con el motivo.
pub async fn elegir_y_copiar(
    ventana: &gtk::Window,
    vault: std::sync::Arc<Vault>,
    titulo: String,
    anio: Option<u16>,
) -> Option<Result<RelPath, String>> {
    let origen = elegir(ventana).await?;
    Some(
        gio::spawn_blocking(move || copiar(&vault, &origen, &titulo, anio))
            .await
            .unwrap_or_else(|_| Err("Falló la copia de la portada".to_owned())),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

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
