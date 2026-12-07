//! GIF del visor: decodificación en un hilo propio y como máximo un cuadro pendiente.
use gtk::prelude::*;
use gtk::{gdk, glib};
use std::path::PathBuf;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::time::{Duration, SystemTime};

pub(super) struct Animacion {
    detener: Arc<AtomicBool>,
    tarea: glib::JoinHandle<()>,
    hilo: std::thread::Thread,
}

impl Animacion {
    pub(super) fn nueva(path: PathBuf, pic: &gtk::Picture) -> Self {
        let detener = Arc::new(AtomicBool::new(false));
        let cancelado = detener.clone();
        let (mut tx, mut rx) = futures_channel::mpsc::channel(0);
        let worker = std::thread::spawn(move || {
            use gtk::gdk_pixbuf::{PixbufLoader, prelude::*};
            let loader = PixbufLoader::new();
            loader.connect_size_prepared(|l, w, h| {
                let escala =
                    (f64::from(crate::imagenes::LADO_MAXIMO) / f64::from(w.max(h))).min(1.0);
                l.set_size(
                    (f64::from(w) * escala).max(1.0) as i32,
                    (f64::from(h) * escala).max(1.0) as i32,
                );
            });
            // Lectura por tandas para poder cancelar incluso antes del primer cuadro.
            use std::io::Read;
            let Ok(mut file) = std::fs::File::open(path) else {
                return;
            };
            let mut bytes = [0; 64 << 10];
            loop {
                if cancelado.load(Ordering::Relaxed) {
                    let _ = loader.close();
                    return;
                }
                match file.read(&mut bytes) {
                    Ok(0) => break,
                    Ok(n) if loader.write(&bytes[..n]).is_ok() => {}
                    _ => {
                        let _ = loader.close();
                        return;
                    }
                }
            }
            if loader.close().is_err() {
                return;
            }
            let Some(animacion) = loader.animation() else {
                return;
            };
            let iter = animacion.iter(Some(SystemTime::now()));
            loop {
                if cancelado.load(Ordering::Relaxed) {
                    return;
                }
                let pb = iter.pixbuf();
                // Copiar: PixbufAnimation reutiliza y modifica sus píxeles al avanzar.
                let pixels = glib::Bytes::from_owned(pb.read_pixel_bytes().as_ref().to_vec());
                let _ = tx.try_send((
                    pixels,
                    pb.width(),
                    pb.height(),
                    pb.rowstride(),
                    pb.has_alpha(),
                ));
                let Some(delay) = iter.delay_time() else {
                    return;
                };
                std::thread::park_timeout(delay.max(Duration::from_millis(20)));
                iter.advance(SystemTime::now());
            }
        });
        let pic = pic.downgrade();
        let tarea = glib::spawn_future_local(async move {
            use futures_core::Stream;
            while let Some((bytes, w, h, fila, alfa)) =
                std::future::poll_fn(|cx| std::pin::Pin::new(&mut rx).poll_next(cx)).await
            {
                let Some(pic) = pic.upgrade() else { break };
                let formato = if alfa {
                    gdk::MemoryFormat::R8g8b8a8
                } else {
                    gdk::MemoryFormat::R8g8b8
                };
                pic.set_paintable(Some(&gdk::MemoryTexture::new(
                    w,
                    h,
                    formato,
                    &bytes,
                    fila as usize,
                )));
            }
        });
        Self {
            detener,
            tarea,
            hilo: worker.thread().clone(),
        }
    }
}

impl Drop for Animacion {
    fn drop(&mut self) {
        self.detener.store(true, Ordering::Relaxed);
        self.hilo.unpark();
        self.tarea.abort();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requiere una sesión gráfica; tools/pruebas-gtk.sh"]
    fn visor_gif_cambia_cuadros_y_cancela() {
        adw::init().unwrap();
        glib::MainContext::default().block_on(async {
            let dir =
                std::env::temp_dir().join(format!("orbital-visor-gif-{}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            let path = dir.join("animado.gif");
            let mut gif = b"GIF89a\x01\0\x01\0\x80\0\0\xff\0\0\0\0\xff".to_vec();
            gif.extend_from_slice(b"\x21\xff\x0bNETSCAPE2.0\x03\x01\0\0\0");
            for pixel in [0x44, 0x4c] {
                gif.extend_from_slice(
                    b"\x21\xf9\x04\0\x08\0\0\0\x2c\0\0\0\0\x01\0\x01\0\0\x02\x02",
                );
                gif.extend_from_slice(&[pixel, 1, 0]);
            }
            gif.push(0x3b);
            std::fs::write(&path, gif).unwrap();
            let z =
                super::super::zoom::Zoom::nueva(path, "GIF de prueba", std::rc::Rc::new(|_| {}));
            let pic = z.picture().clone();
            let mut colores = Vec::new();
            for _ in 0..80 {
                glib::timeout_future(Duration::from_millis(10)).await;
                if let Some(t) = pic.paintable().and_downcast::<gdk::Texture>() {
                    let mut pixel = [0; 4];
                    t.download(&mut pixel, 4);
                    if !colores.contains(&pixel) {
                        colores.push(pixel);
                    }
                    if colores.len() == 2 {
                        break;
                    }
                }
            }
            assert_eq!(colores.len(), 2, "el visor debe mostrar ambos cuadros");
            let cancelacion = z.animacion.borrow().as_ref().unwrap().detener.clone();
            drop(z);
            assert!(
                cancelacion.load(Ordering::Relaxed),
                "cerrar o navegar cancela el worker"
            );
            let antes = pic.paintable();
            glib::timeout_future(Duration::from_millis(150)).await;
            assert_eq!(pic.paintable(), antes, "no entrega cuadros tras cerrar");
            std::fs::remove_dir_all(dir).unwrap();
        });
    }
}
