//! Capa de anotaciones a mano alzada (trazos vectoriales Cairo en coordenadas normalizadas) y
//! visualizador de forma de onda de audio para el carrusel avanzado (068).

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use orbital_vault::carrusel::Trazo;

/// Colores rápidos para dibujar sobre imágenes del carrusel.
pub const COLORES_DIBUJO: &[(&str, &str)] = &[
    ("Rosa", "#ff8cc6"),
    ("Amarillo", "#ffd166"),
    ("Celeste", "#7dcfff"),
    ("Blanco", "#f8f8f2"),
];

type AlCambiarFn = Rc<dyn Fn(Vec<Trazo>)>;

struct DibujoInner {
    area: gtk::DrawingArea,
    trazos: RefCell<Vec<Trazo>>,
    activo: Cell<bool>,
    color: RefCell<String>,
    grosor: Cell<f32>,
    en_curso: RefCell<Option<Vec<(f32, f32)>>>,
    al_cambiar: AlCambiarFn,
}

/// Capa transparente encima de una imagen del carrusel para dibujar anotaciones vectoriales sin
/// modificar el archivo de imagen original.
#[derive(Clone)]
pub struct CapaDibujo(Rc<DibujoInner>);

impl CapaDibujo {
    pub fn nueva(iniciales: Vec<Trazo>, al_cambiar: AlCambiarFn) -> Self {
        let area = gtk::DrawingArea::builder()
            .hexpand(true)
            .vexpand(true)
            .can_target(false)
            .build();
        area.update_property(&[gtk::accessible::Property::Label(
            "Capa de dibujo sobre imagen",
        )]);
        let this = Self(Rc::new(DibujoInner {
            area,
            trazos: RefCell::new(iniciales),
            activo: Cell::new(false),
            color: RefCell::new(COLORES_DIBUJO[0].1.to_owned()),
            grosor: Cell::new(3.0),
            en_curso: RefCell::new(None),
            al_cambiar,
        }));
        this.conectar();
        this
    }

    pub fn widget(&self) -> &gtk::DrawingArea {
        &self.0.area
    }

    pub fn set_activo(&self, activo: bool) {
        self.0.activo.set(activo);
        self.0.area.set_can_target(activo);
        let cursor = if activo {
            gdk::Cursor::from_name("crosshair", None)
        } else {
            None
        };
        self.0.area.set_cursor(cursor.as_ref());
    }

    pub fn set_color(&self, hex: &str) {
        *self.0.color.borrow_mut() = hex.to_owned();
    }

    pub fn deshacer(&self) {
        let cambio = self.0.trazos.borrow_mut().pop().is_some();
        if cambio {
            self.0.area.queue_draw();
            (self.0.al_cambiar)(self.0.trazos.borrow().clone());
        }
    }

    pub fn limpiar(&self) {
        if self.0.trazos.borrow().is_empty() {
            return;
        }
        self.0.trazos.borrow_mut().clear();
        self.0.area.queue_draw();
        (self.0.al_cambiar)(Vec::new());
    }

    fn conectar(&self) {
        let debil = Rc::downgrade(&self.0);
        self.0.area.set_draw_func(move |_, cr, w, h| {
            let Some(i) = debil.upgrade() else { return };
            let (wf, hf) = (f64::from(w.max(1)), f64::from(h.max(1)));
            cr.set_line_cap(gtk::cairo::LineCap::Round);
            cr.set_line_join(gtk::cairo::LineJoin::Round);
            for t in i.trazos.borrow().iter() {
                dibujar_trazo(cr, &t.puntos, &t.color, f64::from(t.grosor), wf, hf);
            }
            if let Some(pts) = i.en_curso.borrow().as_ref() {
                dibujar_trazo(
                    cr,
                    pts,
                    &i.color.borrow(),
                    f64::from(i.grosor.get()),
                    wf,
                    hf,
                );
            }
        });

        let arrastre = gtk::GestureDrag::new();
        {
            let d = Rc::downgrade(&self.0);
            arrastre.connect_drag_begin(move |_, x, y| {
                let Some(i) = d.upgrade() else { return };
                if !i.activo.get() {
                    return;
                }
                let (w, h) = (
                    f64::from(i.area.width().max(1)),
                    f64::from(i.area.height().max(1)),
                );
                let nx = (x / w).clamp(0.0, 1.0) as f32;
                let ny = (y / h).clamp(0.0, 1.0) as f32;
                *i.en_curso.borrow_mut() = Some(vec![(nx, ny)]);
                i.area.queue_draw();
            });
        }
        {
            let d = Rc::downgrade(&self.0);
            arrastre.connect_drag_update(move |g, dx, dy| {
                let Some(i) = d.upgrade() else { return };
                if !i.activo.get() {
                    return;
                }
                let Some((sx, sy)) = g.start_point() else {
                    return;
                };
                let (w, h) = (
                    f64::from(i.area.width().max(1)),
                    f64::from(i.area.height().max(1)),
                );
                let nx = ((sx + dx) / w).clamp(0.0, 1.0) as f32;
                let ny = ((sy + dy) / h).clamp(0.0, 1.0) as f32;
                if let Some(pts) = i.en_curso.borrow_mut().as_mut() {
                    let agregar = pts
                        .last()
                        .is_none_or(|&(lx, ly)| (lx - nx).hypot(ly - ny) > 0.004);
                    if agregar {
                        pts.push((nx, ny));
                        i.area.queue_draw();
                    }
                }
            });
        }
        {
            let d = Rc::downgrade(&self.0);
            arrastre.connect_drag_end(move |_, _, _| {
                let Some(i) = d.upgrade() else { return };
                if let Some(pts) = i.en_curso.borrow_mut().take()
                    && !pts.is_empty()
                {
                    let trazo = Trazo {
                        color: i.color.borrow().clone(),
                        grosor: i.grosor.get(),
                        puntos: pts,
                    };
                    i.trazos.borrow_mut().push(trazo);
                    i.area.queue_draw();
                    (i.al_cambiar)(i.trazos.borrow().clone());
                }
            });
        }
        self.0.area.add_controller(arrastre);
    }
}

fn dibujar_trazo(
    cr: &gtk::cairo::Context,
    puntos: &[(f32, f32)],
    hex: &str,
    grosor: f64,
    w: f64,
    h: f64,
) {
    if puntos.is_empty() {
        return;
    }
    let (r, g, b) = hex_a_rgb(hex);
    cr.set_source_rgba(r, g, b, 0.92);
    cr.set_line_width(grosor.clamp(1.0, 16.0));
    let (x0, y0) = (f64::from(puntos[0].0) * w, f64::from(puntos[0].1) * h);
    cr.move_to(x0, y0);
    if puntos.len() == 1 {
        cr.line_to(x0 + 0.5, y0 + 0.5);
    } else {
        for &(px, py) in &puntos[1..] {
            cr.line_to(f64::from(px) * w, f64::from(py) * h);
        }
    }
    let _ = cr.stroke();
}

fn hex_a_rgb(hex: &str) -> (f64, f64, f64) {
    let h = hex.trim().trim_start_matches('#');
    if h.len() == 6
        && let (Ok(r), Ok(g), Ok(b)) = (
            u8::from_str_radix(&h[0..2], 16),
            u8::from_str_radix(&h[2..4], 16),
            u8::from_str_radix(&h[4..6], 16),
        )
    {
        return (
            f64::from(r) / 255.0,
            f64::from(g) / 255.0,
            f64::from(b) / 255.0,
        );
    }
    (1.0, 0.55, 0.78)
}

/// Visualizador liviano de forma de onda para diapositivas de audio (068): calcula 64 barras de
/// envolvente fuera del hilo GTK y las dibuja con Cairo en la paleta rosa de Orbital.
pub fn onda_audio(abs: PathBuf) -> gtk::DrawingArea {
    const BARRAS: usize = 64;
    let picos: Rc<RefCell<Vec<f32>>> = Rc::new(RefCell::new(vec![0.15; BARRAS]));
    let area = gtk::DrawingArea::builder()
        .content_height(68)
        .hexpand(true)
        .build();
    area.update_property(&[gtk::accessible::Property::Label(
        "Visualizador de forma de onda del audio",
    )]);
    let p_draw = picos.clone();
    area.set_draw_func(move |_, cr, w, h| {
        let vals = p_draw.borrow();
        let n = vals.len().max(1);
        let wf = f64::from(w.max(1));
        let hf = f64::from(h.max(1));
        let paso = wf / n as f64;
        let ancho_barra = (paso * 0.62).max(2.0);
        let centro = hf / 2.0;
        for (idx, &v) in vals.iter().enumerate() {
            let amp = f64::from(v.clamp(0.08, 1.0)) * (hf * 0.44);
            let x = idx as f64 * paso + (paso - ancho_barra) * 0.5;
            cr.set_source_rgba(1.0, 0.55, 0.78, 0.85);
            cr.rectangle(x, centro - amp, ancho_barra, (amp * 2.0).max(2.0));
            let _ = cr.fill();
        }
    });

    let area_d = area.downgrade();
    let p_fill = picos;
    glib::spawn_future_local(async move {
        let calculados = gio::spawn_blocking(move || muestrear_picos_audio(&abs, BARRAS))
            .await
            .ok();
        if let (Some(a), Some(vals)) = (area_d.upgrade(), calculados) {
            *p_fill.borrow_mut() = vals;
            a.queue_draw();
        }
    });
    area
}

/// Muestrea hasta 256 KiB distribuidos en el archivo de audio para armar una envolvente visual
/// rápida y determinista sin bloquear la interfaz ni requerir decodificación completa.
fn muestrear_picos_audio(abs: &std::path::Path, barras: usize) -> Vec<f32> {
    use std::io::{Read, Seek, SeekFrom};
    let Ok(mut f) = std::fs::File::open(abs) else {
        return vec![0.15; barras];
    };
    let len = f.metadata().map(|m| m.len()).unwrap_or(0);
    if len < 64 {
        return vec![0.15; barras];
    }
    let paso = (len / barras as u64).max(1);
    let mut buf = [0u8; 512];
    let mut raw = Vec::with_capacity(barras);
    for k in 0..barras {
        let pos = (k as u64 * paso).min(len.saturating_sub(1));
        if f.seek(SeekFrom::Start(pos)).is_err() {
            raw.push(0.2);
            continue;
        }
        let n = f.read(&mut buf).unwrap_or(0);
        if n == 0 {
            raw.push(0.2);
            continue;
        }
        let mut acc = 0.0f64;
        for &b in &buf[..n] {
            let d = (f64::from(b) - 128.0).abs() / 128.0;
            acc += d;
        }
        raw.push((acc / n as f64) as f32);
    }
    let max_v = raw.iter().copied().fold(0.01f32, f32::max);
    let min_v = raw.iter().copied().fold(1.0f32, f32::min);
    let span = (max_v - min_v).max(0.05);
    raw.into_iter()
        .map(|v| 0.16 + ((v - min_v) / span).clamp(0.0, 1.0) * 0.84)
        .collect()
}
