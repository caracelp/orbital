//! Visor de oclusión de imagen en repaso y Editor visual interactivo (`024b`).
//!
//! Usa `gtk::DrawingArea` + Cairo + `gdk_pixbuf::Pixbuf` (o `gtk::gdk::Texture` vía pixbuf/Cairo)
//! para dibujar la imagen escalada y rectángulos normalizados (`0.0..=1.0`).

use std::cell::{Cell, RefCell};
use std::path::Path;
use std::rc::Rc;

use adw::prelude::*;
use gtk::gdk;
use orbital_flashcards::{CajaOclusion, DatosOclusion, serializar_bloque_oclusion};

struct EstadoVisor {
    pixbuf: Option<gtk::gdk_pixbuf::Pixbuf>,
    datos: Option<DatosOclusion>,
    revelada: bool,
}

/// Widget que dibuja una tarjeta de oclusión de imagen dentro de la sesión de repaso.
#[derive(Clone)]
pub struct VisorOclusion {
    area: gtk::DrawingArea,
    estado: Rc<RefCell<EstadoVisor>>,
}

impl VisorOclusion {
    pub fn new() -> Self {
        let estado = Rc::new(RefCell::new(EstadoVisor {
            pixbuf: None,
            datos: None,
            revelada: false,
        }));
        let area = gtk::DrawingArea::builder()
            .content_height(260)
            .hexpand(true)
            .vexpand(true)
            .visible(false)
            .build();
        area.update_property(&[gtk::accessible::Property::Label(
            "Imagen con regiones ocluidas para repaso",
        )]);
        {
            let est = estado.clone();
            area.set_draw_func(move |_, cr, w, h| {
                let g = est.borrow();
                dibujar_visor(cr, w as f64, h as f64, &g);
            });
        }
        Self { area, estado }
    }

    pub fn widget(&self) -> &gtk::DrawingArea {
        &self.area
    }

    pub fn limpiar(&self) {
        let mut g = self.estado.borrow_mut();
        g.pixbuf = None;
        g.datos = None;
        g.revelada = false;
        self.area.set_visible(false);
    }

    pub fn cargar(&self, ruta_imagen: Option<&Path>, datos: DatosOclusion) {
        let pix = ruta_imagen.and_then(|p| gtk::gdk_pixbuf::Pixbuf::from_file(p).ok());
        {
            let mut g = self.estado.borrow_mut();
            g.pixbuf = pix;
            g.datos = Some(datos);
            g.revelada = false;
        }
        self.area.set_visible(true);
        self.area.queue_draw();
    }

    pub fn set_revelada(&self, revelada: bool) {
        self.estado.borrow_mut().revelada = revelada;
        self.area.queue_draw();
    }
}

/// Calcula el rectángulo `(ox, oy, rw, rh)` donde encaja la imagen conservando proporción.
fn rect_imagen(w: f64, h: f64, iw: f64, ih: f64) -> (f64, f64, f64, f64) {
    let escala = (w / iw.max(1.0)).min(h / ih.max(1.0));
    let rw = iw * escala;
    let rh = ih * escala;
    ((w - rw) / 2.0, (h - rh) / 2.0, rw, rh)
}

fn dibujar_pixbuf(
    cr: &gtk::cairo::Context,
    pix: &gtk::gdk_pixbuf::Pixbuf,
    ox: f64,
    oy: f64,
    rw: f64,
    rh: f64,
) {
    let iw = pix.width() as f64;
    let ih = pix.height() as f64;
    if iw <= 0.0 || ih <= 0.0 {
        return;
    }
    let _ = cr.save();
    cr.translate(ox, oy);
    cr.scale(rw / iw, rh / ih);
    gtk::prelude::GdkCairoContextExt::set_source_pixbuf(cr, pix, 0.0, 0.0);
    let _ = cr.paint();
    let _ = cr.restore();
}

fn dibujar_visor(cr: &gtk::cairo::Context, w: f64, h: f64, est: &EstadoVisor) {
    cr.set_source_rgb(0.09, 0.09, 0.11);
    let _ = cr.paint();

    let Some(datos) = &est.datos else { return };
    let (ox, oy, rw, rh) = if let Some(pix) = &est.pixbuf {
        let r = rect_imagen(w, h, pix.width() as f64, pix.height() as f64);
        dibujar_pixbuf(cr, pix, r.0, r.1, r.2, r.3);
        r
    } else {
        // Respaldo si falta el archivo: rectángulo proporcional.
        let r = (16.0, 16.0, (w - 32.0).max(40.0), (h - 32.0).max(40.0));
        cr.set_source_rgb(0.16, 0.16, 0.20);
        cr.rectangle(r.0, r.1, r.2, r.3);
        let _ = cr.fill();
        r
    };

    for (idx, caja) in datos.cajas.iter().enumerate() {
        let x = ox + caja.x * rw;
        let y = oy + caja.y * rh;
        let bw = caja.w * rw;
        let bh = caja.h * rh;
        let es_activa = idx == datos.caja_activa;

        if es_activa {
            if est.revelada {
                // Destapada: borde verde brillante + etiqueta arriba.
                cr.set_source_rgba(0.41, 0.86, 0.49, 0.22);
                cr.rectangle(x, y, bw, bh);
                let _ = cr.fill();
                cr.set_source_rgb(0.41, 0.86, 0.49);
                cr.set_line_width(3.0);
                cr.rectangle(x, y, bw, bh);
                let _ = cr.stroke();
            } else {
                // Oculta: máscara rosa opaca Orbital con signo `?`.
                cr.set_source_rgb(0.72, 0.27, 0.49);
                cr.rectangle(x, y, bw, bh);
                let _ = cr.fill();
                cr.set_source_rgb(1.0, 0.55, 0.78);
                cr.set_line_width(2.0);
                cr.rectangle(x, y, bw, bh);
                let _ = cr.stroke();
                cr.set_source_rgb(1.0, 1.0, 1.0);
                cr.set_font_size((bh * 0.55).clamp(12.0, 22.0));
                cr.move_to(x + bw * 0.42, y + bh * 0.65);
                let _ = cr.show_text("?");
            }
        } else {
            // Cajas hermanas: máscara neutra discreta.
            cr.set_source_rgba(0.24, 0.22, 0.28, 0.82);
            cr.rectangle(x, y, bw, bh);
            let _ = cr.fill();
            cr.set_source_rgba(0.75, 0.72, 0.78, 0.65);
            cr.set_line_width(1.2);
            cr.rectangle(x, y, bw, bh);
            let _ = cr.stroke();
        }
    }
}

/// Abre una ventana interactiva para dibujar rectángulos de oclusión arrastrando el mouse sobre
/// `imagen_abs` e insertar el bloque `:::oclusion` en la nota abierta.
pub fn abrir_editor_oclusion(
    parent: &adw::ApplicationWindow,
    imagen_abs: &Path,
    ruta_rel: String,
    al_insertar: impl Fn(String) + 'static,
) {
    let pixbuf = gtk::gdk_pixbuf::Pixbuf::from_file(imagen_abs).ok();
    let cajas: Rc<RefCell<Vec<CajaOclusion>>> = Rc::new(RefCell::new(Vec::new()));
    type RectBorrador = Option<(f64, f64, f64, f64)>;
    let borrador: Rc<RefCell<RectBorrador>> = Rc::new(RefCell::new(None));
    let inicio_drag: Rc<Cell<(f64, f64)>> = Rc::new(Cell::new((0.0, 0.0)));

    let win = adw::Window::builder()
        .transient_for(parent)
        .modal(true)
        .title("Crear tarjeta de oclusión de imagen")
        .default_width(820)
        .default_height(640)
        .build();

    let header = adw::HeaderBar::new();
    let btn_cancelar = gtk::Button::with_label("Cancelar");
    let btn_insertar = gtk::Button::builder()
        .label("Insertar en nota")
        .css_classes(["suggested-action"])
        .sensitive(false)
        .build();
    header.pack_start(&btn_cancelar);
    header.pack_end(&btn_insertar);

    let ayuda = gtk::Label::builder()
        .label("Arrastrá con el mouse sobre la imagen para tapar cada región. Luego podés nombrar cada caja abajo.")
        .xalign(0.0)
        .wrap(true)
        .margin_start(14)
        .margin_end(14)
        .margin_top(8)
        .css_classes(["dim-label", "caption"])
        .build();

    let area = gtk::DrawingArea::builder()
        .content_height(360)
        .hexpand(true)
        .vexpand(true)
        .build();
    area.set_cursor(gdk::Cursor::from_name("crosshair", None).as_ref());

    let lista_cajas = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(6)
        .margin_start(14)
        .margin_end(14)
        .margin_bottom(12)
        .build();

    let reconstruir_lista: Rc<dyn Fn()> = {
        let cajas = cajas.clone();
        let lista = lista_cajas.clone();
        let area_cl = area.clone();
        let btn_ins = btn_insertar.clone();
        Rc::new(move || {
            while let Some(ch) = lista.first_child() {
                lista.remove(&ch);
            }
            let items = cajas.borrow().clone();
            btn_ins.set_sensitive(!items.is_empty());
            for (idx, c) in items.iter().enumerate() {
                let fila = gtk::Box::builder()
                    .orientation(gtk::Orientation::Horizontal)
                    .spacing(8)
                    .build();
                fila.append(
                    &gtk::Label::builder()
                        .label(format!("#{}", c.id_caja))
                        .css_classes(["heading"])
                        .build(),
                );
                let ent = gtk::Entry::builder()
                    .text(&c.etiqueta)
                    .placeholder_text("Etiqueta o respuesta de esta región (opcional)")
                    .hexpand(true)
                    .build();
                {
                    let cajas_e = cajas.clone();
                    ent.connect_changed(move |e| {
                        if let Some(item) = cajas_e.borrow_mut().get_mut(idx) {
                            item.etiqueta = e.text().to_string();
                        }
                    });
                }
                let b_del = gtk::Button::builder()
                    .icon_name("user-trash-symbolic")
                    .tooltip_text("Quitar región")
                    .css_classes(["flat"])
                    .build();
                {
                    let cajas_d = cajas.clone();
                    let area_d = area_cl.clone();
                    let lista_d = lista.clone();
                    let btn_d = btn_ins.clone();
                    b_del.connect_clicked(move |_| {
                        if idx < cajas_d.borrow().len() {
                            cajas_d.borrow_mut().remove(idx);
                            for (k, item) in cajas_d.borrow_mut().iter_mut().enumerate() {
                                item.id_caja = (k + 1) as u32;
                            }
                            btn_d.set_sensitive(!cajas_d.borrow().is_empty());
                            // Quitar fila visualmente y repintar lienzo.
                            if let Some(parent_row) = lista_d.first_child() {
                                let mut cur = Some(parent_row);
                                let mut n = 0;
                                while let Some(w) = cur {
                                    if n == idx {
                                        lista_d.remove(&w);
                                        break;
                                    }
                                    n += 1;
                                    cur = w.next_sibling();
                                }
                            }
                            area_d.queue_draw();
                        }
                    });
                }
                fila.append(&ent);
                fila.append(&b_del);
                lista.append(&fila);
            }
        })
    };

    // Dibujo del lienzo interactivo.
    {
        let pix_cl = pixbuf.clone();
        let cajas_cl = cajas.clone();
        let borr_cl = borrador.clone();
        area.set_draw_func(move |_, cr, w, h| {
            let (wf, hf) = (w as f64, h as f64);
            cr.set_source_rgb(0.09, 0.09, 0.11);
            let _ = cr.paint();
            let (ox, oy, rw, rh) = if let Some(pix) = &pix_cl {
                let r = rect_imagen(wf, hf, pix.width() as f64, pix.height() as f64);
                dibujar_pixbuf(cr, pix, r.0, r.1, r.2, r.3);
                r
            } else {
                (16.0, 16.0, (wf - 32.0).max(40.0), (hf - 32.0).max(40.0))
            };
            for c in cajas_cl.borrow().iter() {
                let x = ox + c.x * rw;
                let y = oy + c.y * rh;
                let bw = c.w * rw;
                let bh = c.h * rh;
                cr.set_source_rgba(0.72, 0.27, 0.49, 0.72);
                cr.rectangle(x, y, bw, bh);
                let _ = cr.fill();
                cr.set_source_rgb(1.0, 0.55, 0.78);
                cr.set_line_width(2.0);
                cr.rectangle(x, y, bw, bh);
                let _ = cr.stroke();
                cr.set_source_rgb(1.0, 1.0, 1.0);
                cr.set_font_size(13.0);
                cr.move_to(x + 6.0, y + 16.0);
                let _ = cr.show_text(&format!("#{}", c.id_caja));
            }
            if let Some((bx, by, bw, bh)) = *borr_cl.borrow() {
                cr.set_source_rgba(1.0, 0.55, 0.78, 0.35);
                cr.rectangle(bx, by, bw, bh);
                let _ = cr.fill();
                cr.set_source_rgb(1.0, 0.55, 0.78);
                cr.set_line_width(1.8);
                cr.rectangle(bx, by, bw, bh);
                let _ = cr.stroke();
            }
        });
    }

    // Gesto de arrastre para dibujar cajas.
    let drag = gtk::GestureDrag::new();
    {
        let ini = inicio_drag.clone();
        let borr = borrador.clone();
        drag.connect_drag_begin(move |_, x, y| {
            ini.set((x, y));
            *borr.borrow_mut() = Some((x, y, 0.0, 0.0));
        });
    }
    {
        let ini = inicio_drag.clone();
        let borr = borrador.clone();
        let area_cl = area.clone();
        drag.connect_drag_update(move |_, dx, dy| {
            let (sx, sy) = ini.get();
            let x = sx.min(sx + dx);
            let y = sy.min(sy + dy);
            *borr.borrow_mut() = Some((x, y, dx.abs(), dy.abs()));
            area_cl.queue_draw();
        });
    }
    {
        let ini = inicio_drag.clone();
        let borr = borrador.clone();
        let cajas_cl = cajas.clone();
        let pix_cl = pixbuf.clone();
        let area_cl = area.clone();
        let rec = reconstruir_lista.clone();
        drag.connect_drag_end(move |_, dx, dy| {
            *borr.borrow_mut() = None;
            if dx.abs() < 10.0 || dy.abs() < 10.0 {
                area_cl.queue_draw();
                return;
            }
            let (sx, sy) = ini.get();
            let x = sx.min(sx + dx);
            let y = sy.min(sy + dy);
            let bw = dx.abs();
            let bh = dy.abs();
            let (wf, hf) = (area_cl.width() as f64, area_cl.height() as f64);
            let (ox, oy, rw, rh) = if let Some(pix) = &pix_cl {
                rect_imagen(wf, hf, pix.width() as f64, pix.height() as f64)
            } else {
                (16.0, 16.0, (wf - 32.0).max(40.0), (hf - 32.0).max(40.0))
            };
            let nx = ((x - ox) / rw).clamp(0.0, 0.98);
            let ny = ((y - oy) / rh).clamp(0.0, 0.98);
            let nw = (bw / rw).clamp(0.02, 1.0 - nx);
            let nh = (bh / rh).clamp(0.02, 1.0 - ny);
            let id_caja = (cajas_cl.borrow().len() + 1) as u32;
            cajas_cl.borrow_mut().push(CajaOclusion {
                id_caja,
                x: nx,
                y: ny,
                w: nw,
                h: nh,
                etiqueta: String::new(),
            });
            rec();
            area_cl.queue_draw();
        });
    }
    area.add_controller(drag);

    {
        let w_cl = win.clone();
        btn_cancelar.connect_clicked(move |_| w_cl.close());
    }
    {
        let w_cl = win.clone();
        let cajas_cl = cajas.clone();
        btn_insertar.connect_clicked(move |_| {
            let items = cajas_cl.borrow();
            if !items.is_empty() {
                let id = format!("oc-{}", orbital_flashcards::dia_actual_unix() % 10_000);
                let bloque = serializar_bloque_oclusion(&id, &ruta_rel, &items);
                al_insertar(bloque);
            }
            w_cl.close();
        });
    }

    let scroll_cajas = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .max_content_height(150)
        .propagate_natural_height(true)
        .child(&lista_cajas)
        .build();
    let contenido = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(8)
        .build();
    contenido.append(&header);
    contenido.append(&ayuda);
    contenido.append(&area);
    contenido.append(&scroll_cajas);
    win.set_content(Some(&contenido));
    win.present();
}
