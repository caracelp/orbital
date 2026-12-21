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

thread_local! {
    /// Medición: tiempo y cantidad de celdas armadas (`bind`) desde la última lectura.
    pub static ARMADO: std::cell::Cell<(std::time::Duration, u32)> =
        const { std::cell::Cell::new((std::time::Duration::ZERO, 0)) };
}

/// El nombre accesible de la obra `i`.
pub type Nombre = Rc<dyn Fn(u32) -> Option<String>>;

/// La fábrica de celdas (grilla o lista compacta). Armar una celda es barato: los datos se leen
/// al dibujarla ([`Celda::mostrar_obra`]).
pub fn fabrica(
    compacta: bool,
    datos: celda::Proveedor,
    nombre: Nombre,
) -> gtk::SignalListItemFactory {
    let f = gtk::SignalListItemFactory::new();
    f.connect_setup(move |_, item| {
        let Some(item) = item.downcast_ref::<gtk::ListItem>() else {
            return;
        };
        let c = Celda::new(compacta);
        c.set_proveedor(datos.clone());
        item.set_child(Some(&c));
    });
    f.connect_bind(move |_, item| {
        let Some(item) = item.downcast_ref::<gtk::ListItem>() else {
            return;
        };
        let t0 = std::time::Instant::now();
        let _medida = Medida(t0);
        let (Some(fila), Some(c)) = (
            item.item().and_downcast::<Fila>(),
            item.child().and_downcast::<Celda>(),
        ) else {
            return;
        };
        c.mostrar_obra(fila.a());
        if let Some(n) = nombre(fila.a()) {
            item.set_accessible_label(&n);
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

/// Suma lo que tardó un `bind` al salir.
struct Medida(std::time::Instant);

impl Drop for Medida {
    fn drop(&mut self) {
        let d = self.0.elapsed();
        ARMADO.with(|a| {
            let (t, n) = a.get();
            a.set((t + d, n + 1));
        });
    }
}

mod imp_modelo {
    use super::*;
    use std::cell::RefCell;

    #[derive(Default)]
    pub struct Modelo {
        pub indices: RefCell<Vec<u32>>,
        /// Una fila por obra, creada la primera vez que la vista la pide y reusada después.
        pub filas: RefCell<Vec<Option<Fila>>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Modelo {
        const NAME: &'static str = "OrbitalGardenModelo";
        type Type = super::Modelo;
        type Interfaces = (gio::ListModel,);
    }

    impl ObjectImpl for Modelo {}

    impl ListModelImpl for Modelo {
        fn item_type(&self) -> glib::Type {
            Fila::static_type()
        }

        fn n_items(&self) -> u32 {
            self.indices.borrow().len() as u32
        }

        fn item(&self, pos: u32) -> Option<glib::Object> {
            let n = *self.indices.borrow().get(pos as usize)?;
            let mut filas = self.filas.borrow_mut();
            let k = n as usize;
            if filas.len() <= k {
                filas.resize(k + 1, None);
            }
            Some(
                filas[k]
                    .get_or_insert_with(|| Fila::new(n, 0))
                    .clone()
                    .upcast(),
            )
        }
    }
}

glib::wrapper! {
    /// El resultado de la colección como modelo de lista (082, research R6): guarda solo los
    /// índices; las filas se crean cuando la vista las pide (las visibles) y se reusan. Volcar
    /// un resultado nuevo no crea 2000 objetos.
    pub struct Modelo(ObjectSubclass<imp_modelo::Modelo>) @implements gio::ListModel;
}

impl Default for Modelo {
    fn default() -> Self {
        glib::Object::new()
    }
}

impl Modelo {
    /// Los índices cambiaron de significado (otra colección): las filas guardadas no sirven.
    pub fn olvidar_todo(&self) {
        self.imp().filas.borrow_mut().clear();
    }

    /// La obra `n` cambió: la próxima vez se crea otra fila, así la vista la vuelve a dibujar.
    pub fn olvidar(&self, n: u32) {
        if let Some(f) = self.imp().filas.borrow_mut().get_mut(n as usize) {
            *f = None;
        }
    }

    /// Avisa que la fila de la posición `pos` cambió.
    pub fn cambio_en(&self, pos: u32) {
        self.items_changed(pos, 1, 1);
    }

    pub fn n(&self) -> u32 {
        self.imp().indices.borrow().len() as u32
    }

    /// Reemplaza el resultado.
    pub fn volcar(&self, indices: &[u32]) {
        let imp = self.imp();
        let antes = imp.indices.borrow().len() as u32;
        {
            let mut v = imp.indices.borrow_mut();
            v.clear();
            v.extend_from_slice(indices);
        }
        self.items_changed(0, antes, indices.len() as u32);
    }
}
