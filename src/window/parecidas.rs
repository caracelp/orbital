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
    /// Alcance guardado (se aplica al panel cuando se crea).
    por_seccion: Cell<bool>,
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

/// Lo necesario para usar el motor desde otro hilo (lo arma si falta).
struct Pedido {
    indice: Arc<std::sync::RwLock<orbital_vault::SearchIndex>>,
    motor: MotorCompartido,
    raiz: PathBuf,
    opciones: Opciones,
}

impl Pedido {
    /// Corre `f` con el motor, armándolo antes si hace falta. Bloquea: va en otro hilo.
    fn con<R>(self, f: impl FnOnce(&Motor) -> R) -> Option<R> {
        let armado = self.motor.lock().ok().is_some_and(|g| g.is_some());
        if !armado {
            let idx = self.indice.read().ok()?;
            let mut g = self.motor.lock().ok()?;
            if g.is_none() {
                *g = Some(Motor::construir(&idx, &self.raiz, self.opciones));
            }
        }
        let g = self.motor.lock().ok()?;
        Some(f(g.as_ref()?))
    }
}

impl Window {
    /// El pedido al motor de la bóveda abierta (`None` mientras se arma el índice de búsqueda).
    fn pedido_parecidas(&self) -> Option<Pedido> {
        let i = &self.0;
        let indice = i.search_index.borrow().clone()?;
        let raiz = i.vault.borrow().as_ref()?.root().to_owned();
        Some(Pedido {
            indice,
            motor: i.parecidas.motor(),
            raiz,
            opciones: Opciones {
                excluir: i.parecidas.excluir.borrow().clone(),
            },
        })
    }

    /// Lee las preferencias de Notas parecidas fuera del hilo de la interfaz (una vez) y sigue
    /// con `despues`.
    pub(super) fn con_preferencias_parecidas(&self, despues: impl FnOnce(Window) + 'static) {
        if self.0.parecidas.preferencias.get() {
            despues(self.clone());
            return;
        }
        let weak = Rc::downgrade(&self.0);
        let persist = self.0.persist.get();
        glib::spawn_future_local(async move {
            let pref = if persist {
                gio::spawn_blocking(|| AppState::load().parecidas)
                    .await
                    .unwrap_or_default()
            } else {
                crate::state::Parecidas::default()
            };
            let Some(i) = weak.upgrade() else { return };
            let w = Window(i);
            if !w.0.parecidas.preferencias.get() {
                *w.0.parecidas.excluir.borrow_mut() = pref.excluir;
                w.0.parecidas.por_seccion.set(pref.por_seccion);
                if let Some(p) = w.0.panel.parecidas() {
                    p.set_por_seccion(pref.por_seccion);
                }
                w.0.parecidas.preferencias.set(true);
            }
            despues(w);
        });
    }

    /// Abre una sugerencia en su línea.
    fn abrir_sugerencia(&self, ruta: &str, linea: u32) {
        let Ok(rel) = RelPath::new(ruta) else { return };
        if linea > 1 {
            self.0.pending_line.set(Some((rel, linea as usize)));
        }
        self.show_path(ruta);
    }

    /// Conecta el modo «Notas parecidas» recién cuando se elige por primera vez.
    pub(super) fn setup_panel_parecidas(&self) {
        let weak = Rc::downgrade(&self.0);
        self.0.panel.connect_parecidas(move |p| {
            let Some(i) = weak.upgrade() else { return };
            let w = Window(i);

            let weak_ab = Rc::downgrade(&w.0);
            p.connect_abrir(move |ruta, linea| {
                if let Some(i) = weak_ab.upgrade() {
                    Window(i).abrir_sugerencia(ruta, linea);
                }
            });

            let weak_al = Rc::downgrade(&w.0);
            p.connect_alcance(move |por_seccion| {
                let Some(i) = weak_al.upgrade() else { return };
                let w = Window(i);
                w.0.parecidas.por_seccion.set(por_seccion);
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

            // Alcance Sección: la lista sigue al cursor, con una pausa.
            let pendiente = Rc::new(Cell::new(0u64));
            let weak_cur = Rc::downgrade(&w.0);
            let pw = p.widget().downgrade();
            w.0.code_editor
                .buffer()
                .connect_cursor_position_notify(move |_| {
                    let Some(panel) = pw.upgrade() else { return };
                    let Some(i) = weak_cur.upgrade() else { return };
                    if !panel.is_mapped() || !i.panel.parecidas().is_some_and(|p| p.por_seccion())
                    {
                        return;
                    }
                    let n = pendiente.get() + 1;
                    pendiente.set(n);
                    let pendiente = pendiente.clone();
                    let weak = Rc::downgrade(&i);
                    glib::timeout_add_local_once(
                        std::time::Duration::from_millis(300),
                        move || {
                            if pendiente.get() == n
                                && let Some(i) = weak.upgrade()
                            {
                                Window(i).refresh_panel_parecidas();
                            }
                        },
                    );
                });

            // Si las preferencias ya se leyeron (por la búsqueda), el alcance guardado.
            if w.0.parecidas.preferencias.get() {
                p.set_por_seccion(w.0.parecidas.por_seccion.get());
            }
            w.con_preferencias_parecidas(|w| w.refresh_panel_parecidas());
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
        let Some(pedido) = self.pedido_parecidas() else {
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
        let ruta = entry.path.clone();
        let this = self.clone();
        glib::spawn_future_local(async move {
            let r = gio::spawn_blocking(move || {
                pedido.con(|m| m.parecidas(&ruta, alcance, CANTIDAD))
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

    /// «Buscar por significado…» (080, US2): una frase y las notas o secciones más cercanas.
    pub(super) fn buscar_por_significado(&self) {
        let dialogo = adw::Dialog::builder()
            .title("Buscar por significado")
            .content_width(560)
            .content_height(560)
            .build();
        let entrada = gtk::SearchEntry::builder()
            .placeholder_text("Una idea, una pregunta o unas palabras")
            .search_delay(200)
            .hexpand(true)
            .build();
        entrada.update_property(&[gtk::accessible::Property::Label("Qué buscar")]);
        let lista = crate::parecidas_panel::ListaSugerencias::new("Resultados");
        lista.mostrar(Err((
            "Buscar por significado",
            "Encuentra notas que hablan de lo mismo aunque usen otras formas de las palabras.",
        )));
        let caja = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(10)
            .margin_top(6)
            .margin_start(12)
            .margin_end(12)
            .build();
        caja.append(&entrada);
        caja.append(lista.widget());
        let vista = adw::ToolbarView::new();
        vista.add_top_bar(&adw::HeaderBar::new());
        vista.set_content(Some(&caja));
        dialogo.set_child(Some(&vista));

        let weak = Rc::downgrade(&self.0);
        let d = dialogo.downgrade();
        lista.connect_abrir(move |ruta, linea| {
            if let Some(d) = d.upgrade() {
                d.close();
            }
            if let Some(i) = weak.upgrade() {
                Window(i).abrir_sugerencia(ruta, linea);
            }
        });
        let l = lista.clone();
        entrada.connect_activate(move |_| l.activar_primera());

        let generacion = Rc::new(Cell::new(0u64));
        let weak = Rc::downgrade(&self.0);
        let l = lista.clone();
        entrada.connect_search_changed(move |e| {
            let Some(i) = weak.upgrade() else { return };
            let frase = e.text().trim().to_owned();
            let n = generacion.get() + 1;
            generacion.set(n);
            if frase.is_empty() {
                l.mostrar(Err(("Buscar por significado", "Escribí qué buscar.")));
                return;
            }
            let generacion = generacion.clone();
            let l = l.clone();
            Window(i).con_preferencias_parecidas(move |w| {
                let Some(pedido) = w.pedido_parecidas() else {
                    l.mostrar(Err((
                        "Indexando la bóveda…",
                        "En unos segundos se puede buscar.",
                    )));
                    return;
                };
                glib::spawn_future_local(async move {
                    let r = gio::spawn_blocking(move || {
                        pedido.con(|m| m.buscar(&frase, CANTIDAD))
                    })
                    .await
                    .ok()
                    .flatten();
                    if generacion.get() != n {
                        return;
                    }
                    match r {
                        Some(v) if !v.is_empty() => l.mostrar(Ok(v)),
                        Some(_) => l.mostrar(Err((
                            "Sin resultados",
                            "Probá con otras palabras.",
                        ))),
                        None => l.mostrar(Err((
                            "Indexando la bóveda…",
                            "En unos segundos se puede buscar.",
                        ))),
                    }
                });
            });
        });
        dialogo.present(Some(&self.0.window));
        entrada.grab_focus();
    }
}
