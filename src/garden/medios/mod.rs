//! Garden → Medios (082): el registro de películas, series, canciones, videojuegos y libros.
//!
//! La colección se arma desde el índice de búsqueda en otro hilo (`orbital_garden::Coleccion`)
//! cuando cambia la generación de Garden del índice; filtrar y ordenar se hace en Rust y se
//! vuelca a un `gio::ListStore` de una vez. La ficha es la barra lateral de un
//! `adw::OverlaySplitView` (research R8) y escribe propiedad por propiedad con `Vault::set_prop`.

mod barra;
pub mod celda;
pub mod diario;
pub mod estrellas;
pub mod ficha;
pub mod grilla;
pub mod listas;
pub mod portada;

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

use adw::prelude::*;
use gtk::{gio, glib};
use orbital_garden::{Campo, Coleccion, Consulta};
use orbital_vault::RelPath;

use super::Anfitrion;
use crate::state::MediosState;

pub(crate) struct Inner {
    anfitrion: Rc<dyn Anfitrion>,
    raiz: gtk::Box,
    vistas: adw::ViewStack,
    coleccion: RefCell<Arc<Coleccion>>,
    consulta: RefCell<Consulta>,
    indices: RefCell<Vec<u32>>,
    store: grilla::Modelo,
    seleccion: gtk::SingleSelection,
    grilla: gtk::GridView,
    lista: gtk::ListView,
    forma: gtk::Stack,
    split: adw::OverlaySplitView,
    vacia: adw::StatusPage,
    barra: barra::Barra,
    ficha: ficha::Ficha,
    diario: diario::Diario,
    listas: listas::VistaListas,
    /// Hay una colección armándose en otro hilo; si llega otro cambio, se arma de nuevo al final.
    armando: Cell<bool>,
    pendiente: Cell<bool>,
    /// Ya llegó la primera colección (antes, la grilla muestra «Cargando…»).
    cargada: Cell<bool>,
    /// Medición (`ORBITAL_MEDIR_GARDEN=1`): cuándo empezó a construirse.
    medir: Option<Instant>,
    guardar_estado_pedido: Cell<bool>,
    /// Portadas copiadas en esta sesión: cuentan aunque el recorrido de la bóveda no las tenga.
    recientes: RefCell<Vec<RelPath>>,
}

/// El módulo Medios.
#[derive(Clone)]
pub struct Medios(Rc<Inner>);

impl super::ModuloGarden for Medios {
    fn id(&self) -> &'static str {
        "medios"
    }
    fn nombre(&self) -> &'static str {
        "Medios"
    }
    fn icono(&self) -> &'static str {
        "medios"
    }
    fn widget(&self) -> gtk::Widget {
        self.0.raiz.clone().upcast()
    }
}

/// Imprime una marca de la medición de Garden (`ORBITAL_MEDIR_GARDEN=1`).
pub fn marca(desde: Option<Instant>, que: &str) {
    if let Some(t) = desde {
        println!(
            "ORBITAL_MEDIR_GARDEN: {que}: {:.1} ms",
            t.elapsed().as_secs_f64() * 1000.0
        );
    }
}

pub fn midiendo() -> bool {
    std::env::var_os("ORBITAL_MEDIR_GARDEN").is_some()
}

/// Medición: llama a `hecho` cuando termina de pintarse el próximo cuadro de `w`, con lo que
/// tardó ese cuadro desde que empezó (sin la espera hasta él).
fn al_pintar(w: &impl IsA<gtk::Widget>, hecho: impl FnOnce(f64) + 'static) {
    let hecho = Rc::new(RefCell::new(Some(hecho)));
    w.add_tick_callback(move |_, reloj| {
        let id: Rc<Cell<Option<glib::SignalHandlerId>>> = Rc::default();
        let (id2, reloj2, hecho) = (id.clone(), reloj.clone(), hecho.clone());
        let inicio = Instant::now();
        let fases: Rc<Cell<(f64, f64)>> = Rc::default();
        let (f1, f2, f3) = (fases.clone(), fases.clone(), fases.clone());
        let ids: Rc<RefCell<Vec<glib::SignalHandlerId>>> = Rc::default();
        ids.borrow_mut().push(reloj.connect_layout(move |_| {
            let (_, b) = f1.get();
            f1.set((inicio.elapsed().as_secs_f64() * 1000.0, b));
        }));
        ids.borrow_mut().push(reloj.connect_paint(move |_| {
            let (a, _) = f2.get();
            f2.set((a, inicio.elapsed().as_secs_f64() * 1000.0));
        }));
        let (ids2, reloj3) = (ids.clone(), reloj.clone());
        id.set(Some(reloj.connect_after_paint(move |_| {
            if let Some(f) = hecho.borrow_mut().take() {
                let (a, b) = f3.get();
                println!(
                    "ORBITAL_MEDIR_GARDEN: fases del cuadro: disposición hasta {a:.1} ms, dibujo hasta {b:.1} ms"
                );
                f(inicio.elapsed().as_secs_f64() * 1000.0);
            }
            for i in ids2.borrow_mut().drain(..) {
                reloj3.disconnect(i);
            }
            if let Some(i) = id2.take() {
                reloj2.disconnect(i);
            }
        })));
        glib::ControlFlow::Break
    });
}

impl Medios {
    pub fn new(anfitrion: Rc<dyn Anfitrion>, estado: &MediosState) -> Medios {
        let medir = midiendo().then(Instant::now);
        let vistas = adw::ViewStack::new();
        vistas.set_vexpand(true);
        let barra = Self::construir_barra(&vistas);

        let store = grilla::Modelo::default();
        let seleccion = gtk::SingleSelection::builder()
            .model(&store)
            .autoselect(false)
            .can_unselect(true)
            .build();
        let grilla = gtk::GridView::builder()
            .model(&seleccion)
            .min_columns(2)
            .max_columns(12)
            .single_click_activate(false)
            .css_classes(["orbital-garden-grilla"])
            .build();
        grilla.update_property(&[gtk::accessible::Property::Label("Colección")]);
        // La lista compacta recibe el modelo solo cuando se muestra: con el modelo puesto,
        // una vista oculta también arma sus filas en cada cambio.
        let lista = gtk::ListView::builder()
            .css_classes(["orbital-garden-lista", "navigation-sidebar"])
            .build();
        lista.update_property(&[gtk::accessible::Property::Label("Colección")]);
        let forma = gtk::Stack::new();
        forma.set_vexpand(true);
        forma.set_hexpand(true);
        for (w, n) in [
            (grilla.clone().upcast::<gtk::Widget>(), "grilla"),
            (lista.clone().upcast(), "lista"),
        ] {
            let sc = gtk::ScrolledWindow::builder()
                .child(&w)
                .hscrollbar_policy(gtk::PolicyType::Never)
                .build();
            if let Some(g) = w.downcast_ref::<gtk::GridView>() {
                // Al cambiar el ancho, las columnas que entran (ver `ajustar_columnas`); después
                // de ubicarse, no en medio.
                let g = g.downgrade();
                sc.hadjustment().connect_page_size_notify(move |a| {
                    let (g, ancho) = (g.clone(), a.page_size() as i32);
                    glib::idle_add_local_once(move || {
                        if let Some(g) = g.upgrade() {
                            grilla::ajustar_columnas(&g, ancho);
                        }
                    });
                });
            }
            forma.add_named(&sc, Some(n));
        }
        let vacia = adw::StatusPage::builder()
            .title("Cargando la colección…")
            .vexpand(true)
            .build();
        forma.add_named(&vacia, Some("vacia"));
        forma.set_visible_child_name("vacia");

        let ficha = ficha::Ficha::new();
        let split = adw::OverlaySplitView::builder()
            .content(&forma)
            .sidebar(&ficha.widget)
            .sidebar_position(gtk::PackType::End)
            .min_sidebar_width(360.0)
            .max_sidebar_width(360.0)
            .show_sidebar(false)
            .build();
        let coleccion_caja = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .build();
        coleccion_caja.append(&barra.pastillas_caja);
        coleccion_caja.append(&split);
        let p = vistas.add_titled(&coleccion_caja, Some("coleccion"), "Colección");
        p.set_icon_name(Some("view-grid-symbolic"));
        let diario = diario::Diario::new();
        let p = vistas.add_titled(&diario.widget, Some("diario"), "Diario");
        p.set_icon_name(Some("x-office-calendar-symbolic"));
        let listas = listas::VistaListas::new();
        let p = vistas.add_titled(&listas.widget, Some("listas"), "Listas");
        p.set_icon_name(Some("view-list-symbolic"));

        let raiz = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .build();
        raiz.append(&barra.widget);
        raiz.append(&vistas);
        raiz.update_property(&[gtk::accessible::Property::Label("Medios")]);

        let m = Medios(Rc::new(Inner {
            anfitrion,
            raiz,
            vistas,
            coleccion: RefCell::new(Arc::new(Coleccion::default())),
            consulta: RefCell::new(estado.consulta.clone()),
            indices: RefCell::new(Vec::new()),
            store,
            seleccion,
            grilla,
            lista,
            forma,
            split,
            vacia,
            barra,
            ficha,
            diario,
            listas,
            armando: Cell::new(false),
            pendiente: Cell::new(false),
            cargada: Cell::new(false),
            medir,
            guardar_estado_pedido: Cell::new(false),
            recientes: RefCell::default(),
        }));
        m.conectar(estado);
        marca(medir, "armazón de Medios");
        m
    }

    fn conectar(&self, estado: &MediosState) {
        let i = &self.0;
        let proveedor = {
            let debil = Rc::downgrade(&self.0);
            Rc::new(move |n: u32| {
                let i = debil.upgrade()?;
                let raiz = i.anfitrion.boveda()?.root().to_path_buf();
                let col = i.coleccion.borrow();
                Some(celda::Datos::de(col.obras.get(n as usize)?, &raiz))
            }) as celda::Proveedor
        };
        let nombre = {
            let debil = Rc::downgrade(&self.0);
            Rc::new(move |n: u32| {
                let i = debil.upgrade()?;
                let col = i.coleccion.borrow();
                Some(col.obras.get(n as usize)?.descripcion_accesible())
            }) as grilla::Nombre
        };
        i.grilla.set_factory(Some(&grilla::fabrica(
            false,
            proveedor.clone(),
            nombre.clone(),
        )));
        i.lista
            .set_factory(Some(&grilla::fabrica(true, proveedor, nombre)));
        for vista in [i.grilla.upcast_ref::<gtk::Widget>(), i.lista.upcast_ref()] {
            self.teclas_de_coleccion(vista);
        }
        let debil = Rc::downgrade(&self.0);
        i.grilla.connect_activate(move |_, pos| {
            if let Some(i) = debil.upgrade() {
                Medios(i).abrir_ficha_en(pos);
            }
        });
        let debil = Rc::downgrade(&self.0);
        i.lista.connect_activate(move |_, pos| {
            if let Some(i) = debil.upgrade() {
                Medios(i).abrir_ficha_en(pos);
            }
        });
        // Clic simple: elige y, si la ficha está abierta, la cambia a esa obra.
        let debil = Rc::downgrade(&self.0);
        i.seleccion.connect_selected_notify(move |s| {
            let Some(i) = debil.upgrade() else { return };
            if i.split.shows_sidebar() && !i.ficha.es_nueva() {
                let pos = s.selected();
                if pos != gtk::INVALID_LIST_POSITION {
                    Medios(i).abrir_ficha_en(pos);
                }
            }
        });
        self.conectar_barra();
        self.conectar_ficha();
        self.conectar_diario();
        self.conectar_listas();
        self.acciones();
        self.set_forma_lista(estado.lista, false);
        if !estado.vista.is_empty() && i.vistas.child_by_name(&estado.vista).is_some() {
            i.vistas.set_visible_child_name(&estado.vista);
        }
        let debil = Rc::downgrade(&self.0);
        i.vistas.connect_visible_child_name_notify(move |v| {
            let Some(i) = debil.upgrade() else { return };
            let m = Medios(i);
            let vista = v.visible_child_name();
            m.barra_de_vista(vista.as_deref());
            match vista.as_deref() {
                Some("diario") => m.rearmar_diario(),
                Some("listas") => m.rearmar_listas(),
                _ => {}
            }
            m.guardar_estado();
        });
        self.barra_de_vista(i.vistas.visible_child_name().as_deref());
        self.poner_barra();
        let debil = Rc::downgrade(&self.0);
        i.barra.agregar.connect_clicked(move |_| {
            if let Some(i) = debil.upgrade() {
                Medios(i).nueva_obra();
            }
        });
    }

    /// Las teclas de la colección (contrato §3): `0`…`5` puntúan, `L` alterna «me gusta», el menú
    /// contextual con `Menú` o `Mayús+F10`.
    fn teclas_de_coleccion(&self, vista: &gtk::Widget) {
        let teclas = gtk::EventControllerKey::new();
        let debil = Rc::downgrade(&self.0);
        teclas.connect_key_pressed(move |_, k, _, mods| {
            use gtk::gdk::{Key, ModifierType};
            let Some(i) = debil.upgrade() else {
                return glib::Propagation::Proceed;
            };
            let m = Medios(i);
            let Some(n) = m.obra_elegida() else {
                return glib::Propagation::Proceed;
            };
            if mods.intersects(ModifierType::CONTROL_MASK | ModifierType::ALT_MASK) {
                return glib::Propagation::Proceed;
            }
            let estrellas = match k {
                Key::_0 | Key::KP_0 => Some(None),
                Key::_1 | Key::KP_1 => Some(orbital_garden::Puntuacion::desde_medias(2)),
                Key::_2 | Key::KP_2 => Some(orbital_garden::Puntuacion::desde_medias(4)),
                Key::_3 | Key::KP_3 => Some(orbital_garden::Puntuacion::desde_medias(6)),
                Key::_4 | Key::KP_4 => Some(orbital_garden::Puntuacion::desde_medias(8)),
                Key::_5 | Key::KP_5 => Some(orbital_garden::Puntuacion::desde_medias(10)),
                _ => None,
            };
            if let Some(p) = estrellas {
                m.cambiar(n, Campo::Puntuacion(p));
                return glib::Propagation::Stop;
            }
            match k {
                Key::l | Key::L => {
                    let mg = m.0.coleccion.borrow().obras[n as usize].me_gusta;
                    m.cambiar(n, Campo::MeGusta(!mg));
                    glib::Propagation::Stop
                }
                Key::Menu => {
                    m.menu_de_obra(n);
                    glib::Propagation::Stop
                }
                Key::F10 if mods.contains(ModifierType::SHIFT_MASK) => {
                    m.menu_de_obra(n);
                    glib::Propagation::Stop
                }
                _ => glib::Propagation::Proceed,
            }
        });
        vista.add_controller(teclas);
        let clic = gtk::GestureClick::builder().button(3).build();
        let debil = Rc::downgrade(&self.0);
        let v = vista.clone();
        clic.connect_pressed(move |g, _, x, y| {
            let Some(i) = debil.upgrade() else { return };
            let m = Medios(i);
            // La obra bajo el puntero se elige antes de abrir el menú.
            let mut w = v.pick(x, y, gtk::PickFlags::DEFAULT);
            while let Some(x) = w.clone() {
                if let Some(c) = x.downcast_ref::<celda::Celda>() {
                    let n = c.obra();
                    let pos = m.0.indices.borrow().iter().position(|k| *k == n);
                    if let Some(p) = pos {
                        m.0.seleccion.set_selected(p as u32);
                    }
                    break;
                }
                if x == v {
                    break;
                }
                w = x.parent();
            }
            g.set_state(gtk::EventSequenceState::Claimed);
            if let Some(n) = m.obra_elegida() {
                m.menu_de_obra_en(n, Some((x, y)), &v);
            }
        });
        vista.add_controller(clic);
    }

    /// La raíz de la bóveda abierta.
    fn raiz_boveda(&self) -> Option<std::path::PathBuf> {
        self.0.anfitrion.boveda().map(|v| v.root().to_path_buf())
    }

    /// La obra elegida en la colección.
    pub fn obra_elegida(&self) -> Option<u32> {
        let pos = self.0.seleccion.selected();
        if pos == gtk::INVALID_LIST_POSITION {
            return None;
        }
        self.0.indices.borrow().get(pos as usize).copied()
    }

    /// Mira si la colección cambió en el índice y, si cambió, la arma de nuevo en otro hilo.
    pub fn refrescar(&self) {
        let i = &self.0;
        let (Some(indice), Some(vault)) = (i.anfitrion.indice(), i.anfitrion.boveda()) else {
            return;
        };
        let generacion = indice.read().map(|x| x.generacion_garden()).unwrap_or(0);
        if i.cargada.get() && generacion == i.coleccion.borrow().generacion {
            return;
        }
        if i.armando.get() {
            i.pendiente.set(true);
            return;
        }
        i.armando.set(true);
        let this = self.clone();
        let medir = i.medir.filter(|_| !i.cargada.get());
        let recientes = i.recientes.borrow().clone();
        glib::spawn_future_local(async move {
            let t0 = Instant::now();
            let col = gio::spawn_blocking(move || {
                let t = Instant::now();
                let idx = indice.read().ok()?;
                let espera = t.elapsed();
                let col = Coleccion::desde_indice_con(&idx, &vault, &recientes);
                Some((col, espera, t.elapsed() - espera))
            })
            .await
            .ok()
            .flatten();
            let col = col.map(|(col, espera, armado)| {
                if medir.is_some() {
                    println!(
                        "ORBITAL_MEDIR_GARDEN: colección: {:.1} ms esperando el índice, {:.1} ms armándola",
                        espera.as_secs_f64() * 1000.0,
                        armado.as_secs_f64() * 1000.0
                    );
                }
                col
            });
            let i = &this.0;
            i.armando.set(false);
            if let Some(col) = col {
                if medir.is_some() {
                    println!(
                        "ORBITAL_MEDIR_GARDEN: colección de {} obras armada en {:.1} ms (otro hilo)",
                        col.obras.len(),
                        t0.elapsed().as_secs_f64() * 1000.0
                    );
                }
                this.poner_coleccion(Arc::new(col), medir);
            }
            if i.pendiente.replace(false) {
                this.refrescar();
            }
        });
        if !i.cargada.get() {
            // Mientras la colección se arma en otro hilo.
            celda::precalentar(&i.grilla);
        }
    }

    /// Cambia a una colección nueva conservando la obra elegida y la ficha.
    fn poner_coleccion(&self, col: Arc<Coleccion>, medir: Option<Instant>) {
        let i = &self.0;
        let vieja = std::mem::replace(&mut *i.coleccion.borrow_mut(), col);
        let primera = !i.cargada.replace(true);
        let mismas_obras = vieja.obras.len() == i.coleccion.borrow().obras.len()
            && vieja
                .obras
                .iter()
                .zip(i.coleccion.borrow().obras.iter())
                .all(|(a, b)| a.ruta == b.ruta);
        self.opciones_de_filtros();
        // Mismas obras en el mismo orden base: si el resultado es el mismo, no se vuelca (no se
        // pierde el lugar); en cualquier caso se vuelven a mostrar las celdas de las obras que
        // cambiaron.
        let mut nuevos = Vec::new();
        i.coleccion
            .borrow()
            .consultar(&i.consulta.borrow(), &mut nuevos);
        if primera || !mismas_obras || nuevos != *i.indices.borrow() {
            self.aplicar_consulta(false);
        }
        if !primera {
            let col = i.coleccion.borrow().clone();
            if mismas_obras {
                i.store
                    .refrescar(|n| vieja.obras.get(n as usize) != col.obras.get(n as usize));
            } else {
                i.store.refrescar(|_| true);
            }
        }
        if primera && let Some(t) = medir {
            marca(Some(t), "grilla con bloques de color (consulta y volcado)");
            let this = self.clone();
            al_pintar(&i.grilla, move |_| {
                marca(Some(t), "primer cuadro de la grilla");
                this.esperar_portadas(t);
            });
        }
        self.mostrar_ficha_actual();
        if i.vistas.visible_child_name().as_deref() == Some("diario") {
            self.rearmar_diario();
        }
        if i.vistas.visible_child_name().as_deref() == Some("listas") {
            self.rearmar_listas();
        }
    }

    /// Medición: cuándo llegan las portadas visibles.
    fn esperar_portadas(&self, t: Instant) {
        glib::timeout_add_local(std::time::Duration::from_millis(4), move || {
            if celda::PENDIENTES.with(Cell::get) == 0 {
                let n = celda::PEDIDAS.with(|p| p.replace(0));
                marca(Some(t), &format!("portadas visibles ({n} pedidas)"));
                glib::ControlFlow::Break
            } else if t.elapsed().as_secs() > 10 {
                marca(Some(t), "portadas visibles (tiempo agotado)");
                glib::ControlFlow::Break
            } else {
                glib::ControlFlow::Continue
            }
        });
    }

    /// Vuelve a consultar y vuelca el resultado. `guardar`: la consulta cambió y se recuerda.
    pub fn aplicar_consulta(&self, guardar: bool) {
        let i = &self.0;
        let t0 = Instant::now();
        let elegida = self
            .obra_elegida()
            .map(|n| i.coleccion.borrow().obras[n as usize].ruta.clone());
        let mut indices = std::mem::take(&mut *i.indices.borrow_mut());
        i.coleccion
            .borrow()
            .consultar(&i.consulta.borrow(), &mut indices);
        let calculo = t0.elapsed();
        grilla::ajustar_columnas(&i.grilla, i.forma.width());
        i.store.volcar(&indices);
        // Una consulta nueva muestra el resultado desde el principio (los lugares del modelo no
        // cambian, así que la vista no vuelve sola al comienzo).
        if guardar && !indices.is_empty() {
            if i.barra.forma_lista.is_active() {
                i.lista.scroll_to(0, gtk::ListScrollFlags::NONE, None);
            } else {
                i.grilla.scroll_to(0, gtk::ListScrollFlags::NONE, None);
            }
        }
        let total = i.coleccion.borrow().obras.len();
        let n = indices.len();
        *i.indices.borrow_mut() = indices;
        if midiendo() {
            let (armado, celdas) = grilla::ARMADO.with(|a| a.replace(Default::default()));
            println!(
                "ORBITAL_MEDIR_GARDEN: consulta: {:.2} ms de cálculo, {:.2} ms con el volcado ({n} de {total}; {celdas} celdas armadas en {:.2} ms)",
                calculo.as_secs_f64() * 1000.0,
                t0.elapsed().as_secs_f64() * 1000.0,
                armado.as_secs_f64() * 1000.0
            );
            celda::DIBUJADAS.with(|d| d.set((0, 0)));
            al_pintar(&i.forma, move |cuadro| {
                let n = celda::PEDIDAS.with(|p| p.replace(0));
                let (k, us) = celda::DIBUJADAS.with(|d| d.replace((0, 0)));
                marca(
                    Some(t0),
                    &format!(
                        "consulta hasta el cuadro pintado ({n} portadas pedidas; el cuadro, {cuadro:.1} ms; {k} celdas dibujadas en {:.1} ms)",
                        us as f64 / 1000.0
                    ),
                );
            });
        }
        let texto = if !i.cargada.get() {
            String::new()
        } else if n == total {
            format!(
                "{} {}",
                miles(total),
                if total == 1 { "obra" } else { "obras" }
            )
        } else {
            format!("{} de {}", miles(n), miles(total))
        };
        i.barra.contador.set_label(&texto);
        if i.cargada.get() {
            if total == 0 {
                i.vacia.set_title("Todavía no hay obras");
                i.vacia.set_description(Some(
                    "Agregá una película, serie, canción, videojuego o libro con «Agregar obra».",
                ));
                i.forma.set_visible_child_name("vacia");
            } else {
                self.mostrar_forma();
            }
        }
        // La obra elegida sigue elegida si sigue en el resultado.
        let pos = elegida.and_then(|r| {
            let col = i.coleccion.borrow();
            let k = col.indice_de(&r)?;
            i.indices.borrow().iter().position(|x| *x == k)
        });
        i.seleccion
            .set_selected(pos.map_or(gtk::INVALID_LIST_POSITION, |p| p as u32));
        self.marcar_filtros();
        if guardar {
            self.guardar_estado();
        }
    }

    fn mostrar_forma(&self) {
        let i = &self.0;
        let lista = i.barra.forma_lista.is_active();
        // Solo la vista visible tiene el modelo (la oculta no arma celdas).
        let (con, sin): (&gtk::Widget, &gtk::Widget) = if lista {
            (i.lista.upcast_ref(), i.grilla.upcast_ref())
        } else {
            (i.grilla.upcast_ref(), i.lista.upcast_ref())
        };
        if let Some(v) = sin.downcast_ref::<gtk::GridView>() {
            v.set_model(None::<&gtk::SelectionModel>);
        } else if let Some(v) = sin.downcast_ref::<gtk::ListView>() {
            v.set_model(None::<&gtk::SelectionModel>);
        }
        if let Some(v) = con.downcast_ref::<gtk::GridView>() {
            if v.model().is_none() {
                v.set_model(Some(&i.seleccion));
            }
        } else if let Some(v) = con.downcast_ref::<gtk::ListView>()
            && v.model().is_none()
        {
            v.set_model(Some(&i.seleccion));
        }
        i.forma
            .set_visible_child_name(if lista { "lista" } else { "grilla" });
    }

    fn set_forma_lista(&self, lista: bool, guardar: bool) {
        let b = &self.0.barra;
        b.poniendo.set(true);
        if lista {
            b.forma_lista.set_active(true);
        } else {
            b.forma_grilla.set_active(true);
        }
        b.poniendo.set(false);
        if self.0.forma.visible_child_name().as_deref() != Some("vacia") {
            self.mostrar_forma();
        }
        if guardar {
            self.guardar_estado();
        }
    }

    /// Lo que se recuerda de Medios (sin el texto de búsqueda).
    pub fn estado(&self) -> MediosState {
        let mut consulta = self.0.consulta.borrow().clone();
        consulta.texto = "".into();
        MediosState {
            vista: self
                .0
                .vistas
                .visible_child_name()
                .map(|s| s.to_string())
                .unwrap_or_default(),
            lista: self.0.barra.forma_lista.is_active(),
            consulta,
        }
    }

    /// Guarda la vista de Medios (en el próximo momento libre, una sola vez por tanda).
    fn guardar_estado(&self) {
        let i = &self.0;
        if !i.anfitrion.persistir() || i.guardar_estado_pedido.replace(true) {
            return;
        }
        let this = self.clone();
        glib::timeout_add_local_once(std::time::Duration::from_millis(400), move || {
            this.0.guardar_estado_pedido.set(false);
            let medios = this.estado();
            glib::spawn_future_local(async move {
                let _ = gio::spawn_blocking(move || {
                    let mut s = crate::state::AppState::load();
                    s.garden.medios = medios;
                    s.save()
                })
                .await;
            });
        });
    }

    /// Escribe un campo de la obra `n` en su nota, en otro hilo (FR-015).
    pub fn cambiar(&self, n: u32, campo: Campo) {
        let ruta = {
            let col = self.0.coleccion.borrow();
            let Some(o) = col.obras.get(n as usize) else {
                return;
            };
            if o.solo_lectura() {
                self.0
                    .anfitrion
                    .aviso("Las notas de raw/ son de solo lectura");
                return;
            }
            o.ruta.clone()
        };
        self.escribir_campo(ruta, campo);
    }

    /// Escribe un campo en la nota `ruta`.
    pub fn escribir_campo(&self, ruta: RelPath, campo: Campo) {
        self.escribir_campos(ruta, vec![campo]);
    }

    /// Escribe varios campos en la nota `ruta`, uno tras otro en la misma tarea (dos tareas
    /// separadas leerían la misma versión y la segunda pisaría a la primera).
    pub fn escribir_campos(&self, ruta: RelPath, campos: Vec<Campo>) {
        let Some(vault) = self.0.anfitrion.boveda() else {
            return;
        };
        let cambios: Vec<_> = campos
            .into_iter()
            .map(orbital_garden::escribir::cambio)
            .collect();
        let this = self.clone();
        glib::spawn_future_local(async move {
            let r = ruta.clone();
            let res = gio::spawn_blocking(move || {
                let ctx = crate::write_ctx::now(Some(vault.config()));
                for (clave, valor) in &cambios {
                    let nota = vault.read_note(&r)?;
                    match valor {
                        Some(v) => vault.set_prop(&nota, clave, v, &ctx)?,
                        None => vault.remove_prop(&nota, clave, &ctx)?,
                    };
                }
                Ok::<_, orbital_vault::VaultError>(())
            })
            .await;
            match res {
                Ok(Ok(_)) => this.0.anfitrion.escrito(&ruta),
                Ok(Err(e)) => this.0.anfitrion.aviso(&format!("No se pudo guardar: {e}")),
                Err(_) => this.0.anfitrion.aviso("No se pudo guardar"),
            }
        });
    }

    /// Abre la ficha de la obra en la posición `pos` del resultado.
    fn abrir_ficha_en(&self, pos: u32) {
        let n = self.0.indices.borrow().get(pos as usize).copied();
        if let Some(n) = n {
            if self.0.seleccion.selected() != pos {
                self.0.seleccion.set_selected(pos);
            }
            self.abrir_ficha(n);
        }
    }

    /// Elige la obra `ruta` en la colección (si está en el resultado) y abre su ficha.
    pub fn elegir_ruta(&self, ruta: &RelPath) {
        let i = &self.0;
        let k = i.coleccion.borrow().indice_de(ruta);
        if let Some(k) = k {
            let pos = i.indices.borrow().iter().position(|x| *x == k);
            if let Some(p) = pos {
                i.seleccion.set_selected(p as u32);
                i.grilla
                    .scroll_to(p as u32, gtk::ListScrollFlags::FOCUS, None);
            }
            self.abrir_ficha(k);
        }
    }

    /// «Lista nueva»: la vista de Listas con el formulario abierto.
    pub fn lista_nueva(&self) {
        self.mostrar_vista("listas");
        let b = self.0.listas.boton_nueva();
        glib::idle_add_local_once(move || b.popup());
    }

    /// Muestra la vista pedida (`coleccion`, `diario` o `listas`).
    /// Búsqueda, orden y forma son de la colección: en el Diario y en las Listas no se muestran.
    fn barra_de_vista(&self, vista: Option<&str>) {
        let b = &self.0.barra;
        let coleccion = !matches!(vista, Some("diario" | "listas"));
        b.busqueda.set_visible(coleccion);
        b.orden.set_visible(coleccion);
        b.sentido.set_visible(coleccion);
        if let Some(forma) = b.forma_grilla.parent() {
            forma.set_visible(coleccion);
        }
    }

    pub fn mostrar_vista(&self, vista: &str) {
        self.0.vistas.set_visible_child_name(vista);
    }

    /// Acciones del grupo `medios.*` (menú contextual y popover de filtros).
    fn acciones(&self) {
        let grupo = gio::SimpleActionGroup::new();
        let debil = Rc::downgrade(&self.0);
        let a = gio::SimpleAction::new("quitar-filtros", None);
        a.connect_activate(move |_, _| {
            let Some(i) = debil.upgrade() else { return };
            let m = Medios(i);
            {
                let mut q = m.0.consulta.borrow_mut();
                let (medio, orden, desc, texto) =
                    (q.medio.clone(), q.orden, q.descendente, q.texto.clone());
                *q = Consulta {
                    medio,
                    orden,
                    descendente: desc,
                    texto,
                    ..Consulta::default()
                };
            }
            m.poner_barra();
            m.aplicar_consulta(true);
        });
        grupo.add_action(&a);
        let con_obra = |nombre: &str, f: fn(&Medios, u32)| {
            let a = gio::SimpleAction::new(nombre, Some(glib::VariantTy::UINT32));
            let debil = Rc::downgrade(&self.0);
            a.connect_activate(move |_, p| {
                let (Some(i), Some(n)) = (debil.upgrade(), p.and_then(|p| p.get::<u32>())) else {
                    return;
                };
                f(&Medios(i), n);
            });
            a
        };
        grupo.add_action(&con_obra("abrir-nota", |m, n| {
            let r =
                m.0.coleccion
                    .borrow()
                    .obras
                    .get(n as usize)
                    .map(|o| o.ruta.clone());
            if let Some(r) = r {
                m.0.anfitrion.abrir_nota(&r);
            }
        }));
        grupo.add_action(&con_obra("registrar-hoy", Medios::registrar_hoy));
        grupo.add_action(&con_obra("me-gusta", |m, n| {
            let mg = m.0.coleccion.borrow().obras[n as usize].me_gusta;
            m.cambiar(n, Campo::MeGusta(!mg));
        }));
        grupo.add_action(&con_obra("agregar-a-lista", Medios::elegir_lista_para));
        grupo.add_action(&con_obra("papelera", |m, n| {
            let r =
                m.0.coleccion
                    .borrow()
                    .obras
                    .get(n as usize)
                    .map(|o| o.ruta.clone());
            if let Some(r) = r {
                m.0.anfitrion.papelera(r);
            }
        }));
        self.0.raiz.insert_action_group("medios", Some(&grupo));
    }

    fn menu_de_obra(&self, n: u32) {
        let pos = self.0.seleccion.selected();
        let vista: gtk::Widget = if self.0.barra.forma_lista.is_active() {
            self.0.lista.clone().upcast()
        } else {
            self.0.grilla.clone().upcast()
        };
        let _ = pos;
        self.menu_de_obra_en(n, None, &vista);
    }

    /// El menú contextual de una obra (contrato §3).
    fn menu_de_obra_en(&self, n: u32, punto: Option<(f64, f64)>, sobre: &gtk::Widget) {
        let menu = gio::Menu::new();
        let item = |etiqueta: &str, accion: &str| {
            let it = gio::MenuItem::new(Some(etiqueta), None);
            it.set_action_and_target_value(Some(accion), Some(&n.to_variant()));
            it
        };
        let (medio, mg) = {
            let col = self.0.coleccion.borrow();
            let o = &col.obras[n as usize];
            (o.medio.clone(), o.me_gusta)
        };
        menu.append_item(&item("Abrir la nota", "medios.abrir-nota"));
        menu.append_item(&item(medio.verbo_registro(), "medios.registrar-hoy"));
        menu.append_item(&item(
            if mg {
                "Quitar «me gusta»"
            } else {
                "Me gusta"
            },
            "medios.me-gusta",
        ));
        menu.append_item(&item("Agregar a una lista…", "medios.agregar-a-lista"));
        let fin = gio::Menu::new();
        fin.append_item(&item("Mandar a la papelera", "medios.papelera"));
        menu.append_section(None, &fin);
        let pop = gtk::PopoverMenu::from_model(Some(&menu));
        pop.set_parent(sobre);
        pop.set_has_arrow(false);
        if let Some((x, y)) = punto {
            pop.set_pointing_to(Some(&gtk::gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
        }
        pop.connect_closed(|p| {
            let p = p.clone();
            glib::idle_add_local_once(move || p.unparent());
        });
        pop.popup();
    }

    /// «Registrar hoy» (US4): agrega la fecha de hoy; si estaba pendiente, pasa a terminada.
    pub fn registrar_hoy(&self, n: u32) {
        let hoy = hoy();
        self.registrar_fecha(n, hoy);
    }

    pub fn registrar_fecha(&self, n: u32, fecha: orbital_garden::Fecha) {
        let (ruta, mut registros, pendiente, ya) = {
            let col = self.0.coleccion.borrow();
            let Some(o) = col.obras.get(n as usize) else {
                return;
            };
            (
                o.ruta.clone(),
                o.registros.clone(),
                o.estado
                    .is_none_or(|e| e == orbital_garden::Estado::Pendiente),
                o.registros.contains(&fecha),
            )
        };
        if ya {
            self.0
                .anfitrion
                .aviso(&format!("Ya estaba registrada el {}", fecha.larga()));
            return;
        }
        registros.push(fecha);
        if fecha > hoy() {
            self.0
                .anfitrion
                .aviso("La fecha es futura: se registró igual");
        }
        let mut campos = vec![Campo::Registros(registros)];
        if pendiente {
            campos.push(Campo::Estado(Some(orbital_garden::Estado::Terminada)));
        }
        self.escribir_campos(ruta, campos);
    }

    pub fn quitar_registro(&self, n: u32, fecha: orbital_garden::Fecha) {
        let (ruta, mut registros) = {
            let col = self.0.coleccion.borrow();
            let Some(o) = col.obras.get(n as usize) else {
                return;
            };
            (o.ruta.clone(), o.registros.clone())
        };
        registros.retain(|f| *f != fecha);
        self.escribir_campo(ruta, Campo::Registros(registros));
    }
}

/// Medición (`ORBITAL_MEDIR_GARDEN=auto`).
impl Medios {
    /// Ya llegó la colección y no quedan portadas por cargar.
    pub fn lista_para_medir(&self) -> bool {
        self.0.cargada.get() && celda::PENDIENTES.with(Cell::get) == 0
    }

    /// Corre consultas típicas sobre la colección; `aplicar_consulta` imprime cada tiempo.
    pub async fn medir_consultas(&self) {
        let original = self.0.consulta.borrow().clone();
        type Paso = (&'static str, fn(&mut Consulta));
        let pasos: [Paso; 8] = [
            ("pastilla Películas", |q| {
                q.medio = Some(orbital_garden::Medio::Pelicula)
            }),
            ("pastilla Libros", |q| {
                q.medio = Some(orbital_garden::Medio::Libro)
            }),
            ("pastilla Todo", |q| q.medio = None),
            ("orden por título", |q| {
                q.orden = orbital_garden::Orden::Titulo
            }),
            ("orden por puntuación", |q| {
                q.orden = orbital_garden::Orden::Puntuacion
            }),
            ("desde 3 estrellas", |q| {
                q.puntuacion_min = orbital_garden::Puntuacion::desde_medias(6)
            }),
            ("buscar «la»", |q| q.texto = "la".into()),
            ("sin filtros", |q| *q = Consulta::default()),
        ];
        // Dos vueltas: la primera vez de cada cosa (estilos, texturas) y las siguientes.
        for (que, f) in pasos.into_iter().chain(pasos) {
            println!("ORBITAL_MEDIR_GARDEN: {que}");
            f(&mut self.0.consulta.borrow_mut());
            self.poner_barra();
            self.aplicar_consulta(false);
            // Que se pinte (y lleguen las portadas) antes del paso siguiente.
            glib::timeout_future(std::time::Duration::from_millis(700)).await;
        }
        *self.0.consulta.borrow_mut() = original;
        self.poner_barra();
        self.aplicar_consulta(false);
    }
}

#[cfg(test)]
impl Medios {
    /// Lo que muestra la grilla (índices de obra) y lo que da `Coleccion::consultar` con la
    /// consulta actual.
    pub fn prueba_resultado(&self) -> (Vec<u32>, Vec<u32>) {
        let modelo: Vec<u32> = (0..self.0.store.n_items())
            .filter_map(|k| self.0.store.item(k).and_downcast::<grilla::Fila>())
            .map(|f| f.a())
            .collect();
        let mut esperado = Vec::new();
        self.0
            .coleccion
            .borrow()
            .consultar(&self.0.consulta.borrow(), &mut esperado);
        (modelo, esperado)
    }

    /// `Intro` sobre la celda `pos` de la grilla.
    pub fn prueba_activar(&self, pos: u32) {
        self.0.grilla.emit_by_name::<()>("activate", &[&pos]);
    }

    /// Cuántas obras muestra la colección (0 hasta que carga).
    pub fn resultados(&self) -> u32 {
        self.0.store.n()
    }

    /// Cambia la consulta como lo harían los controles.
    pub fn consultar_con(&self, f: impl FnOnce(&mut Consulta)) {
        f(&mut self.0.consulta.borrow_mut());
        self.poner_barra();
        self.aplicar_consulta(false);
    }

    /// El título de la obra en la posición `pos` del resultado.
    pub fn titulo_en(&self, pos: usize) -> Option<String> {
        let n = *self.0.indices.borrow().get(pos)?;
        Some(
            self.0.coleccion.borrow().obras[n as usize]
                .titulo
                .to_string(),
        )
    }

    pub fn indice_de(&self, ruta: &str) -> Option<u32> {
        self.0
            .coleccion
            .borrow()
            .indice_de(&RelPath::new(ruta).ok()?)
    }

    pub fn contador(&self) -> String {
        self.0.barra.contador.label().to_string()
    }
}

/// La fecha de hoy en la zona horaria local.
pub fn hoy() -> orbital_garden::Fecha {
    let d = glib::DateTime::now_local().ok();
    d.and_then(|d| {
        orbital_garden::Fecha::new(
            u16::try_from(d.year()).ok()?,
            u8::try_from(d.month()).ok()?,
            u8::try_from(d.day_of_month()).ok()?,
        )
    })
    .unwrap_or(orbital_garden::Fecha {
        anio: 2026,
        mes: 1,
        dia: 1,
    })
}

/// `1 284`: miles con espacio fino, como en la maqueta.
pub fn miles(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + 4);
    for (k, c) in s.chars().enumerate() {
        if k > 0 && (s.len() - k).is_multiple_of(3) {
            out.push('\u{202f}');
        }
        out.push(c);
    }
    out
}
