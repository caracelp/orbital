//! Barra derecha del diseño de interfaz (025) con tres modos, como la maqueta:
//! - **Propiedades**: «Metadatos de la nota» (Nombre, Formato, Ubicación, Palabras) y «Etiquetas».
//! - **Contexto**: retroenlaces (el panel de la 003) y «Etiquetas». La sección «Enlaces entrantes»
//!   de la maqueta se quitó en la 049: repetía las mismas notas que Retroenlaces (salían de los
//!   mismos retroenlaces del grafo).
//! - **Grafo**: la nota abierta y sus vecinos (decisión de la usuaria: grafo local real).
//! - **Galería** (034): las imágenes y los videos de la nota abierta ([`GaleriaLateral`]), que
//!   se arma recién la primera vez que se elige.
//! - **Notas parecidas** (080): las notas o secciones más parecidas a la abierta
//!   ([`PanelParecidas`]), también armado al elegirlo por primera vez.
//!
//! Solo muestra: los datos los arma la ventana. El grafo local se pide solo con su modo a la vista.

use gtk::prelude::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::editor::right_sidebar::RightSidebar;
use crate::falacias_panel::PanelFalacias;
use crate::galeria_lateral::GaleriaLateral;
use crate::grafo::{GrafoDatos, VistaGrafo};
use crate::parecidas_panel::PanelParecidas;
use crate::poesia_panel::PanelPoesia;

/// Datos de «Metadatos de la nota».
pub struct Metadatos {
    pub nombre: String,
    pub formato: String,
    pub ubicacion: String,
    pub palabras: Option<usize>,
    pub etiquetas: Vec<String>,
}

type ModoFn = Box<dyn Fn(&str)>;
type AbrirFn = Box<dyn Fn(&str)>;
type CrearGaleriaFn = Box<dyn Fn(&GaleriaLateral)>;
type CrearPoesiaFn = Box<dyn Fn(&PanelPoesia)>;
type CrearFalaciasFn = Box<dyn Fn(&PanelFalacias)>;
type CrearParecidasFn = Box<dyn Fn(&PanelParecidas)>;

struct Inner {
    root: gtk::Box,
    stack: gtk::Stack,
    valores: [gtk::Label; 4],
    chips: [gtk::FlowBox; 2],
    grafo: VistaGrafo,
    grafo_msg: gtk::Label,
    saltos: Cell<u8>,
    botones_saltos: [gtk::ToggleButton; 3],
    al_cambiar_modo: RefCell<Option<ModoFn>>,
    al_abrir: RefCell<Option<AbrirFn>>,
    /// Páginas que todavía no están en el `Stack` (se agregan al elegirlas).
    pendientes: RefCell<Vec<(&'static str, gtk::Box)>>,
    /// La galería lateral, creada al elegir su modo por primera vez.
    galeria: RefCell<Option<GaleriaLateral>>,
    al_crear_galeria: RefCell<Option<CrearGaleriaFn>>,
    boton_galeria: gtk::ToggleButton,
    /// Panel de Poesía y Rap (020a), creado recién al abrirlo por primera vez.
    poesia: RefCell<Option<PanelPoesia>>,
    al_crear_poesia: RefCell<Option<CrearPoesiaFn>>,
    boton_poesia: gtk::ToggleButton,
    /// Panel de Lógica y Falacias (022), creado recién al abrirlo por primera vez.
    falacias: RefCell<Option<PanelFalacias>>,
    al_crear_falacias: RefCell<Option<CrearFalaciasFn>>,
    /// Notas parecidas (080), creado recién al abrirlo por primera vez.
    parecidas: RefCell<Option<PanelParecidas>>,
    al_crear_parecidas: RefCell<Option<CrearParecidasFn>>,
    boton_parecidas: gtk::ToggleButton,
    boton_falacias: gtk::ToggleButton,
}

#[derive(Clone)]
pub struct PanelDerecho(Rc<Inner>);

/// Título de bloque en mayúsculas (`.right-content h3` de la maqueta).
fn titulo(texto: &str) -> gtk::Label {
    gtk::Label::builder()
        .label(texto)
        .xalign(0.0)
        .css_classes(["orbital-right-heading"])
        .build()
}

fn chips() -> gtk::FlowBox {
    let f = gtk::FlowBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .column_spacing(7)
        .row_spacing(7)
        .max_children_per_line(8)
        .homogeneous(false)
        .build();
    f.update_property(&[gtk::accessible::Property::Label("Etiquetas de la nota")]);
    f
}

fn bloque(hijos: &[&gtk::Widget]) -> gtk::Box {
    let b = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(10)
        .css_classes(["orbital-right-block"])
        .build();
    for h in hijos {
        b.append(*h);
    }
    b
}

fn desplazable(contenido: &gtk::Box) -> gtk::ScrolledWindow {
    gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vexpand(true)
        .child(contenido)
        .build()
}

impl PanelDerecho {
    pub fn new(contexto: &RightSidebar) -> Self {
        // Cabecera: los tres modos.
        let cabecera = gtk::Box::builder()
            .spacing(5)
            .css_classes(["orbital-right-head"])
            .build();
        cabecera.update_property(&[gtk::accessible::Property::Label("Modo del panel derecho")]);
        let b_prop = crate::iconos::boton_alternable("archivo", "Propiedades YAML");
        let b_ctx = crate::iconos::boton_alternable("red", "Contexto");
        let b_graf = crate::iconos::boton_alternable("estrella", "Grafo de conexiones");
        let b_gal = crate::iconos::boton_alternable("tipo-imagen", "Galería de la nota");
        let b_poe = crate::iconos::boton_alternable("lirica", "Poesía y Rap");
        let b_log = crate::iconos::boton_alternable("logica", "Lógica y Falacias");
        let b_par = crate::iconos::boton_alternable("parecidas", "Notas parecidas");
        b_ctx.set_group(Some(&b_prop));
        b_graf.set_group(Some(&b_prop));
        b_gal.set_group(Some(&b_prop));
        b_poe.set_group(Some(&b_prop));
        b_log.set_group(Some(&b_prop));
        b_par.set_group(Some(&b_prop));
        b_prop.set_active(true);
        cabecera.append(&b_prop);
        cabecera.append(&b_ctx);
        cabecera.append(&b_graf);
        cabecera.append(&b_gal);
        cabecera.append(&b_poe);
        cabecera.append(&b_log);
        cabecera.append(&b_par);

        // Propiedades: metadatos y etiquetas.
        let valores: [gtk::Label; 4] = std::array::from_fn(|_| {
            gtk::Label::builder()
                .xalign(1.0)
                .hexpand(true)
                .wrap(true)
                .wrap_mode(gtk::pango::WrapMode::WordChar)
                .selectable(true)
                .css_classes(["orbital-meta-value"])
                .build()
        });
        let meta = bloque(&[titulo("METADATOS DE LA NOTA").upcast_ref()]);
        for (rotulo, valor) in ["Nombre", "Formato", "Ubicación", "Palabras"]
            .iter()
            .zip(&valores)
        {
            let fila = gtk::Box::builder()
                .spacing(12)
                .css_classes(["orbital-meta-row"])
                .build();
            fila.append(
                &gtk::Label::builder()
                    .label(*rotulo)
                    .xalign(0.0)
                    .css_classes(["orbital-meta-label"])
                    .build(),
            );
            fila.append(valor);
            meta.append(&fila);
        }
        let chips: [gtk::FlowBox; 2] = std::array::from_fn(|_| chips());
        let propiedades = gtk::Box::new(gtk::Orientation::Vertical, 0);
        propiedades.append(&meta);
        propiedades.append(&bloque(&[
            titulo("ETIQUETAS").upcast_ref(),
            chips[0].upcast_ref(),
        ]));

        // Contexto: retroenlaces (el panel existente) y etiquetas.
        let ctx = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let retro = contexto.widget();
        retro.set_vexpand(false);
        ctx.append(retro);
        ctx.append(&bloque(&[
            titulo("ETIQUETAS").upcast_ref(),
            chips[1].upcast_ref(),
        ]));

        // Grafo local (025, 030): cabecera con selector compacto de saltos «1 · 2 · 3».
        let grafo_cabecera = gtk::Box::builder()
            .orientation(gtk::Orientation::Horizontal)
            .spacing(6)
            .build();
        let grafo_titulo = titulo("GRAFO DE CONEXIONES");
        grafo_titulo.set_hexpand(true);
        let caja_saltos = gtk::Box::builder()
            .orientation(gtk::Orientation::Horizontal)
            .spacing(2)
            .valign(gtk::Align::Center)
            .build();
        caja_saltos.update_property(&[gtk::accessible::Property::Label(
            "Profundidad en saltos del grafo local",
        )]);
        let b_s1 = gtk::ToggleButton::builder()
            .label("1")
            .tooltip_text("Vecinos a 1 salto")
            .css_classes(["flat", "caption"])
            .build();
        b_s1.update_property(&[gtk::accessible::Property::Label("1 salto")]);
        let b_s2 = gtk::ToggleButton::builder()
            .label("2")
            .tooltip_text("Vecinos hasta 2 saltos")
            .css_classes(["flat", "caption"])
            .build();
        b_s2.update_property(&[gtk::accessible::Property::Label("2 saltos")]);
        let b_s3 = gtk::ToggleButton::builder()
            .label("3")
            .tooltip_text("Vecinos hasta 3 saltos")
            .css_classes(["flat", "caption"])
            .build();
        b_s3.update_property(&[gtk::accessible::Property::Label("3 saltos")]);
        b_s2.set_group(Some(&b_s1));
        b_s3.set_group(Some(&b_s1));
        b_s1.set_active(true);
        caja_saltos.append(&b_s1);
        caja_saltos.append(&b_s2);
        caja_saltos.append(&b_s3);
        grafo_cabecera.append(&grafo_titulo);
        grafo_cabecera.append(&caja_saltos);
        let botones_saltos = [b_s1, b_s2, b_s3];

        let grafo = VistaGrafo::new();
        grafo.set_height_request(260);
        grafo.update_property(&[gtk::accessible::Property::Label(
            "Grafo de conexiones de la nota: la nota en el centro y sus vecinas alrededor",
        )]);
        let grafo_msg = gtk::Label::builder()
            .wrap(true)
            .xalign(0.0)
            .css_classes(["orbital-context-empty"])
            .build();
        let graf = bloque(&[
            grafo_cabecera.upcast_ref(),
            grafo.upcast_ref(),
            grafo_msg.upcast_ref(),
        ]);

        // No homogéneo: el alto y el ancho son los de la página a la vista (las otras no se miden
        // en cada disposición). Contexto y Grafo se agregan la primera vez que se eligen.
        let stack = gtk::Stack::builder()
            .transition_type(gtk::StackTransitionType::Crossfade)
            .hhomogeneous(false)
            .vhomogeneous(false)
            .vexpand(true)
            .build();
        stack.add_named(&desplazable(&propiedades), Some("propiedades"));
        let pendientes = RefCell::new(vec![("contexto", ctx), ("grafo", graf)]);

        let root = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .css_classes(["orbital-right-panel"])
            .build();
        root.update_property(&[gtk::accessible::Property::Label("Panel de la nota")]);
        root.append(&cabecera);
        root.append(&stack);

        let this = Self(Rc::new(Inner {
            root,
            stack,
            valores,
            chips,
            grafo,
            grafo_msg,
            saltos: Cell::new(1),
            botones_saltos,
            al_cambiar_modo: RefCell::new(None),
            al_abrir: RefCell::new(None),
            pendientes,
            galeria: RefCell::new(None),
            al_crear_galeria: RefCell::new(None),
            boton_galeria: b_gal.clone(),
            poesia: RefCell::new(None),
            al_crear_poesia: RefCell::new(None),
            boton_poesia: b_poe.clone(),
            falacias: RefCell::new(None),
            al_crear_falacias: RefCell::new(None),
            boton_falacias: b_log.clone(),
            parecidas: RefCell::new(None),
            al_crear_parecidas: RefCell::new(None),
            boton_parecidas: b_par.clone(),
        }));
        for (idx, b) in this.0.botones_saltos.iter().enumerate() {
            let n_saltos = (idx + 1) as u8;
            let weak = Rc::downgrade(&this.0);
            b.connect_toggled(move |b| {
                let Some(i) = weak.upgrade() else { return };
                if b.is_active() && i.saltos.get() != n_saltos {
                    i.saltos.set(n_saltos);
                    if let Some(f) = i.al_cambiar_modo.borrow().as_ref() {
                        f("grafo");
                    }
                }
            });
        }
        for (b, modo) in [
            (b_prop, "propiedades"),
            (b_ctx, "contexto"),
            (b_graf, "grafo"),
            (b_gal, "galeria"),
            (b_poe, "lirica"),
            (b_log, "logica"),
            (b_par, "parecidas"),
        ] {
            let weak = Rc::downgrade(&this.0);
            b.connect_toggled(move |b| {
                let Some(i) = weak.upgrade() else { return };
                if b.is_active() {
                    if modo == "galeria" && i.galeria.borrow().is_none() {
                        // La galería tiene su propio desplazamiento.
                        let g = GaleriaLateral::new();
                        i.stack.add_named(g.widget(), Some("galeria"));
                        *i.galeria.borrow_mut() = Some(g.clone());
                        if let Some(f) = i.al_crear_galeria.borrow().as_ref() {
                            f(&g);
                        }
                    }
                    if modo == "lirica" && i.poesia.borrow().is_none() {
                        let p = PanelPoesia::new();
                        i.stack.add_named(p.widget(), Some("lirica"));
                        *i.poesia.borrow_mut() = Some(p.clone());
                        if let Some(f) = i.al_crear_poesia.borrow().as_ref() {
                            f(&p);
                        }
                    }
                    if modo == "logica" && i.falacias.borrow().is_none() {
                        let fpanel = PanelFalacias::new();
                        i.stack.add_named(fpanel.widget(), Some("logica"));
                        *i.falacias.borrow_mut() = Some(fpanel.clone());
                        if let Some(f) = i.al_crear_falacias.borrow().as_ref() {
                            f(&fpanel);
                        }
                    }
                    if modo == "parecidas" && i.parecidas.borrow().is_none() {
                        let p = PanelParecidas::new();
                        i.stack.add_named(p.widget(), Some("parecidas"));
                        *i.parecidas.borrow_mut() = Some(p.clone());
                        if let Some(f) = i.al_crear_parecidas.borrow().as_ref() {
                            f(&p);
                        }
                    }
                    let pagina = {
                        let mut p = i.pendientes.borrow_mut();
                        p.iter().position(|(m, _)| *m == modo).map(|n| p.remove(n))
                    };
                    if let Some((nombre, contenido)) = pagina {
                        i.stack.add_named(&desplazable(&contenido), Some(nombre));
                    }
                    i.stack.set_visible_child_name(modo);
                    if let Some(f) = i.al_cambiar_modo.borrow().as_ref() {
                        f(modo);
                    }
                }
            });
        }
        let weak = Rc::downgrade(&this.0);
        this.0.grafo.set_on_abrir(move |ruta| {
            if let Some(i) = weak.upgrade()
                && let Some(f) = i.al_abrir.borrow().as_ref()
            {
                f(ruta);
            }
        });
        this.set_nota(None);
        this
    }

    pub fn widget(&self) -> &gtk::Box {
        &self.0.root
    }

    /// La galería lateral, si ya se eligió su modo alguna vez.
    pub fn galeria(&self) -> Option<GaleriaLateral> {
        self.0.galeria.borrow().clone()
    }

    /// Lo que se hace con la galería lateral al crearla (conectar sus pedidos).
    pub fn connect_galeria(&self, f: impl Fn(&GaleriaLateral) + 'static) {
        *self.0.al_crear_galeria.borrow_mut() = Some(Box::new(f));
    }

    /// Muestra el modo Galería (el atajo de la galería lateral).
    pub fn mostrar_galeria(&self) {
        self.0.boton_galeria.set_active(true);
    }

    /// El panel de Poesía y Rap (020a), si ya se abrió alguna vez.
    pub fn poesia(&self) -> Option<PanelPoesia> {
        self.0.poesia.borrow().clone()
    }

    /// Conecta la inicialización perezosa del panel de Poesía y Rap (020a).
    pub fn connect_poesia(&self, f: impl Fn(&PanelPoesia) + 'static) {
        *self.0.al_crear_poesia.borrow_mut() = Some(Box::new(f));
    }

    /// Muestra el modo «Poesía y Rap» en la barra derecha.
    pub fn mostrar_poesia(&self) {
        self.0.boton_poesia.set_active(true);
    }

    /// El panel de Lógica y Falacias (022), si ya se abrió alguna vez.
    pub fn falacias(&self) -> Option<PanelFalacias> {
        self.0.falacias.borrow().clone()
    }

    /// Conecta la inicialización perezosa del panel de Lógica y Falacias (022).
    pub fn connect_falacias(&self, f: impl Fn(&PanelFalacias) + 'static) {
        *self.0.al_crear_falacias.borrow_mut() = Some(Box::new(f));
    }

    /// Muestra el modo «Lógica y Falacias» en la barra derecha.
    pub fn mostrar_falacias(&self) {
        self.0.boton_falacias.set_active(true);
    }

    pub fn parecidas(&self) -> Option<PanelParecidas> {
        self.0.parecidas.borrow().clone()
    }

    /// Conecta la inicialización perezosa de Notas parecidas (080).
    pub fn connect_parecidas(&self, f: impl Fn(&PanelParecidas) + 'static) {
        *self.0.al_crear_parecidas.borrow_mut() = Some(Box::new(f));
    }

    /// Muestra el modo «Notas parecidas» en la barra derecha.
    pub fn mostrar_parecidas(&self) {
        self.0.boton_parecidas.set_active(true);
    }

    /// Modo a la vista: `propiedades`, `contexto`, `grafo` o `galeria`.
    pub fn modo(&self) -> String {
        self.0
            .stack
            .visible_child_name()
            .map(|s| s.to_string())
            .unwrap_or_default()
    }

    /// Cantidad de saltos elegida para el grafo local (`1`, `2` o `3`).
    pub fn saltos(&self) -> u8 {
        self.0.saltos.get()
    }

    /// Cambia el número de saltos del grafo local (`1..=3`) activando su botón.
    #[cfg(test)]
    pub fn set_saltos(&self, saltos: u8) {
        let idx = (saltos.clamp(1, 3) - 1) as usize;
        self.0.botones_saltos[idx].set_active(true);
    }

    /// Elige un modo como lo haría la usuaria (para las pruebas y capturas).
    #[cfg(test)]
    pub fn set_modo(&self, modo: &str) {
        let indice = [
            "propiedades",
            "contexto",
            "grafo",
            "galeria",
            "lirica",
            "logica",
            "parecidas",
        ]
        .iter()
        .position(|m| *m == modo);
        let mut hijo = self.0.root.first_child().and_then(|c| c.first_child());
        let mut n = 0;
        while let Some(w) = hijo {
            if Some(n) == indice
                && let Some(b) = w.downcast_ref::<gtk::ToggleButton>()
            {
                b.set_active(true);
            }
            n += 1;
            hijo = w.next_sibling();
        }
    }

    pub fn connect_modo(&self, f: impl Fn(&str) + 'static) {
        *self.0.al_cambiar_modo.borrow_mut() = Some(Box::new(f));
    }

    /// Abrir una nota desde un nodo del grafo local.
    pub fn connect_abrir(&self, f: impl Fn(&str) + 'static) {
        *self.0.al_abrir.borrow_mut() = Some(Box::new(f));
    }

    /// Metadatos y etiquetas de la nota abierta (o nada).
    pub fn set_nota(&self, nota: Option<Metadatos>) {
        let i = &self.0;
        let (vals, etiquetas): ([String; 4], Vec<String>) = match nota {
            Some(m) => (
                [
                    m.nombre,
                    m.formato,
                    m.ubicacion,
                    m.palabras.map_or_else(|| "—".to_owned(), |p| p.to_string()),
                ],
                m.etiquetas,
            ),
            None => (std::array::from_fn(|_| "—".to_owned()), Vec::new()),
        };
        for (l, v) in i.valores.iter().zip(vals) {
            l.set_label(&v);
        }
        for f in &i.chips {
            f.remove_all();
            if etiquetas.is_empty() {
                f.append(
                    &gtk::Label::builder()
                        .label("Sin etiquetas")
                        .css_classes(["orbital-context-empty"])
                        .build(),
                );
            }
            for e in &etiquetas {
                f.append(
                    &gtk::Label::builder()
                        .label(format!("#{e}"))
                        .css_classes(["orbital-tag-chip"])
                        .build(),
                );
            }
        }
    }

    /// Cambia solo «Palabras» (mientras se escribe).
    pub fn set_palabras(&self, palabras: usize) {
        self.0.valores[3].set_label(&palabras.to_string());
    }

    /// Datos del grafo local (`None`: sin nota o cargando).
    pub fn set_grafo(&self, datos: Option<Rc<GrafoDatos>>, mensaje: &str) {
        let i = &self.0;
        match datos {
            Some(d) => {
                i.grafo.set_visible(true);
                i.grafo.set_datos(d);
            }
            None => {
                i.grafo.limpiar();
                i.grafo.set_visible(false);
            }
        }
        i.grafo_msg.set_label(mensaje);
        i.grafo_msg.set_visible(!mensaje.is_empty());
    }
}
