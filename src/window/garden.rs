//! Ground y Garden en la ventana (082, contrato de interfaz §1 y §2): el alternador, la pila
//! `modo`, lo que se oculta en Garden y el anfitrión de los módulos.
//!
//! Garden se construye la primera vez que se entra (FR-009). En Garden se desactivan las
//! acciones de la ventana que actúan sobre la nota o el explorador (así `Supr`, `F2` y compañía
//! no tocan la nota abierta en Ground); las que llevan a Ground (nota nueva, selector rápido…)
//! quedan y primero vuelven a Ground.

use std::time::Instant;

use crate::garden::{Anfitrion, Garden, Modo};

use super::*;

/// Lo que arma el esqueleto y cambia con el modo.
pub(super) struct Piezas {
    pub(super) modo: gtk::Stack,
    pub(super) riel_arriba: gtk::Stack,
    pub(super) alternador: gtk::ToggleButton,
    pub(super) marca: gtk::Label,
    pub(super) modos: gtk::Box,
    pub(super) izquierda: gtk::Box,
    pub(super) retroenlaces: gtk::ToggleButton,
}

/// El estado de Garden en la ventana.
pub(super) struct EstadoGarden {
    pub(super) piezas: Piezas,
    pub(super) garden: std::cell::OnceCell<Garden>,
    pub(super) modo: Cell<Modo>,
    /// Lo leído de `estado.yaml` al arrancar.
    pub(super) inicial: RefCell<crate::state::GardenState>,
    /// Acciones desactivadas al entrar a Garden y si estaban activas.
    pub(super) acciones: RefCell<Vec<(gio::SimpleAction, bool)>>,
    /// Visibilidad de lo que se oculta en Garden.
    pub(super) ocultos: RefCell<Vec<(gtk::Widget, bool)>>,
    pub(super) arranque_hecho: Cell<bool>,
}

impl EstadoGarden {
    pub(super) fn new(piezas: Piezas, inicial: crate::state::GardenState) -> Self {
        EstadoGarden {
            piezas,
            garden: std::cell::OnceCell::new(),
            modo: Cell::new(Modo::Ground),
            inicial: RefCell::new(inicial),
            acciones: RefCell::new(Vec::new()),
            ocultos: RefCell::new(Vec::new()),
            arranque_hecho: Cell::new(false),
        }
    }
}

/// Acciones que siguen activas en Garden (las demás actúan sobre Ground).
const EN_GARDEN: &[&str] = &[
    "alternar-garden",
    "garden-agregar",
    "garden-diario",
    "garden-lista-nueva",
    "command-palette",
    "preferences",
    "shortcuts",
    "quick-open",
    "new-note",
    "journal",
    "search",
    "open",
    "open-as",
    "ver-grafo",
    "ver-brujula",
    "ver-flashcards",
    "nuevo-canvas",
    "new-base",
];

/// Las que llevan a Ground: se envuelven para volver primero.
const A_GROUND: &[&str] = &[
    "quick-open",
    "new-note",
    "journal",
    "search",
    "open",
    "open-as",
    "ver-grafo",
    "ver-brujula",
    "ver-flashcards",
    "nuevo-canvas",
    "new-base",
];

/// El anfitrión de Garden: la ventana, sin retenerla.
struct Host(std::rc::Weak<Inner>);

impl Host {
    fn w(&self) -> Option<Window> {
        self.0.upgrade().map(Window)
    }
}

impl Anfitrion for Host {
    fn boveda(&self) -> Option<Arc<Vault>> {
        self.w()?.0.vault.borrow().clone()
    }
    fn indice(&self) -> Option<Arc<std::sync::RwLock<orbital_vault::SearchIndex>>> {
        self.w()?.0.search_index.borrow().clone()
    }
    fn aviso(&self, texto: &str) {
        if let Some(w) = self.w() {
            w.toast(texto);
        }
    }
    fn abrir_nota(&self, ruta: &RelPath) {
        let Some(w) = self.w() else { return };
        w.asegurar_ground();
        w.show_path(ruta.as_str());
    }
    fn papelera(&self, ruta: RelPath) {
        let Some(w) = self.w() else { return };
        glib::spawn_future_local(async move { w.do_trash(ruta).await });
    }
    fn escrito(&self, ruta: &RelPath) {
        let Some(w) = self.w() else { return };
        // No se registra como escritura propia: el índice tiene que leerla igual.
        w.update_search_index(ruta.clone(), false);
        if ruta.as_str().ends_with(".md") {
            w.update_graph(ruta.clone(), false);
        }
    }
    fn ventana(&self) -> gtk::Window {
        self.w()
            .map(|w| w.0.window.clone().upcast())
            .unwrap_or_default()
    }
    fn persistir(&self) -> bool {
        self.w().is_some_and(|w| w.0.persist.get())
    }
}

impl Window {
    /// Las acciones de Garden (se llama desde `setup_actions`, al final).
    pub(super) fn setup_garden_actions(&self, app: &adw::Application) {
        let w = &self.0.window;
        let alternar =
            gio::SimpleAction::new_stateful("alternar-garden", None, &false.to_variant());
        let this = self.clone();
        alternar.connect_activate(move |_, _| this.alternar_garden());
        w.add_action(&alternar);
        let simple = |nombre: &str, f: fn(&Window)| {
            let a = gio::SimpleAction::new(nombre, None);
            let this = self.clone();
            a.connect_activate(move |_, _| f(&this));
            w.add_action(&a);
        };
        simple("garden-agregar", |w| {
            if let Some(m) = w.entrar_garden() {
                m.nueva_obra();
            }
        });
        simple("garden-diario", |w| {
            if let Some(m) = w.entrar_garden() {
                m.mostrar_vista("diario");
            }
        });
        simple("garden-lista-nueva", |w| {
            if let Some(m) = w.entrar_garden() {
                m.lista_nueva();
            }
        });
        for nombre in A_GROUND {
            let Some(orig) = w.lookup_action(nombre) else {
                continue;
            };
            if orig.state().is_some() {
                continue;
            }
            let nueva = gio::SimpleAction::new(nombre, orig.parameter_type().as_deref());
            orig.bind_property("enabled", &nueva, "enabled")
                .sync_create()
                .build();
            let this = self.clone();
            nueva.connect_activate(move |_, p| {
                this.asegurar_ground();
                orig.activate(p);
            });
            w.remove_action(nombre);
            w.add_action(&nueva);
        }
        app.set_accels_for_action("win.alternar-garden", &["<Control><Alt>space"]);
    }

    /// Cambia de Ground a Garden o al revés.
    pub(super) fn alternar_garden(&self) {
        if self.0.garden.modo.get() == Modo::Garden {
            self.asegurar_ground();
        } else {
            self.entrar_garden();
        }
    }

    /// Pasa a Garden (construyéndolo si hace falta) y devuelve Medios.
    pub(super) fn entrar_garden(&self) -> Option<crate::garden::medios::Medios> {
        let i = &self.0;
        if i.vault.borrow().is_none() {
            self.toast("Abrí una bóveda para usar Garden");
            self.sincronizar_alternador();
            return None;
        }
        let g = &i.garden;
        let t0 = Instant::now();
        let construido = g.garden.get().is_none();
        let garden = g.garden.get_or_init(|| {
            let host: Rc<dyn Anfitrion> = Rc::new(Host(Rc::downgrade(&self.0)));
            let garden = Garden::new(host, &g.inicial.borrow());
            g.piezas.modo.add_named(&garden.pila, Some("garden"));
            g.piezas.riel_arriba.add_named(&garden.riel, Some("garden"));
            garden
        });
        if g.modo.get() != Modo::Garden {
            g.modo.set(Modo::Garden);
            // Ocultar lo de Ground.
            let mut ocultos = g.ocultos.borrow_mut();
            ocultos.clear();
            for w in [
                g.piezas.modos.clone().upcast::<gtk::Widget>(),
                g.piezas.izquierda.clone().upcast(),
                g.piezas.retroenlaces.clone().upcast(),
                i.status.widget().clone().upcast(),
                i.status.tab().clone().upcast(),
            ] {
                ocultos.push((w.clone(), w.is_visible()));
                w.set_visible(false);
            }
            drop(ocultos);
            // Desactivar las acciones de Ground.
            let mut acciones = g.acciones.borrow_mut();
            acciones.clear();
            for nombre in i.window.list_actions() {
                if EN_GARDEN.contains(&nombre.as_str()) {
                    continue;
                }
                if let Some(a) = i
                    .window
                    .lookup_action(&nombre)
                    .and_downcast::<gio::SimpleAction>()
                {
                    acciones.push((a.clone(), a.is_enabled()));
                    a.set_enabled(false);
                }
            }
            drop(acciones);
            g.piezas.modo.set_visible_child_name("garden");
            g.piezas.riel_arriba.set_visible_child_name("garden");
            g.piezas.marca.set_label("orbital · garden");
            self.sincronizar_alternador();
            self.guardar_modo();
            garden.medios.refrescar();
            if crate::garden::medios::midiendo() {
                let que = if construido {
                    "entrar a Garden (construcción)"
                } else {
                    "entrar a Garden"
                };
                i.window.add_tick_callback(move |_, _| {
                    crate::garden::medios::marca(Some(t0), que);
                    glib::ControlFlow::Break
                });
            }
        }
        Some(garden.medios.clone())
    }

    /// Vuelve a Ground si está en Garden (lo de Ground queda como estaba).
    pub(super) fn asegurar_ground(&self) {
        let i = &self.0;
        let g = &i.garden;
        if g.modo.get() != Modo::Garden {
            return;
        }
        let t0 = Instant::now();
        g.modo.set(Modo::Ground);
        for (a, activa) in g.acciones.borrow_mut().drain(..) {
            a.set_enabled(activa);
        }
        for (w, visible) in g.ocultos.borrow_mut().drain(..) {
            w.set_visible(visible);
        }
        // Los modos siguen a la barra izquierda.
        g.piezas.modos.set_visible(i.split.shows_sidebar());
        g.piezas.modo.set_visible_child_name("ground");
        g.piezas.riel_arriba.set_visible_child_name("ground");
        g.piezas.marca.set_label("orbital");
        self.sincronizar_alternador();
        self.guardar_modo();
        if crate::garden::medios::midiendo() {
            i.window.add_tick_callback(move |_, _| {
                crate::garden::medios::marca(Some(t0), "volver a Ground");
                glib::ControlFlow::Break
            });
        }
    }

    fn sincronizar_alternador(&self) {
        let g = &self.0.garden;
        let en_garden = g.modo.get() == Modo::Garden;
        if let Some(a) = self
            .0
            .window
            .lookup_action("alternar-garden")
            .and_downcast::<gio::SimpleAction>()
        {
            a.set_state(&en_garden.to_variant());
        }
        let t = if en_garden {
            "Volver a Ground (Ctrl+Alt+Espacio)"
        } else {
            "Ir a Garden (Ctrl+Alt+Espacio)"
        };
        let b = &g.piezas.alternador;
        b.set_tooltip_text(Some(t));
        b.update_property(&[gtk::accessible::Property::Description(t)]);
    }

    /// Guarda el modo y el módulo (en otro hilo).
    fn guardar_modo(&self) {
        if !self.0.persist.get() {
            return;
        }
        let g = &self.0.garden;
        let modo = g.modo.get();
        let modulo = g.garden.get().map(Garden::modulo);
        let medios = g.garden.get().map(|x| x.medios.estado());
        glib::spawn_future_local(async move {
            let _ = gio::spawn_blocking(move || {
                let mut s = AppState::load();
                s.garden.modo = modo;
                if let Some(m) = modulo {
                    s.garden.modulo = m;
                }
                if let Some(m) = medios {
                    s.garden.medios = m;
                }
                s.save()
            })
            .await;
        });
    }

    /// Al mostrar la bóveda por primera vez: abre en Garden si se cerró en Garden (R10).
    pub(super) fn garden_al_mostrar_boveda(&self) {
        let g = &self.0.garden;
        if g.arranque_hecho.replace(true) {
            if g.modo.get() == Modo::Garden
                && let Some(x) = g.garden.get()
            {
                x.medios.refrescar();
            }
            return;
        }
        if g.inicial.borrow().modo == Modo::Garden {
            self.entrar_garden();
        }
        if std::env::var("ORBITAL_MEDIR_GARDEN").is_ok_and(|v| v == "auto") {
            self.medir_garden_automatico();
        }
    }

    /// Medición de desarrollo (`ORBITAL_MEDIR_GARDEN=auto`): espera el índice, entra a Garden,
    /// espera la grilla y las portadas, mide consultas y cinco idas y vueltas, y cierra la app.
    fn medir_garden_automatico(&self) {
        let this = self.clone();
        glib::spawn_future_local(async move {
            let espera = std::time::Duration::from_millis(5);
            while this.0.search_index.borrow().is_none() {
                glib::timeout_future(espera).await;
            }
            // Que el resto del arranque (grafo, etiquetas) no se mezcle con la medición.
            glib::timeout_future(std::time::Duration::from_millis(1500)).await;
            println!("ORBITAL_MEDIR_GARDEN: índice listo; entrando a Garden");
            let Some(m) = this.entrar_garden() else {
                return;
            };
            let t = Instant::now();
            while !m.lista_para_medir() && t.elapsed().as_secs() < 20 {
                glib::timeout_future(espera).await;
            }
            glib::timeout_future(std::time::Duration::from_millis(500)).await;
            m.medir_consultas().await;
            for _ in 0..5 {
                glib::timeout_future(std::time::Duration::from_millis(300)).await;
                this.asegurar_ground();
                glib::timeout_future(std::time::Duration::from_millis(300)).await;
                this.entrar_garden();
            }
            glib::timeout_future(std::time::Duration::from_millis(300)).await;
            // Sin cerrar la ventana (no hay nada que guardar: la medición no persiste).
            std::process::exit(0);
        });
    }

    /// El índice cambió: Medios se pone al día si ya existe.
    pub(super) fn garden_refrescar(&self) {
        if let Some(g) = self.0.garden.garden.get() {
            g.medios.refrescar();
        }
    }

    /// Los comandos de Garden para la paleta.
    pub(super) fn comandos_garden(&self) -> Vec<crate::switcher::CommandEntry> {
        let en_garden = self.0.garden.modo.get() == Modo::Garden;
        let hay_boveda = self.0.vault.borrow().is_some();
        let c = |n: &str, a: &str, accel: Option<&str>| {
            crate::switcher::CommandEntry::new(
                n.to_owned(),
                a.to_owned(),
                accel.map(str::to_owned),
                hay_boveda,
            )
        };
        vec![
            c(
                if en_garden {
                    "Volver a Ground"
                } else {
                    "Ir a Garden"
                },
                "alternar-garden",
                Some("<Control><Alt>space"),
            ),
            c("Garden: agregar obra", "garden-agregar", None),
            c("Garden: abrir el Diario", "garden-diario", None),
            c("Garden: lista nueva", "garden-lista-nueva", None),
        ]
    }

    #[cfg(test)]
    pub(super) fn garden_construido(&self) -> bool {
        self.0.garden.garden.get().is_some()
    }

    #[cfg(test)]
    pub(super) fn modo_garden(&self) -> Modo {
        self.0.garden.modo.get()
    }
}
