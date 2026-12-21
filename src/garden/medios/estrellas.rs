//! Estrellas de puntuación (082, research R9): un control de valor con rol `Slider`, de media a
//! cinco estrellas en pasos de media, que Orca lee en palabras («tres estrellas y media»).
//!
//! Teclado: `←`/`→` ±0,5; `Inicio` media estrella; `Fin` cinco; `Supr`/`Retroceso` sin puntuar.
//! Ratón: clic en la mitad izquierda o derecha de cada estrella; clic sobre el valor actual lo
//! borra.

use std::cell::{Cell, RefCell};

use gtk::{gdk, glib, prelude::*, subclass::prelude::*};
use orbital_garden::Puntuacion;
use orbital_garden::obra::puntuacion_en_palabras;

type Cambio = Box<dyn Fn(Option<Puntuacion>)>;

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Estrellas {
        /// Medias estrellas (0 = sin puntuar).
        pub medias: Cell<u8>,
        pub lado: Cell<i32>,
        pub cambio: RefCell<Option<Cambio>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Estrellas {
        const NAME: &'static str = "OrbitalGardenEstrellas";
        type Type = super::Estrellas;
        type ParentType = gtk::Widget;

        fn class_init(klass: &mut Self::Class) {
            klass.set_css_name("orbital-estrellas");
            klass.set_accessible_role(gtk::AccessibleRole::Slider);
        }
    }

    impl ObjectImpl for Estrellas {}

    impl WidgetImpl for Estrellas {
        fn measure(&self, o: gtk::Orientation, _: i32) -> (i32, i32, i32, i32) {
            let l = self.lado.get();
            let n = if o == gtk::Orientation::Horizontal {
                l * 5 + 4 * (l / 6)
            } else {
                l
            };
            (n, n, -1, -1)
        }

        fn snapshot(&self, s: &gtk::Snapshot) {
            let w = self.obj();
            let l = self.lado.get() as f32;
            let paso = l + (self.lado.get() / 6) as f32;
            let rosa = crate::style::ACCENT_TEXT.rgba(1.0);
            let apagado = gdk::RGBA::new(0.6, 0.58, 0.62, 1.0);
            let medias = self.medias.get();
            let y = (w.height() as f32 - l) / 2.0;
            for i in 0..5u8 {
                let x = f32::from(i) * paso;
                let llenas = medias.saturating_sub(i * 2).min(2);
                if llenas > 0 {
                    crate::iconos::rellenar(s, "estrella", x, y, l, f32::from(llenas) / 2.0, &rosa);
                }
                crate::iconos::dibujar(
                    s,
                    "estrella",
                    x,
                    y,
                    l,
                    if llenas > 0 { &rosa } else { &apagado },
                );
            }
        }
    }
}

glib::wrapper! {
    pub struct Estrellas(ObjectSubclass<imp::Estrellas>) @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Estrellas {
    /// Estrellas interactivas de `lado` píxeles cada una.
    pub fn new(lado: i32) -> Self {
        let e: Self = glib::Object::new();
        e.imp().lado.set(lado);
        e.set_focusable(true);
        e.set_can_focus(true);
        e.set_valign(gtk::Align::Center);
        e.set_halign(gtk::Align::Start);
        e.update_property(&[
            gtk::accessible::Property::Label("Puntuación"),
            gtk::accessible::Property::ValueMin(0.0),
            gtk::accessible::Property::ValueMax(5.0),
        ]);
        e.set_tooltip_text(Some(
            "Puntuación: flechas para cambiarla, Supr para quitarla",
        ));
        e.actualizar_accesible();

        let teclas = gtk::EventControllerKey::new();
        let w = e.downgrade();
        teclas.connect_key_pressed(move |_, k, _, mods| {
            let Some(e) = w.upgrade() else {
                return glib::Propagation::Proceed;
            };
            if mods.intersects(gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::ALT_MASK) {
                return glib::Propagation::Proceed;
            }
            let m = e.imp().medias.get();
            let nuevo = match k {
                gdk::Key::Left | gdk::Key::KP_Left | gdk::Key::Down => {
                    Some(m.saturating_sub(1).max(1))
                }
                gdk::Key::Right | gdk::Key::KP_Right | gdk::Key::Up => Some((m + 1).min(10)),
                gdk::Key::Home => Some(1),
                gdk::Key::End => Some(10),
                gdk::Key::Delete | gdk::Key::BackSpace => Some(0),
                _ => None,
            };
            match nuevo {
                Some(n) => {
                    e.elegir(n);
                    glib::Propagation::Stop
                }
                None => glib::Propagation::Proceed,
            }
        });
        e.add_controller(teclas);

        let clic = gtk::GestureClick::new();
        let w = e.downgrade();
        clic.connect_pressed(move |g, _, x, _| {
            let Some(e) = w.upgrade() else { return };
            g.set_state(gtk::EventSequenceState::Claimed);
            e.grab_focus();
            let lado = f64::from(e.imp().lado.get());
            let paso = lado + f64::from(e.imp().lado.get() / 6);
            let i = (x / paso).floor().clamp(0.0, 4.0) as u8;
            let dentro = x - f64::from(i) * paso;
            let m = i * 2 + if dentro < lado / 2.0 { 1 } else { 2 };
            if m == e.imp().medias.get() {
                e.elegir(0);
            } else {
                e.elegir(m);
            }
        });
        e.add_controller(clic);
        e
    }

    /// Pone el valor sin avisar (al mostrar una obra).
    pub fn set_valor(&self, p: Option<Puntuacion>) {
        self.imp().medias.set(p.map_or(0, Puntuacion::medias));
        self.actualizar_accesible();
        self.queue_draw();
    }

    pub fn valor(&self) -> Option<Puntuacion> {
        Puntuacion::desde_medias(self.imp().medias.get())
    }

    /// Lo que se llama cuando la usuaria cambia el valor.
    pub fn connect_cambio(&self, f: impl Fn(Option<Puntuacion>) + 'static) {
        *self.imp().cambio.borrow_mut() = Some(Box::new(f));
    }

    /// Cambia el valor como lo haría la usuaria (teclado o clic) y avisa.
    pub fn elegir(&self, medias: u8) {
        if medias == self.imp().medias.get() {
            return;
        }
        self.imp().medias.set(medias);
        self.actualizar_accesible();
        self.queue_draw();
        if let Some(f) = self.imp().cambio.borrow().as_ref() {
            f(Puntuacion::desde_medias(medias));
        }
    }

    fn actualizar_accesible(&self) {
        let p = Puntuacion::desde_medias(self.imp().medias.get());
        self.update_property(&[
            gtk::accessible::Property::ValueNow(p.map_or(0.0, |p| f64::from(p.estrellas()))),
            gtk::accessible::Property::ValueText(&puntuacion_en_palabras(p)),
        ]);
    }
}
