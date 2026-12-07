//! Notas parecidas (080): el motor de `orbital-conexiones` se arma en otro hilo la primera vez
//! que se pide (modo a la vista), se actualiza con los mismos cambios que el índice de búsqueda
//! y se descarta cuando ese índice se rearma (otra bóveda).
//!
//! Orden de los candados: **siempre** primero el índice de búsqueda y después el motor (armar y
//! actualizar toman los dos), así nunca se bloquean entre sí.

use std::sync::Mutex;

use orbital_conexiones::{Alcance, Motor, Opciones, SinSugerencias};

use super::*;
use crate::parecidas_panel::Vacio;

/// Cuántas sugerencias muestra el panel.
const CANTIDAD: usize = 20;

pub(super) type MotorCompartido = Arc<Mutex<Option<Motor>>>;

/// Estado de Notas parecidas en la ventana.
#[derive(Default)]
pub(super) struct EstadoParecidas {
    /// Se reemplaza (no se vacía) al rearmar el índice: un hilo viejo escribe en el `Arc` viejo.
    motor: RefCell<MotorCompartido>,
    /// Ya respondió al menos una vez (el motor está armado).
    armado: Cell<bool>,
    generacion: Cell<u64>,
    /// Las preferencias ya se leyeron (alcance y carpetas excluidas).
    preferencias: Cell<bool>,
    excluir: RefCell<Vec<String>>,
}

impl EstadoParecidas {
    /// El motor actual, para actualizarlo junto con el índice de búsqueda.
    pub(super) fn motor(&self) -> MotorCompartido {
        self.motor.borrow().clone()
    }

    /// Descarta el motor (otra bóveda o índice rearmado).
    pub(super) fn reiniciar(&self) {
        *self.motor.borrow_mut() = Arc::default();
        self.armado.set(false);
    }
}

/// Aplica a un motor (si está armado) los cambios que ya se aplicaron al índice. Se llama con el
/// índice tomado para escribir (el orden de los candados lo pide).
pub(super) fn actualizar_motor(
    motor: &MotorCompartido,
    indice: &orbital_vault::SearchIndex,
    cambios: &[RelPath],
) {
    let Ok(mut g) = motor.lock() else { return };
    let Some(m) = g.as_mut() else { return };
    for ruta in cambios {
        m.actualizar_nota(ruta, indice.doc(ruta));
    }
}

impl Window {
    /// Conecta el modo «Notas parecidas» recién cuando se elige por primera vez.
    pub(super) fn setup_panel_parecidas(&self) {
        let weak = Rc::downgrade(&self.0);
        self.0.panel.connect_parecidas(move |p| {
            let Some(i) = weak.upgrade() else { return };
            let w = Window(i);

            let weak_ab = Rc::downgrade(&w.0);
            p.connect_abrir(move |ruta, linea| {
                let Some(i) = weak_ab.upgrade() else { return };
                let Ok(rel) = RelPath::new(ruta) else { return };
                let w = Window(i);
                if linea > 1 {
                    w.0.pending_line.set(Some((rel, linea as usize)));
                }
                w.show_path(ruta);
            });

            let weak_al = Rc::downgrade(&w.0);
            p.connect_alcance(move |por_seccion| {
                let Some(i) = weak_al.upgrade() else { return };
                let w = Window(i);
                if w.0.persist.get() && w.0.parecidas.preferencias.get() {
                    glib::spawn_future_local(async move {
                        let _ = gio::spawn_blocking(move || {
                            let mut s = AppState::load();
                            s.parecidas.por_seccion = por_seccion;
                            s.save()
                        })
                        .await;
                    });
                }
                w.refresh_panel_parecidas();
            });

            // Preferencias guardadas, leídas fuera del hilo de la interfaz.
            let weak_pref = Rc::downgrade(&w.0);
            let persist = w.0.persist.get();
            glib::spawn_future_local(async move {
                let pref = if persist {
                    gio::spawn_blocking(|| AppState::load().parecidas)
                        .await
                        .unwrap_or_default()
                } else {
                    crate::state::Parecidas::default()
                };
                let Some(i) = weak_pref.upgrade() else { return };
                let w = Window(i);
                *w.0.parecidas.excluir.borrow_mut() = pref.excluir;
                if let Some(p) = w.0.panel.parecidas() {
                    p.set_por_seccion(pref.por_seccion);
                }
                w.0.parecidas.preferencias.set(true);
                w.refresh_panel_parecidas();
            });
        });
    }

    /// Pide en otro hilo las notas parecidas a la abierta (si el modo está a la vista).
    pub(super) fn refresh_panel_parecidas(&self) {
        let i = &self.0;
        let Some(p) = i.panel.parecidas() else { return };
        if !i.right_split.shows_sidebar() || i.panel.modo() != "parecidas" {
            return;
        }
        if !i.parecidas.preferencias.get() {
            p.mostrar(Err(Vacio::Indexando));
            return;
        }
        let Some(entry) = i.current_entry.borrow().clone() else {
            p.mostrar(Err(Vacio::SinNota));
            return;
        };
        let (Some(indice), Some(vault)) =
            (i.search_index.borrow().clone(), i.vault.borrow().clone())
        else {
            p.mostrar(Err(Vacio::Indexando));
            return;
        };
        if !i.parecidas.armado.get() {
            p.mostrar(Err(Vacio::Indexando));
        }
        let alcance = if p.por_seccion() {
            let linea = if i.code_editor.current_path().as_ref() == Some(&entry.path) {
                i.code_editor.linea_cursor_actual() as u32
            } else {
                1
            };
            Alcance::Seccion { linea }
        } else {
            Alcance::Nota
        };
        let generacion = i.parecidas.generacion.get() + 1;
        i.parecidas.generacion.set(generacion);
        let motor = i.parecidas.motor();
        let opciones = Opciones {
            excluir: i.parecidas.excluir.borrow().clone(),
        };
        let ruta = entry.path.clone();
        let this = self.clone();
        glib::spawn_future_local(async move {
            let r = gio::spawn_blocking(move || {
                let armado = motor.lock().ok().is_some_and(|g| g.is_some());
                if !armado {
                    let idx = indice.read().ok()?;
                    let mut g = motor.lock().ok()?;
                    if g.is_none() {
                        *g = Some(Motor::construir(&idx, vault.root(), opciones));
                    }
                }
                let g = motor.lock().ok()?;
                Some(g.as_ref()?.parecidas(&ruta, alcance, CANTIDAD))
            })
            .await
            .ok()
            .flatten();
            let i = &this.0;
            if i.parecidas.generacion.get() != generacion {
                return;
            }
            let Some(p) = i.panel.parecidas() else { return };
            let Some(r) = r else {
                p.mostrar(Err(Vacio::Indexando));
                return;
            };
            i.parecidas.armado.set(true);
            p.set_estado("Parecido por palabras en común.");
            p.mostrar(r.map_err(|e| match e {
                SinSugerencias::MuyCorta => Vacio::MuyCorta,
                SinSugerencias::NoIndexada => Vacio::NoIndexada,
            }));
        });
    }
}
