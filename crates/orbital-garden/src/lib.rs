//! Garden de Orbital (082): el núcleo del registro de medios, sin GTK.
//!
//! Una obra es una nota `.md` de la bóveda con `type: obra` y sus datos en las propiedades; una
//! lista es una nota con `type: lista-medios` y las obras como enlaces (`docs/formato-boveda.md`).
//! La colección se arma desde el índice de búsqueda en memoria, en otro hilo, y se consulta con
//! filtros y orden sin tocar el disco.

#![forbid(unsafe_code)]

pub mod coleccion;
pub mod escribir;
pub mod fecha;
pub mod lista;
pub mod obra;

pub use coleccion::{Coleccion, Consulta, EntradaDiario, Orden};
pub use escribir::{Campo, ObraNueva};
pub use fecha::Fecha;
pub use lista::{EntradaLista, Lista};
pub use obra::{Estado, IdsExternos, Medio, Obra, Problemas, Propios, Puntuacion};
