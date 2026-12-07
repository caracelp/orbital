//! Notas parecidas (080): el motor de `orbital-conexiones` se arma en otro hilo la primera vez
//! que se pide (modo a la vista), se actualiza con los mismos cambios que el índice de búsqueda
//! y se descarta cuando ese índice se rearma (otra bóveda).
//!
//! Orden de los candados: **siempre** primero el índice de búsqueda y después el motor (armar y
//! actualizar toman los dos), así nunca se bloquean entre sí.

use std::sync::Mutex;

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

    /// Cómo se escribe el enlace a `ruta`: el nombre sin extensión, o con su carpeta (dentro de
    /// `wiki/`) si otro archivo de la bóveda se llama igual, como el autocompletado.
    fn destino_enlace(&self, ruta: &RelPath) -> String {
        let tallo = |r: &str| -> String {
            let nombre = r.rsplit_once('/').map_or(r, |(_, n)| n);
            nombre.rsplit_once('.').map_or(nombre, |(s, _)| s).to_owned()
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
        let tipo = gtk::DropDown::builder()
            .model(&modelo)
            .enable_search(true)
            .expression(gtk::PropertyExpression::new(
                gtk::StringObject::static_type(),
                None::<&gtk::Expression>,
                "string",
            ))
            .build();
        tipo.update_property(&[gtk::accessible::Property::Label("Tipo de conexión")]);
        let motivo = gtk::Entry::builder()
            .placeholder_text("Motivo (opcional)")
            .activates_default(true)
            .build();
        motivo.update_property(&[gtk::accessible::Property::Label("Motivo")]);
        let caja = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(8)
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
