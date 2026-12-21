//! Garden (082): la parte «superior» de Orbital, con módulos propios. Ground es todo lo demás
//! (bóveda, explorador, editor…). El alternador del riel pasa de uno a otro.
//!
//! Nada de Garden se construye ni se lee hasta la primera vez que se entra en una sesión
//! (FR-009): la ventana guarda un `Option<Garden>` que vale `None` hasta entonces.

pub mod medios;

use std::rc::Rc;
use std::sync::{Arc, RwLock};

use adw::prelude::*;
use orbital_vault::{RelPath, SearchIndex, Vault};

/// Ground o Garden. Uno solo activo por ventana; se recuerda entre sesiones.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Modo {
    #[default]
    Ground,
    Garden,
}

impl Modo {
    pub fn clave(self) -> &'static str {
        match self {
            Modo::Ground => "ground",
            Modo::Garden => "garden",
        }
    }

    pub fn leer(t: &str) -> Modo {
        if t == "garden" {
            Modo::Garden
        } else {
            Modo::Ground
        }
    }
}

/// Lo que Garden necesita de la ventana (la implementa `window/garden.rs`).
pub trait Anfitrion {
    fn boveda(&self) -> Option<Arc<Vault>>;
    fn indice(&self) -> Option<Arc<RwLock<SearchIndex>>>;
    fn aviso(&self, texto: &str);
    /// Vuelve a Ground y abre la nota.
    fn abrir_nota(&self, ruta: &RelPath);
    /// Manda un archivo a la papelera (con «Deshacer»).
    fn papelera(&self, ruta: RelPath);
    /// Garden escribió un archivo: el índice y el grafo lo leen ya, sin esperar al vigilante.
    fn escrito(&self, ruta: &RelPath);
    fn ventana(&self) -> gtk::Window;
    /// Si se guarda el estado de la app (no en el modo de captura).
    fn persistir(&self) -> bool;
}

/// Un módulo de Garden: nombre, ícono y su vista, que se construye la primera vez (FR-008).
pub trait ModuloGarden {
    fn id(&self) -> &'static str;
    fn nombre(&self) -> &'static str;
    fn icono(&self) -> &'static str;
    fn widget(&self) -> gtk::Widget;
}

/// Garden ya construido: la pila de módulos y sus botones en el riel.
pub struct Garden {
    pub pila: adw::ViewStack,
    pub riel: gtk::Box,
    pub medios: medios::Medios,
}

impl Garden {
    /// Arma Garden con su módulo inicial. `paleta` es el botón de la Paleta de comandos para la
    /// zona del riel de Garden (la única acción global del riel, contrato §1).
    pub fn new(anfitrion: Rc<dyn Anfitrion>, estado: &crate::state::GardenState) -> Garden {
        let pila = adw::ViewStack::new();
        pila.add_css_class("orbital-garden");
        let riel = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(8)
            .build();
        let medios = medios::Medios::new(anfitrion, &estado.medios);
        let modulos: [&dyn ModuloGarden; 1] = [&medios];
        let mut grupo: Option<gtk::ToggleButton> = None;
        for m in modulos {
            pila.add_titled(&m.widget(), Some(m.id()), m.nombre());
            let b = crate::iconos::boton_alternable(m.icono(), m.nombre());
            b.set_group(grupo.as_ref());
            if grupo.is_none() {
                b.set_active(true);
                grupo = Some(b.clone());
            }
            let (pila, id) = (pila.clone(), m.id());
            b.connect_toggled(move |b| {
                if b.is_active() {
                    pila.set_visible_child_name(id);
                }
            });
            riel.append(&b);
        }
        let paleta = crate::iconos::boton("comandos", "Paleta de comandos");
        paleta.set_action_name(Some("win.command-palette"));
        riel.append(&paleta);
        if pila.child_by_name(&estado.modulo).is_some() {
            pila.set_visible_child_name(&estado.modulo);
        }
        Garden { pila, riel, medios }
    }

    /// El módulo visible.
    pub fn modulo(&self) -> String {
        self.pila
            .visible_child_name()
            .map(|s| s.to_string())
            .unwrap_or_else(|| "medios".to_owned())
    }
}
