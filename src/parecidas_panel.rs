//! Modo «Notas parecidas» de la barra derecha (080): las notas o secciones de la bóveda que más
//! se parecen a la nota abierta (o a la sección del cursor). Se construye la primera vez que se
//! elige el modo. Solo muestra: el cálculo lo hace la ventana en otro hilo
//! (`window/parecidas.rs`).

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use orbital_conexiones::{Estado, Sugerencia, Tipo};

/// Por qué la lista está vacía.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Vacio {
    SinNota,
    Indexando,
    MuyCorta,
    NoIndexada,
    Ninguna,
}


/// Grado de parecido en palabras (para la fila y el lector de pantalla).
pub fn grado(puntaje: f32) -> &'static str {
    if puntaje >= 0.5 {
        "parecido alto"
    } else if puntaje >= 0.25 {
        "parecido medio"
    } else {
        "parecido bajo"
    }
}

fn marca(estado: &Estado) -> Option<String> {
    match estado {
        Estado::Ninguno => None,
        Estado::Enlazada => Some("ya enlazada".into()),
        Estado::Conectada(tipo) => Some(format!("conectada: {tipo}")),
    }
}

fn carpeta(ruta: &str) -> &str {
    ruta.rsplit_once('/').map_or("", |(c, _)| c)
}

fn fila(s: &Sugerencia) -> gtk::ListBoxRow {
    let caja = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(3)
        .margin_top(8)
        .margin_bottom(8)
        .margin_start(10)
        .margin_end(10)
        .build();
    let titulo = match (&s.seccion, s.tipo) {
        (Some(sec), _) => format!("{} › {sec}", s.titulo),
        (None, Tipo::Trozo) => format!("{} (fragmento)", s.titulo),
        _ => s.titulo.clone(),
    };
    caja.append(
        &gtk::Label::builder()
            .label(&titulo)
            .xalign(0.0)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .css_classes(["heading"])
            .build(),
    );
    let meta = gtk::Box::builder().spacing(6).build();
    let barra = gtk::LevelBar::builder()
        .min_value(0.0)
        .max_value(1.0)
        .value(f64::from(s.puntaje))
        .width_request(40)
        .valign(gtk::Align::Center)
        .build();
    barra.update_property(&[gtk::accessible::Property::Label(grado(s.puntaje))]);
    meta.append(&barra);
    let mut detalle = vec![grado(s.puntaje).to_owned()];
    let c = carpeta(s.ruta.as_str());
    if !c.is_empty() {
        detalle.insert(0, c.to_owned());
    }
    if let Some(m) = marca(&s.estado) {
        detalle.push(m);
    }
    meta.append(
        &gtk::Label::builder()
            .label(detalle.join(" · "))
            .xalign(0.0)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .css_classes(["dim-label", "caption"])
            .build(),
    );
    caja.append(&meta);
    if !s.extracto.is_empty() {
        caja.append(
            &gtk::Label::builder()
                .label(&s.extracto)
                .xalign(0.0)
                .wrap(true)
                .wrap_mode(gtk::pango::WrapMode::WordChar)
                .lines(3)
                .ellipsize(gtk::pango::EllipsizeMode::End)
                .css_classes(["caption"])
                .build(),
        );
    }
    let row = gtk::ListBoxRow::builder().child(&caja).build();
    let mut nombre = vec![titulo, grado(s.puntaje).to_owned()];
    if let Some(m) = marca(&s.estado) {
        nombre.push(m);
    }
    row.update_property(&[gtk::accessible::Property::Label(&nombre.join(", "))]);
    row
}

type AlcanceFn = Box<dyn Fn(bool)>;
type AbrirFn = Box<dyn Fn(&str, u32)>;

struct InnerLista {
    paginas: gtk::Stack,
    lista: gtk::ListBox,
    vacio: adw::StatusPage,
    sugerencias: RefCell<Vec<Sugerencia>>,
    al_abrir: RefCell<Option<AbrirFn>>,
}

/// Lista de sugerencias con su estado vacío (el panel y «Buscar por significado» la comparten).
#[derive(Clone)]
pub struct ListaSugerencias(Rc<InnerLista>);

impl ListaSugerencias {
    pub fn new(nombre_accesible: &str) -> Self {
        let lista = gtk::ListBox::builder()
            .selection_mode(gtk::SelectionMode::None)
            .css_classes(["boxed-list"])
            .valign(gtk::Align::Start)
            .margin_bottom(16)
            .build();
        lista.update_property(&[gtk::accessible::Property::Label(nombre_accesible)]);
        let vacio = adw::StatusPage::builder()
            .icon_name("edit-find-symbolic")
            .css_classes(["compact"])
            .build();
        let paginas = gtk::Stack::builder().vexpand(true).build();
        paginas.add_named(
            &gtk::ScrolledWindow::builder()
                .hscrollbar_policy(gtk::PolicyType::Never)
                .vexpand(true)
                .child(&lista)
                .build(),
            Some("lista"),
        );
        paginas.add_named(&vacio, Some("vacio"));
        let this = Self(Rc::new(InnerLista {
            paginas,
            lista,
            vacio,
            sugerencias: RefCell::new(Vec::new()),
            al_abrir: RefCell::new(None),
        }));
        let weak = Rc::downgrade(&this.0);
        this.0.lista.connect_row_activated(move |_, row| {
            let Some(i) = weak.upgrade() else { return };
            let destino = i
                .sugerencias
                .borrow()
                .get(row.index() as usize)
                .map(|s| (s.ruta.as_str().to_owned(), s.lineas.0));
            if let Some((ruta, linea)) = destino
                && let Some(f) = i.al_abrir.borrow().as_ref()
            {
                f(&ruta, linea);
            }
        });
        this
    }

    pub fn widget(&self) -> &gtk::Stack {
        &self.0.paginas
    }

    /// Abrir una sugerencia: ruta y primera línea de la unidad.
    pub fn connect_abrir(&self, f: impl Fn(&str, u32) + 'static) {
        *self.0.al_abrir.borrow_mut() = Some(Box::new(f));
    }

    /// Activa la primera fila (Enter en la búsqueda).
    pub fn activar_primera(&self) {
        if let Some(r) = self.0.lista.row_at_index(0) {
            r.activate();
        }
    }

    /// Muestra las sugerencias, o el estado vacío con su título y descripción.
    pub fn mostrar(&self, r: Result<Vec<Sugerencia>, (&str, &str)>) {
        let i = &self.0;
        match r {
            // Lo mismo que ya está a la vista (el cursor se movió dentro de la misma sección):
            // no se rearma la lista.
            Ok(v) if i.paginas.visible_child_name().as_deref() == Some("lista")
                && *i.sugerencias.borrow() == v => {}
            Ok(v) => {
                while let Some(c) = i.lista.first_child() {
                    i.lista.remove(&c);
                }
                for s in &v {
                    i.lista.append(&fila(s));
                }
                *i.sugerencias.borrow_mut() = v;
                i.paginas.set_visible_child_name("lista");
            }
            Err((titulo, desc)) => {
                while let Some(c) = i.lista.first_child() {
                    i.lista.remove(&c);
                }
                i.sugerencias.borrow_mut().clear();
                i.vacio.set_title(titulo);
                i.vacio.set_description(Some(desc));
                i.paginas.set_visible_child_name("vacio");
            }
        }
    }

    /// Rutas listadas, en orden (pruebas).
    #[cfg(test)]
    pub fn rutas(&self) -> Vec<String> {
        self.0
            .sugerencias
            .borrow()
            .iter()
            .map(|s| s.ruta.as_str().to_owned())
            .collect()
    }

    /// Título del estado vacío a la vista, si lo hay (pruebas).
    #[cfg(test)]
    pub fn titulo_vacio(&self) -> Option<String> {
        (self.0.paginas.visible_child_name().as_deref() == Some("vacio"))
            .then(|| self.0.vacio.title().to_string())
    }
}

struct Inner {
    root: gtk::Box,
    estado: gtk::Label,
    lista: ListaSugerencias,
    nota: gtk::ToggleButton,
    seccion: gtk::ToggleButton,
    /// Cambiar el alcance desde el código no avisa.
    silencio: Cell<bool>,
    al_alcance: RefCell<Option<AlcanceFn>>,
}

#[derive(Clone)]
pub struct PanelParecidas(Rc<Inner>);

impl PanelParecidas {
    pub fn new() -> Self {
        let root = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(8)
            .margin_top(10)
            .margin_start(12)
            .margin_end(12)
            .vexpand(true)
            .build();
        root.append(
            &gtk::Label::builder()
                .label("NOTAS PARECIDAS")
                .xalign(0.0)
                .css_classes(["orbital-right-heading"])
                .build(),
        );

        let nota = gtk::ToggleButton::builder()
            .label("Nota")
            .tooltip_text("Comparar la nota entera")
            .build();
        let seccion = gtk::ToggleButton::builder()
            .label("Sección")
            .tooltip_text("Comparar la sección donde está el cursor")
            .group(&nota)
            .build();
        nota.set_active(true);
        let alcance = gtk::Box::builder()
            .css_classes(["linked"])
            .halign(gtk::Align::Start)
            .build();
        alcance.update_property(&[gtk::accessible::Property::Label("Qué comparar")]);
        alcance.append(&nota);
        alcance.append(&seccion);
        root.append(&alcance);

        let estado = gtk::Label::builder()
            .xalign(0.0)
            .wrap(true)
            .css_classes(["dim-label", "caption"])
            .build();
        root.append(&estado);

        let lista = ListaSugerencias::new("Notas parecidas");
        root.append(lista.widget());

        let this = Self(Rc::new(Inner {
            root,
            estado,
            lista,
            nota: nota.clone(),
            seccion: seccion.clone(),
            silencio: Cell::new(false),
            al_alcance: RefCell::new(None),
        }));
        let weak = Rc::downgrade(&this.0);
        seccion.connect_toggled(move |b| {
            if let Some(i) = weak.upgrade()
                && !i.silencio.get()
                && let Some(f) = i.al_alcance.borrow().as_ref()
            {
                f(b.is_active());
            }
        });
        this.mostrar(Err(Vacio::SinNota));
        this
    }

    pub fn widget(&self) -> &gtk::Box {
        &self.0.root
    }

    /// `true` si compara la sección del cursor.
    pub fn por_seccion(&self) -> bool {
        self.0.seccion.is_active()
    }

    /// Pone el alcance sin avisar (la preferencia guardada).
    pub fn set_por_seccion(&self, por_seccion: bool) {
        self.0.silencio.set(true);
        if por_seccion {
            self.0.seccion.set_active(true);
        } else {
            self.0.nota.set_active(true);
        }
        self.0.silencio.set(false);
    }

    /// Elige el alcance Sección como lo haría la usuaria (avisa y se guarda).
    pub fn elegir_seccion(&self) {
        self.0.seccion.set_active(true);
    }

    pub fn connect_alcance(&self, f: impl Fn(bool) + 'static) {
        *self.0.al_alcance.borrow_mut() = Some(Box::new(f));
    }

    /// Abrir una sugerencia: ruta y primera línea de la unidad.
    pub fn connect_abrir(&self, f: impl Fn(&str, u32) + 'static) {
        self.0.lista.connect_abrir(f);
    }

    pub fn set_estado(&self, texto: &str) {
        self.0.estado.set_label(texto);
        self.0.estado.set_visible(!texto.is_empty());
    }

    pub fn mostrar(&self, r: Result<Vec<Sugerencia>, Vacio>) {
        let r = match r {
            Ok(v) if v.is_empty() => Err(Vacio::Ninguna),
            otro => otro,
        };
        self.0.lista.mostrar(r.map_err(|v| match v {
            Vacio::SinNota => ("Sin nota abierta", "Abrí una nota para ver las parecidas."),
            Vacio::Indexando => (
                "Indexando la bóveda…",
                "En unos segundos aparecen las sugerencias.",
            ),
            Vacio::MuyCorta => (
                "Nota demasiado corta",
                "Hace falta un poco más de texto para compararla con otras.",
            ),
            Vacio::NoIndexada => (
                "Esta nota no se compara",
                "Está en una carpeta excluida o no es una nota.",
            ),
            Vacio::Ninguna => (
                "No hay notas parecidas",
                "Ninguna otra nota comparte temas con esta.",
            ),
        }));
    }

    /// Rutas listadas, en orden (pruebas).
    #[cfg(test)]
    pub fn rutas(&self) -> Vec<String> {
        self.0.lista.rutas()
    }

    /// Título del estado vacío a la vista, si lo hay (pruebas).
    #[cfg(test)]
    pub fn titulo_vacio(&self) -> Option<String> {
        self.0.lista.titulo_vacio()
    }
}
