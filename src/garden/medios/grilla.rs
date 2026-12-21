//! La grilla de pósters (`gtk::GridView`) y la lista compacta (`gtk::ListView`) de la colección
//! (082, research R6). El modelo son objetos [`Fila`] livianos (un índice a la colección); filtrar
//! y ordenar se hace en Rust.
//!
//! Las filas del modelo son lugares (una por posición), no obras: un resultado nuevo cambia la
//! obra de cada lugar y avisa solo a las celdas armadas, sin `items-changed` salvo por lo que
//! sobra o falta al final. Así GTK no destruye ni vuelve a crear las celdas (la grilla mantiene
//! hasta 30 filas armadas) al filtrar u ordenar.

use std::cell::Cell;
use std::rc::Rc;

use gtk::{gio, glib, prelude::*, subclass::prelude::*};

use super::celda::{self, Celda};

/// Cómo muestra una celda armada la obra `i`.
type Mostrar = Rc<dyn Fn(u32)>;

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Fila {
        pub a: Cell<u32>,
        pub b: Cell<u32>,
        /// La celda armada con esta fila: cómo mostrarle otra obra.
        pub vinculo: std::cell::RefCell<Option<Mostrar>>,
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

    /// La fila pasa a ser la obra `a`: la celda armada (si hay) la muestra.
    fn poner(&self, a: u32) {
        self.imp().a.set(a);
        self.mostrar();
    }

    /// Vuelve a mostrar su obra en la celda armada (los datos cambiaron).
    fn mostrar(&self) {
        let v = self.imp().vinculo.borrow().clone();
        if let Some(v) = v {
            v(self.a());
        }
    }
}

thread_local! {
    /// Medición: tiempo y cantidad de celdas armadas (`bind`) desde la última lectura.
    pub static ARMADO: std::cell::Cell<(std::time::Duration, u32)> =
        const { std::cell::Cell::new((std::time::Duration::ZERO, 0)) };
}

/// Ancho mínimo de una columna de la grilla: la celda y el relleno de `child` (8 px por lado,
/// `style.rs`).
const COLUMNA: i32 = celda::ANCHO + 16;
/// Relleno horizontal de la grilla (14 px por lado, `style.rs`).
const RELLENO: i32 = 28;

/// Ajusta `max-columns` a las columnas que entran en `ancho` (el de la ventana de desplazamiento),
/// con la misma cuenta que `GtkGridView`: la grilla se ve igual, pero `GtkGridView` mantiene
/// armadas 30 filas de `max-columns` celdas y, con 12 columnas fijas, armaba unas 385 celdas
/// donde se ven 24: crearlas, darles estilo y ubicarlas pesaba en el primer cuadro y en cada
/// cambio.
pub fn ajustar_columnas(grilla: &gtk::GridView, ancho: i32) {
    if ancho <= 0 {
        return;
    }
    let n = ((ancho - RELLENO).max(0) / COLUMNA).clamp(2, 12) as u32;
    if grilla.max_columns() != n {
        grilla.set_max_columns(n);
    }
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
        let Some(fila) = item.item().and_downcast::<Fila>() else {
            return;
        };
        let debil = item.downgrade();
        let nombre = nombre.clone();
        let mostrar: Mostrar = Rc::new(move |a| {
            let _medida = Medida(std::time::Instant::now());
            let Some(item) = debil.upgrade() else { return };
            if let Some(c) = item.child().and_downcast::<Celda>() {
                c.mostrar_obra(a);
            }
            if let Some(n) = nombre(a) {
                item.set_accessible_label(&n);
            }
        });
        mostrar(fila.a());
        *fila.imp().vinculo.borrow_mut() = Some(mostrar);
    });
    f.connect_unbind(|_, item| {
        let Some(item) = item.downcast_ref::<gtk::ListItem>() else {
            return;
        };
        if let Some(fila) = item.item().and_downcast::<Fila>() {
            fila.imp().vinculo.take();
        }
        if let Some(c) = item.child().and_downcast::<Celda>() {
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
        /// Una fila por posición, creada la primera vez que la vista la pide y reusada después.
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
            let k = pos as usize;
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
    /// Vuelve a mostrar las celdas armadas cuya obra cumple `cambio` (sus datos cambiaron).
    pub fn refrescar(&self, cambio: impl Fn(u32) -> bool) {
        let filas: Vec<Fila> = self
            .imp()
            .filas
            .borrow()
            .iter()
            .flatten()
            .cloned()
            .collect();
        for f in filas {
            if f.imp().vinculo.borrow().is_some() && cambio(f.a()) {
                f.mostrar();
            }
        }
    }

    pub fn n(&self) -> u32 {
        self.imp().indices.borrow().len() as u32
    }

    /// Reemplaza el resultado: cada lugar toma su obra nueva (solo las celdas armadas se
    /// enteran) y `items-changed` avisa solo lo que se agrega o se quita al final.
    pub fn volcar(&self, indices: &[u32]) {
        let imp = self.imp();
        let antes = imp.indices.borrow().len();
        {
            let mut v = imp.indices.borrow_mut();
            v.clear();
            v.extend_from_slice(indices);
        }
        let cambiadas: Vec<(Fila, u32)> = {
            let mut filas = imp.filas.borrow_mut();
            filas.truncate(indices.len());
            filas
                .iter()
                .zip(indices)
                .filter_map(|(f, n)| Some((f.clone()?, *n)))
                .filter(|(f, n)| f.a() != *n)
                .collect()
        };
        for (f, n) in cambiadas {
            f.poner(n);
        }
        let ahora = indices.len();
        if ahora < antes {
            self.items_changed(ahora as u32, (antes - ahora) as u32, 0);
        } else if ahora > antes {
            self.items_changed(antes as u32, 0, (ahora - antes) as u32);
        }
    }
}
