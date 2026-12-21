//! Listas (US5, contrato de interfaz §3): una columna con las listas y, al elegir una, sus obras
//! en orden. Reordenar con `Alt+↑`/`Alt+↓`; «Quitar de la lista» en cada fila; «Lista nueva».
//!
//! Cada cambio relee la nota de la lista, aplica la operación sobre sus entradas y reescribe
//! solo el tramo de la lista (`Lista::reescribir`): el resto del texto queda igual.

use orbital_garden::{EntradaLista, Lista};

use super::*;

type Operacion = Box<dyn FnOnce(&mut Vec<EntradaLista>) + Send>;

pub struct VistaListas {
    pub widget: gtk::Box,
    columna: gtk::ListBox,
    titulo: gtk::Label,
    descripcion: gtk::Label,
    entradas: gtk::ListBox,
    nueva: gtk::MenuButton,
    pila: gtk::Stack,
    /// La lista elegida (por ruta).
    elegida: RefCell<Option<RelPath>>,
    /// Después de reordenar, la fila que vuelve a tener el foco.
    foco: Cell<Option<usize>>,
    poniendo: Cell<bool>,
}

impl VistaListas {
    pub fn new() -> VistaListas {
        let columna = gtk::ListBox::builder()
            .css_classes(["navigation-sidebar"])
            .selection_mode(gtk::SelectionMode::Single)
            .build();
        columna.update_property(&[gtk::accessible::Property::Label("Listas")]);
        let nueva = gtk::MenuButton::builder()
            .label("Lista nueva")
            .margin_top(8)
            .margin_bottom(8)
            .margin_start(8)
            .margin_end(8)
            .build();
        let izq = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .width_request(260)
            .build();
        izq.append(&nueva);
        izq.append(
            &gtk::ScrolledWindow::builder()
                .child(&columna)
                .vexpand(true)
                .hscrollbar_policy(gtk::PolicyType::Never)
                .build(),
        );
        let titulo = gtk::Label::builder()
            .xalign(0.0)
            .wrap(true)
            .css_classes(["orbital-garden-ficha-titulo"])
            .build();
        let descripcion = gtk::Label::builder()
            .xalign(0.0)
            .wrap(true)
            .css_classes(["dim-label"])
            .build();
        let entradas = gtk::ListBox::builder()
            .css_classes(["boxed-list"])
            .selection_mode(gtk::SelectionMode::None)
            .build();
        entradas.update_property(&[gtk::accessible::Property::Label("Obras de la lista")]);
        let der = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(8)
            .margin_top(14)
            .margin_bottom(14)
            .margin_start(18)
            .margin_end(18)
            .build();
        let ayuda = gtk::Label::builder()
            .label("Alt+↑ / Alt+↓ mueve la obra con foco · la nota de la lista guarda los enlaces en este orden")
            .xalign(0.0)
            .wrap(true)
            .css_classes(["dim-label", "caption"])
            .build();
        der.append(&titulo);
        der.append(&descripcion);
        der.append(&entradas);
        der.append(&ayuda);
        let pila = gtk::Stack::new();
        pila.add_named(
            &gtk::ScrolledWindow::builder()
                .child(&der)
                .hscrollbar_policy(gtk::PolicyType::Never)
                .hexpand(true)
                .build(),
            Some("lista"),
        );
        pila.add_named(
            &adw::StatusPage::builder()
                .title("Elegí una lista")
                .description("O creá una con «Lista nueva».")
                .hexpand(true)
                .build(),
            Some("vacia"),
        );
        pila.set_visible_child_name("vacia");
        let widget = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        widget.append(&izq);
        widget.append(&gtk::Separator::new(gtk::Orientation::Vertical));
        widget.append(&pila);
        VistaListas {
            widget,
            columna,
            titulo,
            descripcion,
            entradas,
            nueva,
            pila,
            elegida: RefCell::new(None),
            foco: Cell::new(None),
            poniendo: Cell::new(false),
        }
    }
}

impl VistaListas {
    pub fn boton_nueva(&self) -> gtk::MenuButton {
        self.nueva.clone()
    }
}

/// El destino de un wikilink a una obra: el nombre del archivo sin `.md`.
fn destino_de(o: &orbital_garden::Obra) -> String {
    let n = o
        .ruta
        .as_str()
        .rsplit('/')
        .next()
        .unwrap_or(o.ruta.as_str());
    n.strip_suffix(".md").unwrap_or(n).to_owned()
}

impl Medios {
    pub(super) fn conectar_listas(&self) {
        let l = &self.0.listas;
        let debil = Rc::downgrade(&self.0);
        l.columna.connect_row_selected(move |_, fila| {
            let Some(i) = debil.upgrade() else { return };
            if i.listas.poniendo.get() {
                return;
            }
            let k = fila.map(|f| f.index() as usize);
            let ruta = k.and_then(|k| i.coleccion.borrow().listas.get(k).map(|l| l.ruta.clone()));
            *i.listas.elegida.borrow_mut() = ruta;
            Medios(i).poner_lista();
        });
        l.nueva.set_popover(Some(&self.popover_lista_nueva(None)));
    }

    /// El popover de «Lista nueva». Con `obra`, la agrega a la lista recién creada.
    fn popover_lista_nueva(&self, obra: Option<u32>) -> gtk::Popover {
        let caja = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(8)
            .margin_top(10)
            .margin_bottom(10)
            .margin_start(10)
            .margin_end(10)
            .width_request(300)
            .build();
        let nombre = gtk::Entry::builder().placeholder_text("Nombre").build();
        nombre.update_property(&[gtk::accessible::Property::Label("Nombre de la lista")]);
        let desc = gtk::Entry::builder()
            .placeholder_text("Descripción (opcional)")
            .build();
        desc.update_property(&[gtk::accessible::Property::Label("Descripción")]);
        let numerada = gtk::CheckButton::with_label("Numerada (un ranking)");
        let crear = gtk::Button::builder()
            .label("Crear")
            .css_classes(["suggested-action"])
            .build();
        caja.append(&nombre);
        caja.append(&desc);
        caja.append(&numerada);
        caja.append(&crear);
        let pop = gtk::Popover::builder().child(&caja).build();
        let debil = Rc::downgrade(&self.0);
        let p = pop.downgrade();
        let hacer = Rc::new(move || {
            let Some(i) = debil.upgrade() else { return };
            let n = nombre.text().trim().to_owned();
            if n.is_empty() {
                nombre.grab_focus();
                return;
            }
            Medios(i).crear_lista(n, desc.text().to_string(), numerada.is_active(), obra);
            nombre.set_text("");
            desc.set_text("");
            if let Some(p) = p.upgrade() {
                p.popdown();
            }
        });
        let h = hacer.clone();
        crear.connect_clicked(move |_| h());
        pop
    }

    fn crear_lista(&self, titulo: String, descripcion: String, numerada: bool, obra: Option<u32>) {
        let Some(vault) = self.0.anfitrion.boveda() else {
            return;
        };
        let destino = obra.and_then(|n| {
            self.0
                .coleccion
                .borrow()
                .obras
                .get(n as usize)
                .map(destino_de)
        });
        let hoy = hoy().to_string();
        let this = self.clone();
        glib::spawn_future_local(async move {
            let res = gio::spawn_blocking(move || -> Result<RelPath, String> {
                let carpeta = vault.config().carpeta_listas();
                let base = orbital_garden::escribir::limpiar(&titulo);
                let base = if base.is_empty() {
                    "Lista".to_owned()
                } else {
                    base
                };
                let dir = RelPath::new(carpeta).map_err(|e| e.to_string())?;
                let abs = dir.to_path(vault.root());
                let mut nombre = format!("{base}.md");
                let mut k = 2;
                while abs.join(&nombre).exists() {
                    nombre = format!("{base} {k}.md");
                    k += 1;
                }
                let rel = dir.join(&nombre).map_err(|e| e.to_string())?;
                let mut texto =
                    orbital_garden::lista::texto_lista_nueva(&titulo, &descripcion, numerada, &hoy);
                if let Some(d) = destino {
                    let l = Lista::analizar(rel.clone(), &titulo, numerada, &texto);
                    texto = l.reescribir(&texto, &[EntradaLista::nueva(&d, None)], numerada);
                }
                let ctx = crate::write_ctx::now(Some(vault.config()));
                orbital_vault::write::safe_write(vault.root(), &rel, texto.as_bytes(), None, &ctx)
                    .map_err(|e| e.to_string())?;
                Ok(rel)
            })
            .await
            .unwrap_or_else(|_| Err("No se pudo crear la lista".to_owned()));
            match res {
                Ok(rel) => {
                    this.0.anfitrion.escrito(&rel);
                    *this.0.listas.elegida.borrow_mut() = Some(rel);
                    this.0.anfitrion.aviso("Lista creada");
                }
                Err(e) => this
                    .0
                    .anfitrion
                    .aviso(&format!("No se pudo crear la lista: {e}")),
            }
        });
    }

    /// Rearma la columna de listas y la lista elegida.
    pub(super) fn rearmar_listas(&self) {
        let i = &self.0;
        let l = &i.listas;
        let col = i.coleccion.borrow().clone();
        l.poniendo.set(true);
        l.columna.remove_all();
        let elegida = l.elegida.borrow().clone();
        let mut fila_elegida = None;
        for (k, lista) in col.listas.iter().enumerate() {
            let fila = adw::ActionRow::builder()
                .title(&*lista.titulo)
                .subtitle(format!(
                    "{} {}",
                    lista.entradas.len(),
                    if lista.entradas.len() == 1 {
                        "obra"
                    } else {
                        "obras"
                    }
                ))
                .build();
            l.columna.append(&fila);
            if elegida.as_ref() == Some(&lista.ruta) {
                fila_elegida = Some(k);
            }
        }
        if let Some(k) = fila_elegida {
            l.columna
                .select_row(l.columna.row_at_index(k as i32).as_ref());
        } else {
            *l.elegida.borrow_mut() = None;
        }
        l.poniendo.set(false);
        self.poner_lista();
    }

    fn lista_elegida(&self) -> Option<(usize, Arc<Coleccion>)> {
        let col = self.0.coleccion.borrow().clone();
        let r = self.0.listas.elegida.borrow().clone()?;
        let k = col.listas.iter().position(|l| l.ruta == r)?;
        Some((k, col))
    }

    /// Muestra las obras de la lista elegida.
    fn poner_lista(&self) {
        let l = &self.0.listas;
        l.entradas.remove_all();
        let Some((k, col)) = self.lista_elegida() else {
            l.pila.set_visible_child_name("vacia");
            return;
        };
        l.pila.set_visible_child_name("lista");
        let lista = &col.listas[k];
        l.titulo.set_label(&lista.titulo);
        // Como en la maqueta: «descripción · numerada · 5 obras».
        let n = lista.entradas.len();
        let mut resumen = String::new();
        if let Some(d) = lista.descripcion.as_deref() {
            resumen.push_str(d);
            resumen.push_str(" · ");
        }
        if lista.numerada {
            resumen.push_str("numerada · ");
        }
        resumen.push_str(&format!("{n} {}", if n == 1 { "obra" } else { "obras" }));
        l.descripcion.set_label(&resumen);
        let raiz = self.raiz_boveda();
        let total = lista.entradas.len();
        for (pos, e) in lista.entradas.iter().enumerate() {
            let fila = gtk::ListBoxRow::new();
            let caja = gtk::Box::builder()
                .spacing(10)
                .margin_start(8)
                .margin_end(8)
                .build();
            let numero = gtk::Label::builder()
                .label(if lista.numerada {
                    format!("{}.", pos + 1)
                } else {
                    "·".to_owned()
                })
                .width_chars(3)
                .xalign(1.0)
                .build();
            caja.append(&numero);
            let obra = e.obra.and_then(|n| col.obras.get(n as usize));
            let mut nombre = String::new();
            if lista.numerada {
                nombre.push_str(&format!("{}. ", pos + 1));
            }
            match (obra, raiz.as_ref()) {
                (Some(o), Some(raiz)) => {
                    let c = celda::Celda::new(true);
                    c.mostrar(celda::Datos::de(o, raiz));
                    caja.append(&c);
                    nombre.push_str(&o.descripcion_accesible());
                }
                _ => {
                    let t = format!("{} (no se encuentra)", e.destino);
                    caja.append(
                        &gtk::Label::builder()
                            .label(&t)
                            .xalign(0.0)
                            .hexpand(true)
                            .css_classes(["dim-label"])
                            .build(),
                    );
                    nombre.push_str(&t);
                }
            }
            if let Some(c) = &e.comentario {
                caja.append(
                    &gtk::Label::builder()
                        .label(&**c)
                        .wrap(true)
                        .max_width_chars(36)
                        .xalign(0.0)
                        .css_classes(["dim-label"])
                        .build(),
                );
                nombre.push_str(", ");
                nombre.push_str(c);
            }
            let quitar = crate::iconos::boton("cerrar", "Quitar de la lista");
            quitar.set_valign(gtk::Align::Center);
            let debil = Rc::downgrade(&self.0);
            quitar.connect_clicked(move |_| {
                if let Some(i) = debil.upgrade() {
                    Medios(i).operar_lista(
                        Box::new(move |v| {
                            if pos < v.len() {
                                v.remove(pos);
                            }
                        }),
                        Some(pos.saturating_sub(1)),
                    );
                }
            });
            caja.append(&quitar);
            fila.set_child(Some(&caja));
            fila.update_property(&[gtk::accessible::Property::Label(&nombre)]);
            fila.set_tooltip_text(Some("Alt+↑ / Alt+↓ para mover"));
            let teclas = gtk::EventControllerKey::new();
            let debil = Rc::downgrade(&self.0);
            teclas.connect_key_pressed(move |_, k, _, mods| {
                use gtk::gdk::{Key, ModifierType};
                if !mods.contains(ModifierType::ALT_MASK) {
                    return glib::Propagation::Proceed;
                }
                let delta: isize = match k {
                    Key::Up | Key::KP_Up => -1,
                    Key::Down | Key::KP_Down => 1,
                    _ => return glib::Propagation::Proceed,
                };
                let destino = pos as isize + delta;
                if destino < 0 || destino as usize >= total {
                    return glib::Propagation::Stop;
                }
                if let Some(i) = debil.upgrade() {
                    Medios(i).mover_entrada(pos, destino as usize);
                }
                glib::Propagation::Stop
            });
            fila.add_controller(teclas);
            if let Some(n) = e.obra {
                fila.set_activatable(true);
                let debil = Rc::downgrade(&self.0);
                fila.connect_activate(move |_| {
                    if let Some(i) = debil.upgrade() {
                        let m = Medios(i);
                        m.mostrar_vista("coleccion");
                        m.abrir_ficha(n);
                    }
                });
            }
            l.entradas.append(&fila);
        }
        if let Some(p) = l.foco.take()
            && let Some(f) = l.entradas.row_at_index(p as i32)
        {
            f.grab_focus();
        }
    }

    /// Cambia de lugar dos entradas de la lista elegida (`Alt+↑`/`Alt+↓`); el foco sigue a la
    /// entrada movida.
    pub(super) fn mover_entrada(&self, pos: usize, d: usize) {
        self.operar_lista(
            Box::new(move |v| {
                if pos < v.len() && d < v.len() {
                    v.swap(pos, d);
                }
            }),
            Some(d),
        );
    }

    /// Aplica una operación a las entradas de la lista elegida y la reescribe.
    fn operar_lista(&self, op: Operacion, foco: Option<usize>) {
        let Some((k, col)) = self.lista_elegida() else {
            return;
        };
        self.0.listas.foco.set(foco);
        self.escribir_lista(&col.listas[k], op);
    }

    fn escribir_lista(&self, lista: &Lista, op: Operacion) {
        let Some(vault) = self.0.anfitrion.boveda() else {
            return;
        };
        if vault.zone(&lista.ruta) == orbital_vault::Zone::Raw {
            self.0
                .anfitrion
                .aviso("Las notas de raw/ son de solo lectura");
            return;
        }
        let (ruta, titulo, numerada) = (lista.ruta.clone(), lista.titulo.clone(), lista.numerada);
        let this = self.clone();
        glib::spawn_future_local(async move {
            let r = ruta.clone();
            let res = gio::spawn_blocking(move || -> Result<(), String> {
                let nota = vault.read_note(&r).map_err(|e| e.to_string())?;
                let l = Lista::analizar(r.clone(), &titulo, numerada, &nota.source);
                let mut entradas = l.entradas.clone();
                op(&mut entradas);
                let nuevo = l.reescribir(&nota.source, &entradas, numerada);
                if nuevo != nota.source {
                    let ctx = crate::write_ctx::now(Some(vault.config()));
                    vault
                        .save_note(&nota, &nuevo, &ctx)
                        .map_err(|e| e.to_string())?;
                }
                Ok(())
            })
            .await
            .unwrap_or_else(|_| Err("No se pudo guardar la lista".to_owned()));
            match res {
                Ok(()) => this.0.anfitrion.escrito(&ruta),
                Err(e) => this
                    .0
                    .anfitrion
                    .aviso(&format!("No se pudo guardar la lista: {e}")),
            }
        });
    }

    /// «Agregar a una lista…»: un menú con las listas (y una nueva) junto a la obra.
    pub(super) fn elegir_lista_para(&self, n: u32) {
        let col = self.0.coleccion.borrow().clone();
        let Some(o) = col.obras.get(n as usize) else {
            return;
        };
        let destino = destino_de(o);
        let caja = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(6)
            .margin_top(8)
            .margin_bottom(8)
            .margin_start(8)
            .margin_end(8)
            .width_request(280)
            .build();
        caja.append(
            &gtk::Label::builder()
                .label(format!("Agregar «{}» a…", o.titulo))
                .xalign(0.0)
                .wrap(true)
                .css_classes(["heading"])
                .build(),
        );
        let lb = gtk::ListBox::builder().css_classes(["boxed-list"]).build();
        lb.update_property(&[gtk::accessible::Property::Label("Listas")]);
        let pop = gtk::Popover::new();
        for lista in &col.listas {
            let ya = lista.entradas.iter().any(|e| e.obra == Some(n));
            let fila = adw::ActionRow::builder()
                .title(&*lista.titulo)
                .activatable(!ya)
                .sensitive(!ya)
                .build();
            if ya {
                fila.set_subtitle("Ya está en esta lista");
            }
            let debil = Rc::downgrade(&self.0);
            let l = lista.clone();
            let d = destino.clone();
            let p = pop.downgrade();
            fila.connect_activated(move |_| {
                if let Some(i) = debil.upgrade() {
                    let d = d.clone();
                    Medios(i).escribir_lista(
                        &l,
                        Box::new(move |v| v.push(EntradaLista::nueva(&d, None))),
                    );
                }
                if let Some(p) = p.upgrade() {
                    p.popdown();
                }
            });
            lb.append(&fila);
        }
        if !col.listas.is_empty() {
            caja.append(
                &gtk::ScrolledWindow::builder()
                    .child(&lb)
                    .propagate_natural_height(true)
                    .max_content_height(320)
                    .hscrollbar_policy(gtk::PolicyType::Never)
                    .build(),
            );
        }
        let nueva = gtk::MenuButton::builder()
            .label("Lista nueva…")
            .popover(&self.popover_lista_nueva(Some(n)))
            .build();
        caja.append(&nueva);
        pop.set_child(Some(&caja));
        // Junto a la ficha si está abierta; si no, sobre la colección.
        let ancla: gtk::Widget = if self.0.split.shows_sidebar() {
            self.0.ficha.widget.clone().upcast()
        } else {
            self.0.forma.clone().upcast()
        };
        pop.set_parent(&ancla);
        pop.connect_closed(|p| {
            let p = p.clone();
            glib::idle_add_local_once(move || p.unparent());
        });
        pop.popup();
    }
}

/// Para las pruebas GTK (082).
#[cfg(test)]
impl Medios {
    /// Elige la lista de esa nota y la muestra.
    pub fn prueba_elegir_lista(&self, ruta: &str) {
        *self.0.listas.elegida.borrow_mut() = RelPath::new(ruta).ok();
        self.mostrar_vista("listas");
        self.rearmar_listas();
    }

    /// Mueve una entrada de la lista elegida, como `Alt+↓` en la fila `pos`.
    pub fn prueba_mover(&self, pos: usize, d: usize) {
        self.mover_entrada(pos, d);
    }

    /// Si todas las entradas de la lista elegida encuentran su obra.
    pub fn lista_sin_faltantes(&self) -> bool {
        self.lista_elegida()
            .is_some_and(|(k, col)| col.listas[k].entradas.iter().all(|e| e.obra.is_some()))
    }

    /// Cuántas listas hay y cuántas filas muestra la lista elegida.
    pub fn prueba_listas(&self) -> (usize, i32) {
        let mut filas = 0;
        while self.0.listas.entradas.row_at_index(filas).is_some() {
            filas += 1;
        }
        (self.0.coleccion.borrow().listas.len(), filas)
    }
}
