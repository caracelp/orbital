//! Notas parecidas (080): el motor de `orbital-conexiones` se arma en otro hilo la primera vez
//! que se pide (modo a la vista), se actualiza con los mismos cambios que el índice de búsqueda
//! y se descarta cuando ese índice se rearma (otra bóveda).
//!
//! Orden de los candados: **siempre** primero el índice de búsqueda y después el motor (armar y
//! actualizar toman los dos), así nunca se bloquean entre sí.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use orbital_conexiones::modelo::Modelo;
use orbital_conexiones::{Alcance, Motor, Opciones, SinSugerencias};

use super::*;
use crate::parecidas_panel::{Accion, Vacio};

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
    /// Modelo de significado (US5): pedido en Preferencias, cargándose o cargado.
    modelo_pedido: Cell<bool>,
    modelo_cargando: Cell<bool>,
    modelo_activo: Cell<bool>,
    /// Corta una activación en curso (otra bóveda, o se apagó el modelo).
    cancelar_modelo: RefCell<Option<Arc<AtomicBool>>>,
    /// Último pedido al motor: el modelo se libera tras un rato sin uso y con el panel cerrado.
    ultimo_uso: Cell<Option<Instant>>,
    liberador: RefCell<Option<glib::SourceId>>,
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
        self.cortar_activacion();
        self.modelo_activo.set(false);
    }

    fn cortar_activacion(&self) {
        if let Some(c) = self.cancelar_modelo.take() {
            c.store(true, Ordering::Relaxed);
        }
        self.modelo_cargando.set(false);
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
#[derive(Clone)]
struct Pedido {
    indice: Arc<std::sync::RwLock<orbital_vault::SearchIndex>>,
    motor: MotorCompartido,
    raiz: PathBuf,
    opciones: Opciones,
}

impl Pedido {
    /// Corre `f` con el motor, armándolo antes si hace falta. Bloquea: va en otro hilo.
    fn con<R>(self, f: impl FnOnce(&Motor) -> R) -> Option<R> {
        self.con_mut(|m| f(m))
    }

    fn con_mut<R>(self, f: impl FnOnce(&mut Motor) -> R) -> Option<R> {
        let armado = self.motor.lock().ok().is_some_and(|g| g.is_some());
        if !armado {
            let idx = self.indice.read().ok()?;
            let mut g = self.motor.lock().ok()?;
            if g.is_none() {
                *g = Some(Motor::construir(&idx, &self.raiz, self.opciones));
            }
        }
        let mut g = self.motor.lock().ok()?;
        Some(f(g.as_mut()?))
    }
}

/// Segundos sin uso (y con el panel cerrado) antes de soltar el modelo.
fn segundos_liberar() -> u64 {
    std::env::var("ORBITAL_CONEXIONES_LIBERAR_SEG")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(300)
}

/// Guarda en la caché los vectores del motor (si tiene el modelo). Bloquea.
fn guardar_cache(motor: &MotorCompartido, raiz: &Path) {
    let vectores = match motor.lock() {
        Ok(g) => g
            .as_ref()
            .map(Motor::vectores_para_cache)
            .unwrap_or_default(),
        Err(_) => return,
    };
    if vectores.is_empty() {
        return;
    }
    let _ = orbital_conexiones::cache::escribir(
        &crate::parecidas_panel::archivo_cache(raiz),
        orbital_conexiones::modelo::ID,
        vectores.iter().map(|(h, v)| (*h, v)),
    );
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

    /// Aplica las preferencias de Notas parecidas (en memoria, cargadas con el estado de la app;
    /// las de fábrica sin persistencia) y sigue con `despues`.
    pub(super) fn con_preferencias_parecidas(&self, despues: impl FnOnce(Window) + 'static) {
        if !self.0.parecidas.preferencias.get() {
            let pref = if self.0.persist.get() {
                crate::parecidas_panel::preferencias()
            } else {
                crate::state::Parecidas::default()
            };
            let e = &self.0.parecidas;
            *e.excluir.borrow_mut() = pref.excluir;
            e.por_seccion.set(pref.por_seccion);
            e.modelo_pedido.set(pref.modelo);
            if let Some(p) = self.0.panel.parecidas() {
                p.set_por_seccion(pref.por_seccion);
            }
            e.preferencias.set(true);
        }
        despues(self.clone());
    }

    /// Preferencias cambiadas desde el diálogo: carpetas excluidas (se rearma el motor) y modelo.
    pub(super) fn recargar_parecidas(&self) {
        let e = &self.0.parecidas;
        if !e.preferencias.get() || !self.0.persist.get() {
            return;
        }
        let pref = crate::parecidas_panel::preferencias();
        if *e.excluir.borrow() != pref.excluir {
            *e.excluir.borrow_mut() = pref.excluir;
            e.reiniciar();
        }
        if e.modelo_pedido.get() != pref.modelo {
            e.modelo_pedido.set(pref.modelo);
            if !pref.modelo {
                self.liberar_modelo();
            }
        }
        self.refresh_panel_parecidas();
    }

    /// Activa el modelo en otro hilo si está pedido, descargado y todavía no cargado: arma el
    /// motor si falta, reusa la caché y calcula el resto con avance en la etiqueta del panel.
    fn asegurar_modelo(&self, pedido: &Pedido) {
        let e = &self.0.parecidas;
        e.ultimo_uso.set(Some(Instant::now()));
        self.programar_liberacion();
        if !e.modelo_pedido.get() || e.modelo_activo.get() || e.modelo_cargando.get() {
            return;
        }
        let dir = crate::parecidas_panel::dir_modelo();
        e.modelo_cargando.set(true);
        let cancelar = Arc::new(AtomicBool::new(false));
        *e.cancelar_modelo.borrow_mut() = Some(cancelar.clone());
        let hechas = Arc::new(AtomicUsize::new(0));
        let total = Arc::new(AtomicUsize::new(0));
        let pedido = pedido.clone();
        let this = self.clone();
        // El avance, cada medio segundo mientras dura.
        let (h, tt) = (hechas.clone(), total.clone());
        let weak = Rc::downgrade(&self.0);
        glib::timeout_add_local(Duration::from_millis(500), move || {
            let Some(i) = weak.upgrade() else {
                return glib::ControlFlow::Break;
            };
            if !i.parecidas.modelo_cargando.get() {
                return glib::ControlFlow::Break;
            }
            if let Some(p) = i.panel.parecidas() {
                let (h, t) = (h.load(Ordering::Relaxed), tt.load(Ordering::Relaxed));
                p.set_estado(&match (h * 100).checked_div(t) {
                    None => "Cargando el modelo de significado…".to_owned(),
                    Some(pc) => format!("Preparando el modelo de significado… {pc} %"),
                });
            }
            glib::ControlFlow::Continue
        });
        let raiz = pedido.raiz.clone();
        let motor = pedido.motor.clone();
        let c2 = cancelar.clone();
        glib::spawn_future_local(async move {
            let r = gio::spawn_blocking(move || -> Result<(), String> {
                let modelo = Arc::new(Modelo::cargar(&dir).map_err(|e| e.to_string())?);
                let pendientes = pedido
                    .clone()
                    .con(Motor::pendientes_modelo)
                    .ok_or("sin motor")?;
                let guardados = orbital_conexiones::cache::leer(
                    &crate::parecidas_panel::archivo_cache(&raiz),
                    orbital_conexiones::modelo::ID,
                );
                total.store(pendientes.len(), Ordering::Relaxed);
                let calculados = orbital_conexiones::calcular(
                    &modelo,
                    &raiz,
                    &pendientes,
                    &guardados,
                    &mut |h, _| hechas.store(h, Ordering::Relaxed),
                    &c2,
                )
                .ok_or("cancelada")?;
                if c2.load(Ordering::Relaxed) {
                    return Err("cancelada".into());
                }
                pedido
                    .con_mut(|m| m.instalar_modelo(modelo, calculados))
                    .ok_or("sin motor")?;
                guardar_cache(&motor, &raiz);
                Ok(())
            })
            .await
            .unwrap_or_else(|_| Err("falló".into()));
            let e = &this.0.parecidas;
            // Otra activación o un reinicio la reemplazaron: no se toca nada.
            let vigente = e
                .cancelar_modelo
                .borrow()
                .as_ref()
                .is_some_and(|c| Arc::ptr_eq(c, &cancelar));
            if !vigente {
                return;
            }
            e.cancelar_modelo.take();
            e.modelo_cargando.set(false);
            match r {
                Ok(()) => {
                    e.modelo_activo.set(true);
                    this.refresh_panel_parecidas();
                }
                Err(err) => {
                    e.modelo_pedido.set(false);
                    if let Some(p) = this.0.panel.parecidas() {
                        p.set_estado(
                            "No se pudo cargar el modelo: parecido por palabras en común.",
                        );
                    }
                    eprintln!("Notas parecidas: no se pudo cargar el modelo: {err}");
                }
            }
        });
    }

    /// Revisa de a ratos si el modelo lleva mucho sin uso con el panel cerrado.
    fn programar_liberacion(&self) {
        if self.0.parecidas.liberador.borrow().is_some() {
            return;
        }
        let espera = segundos_liberar();
        let weak = Rc::downgrade(&self.0);
        let id = glib::timeout_add_seconds_local(espera.clamp(1, 60) as u32, move || {
            let Some(i) = weak.upgrade() else {
                return glib::ControlFlow::Break;
            };
            let w = Window(i);
            let e = &w.0.parecidas;
            if !e.modelo_activo.get() && !e.modelo_cargando.get() {
                e.liberador.take();
                return glib::ControlFlow::Break;
            }
            let a_la_vista = w.0.right_split.shows_sidebar() && w.0.panel.modo() == "parecidas";
            let quieto = e
                .ultimo_uso
                .get()
                .is_none_or(|u| u.elapsed() >= Duration::from_secs(espera));
            if quieto && !a_la_vista && e.modelo_activo.get() {
                e.liberador.take();
                w.liberar_modelo();
                return glib::ControlFlow::Break;
            }
            glib::ControlFlow::Continue
        });
        *self.0.parecidas.liberador.borrow_mut() = Some(id);
    }

    /// Suelta el modelo (guardando antes la caché), en otro hilo.
    fn liberar_modelo(&self) {
        let e = &self.0.parecidas;
        e.cortar_activacion();
        if !e.modelo_activo.replace(false) {
            return;
        }
        let motor = e.motor();
        let Some(raiz) = self.0.vault.borrow().as_ref().map(|v| v.root().to_owned()) else {
            return;
        };
        glib::spawn_future_local(async move {
            let _ = gio::spawn_blocking(move || {
                guardar_cache(&motor, &raiz);
                if let Ok(mut g) = motor.lock()
                    && let Some(m) = g.as_mut()
                {
                    m.liberar_modelo();
                }
            })
            .await;
        });
    }

    /// El modelo está cargado en el motor (pruebas).
    #[cfg(test)]
    pub(super) fn modelo_parecidas_activo(&self) -> bool {
        self.0.parecidas.modelo_activo.get()
    }

    /// Pide el modelo como si estuviera activado en Preferencias (pruebas).
    #[cfg(test)]
    pub(super) fn pedir_modelo_parecidas(&self) {
        self.con_preferencias_parecidas(|w| {
            w.0.parecidas.modelo_pedido.set(true);
            w.refresh_panel_parecidas();
        });
    }

    /// Al cerrar: guarda la caché de vectores si el modelo está cargado (bloquea un momento).
    pub(super) fn guardar_cache_parecidas(&self) {
        if !self.0.parecidas.modelo_activo.get() {
            return;
        }
        if let Some(raiz) = self.0.vault.borrow().as_ref().map(|v| v.root().to_owned()) {
            guardar_cache(&self.0.parecidas.motor(), &raiz);
        }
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

            let weak_ac = Rc::downgrade(&w.0);
            p.connect_accion(move |accion, s| {
                let Some(i) = weak_ac.upgrade() else { return };
                let w = Window(i);
                match accion {
                    Accion::InsertarEnlace => w.insertar_enlace_parecida(s),
                    Accion::AgregarConexion => w.agregar_conexion_parecida(s),
                }
            });

            let weak_al = Rc::downgrade(&w.0);
            p.connect_alcance(move |por_seccion| {
                let Some(i) = weak_al.upgrade() else { return };
                let w = Window(i);
                w.0.parecidas.por_seccion.set(por_seccion);
                if w.0.persist.get() && w.0.parecidas.preferencias.get() {
                    let mut p = crate::parecidas_panel::preferencias();
                    p.por_seccion = por_seccion;
                    crate::parecidas_panel::set_preferencias(p);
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
                    if !panel.is_mapped() || !i.panel.parecidas().is_some_and(|p| p.por_seccion()) {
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
        self.asegurar_modelo(&pedido);
        let generacion = i.parecidas.generacion.get() + 1;
        i.parecidas.generacion.set(generacion);
        let ruta = entry.path.clone();
        let this = self.clone();
        glib::spawn_future_local(async move {
            let r =
                gio::spawn_blocking(move || pedido.con(|m| m.parecidas(&ruta, alcance, CANTIDAD)))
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
            if !i.parecidas.modelo_cargando.get() {
                p.set_estado(if i.parecidas.modelo_activo.get() {
                    "Parecido por significado y palabras en común."
                } else {
                    "Parecido por palabras en común."
                });
            }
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
                w.asegurar_modelo(&pedido);
                glib::spawn_future_local(async move {
                    let r = gio::spawn_blocking(move || pedido.con(|m| m.buscar(&frase, CANTIDAD)))
                        .await
                        .ok()
                        .flatten();
                    if generacion.get() != n {
                        return;
                    }
                    match r {
                        Some(v) if !v.is_empty() => l.mostrar(Ok(v)),
                        Some(_) => l.mostrar(Err(("Sin resultados", "Probá con otras palabras."))),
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

    /// Cómo se escribe el enlace a `ruta`: el nombre sin extensión, o con su carpeta (dentro de
    /// `wiki/`) si otro archivo de la bóveda se llama igual, como el autocompletado.
    fn destino_enlace(&self, ruta: &RelPath) -> String {
        let tallo = |r: &str| -> String {
            let nombre = r.rsplit_once('/').map_or(r, |(_, n)| n);
            nombre
                .rsplit_once('.')
                .map_or(nombre, |(s, _)| s)
                .to_owned()
        };
        let propio = tallo(ruta.as_str());
        let clave = orbital_vault::fold(&propio);
        let repetido = self.0.vault.borrow().as_ref().is_some_and(|v| {
            v.entries().iter().any(|e| {
                e.path != *ruta
                    && orbital_vault::Format::from_name(e.path.file_name()).is_some()
                    && orbital_vault::fold(&tallo(e.path.as_str())) == clave
            })
        });
        if !repetido {
            return propio;
        }
        let en_wiki = ruta.as_str().strip_prefix("wiki/").unwrap_or(ruta.as_str());
        match en_wiki.rsplit_once('/') {
            Some((dir, _)) => format!("{dir}/{propio}"),
            None => propio,
        }
    }

    /// La nota abierta en el editor de Código, si es Markdown (donde van enlaces y conexiones).
    fn nota_markdown_abierta(&self) -> Option<RelPath> {
        let ruta = self.0.code_editor.current_path()?;
        if ruta.as_str().ends_with(".md") {
            Some(ruta)
        } else {
            self.toast("Los enlaces y las conexiones se agregan en notas Markdown.");
            None
        }
    }

    /// «Insertar enlace» (US4): `[[Nota]]` en el cursor, en un solo paso de deshacer.
    pub(super) fn insertar_enlace_parecida(&self, s: &orbital_conexiones::Sugerencia) {
        if self.nota_markdown_abierta().is_none() {
            return;
        }
        let texto = format!("[[{}]]", self.destino_enlace(&s.ruta));
        let b = self.0.code_editor.buffer();
        b.begin_user_action();
        b.insert_at_cursor(&texto);
        b.end_user_action();
        if let Some(p) = self.0.panel.parecidas() {
            p.marcar(s.ruta.as_str(), orbital_conexiones::Estado::Enlazada);
        }
    }

    /// «Agregar conexión…» (US4): elegir el tipo (049) y un motivo; se escribe en la parte
    /// Conexiones de la nota abierta, en un solo paso de deshacer.
    fn agregar_conexion_parecida(&self, s: &orbital_conexiones::Sugerencia) {
        if self.nota_markdown_abierta().is_none() {
            return;
        }
        // Los tipos usados salen del grafo si está libre; si no, alcanza con la lista base.
        let usados = self
            .0
            .graph
            .borrow()
            .as_ref()
            .and_then(|g| g.try_lock().ok().map(|g| g.tipos_usados()))
            .unwrap_or_default();
        let tipos = crate::editor::completion::base_relation_types(&usados);
        let modelo = gtk::StringList::new(&tipos.iter().map(String::as_str).collect::<Vec<_>>());
        // Filas con título visible: el lector de pantalla anuncia «Tipo» y «Motivo» además del
        // valor (un `GtkDropDown` suelto solo anuncia el valor elegido).
        let tipo = adw::ComboRow::builder()
            .title("Tipo")
            .model(&modelo)
            .enable_search(true)
            .expression(gtk::PropertyExpression::new(
                gtk::StringObject::static_type(),
                None::<&gtk::Expression>,
                "string",
            ))
            .build();
        let motivo = adw::EntryRow::builder()
            .title("Motivo (opcional)")
            .activates_default(true)
            .build();
        let caja = gtk::ListBox::builder()
            .selection_mode(gtk::SelectionMode::None)
            .css_classes(["boxed-list"])
            .build();
        caja.append(&tipo);
        caja.append(&motivo);
        let d = adw::AlertDialog::builder()
            .heading("Agregar conexión")
            .body(format!("Con «{}»", s.titulo))
            .extra_child(&caja)
            .default_response("agregar")
            .close_response("cancelar")
            .build();
        d.add_response("cancelar", "Cancelar");
        d.add_response("agregar", "Agregar");
        d.set_response_appearance("agregar", adw::ResponseAppearance::Suggested);
        let destino = self.destino_enlace(&s.ruta);
        let ruta = s.ruta.as_str().to_owned();
        let weak = Rc::downgrade(&self.0);
        d.connect_response(None, move |_, r| {
            if r != "agregar" {
                return;
            }
            let Some(i) = weak.upgrade() else { return };
            let elegido = tipo
                .selected_item()
                .and_downcast::<gtk::StringObject>()
                .map(|o| o.string().to_string())
                .unwrap_or_else(|| "amplía".to_owned());
            let m = motivo.text();
            Window(i).escribir_conexion(&ruta, &destino, &elegido, Some(m.as_str()));
        });
        d.present(Some(&self.0.window));
    }

    /// Agrega `- tipo:: [[destino]] — motivo` a la parte Conexiones de la nota abierta.
    pub(super) fn escribir_conexion(
        &self,
        ruta: &str,
        destino: &str,
        tipo: &str,
        motivo: Option<&str>,
    ) {
        let renglon = crate::grafo::notas_tres_partes::renglon_conexion(tipo, destino, motivo);
        let b = self.0.code_editor.buffer();
        let texto = b.text(&b.start_iter(), &b.end_iter(), true);
        let (rango, nuevo) =
            crate::grafo::notas_tres_partes::insercion_en_conexiones(&texto, None, &renglon);
        let a = texto[..rango.start].chars().count() as i32;
        let z = a + texto[rango.clone()].chars().count() as i32;
        b.begin_user_action();
        let (mut ia, mut iz) = (b.iter_at_offset(a), b.iter_at_offset(z));
        b.delete(&mut ia, &mut iz);
        let mut ia = b.iter_at_offset(a);
        b.insert(&mut ia, &nuevo);
        b.end_user_action();
        if let Some(p) = self.0.panel.parecidas() {
            p.marcar(ruta, orbital_conexiones::Estado::Conectada(tipo.to_owned()));
        }
    }
}
