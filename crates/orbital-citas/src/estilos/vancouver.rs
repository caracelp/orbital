//! (081) Pendiente: por ahora usa APA.

use super::Resuelto;
use crate::fuente::Fuente;
use crate::texto::Texto;

pub(super) fn cita(items: &[Resuelto], narrativa: bool) -> Texto {
    super::apa::cita(items, narrativa)
}

pub(super) fn entrada(f: &Fuente) -> Texto {
    super::apa::entrada(f, None)
}
