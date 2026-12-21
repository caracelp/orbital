//! Celda de una obra (082, research R6): el póster (o el bloque de color con las iniciales), el
//! título, las estrellas y el corazón, dibujados en un solo `snapshot`, sin widgets hijos. La
//! misma celda sirve para la grilla y, en forma compacta, para la lista.
//!
//! La portada se pide a `imagenes` (fuera del hilo de GTK, con caché) al tamaño en píxeles del
//! dispositivo; mientras no llega, se ve el bloque de color.
//!
//! Armar una celda (`bind`) solo anota qué obra muestra: los datos se leen y la portada se pide
//! la primera vez que la celda se dibuja. La grilla mantiene armadas muchas más celdas que las
//! que se ven (hasta 30 filas); así filtrar u ordenar no lee ni decodifica las de fuera de la
//! pantalla, y las portadas visibles se piden primero. Una celda que se recicla cancela su
//! pedido si todavía no empezó a decodificarse.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;

use gtk::{gdk, glib, graphene, gsk, pango, prelude::*, subclass::prelude::*};
use orbital_garden::Obra;

/// Ancho y alto del póster en la grilla (2:3).
pub const ANCHO: i32 = 150;
pub const ALTO_POSTER: i32 = 225;
/// Alto del texto debajo del póster.
pub const ALTO_TEXTO: i32 = 44;
/// Alto de una fila de la lista compacta.
pub const ALTO_FILA: i32 = 56;
const MINI_ANCHO: f32 = 32.0;
const MINI_ALTO: f32 = 48.0;

/// Lo que la celda necesita de una obra para dibujarse.
#[derive(Default)]
pub struct Datos {
    pub titulo: String,
    pub detalle: String,
    pub iniciales: String,
    pub tipo: String,
    pub tono: usize,
    pub medias: u8,
    pub me_gusta: bool,
    pub cuadrada: bool,
    pub portada: Option<PathBuf>,
}

impl Datos {
    pub fn de(o: &Obra, raiz: &std::path::Path) -> Datos {
        let mut detalle = String::new();
        if let Some(a) = o.anio {
            detalle.push_str(&a.to_string());
            detalle.push_str(" · ");
        }
        detalle.push_str(o.medio.nombre());
        if let Some(c) = o.creador.first() {
            detalle.push_str(" · ");
            detalle.push_str(c);
        }
        Datos {
            titulo: o.titulo.to_string(),
            detalle,
            iniciales: o.iniciales(),
            // Como en la maqueta: «PELÍCULA · 1922» al pie del bloque de color.
            tipo: match o.anio {
                Some(a) => format!("{} · {a}", o.medio.nombre().to_uppercase()),
                None => o.medio.nombre().to_uppercase(),
            },
            tono: o.tono(),
            medias: o.puntuacion.map_or(0, |p| p.medias()),
            me_gusta: o.me_gusta,
            cuadrada: o.medio.portada_cuadrada(),
            portada: o.portada.as_ref().map(|p| p.to_path(raiz)),
        }
    }
}

/// De dónde saca la celda los datos de la obra `n` (al dibujarse).
pub type Proveedor = Rc<dyn Fn(u32) -> Option<Datos>>;

thread_local! {
    /// Portadas pedidas que todavía no llegaron (medición de SC-002).
    pub static PENDIENTES: Cell<usize> = const { Cell::new(0) };
    /// Portadas pedidas al decodificador (mediciones).
    pub static PEDIDAS: Cell<usize> = const { Cell::new(0) };
    /// Medición: celdas dibujadas y lo que tardaron (en microsegundos) desde la última lectura.
    pub static DIBUJADAS: Cell<(usize, u64)> = const { Cell::new((0, 0)) };
}

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Celda {
        pub datos: RefCell<Datos>,
        pub textura: RefCell<Option<gdk::Texture>>,
        /// Sube con cada obra mostrada: una portada que llega tarde para otra obra se descarta.
        pub turno: Cell<u64>,
        pub compacta: Cell<bool>,
        /// La obra mostrada (índice en la colección).
        pub obra: Cell<u32>,
        /// De dónde salen los datos de `obra` (grilla y lista; el Diario y las listas los dan).
        pub proveedor: RefCell<Option<Proveedor>>,
        /// Si `datos` ya son los de la obra mostrada.
        pub cargada: Cell<bool>,
        /// Si la portada ya se pidió para la obra mostrada.
        pub pedida: Cell<bool>,
        /// El pedido de la portada en curso: se cancela al reciclar la celda.
        pub cancelar: RefCell<Option<crate::imagenes::Cancelador>>,
        /// Los textos ya compuestos (título, detalle, iniciales, tipo): dibujar de nuevo la
        /// misma obra no vuelve a componerlos. Se descartan al cambiar de obra o de ancho.
        pub capas: RefCell<[Option<pango::Layout>; 4]>,
        pub ancho_capas: Cell<i32>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Celda {
        const NAME: &'static str = "OrbitalGardenCelda";
        type Type = super::Celda;
        type ParentType = gtk::Widget;

        fn class_init(klass: &mut Self::Class) {
            klass.set_css_name("orbital-garden-celda");
            // La celda no es interactiva: el nombre accesible lo lleva el elemento de la lista.
            klass.set_accessible_role(gtk::AccessibleRole::Presentation);
        }
    }

    impl ObjectImpl for Celda {}

    impl WidgetImpl for Celda {
        fn measure(&self, o: gtk::Orientation, _: i32) -> (i32, i32, i32, i32) {
            let n = match (self.compacta.get(), o) {
                (false, gtk::Orientation::Horizontal) => ANCHO,
                (false, _) => ALTO_POSTER + ALTO_TEXTO,
                (true, gtk::Orientation::Horizontal) => 320,
                (true, _) => ALTO_FILA,
            };
            (n, n, -1, -1)
        }

        fn snapshot(&self, s: &gtk::Snapshot) {
            let t0 = std::time::Instant::now();
            self.obj().preparar();
            if self.compacta.get() {
                self.dibujar_fila(s);
            } else {
                self.dibujar_poster(s);
            }
            let us = t0.elapsed().as_micros() as u64;
            DIBUJADAS.with(|d| {
                let (n, t) = d.get();
                d.set((n + 1, t + us));
            });
        }
    }

    /// Lugares de [`Celda::capas`].
    const TITULO: usize = 0;
    const DETALLE: usize = 1;
    const INICIALES: usize = 2;
    const TIPO: usize = 3;

    thread_local! {
        /// Textos compuestos compartidos entre celdas, por texto: las iniciales y el
        /// «PELÍCULA · 1999» se repiten entre obras, y los títulos vuelven al cambiar de filtro
        /// y volver. Lugares: título del póster, iniciales del póster y de la fila, tipo.
        static COMPARTIDAS: RefCell<[HashMap<Box<str>, pango::Layout>; 4]> = Default::default();
    }

    /// Textos por lugar de [`COMPARTIDAS`] como mucho (al llenarse, se vacía).
    const COMPARTIDAS_MAX: usize = 1024;
    const C_TITULO: usize = 0;
    const C_INICIALES: usize = 1;
    const C_INICIALES_FILA: usize = 2;
    const C_TIPO: usize = 3;

    /// El texto compuesto `texto` del lugar `lugar`, compuesto con `hacer` si no estaba.
    fn compartida(
        lugar: usize,
        texto: &str,
        hacer: impl FnOnce() -> pango::Layout,
    ) -> pango::Layout {
        if let Some(l) = COMPARTIDAS.with_borrow(|c| c[lugar].get(texto).cloned()) {
            return l;
        }
        let l = hacer();
        COMPARTIDAS.with_borrow_mut(|c| {
            let m = &mut c[lugar];
            if m.len() >= COMPARTIDAS_MAX {
                m.clear();
            }
            m.insert(texto.into(), l.clone());
        });
        l
    }

    impl Celda {
        /// La capa `k`, compuesta la primera vez.
        fn capa(&self, k: usize, hacer: impl FnOnce() -> pango::Layout) -> pango::Layout {
            if let Some(l) = &self.capas.borrow()[k] {
                return l.clone();
            }
            let l = hacer();
            self.capas.borrow_mut()[k] = Some(l.clone());
            l
        }

        fn texto(&self, t: &str, ancho: i32, chico: bool) -> pango::Layout {
            let w = self.obj();
            let l = w.create_pango_layout(Some(t));
            if chico {
                let mut f = pango::FontDescription::new();
                f.set_absolute_size(11.0 * f64::from(pango::SCALE));
                l.set_font_description(Some(&f));
            }
            l.set_width(ancho * pango::SCALE);
            l.set_ellipsize(pango::EllipsizeMode::End);
            l.set_single_paragraph_mode(true);
            l
        }

        fn imagen(&self, s: &gtk::Snapshot, r: &graphene::Rect, radio: f32, chica: bool) {
            let d = self.datos.borrow();
            let redondeado = gsk::RoundedRect::from_rect(*r, radio);
            s.push_rounded_clip(&redondeado);
            if let Some(t) = self.textura.borrow().as_ref() {
                // Cubrir: la textura ya viene recortada a la proporción, pero se centra igual.
                let (tw, th) = (t.width() as f32, t.height() as f32);
                let escala = (r.width() / tw).max(r.height() / th);
                let (w, h) = (tw * escala, th * escala);
                let dest = graphene::Rect::new(
                    r.x() + (r.width() - w) / 2.0,
                    r.y() + (r.height() - h) / 2.0,
                    w,
                    h,
                );
                // Ya viene decodificada al tamaño del dispositivo: lineal alcanza (trilineal arma
                // mipmaps de cada portada al subirla).
                s.append_scaled_texture(t, gsk::ScalingFilter::Linear, &dest);
            } else {
                let tono = crate::style::GARDEN_TONOS[d.tono % crate::style::GARDEN_TONOS.len()];
                s.append_color(&tono.rgba(1.0), r);
                // Con la portada en camino (llega en unas décimas) queda el bloque de color solo:
                // componer las iniciales y el tipo era la mitad del cuadro al filtrar.
                if self.cancelar.borrow().is_some() {
                    s.pop();
                    return;
                }
                let texto = crate::style::TEXT_FG.rgba(1.0);
                let lugar = if chica { C_INICIALES_FILA } else { C_INICIALES };
                let ini = self.capa(INICIALES, || {
                    compartida(lugar, &d.iniciales, || {
                        let ini = self.obj().create_pango_layout(Some(&d.iniciales));
                        let mut f = pango::FontDescription::new();
                        f.set_absolute_size(
                            if chica { 11.0 } else { 34.0 } * f64::from(pango::SCALE),
                        );
                        f.set_weight(pango::Weight::Bold);
                        ini.set_font_description(Some(&f));
                        ini
                    })
                });
                s.save();
                if chica {
                    // En la fila compacta, centradas en la miniatura.
                    let (_, lr) = ini.pixel_extents();
                    s.translate(&graphene::Point::new(
                        r.x() + (r.width() - lr.width() as f32) / 2.0,
                        r.y() + (r.height() - lr.height() as f32) / 2.0,
                    ));
                } else {
                    // En el póster, grandes arriba a la izquierda (maqueta).
                    s.translate(&graphene::Point::new(r.x() + 10.0, r.y() + 6.0));
                }
                s.append_layout(&ini, &texto);
                s.restore();
                if !chica {
                    let tipo = self.capa(TIPO, || {
                        compartida(C_TIPO, &d.tipo, || {
                            self.texto(&d.tipo, r.width() as i32 - 20, true)
                        })
                    });
                    s.save();
                    s.translate(&graphene::Point::new(
                        r.x() + 10.0,
                        r.y() + r.height() - 24.0,
                    ));
                    s.append_layout(&tipo, &texto);
                    s.restore();
                }
            }
            s.pop();
        }

        fn estrellas(&self, s: &gtk::Snapshot, x: f32, y: f32, lado: f32) -> f32 {
            let d = self.datos.borrow();
            let rosa = crate::style::ACCENT_TEXT.rgba(1.0);
            let mut x = x;
            if d.medias > 0 {
                for i in 0..5u8 {
                    let llenas = d.medias.saturating_sub(i * 2).min(2);
                    if llenas == 0 {
                        break;
                    }
                    if llenas == 1 {
                        // La media estrella lleva la otra mitad apagada, para que se lea.
                        crate::iconos::rellenar(
                            s,
                            "estrella",
                            x,
                            y,
                            lado,
                            1.0,
                            &crate::style::ACCENT_TEXT.rgba(0.3),
                        );
                    }
                    crate::iconos::rellenar(
                        s,
                        "estrella",
                        x,
                        y,
                        lado,
                        f32::from(llenas) / 2.0,
                        &rosa,
                    );
                    x += lado + 1.0;
                }
            }
            if d.me_gusta {
                x += 4.0;
                crate::iconos::rellenar(s, "corazon", x, y, lado, 1.0, &rosa);
                x += lado;
            }
            x
        }

        fn dibujar_poster(&self, s: &gtk::Snapshot) {
            let cuadrada = self.datos.borrow().cuadrada;
            let (w, h) = (ANCHO as f32, ALTO_POSTER as f32);
            let r = if cuadrada {
                graphene::Rect::new(0.0, (h - w) / 2.0, w, w)
            } else {
                graphene::Rect::new(0.0, 0.0, w, h)
            };
            self.imagen(s, &r, 6.0, false);
            let titulo = self.capa(TITULO, || {
                let d = self.datos.borrow();
                compartida(C_TITULO, &d.titulo, || self.texto(&d.titulo, ANCHO, false))
            });
            s.save();
            s.translate(&graphene::Point::new(0.0, h + 4.0));
            s.append_layout(&titulo, &self.obj().color());
            s.restore();
            self.estrellas(s, 0.0, h + 26.0, 12.0);
        }

        fn dibujar_fila(&self, s: &gtk::Snapshot) {
            let w = self.obj().width();
            let r = graphene::Rect::new(
                0.0,
                (ALTO_FILA as f32 - MINI_ALTO) / 2.0,
                MINI_ANCHO,
                MINI_ALTO,
            );
            self.imagen(s, &r, 3.0, true);
            let x = MINI_ANCHO + 12.0;
            let ancho_texto = (w - x as i32 - 110).max(40);
            if self.ancho_capas.replace(ancho_texto) != ancho_texto {
                let mut c = self.capas.borrow_mut();
                c[TITULO] = None;
                c[DETALLE] = None;
            }
            let d = self.datos.borrow();
            let titulo = self.capa(TITULO, || self.texto(&d.titulo, ancho_texto, false));
            let detalle = self.capa(DETALLE, || self.texto(&d.detalle, ancho_texto, true));
            drop(d);
            s.save();
            s.translate(&graphene::Point::new(x, 8.0));
            s.append_layout(&titulo, &self.obj().color());
            s.translate(&graphene::Point::new(0.0, 22.0));
            s.append_layout(&detalle, &crate::style::MUTED_FG.rgba(1.0));
            s.restore();
            self.estrellas(
                s,
                (w - 104).max(0) as f32,
                (ALTO_FILA as f32 - 12.0) / 2.0,
                12.0,
            );
        }
    }
}

/// Mide de antemano, en las fuentes de las celdas (título, 11 px y las iniciales en 34 px
/// negrita), las letras de los títulos: la primera vez, cada letra en cada tamaño se lee de la
/// fuente, y eso eran 20–30 ms del primer cuadro de la grilla. Se hace mientras la colección se
/// arma en otro hilo. `w`: un widget de la grilla.
pub fn precalentar(w: &impl IsA<gtk::Widget>) {
    const LETRAS: &str = "ABCDEFGHIJKLMNÑOPQRSTUVWXYZÁÉÍÓÚÜÇ abcdefghijklmnñopqrstuvwxyzáéíóúüç \
                          àèìòùâêîôûãõäëïö 0123456789 ·.,:;¿?¡!'’\"«»-–—()&/";
    for (tam, negrita) in [(None, false), (Some(11.0), false), (Some(34.0), true)] {
        let l = w.create_pango_layout(Some(LETRAS));
        if let Some(t) = tam {
            let mut f = pango::FontDescription::new();
            f.set_absolute_size(t * f64::from(pango::SCALE));
            if negrita {
                f.set_weight(pango::Weight::Bold);
            }
            l.set_font_description(Some(&f));
        }
        let _ = l.pixel_extents();
    }
}

glib::wrapper! {
    pub struct Celda(ObjectSubclass<imp::Celda>) @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Celda {
    pub fn new(compacta: bool) -> Self {
        let c: Self = glib::Object::new();
        c.imp().compacta.set(compacta);
        if compacta {
            c.set_hexpand(true);
        }
        c
    }

    /// La celda lee sus datos de `p` (grilla y lista de la colección).
    pub fn set_proveedor(&self, p: Proveedor) {
        *self.imp().proveedor.borrow_mut() = Some(p);
    }

    /// Muestra la obra `n` del proveedor: no lee nada hasta dibujarse.
    pub fn mostrar_obra(&self, n: u32) {
        self.soltar();
        let imp = self.imp();
        imp.obra.set(n);
        imp.cargada.set(false);
        self.queue_draw();
    }

    /// Muestra una obra con sus datos ya armados; la portada se pide al dibujarse.
    pub fn mostrar(&self, datos: Datos) {
        self.soltar();
        let imp = self.imp();
        *imp.datos.borrow_mut() = datos;
        *imp.capas.borrow_mut() = Default::default();
        imp.cargada.set(true);
        self.queue_draw();
    }

    /// Antes de dibujar: los datos de la obra y el pedido de la portada, si faltan.
    fn preparar(&self) {
        let imp = self.imp();
        if !imp.cargada.get() {
            imp.cargada.set(true);
            *imp.capas.borrow_mut() = Default::default();
            let p = imp.proveedor.borrow().clone();
            *imp.datos.borrow_mut() = p.and_then(|p| p(imp.obra.get())).unwrap_or_default();
        }
        if !imp.pedida.get() {
            imp.pedida.set(true);
            self.pedir_portada();
        }
    }

    fn pedir_portada(&self) {
        let imp = self.imp();
        let turno = imp.turno.get();
        let Some(ruta) = imp.datos.borrow().portada.clone() else {
            return;
        };
        let escala = self.scale_factor().max(1);
        let (w, h) = if imp.compacta.get() {
            (MINI_ANCHO as i32, MINI_ALTO as i32)
        } else if imp.datos.borrow().cuadrada {
            (ANCHO, ANCHO)
        } else {
            (ANCHO, ALTO_POSTER)
        };
        let (w, h) = (w * escala, h * escala);
        let aj = crate::imagenes::Ajuste::Cubrir;
        if let Some(t) = crate::imagenes::en_cache_con(&ruta, w, h, aj) {
            *imp.textura.borrow_mut() = Some(t);
            return;
        }
        PENDIENTES.with(|p| p.set(p.get() + 1));
        PEDIDAS.with(|p| p.set(p.get() + 1));
        let debil = self.downgrade();
        let cancelador = crate::imagenes::pedir_cancelable(&ruta, w, h, aj, move |t| {
            PENDIENTES.with(|p| p.set(p.get().saturating_sub(1)));
            let Some(c) = debil.upgrade() else { return };
            if c.imp().turno.get() != turno {
                return;
            }
            // Ya llegó: no hay nada que cancelar.
            drop(c.imp().cancelar.take());
            if let Some(t) = t {
                *c.imp().textura.borrow_mut() = Some(t);
            }
            // Con portada o sin ella (no se pudo leer: van las iniciales).
            c.queue_draw();
        });
        *imp.cancelar.borrow_mut() = cancelador;
    }

    /// La obra mostrada (índice en la colección).
    pub fn obra(&self) -> u32 {
        self.imp().obra.get()
    }

    /// Deja de esperar la portada (la celda se recicla): si el pedido todavía no empezó a
    /// decodificarse, ya no se decodifica.
    pub fn soltar(&self) {
        let imp = self.imp();
        imp.turno.set(imp.turno.get().wrapping_add(1));
        imp.pedida.set(false);
        *imp.textura.borrow_mut() = None;
        if let Some(c) = imp.cancelar.take() {
            c.cancelar();
        }
    }

    /// Para las pruebas: si ya tiene la portada.
    #[cfg(test)]
    pub fn tiene_portada(&self) -> bool {
        self.imp().textura.borrow().is_some()
    }
}
