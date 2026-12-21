//! La grilla de pósters (`gtk::GridView`) y la lista compacta (`gtk::ListView`) de la colección
//! (082, research R6). El modelo son objetos [`Fila`] livianos (un índice a la colección); filtrar
//! y ordenar se hace en Rust y se vuelca con un solo `splice`.

use std::cell::Cell;
use std::rc::Rc;

use gtk::{gio, glib, prelude::*, subclass::prelude::*};

use super::celda::{self, Celda};

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Fila {
        pub a: Cell<u32>,
        pub b: Cell<u32>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Fila {
        const NAME: &'static str = "OrbitalGardenFila";
        type Type = super::Fila;
    }

    impl ObjectImpl for Fila {}
}

glib::wrapper! {
    /// Un elemento de los modelos de Garden: un índice (`a`) y un dato extra (`b`).
    pub struct Fila(ObjectSubclass<imp::Fila>);
}

impl Fila {
    pub fn new(a: u32, b: u32) -> Self {
        let f: Self = glib::Object::new();
        f.imp().a.set(a);
        f.imp().b.set(b);
        f
    }

    pub fn a(&self) -> u32 {
        self.imp().a.get()
    }

    pub fn b(&self) -> u32 {
        self.imp().b.get()
    }
}

/// De dónde sacan las celdas los datos de la obra `i` y su nombre accesible.
pub type Proveedor = Rc<dyn Fn(u32) -> Option<(celda::Datos, String)>>;

/// La fábrica de celdas (grilla o lista compacta).
pub fn fabrica(compacta: bool, datos: Proveedor) -> gtk::SignalListItemFactory {
    let f = gtk::SignalListItemFactory::new();
    f.connect_setup(move |_, item| {
        let Some(item) = item.downcast_ref::<gtk::ListItem>() else {
            return;
        };
        item.set_child(Some(&Celda::new(compacta)));
    });
    f.connect_bind(move |_, item| {
        let Some(item) = item.downcast_ref::<gtk::ListItem>() else {
            return;
        };
        let (Some(fila), Some(c)) = (
            item.item().and_downcast::<Fila>(),
            item.child().and_downcast::<Celda>(),
        ) else {
            return;
        };
        if let Some((d, nombre)) = datos(fila.a()) {
            c.set_obra(fila.a());
            c.mostrar(d);
            item.set_accessible_label(&nombre);
        }
    });
    f.connect_unbind(|_, item| {
        if let Some(c) = item
            .downcast_ref::<gtk::ListItem>()
            .and_then(|i| i.child().and_downcast::<Celda>())
        {
            c.soltar();
        }
    });
    f
}

/// Reemplaza el contenido del modelo por los índices dados, en una sola llamada.
pub fn volcar(store: &gio::ListStore, indices: &[u32]) {
    let nuevos: Vec<glib::Object> = indices.iter().map(|i| Fila::new(*i, 0).upcast()).collect();
    store.splice(0, store.n_items(), &nuevos);
}
