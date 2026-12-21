//! La ficha de una obra (contrato de interfaz §3, «Ficha»): la barra lateral derecha de Medios.
//!
//! Estrellas, «me gusta», estado y registros se guardan al momento; los campos de texto al salir
//! del campo o con Intro; la reseña (el cuerpo de la nota) con la demora del autoguardado.
//!
//! En modo «nueva» se elige primero el tipo y se completan los datos básicos; «Guardar» crea la
//! nota y la ficha sigue abierta sobre la obra recién creada para el resto de los campos.

use std::time::Duration;

use orbital_garden::escribir::ObraNueva;
use orbital_garden::{Estado, Fecha, Medio, Obra, Propios};

use super::*;

/// Demora del guardado de la reseña (la del autoguardado del editor).
const DEMORA_RESENA: Duration = Duration::from_secs(2);

/// Los widgets de la ficha.
pub struct Ficha {
    pub widget: gtk::Box,
    titulo: gtk::Label,
    detalle: gtk::Label,
    portada: gtk::Picture,
    portada_vacia: gtk::Label,
    portada_marco: gtk::Stack,
    estrellas: estrellas::Estrellas,
    me_gusta: gtk::ToggleButton,
    estado: gtk::DropDown,
    registrar: gtk::Button,
    tipo: gtk::DropDown,
    tipo_fila: gtk::Box,
    acciones_nueva: gtk::Box,
    guardar: gtk::Button,
    cancelar: gtk::Button,
    cerrar: gtk::Button,
    elegir_portada: gtk::Button,
    quitar_portada: gtk::Button,
    abrir_nota: gtk::Button,
    aviso: gtk::Label,
    grupos: gtk::Box,
    resena: gtk::TextView,
    resena_grupo: gtk::Box,
    resena_aviso: gtk::Label,
    /// La obra que se muestra (por ruta: los índices cambian al rearmar la colección).
    actual: RefCell<Option<RelPath>>,
    /// El borrador de una obra nueva.
    borrador: RefCell<Option<ObraNueva>>,
    /// Mientras se ponen los valores, los controles no escriben.
    poniendo: Cell<bool>,
    /// El texto de la nota al leer la reseña (para no pisar cambios hechos en otro lado).
    resena_cargada: RefCell<Option<String>>,
    resena_pendiente: RefCell<Option<glib::SourceId>>,
    scroll: gtk::ScrolledWindow,
}

fn etiqueta_estado(e: Option<Estado>, medio: &Medio) -> String {
    e.map_or_else(|| "Sin estado".to_owned(), |e| e.nombre(medio))
}

impl Ficha {
    pub fn new() -> Ficha {
        let caja = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(10)
            .margin_top(14)
            .margin_bottom(18)
            .margin_start(16)
            .margin_end(16)
            .build();
        let arriba = gtk::Box::builder().spacing(6).build();
        let encabezado = gtk::Label::builder()
            .label("Ficha")
            .xalign(0.0)
            .hexpand(true)
            .css_classes(["orbital-right-heading"])
            .build();
        arriba.append(&encabezado);
        let abrir_nota = gtk::Button::builder()
            .label("Abrir la nota")
            .css_classes(["flat"])
            .build();
        arriba.append(&abrir_nota);
        let cerrar = crate::iconos::boton("cerrar", "Cerrar la ficha");
        arriba.append(&cerrar);
        caja.append(&arriba);

        // Tipo (solo en una obra nueva).
        let tipo_fila = gtk::Box::builder().spacing(8).build();
        let tipo_lbl = gtk::Label::new(Some("Tipo"));
        let nombres: Vec<String> = Medio::TODOS
            .iter()
            .map(|m| {
                let mut s = m.nombre().to_owned();
                if let Some(c) = s.get_mut(0..1) {
                    c.make_ascii_uppercase();
                }
                s
            })
            .collect();
        let refs: Vec<&str> = nombres.iter().map(String::as_str).collect();
        let tipo = gtk::DropDown::from_strings(&refs);
        tipo.update_property(&[gtk::accessible::Property::Label("Tipo de obra")]);
        tipo_fila.append(&tipo_lbl);
        tipo_fila.append(&tipo);
        caja.append(&tipo_fila);

        // Portada.
        let portada = gtk::Picture::builder()
            .content_fit(gtk::ContentFit::Cover)
            .can_shrink(true)
            .build();
        portada.set_size_request(200, 300);
        let portada_vacia = gtk::Label::builder()
            .css_classes(["orbital-garden-ficha-titulo"])
            .wrap(true)
            .justify(gtk::Justification::Center)
            .build();
        let portada_marco = gtk::Stack::builder()
            .halign(gtk::Align::Center)
            .width_request(200)
            .height_request(300)
            .build();
        portada_marco.add_named(&portada, Some("imagen"));
        portada_marco.add_named(&portada_vacia, Some("vacia"));
        portada_marco.set_overflow(gtk::Overflow::Hidden);
        portada_marco.add_css_class("card");
        caja.append(&portada_marco);
        let botones_portada = gtk::Box::builder()
            .spacing(6)
            .halign(gtk::Align::Center)
            .build();
        let elegir_portada = gtk::Button::with_label("Elegir portada…");
        let quitar_portada = gtk::Button::builder()
            .label("Quitar portada")
            .css_classes(["flat"])
            .build();
        botones_portada.append(&elegir_portada);
        botones_portada.append(&quitar_portada);
        caja.append(&botones_portada);

        let titulo = gtk::Label::builder()
            .xalign(0.0)
            .wrap(true)
            .selectable(true)
            .css_classes(["orbital-garden-ficha-titulo"])
            .build();
        let detalle = gtk::Label::builder()
            .xalign(0.0)
            .wrap(true)
            .css_classes(["dim-label"])
            .build();
        caja.append(&titulo);
        caja.append(&detalle);
        let aviso = gtk::Label::builder()
            .xalign(0.0)
            .wrap(true)
            .visible(false)
            .css_classes(["orbital-garden-aviso"])
            .build();
        caja.append(&aviso);

        let estrellas = estrellas::Estrellas::new(26);
        caja.append(&estrellas);
        let fila = gtk::Box::builder().spacing(8).build();
        let me_gusta = gtk::ToggleButton::builder()
            .child(&crate::iconos::Icono::new("corazon", 18))
            .tooltip_text("Me gusta (L)")
            .css_classes(["orbital-iconbtn"])
            .build();
        me_gusta.update_property(&[gtk::accessible::Property::Label("Me gusta")]);
        fila.append(&me_gusta);
        let estado = gtk::DropDown::from_strings(&["Sin estado"]);
        estado.update_property(&[gtk::accessible::Property::Label("Estado")]);
        estado.set_hexpand(true);
        fila.append(&estado);
        let registrar = gtk::Button::with_label("Registrar hoy");
        fila.append(&registrar);
        caja.append(&fila);

        let acciones_nueva = gtk::Box::builder()
            .spacing(8)
            .halign(gtk::Align::End)
            .build();
        let cancelar = gtk::Button::with_label("Cancelar");
        let guardar = gtk::Button::builder()
            .label("Guardar")
            .css_classes(["suggested-action"])
            .build();
        acciones_nueva.append(&cancelar);
        acciones_nueva.append(&guardar);

        let grupos = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(14)
            .build();
        caja.append(&grupos);
        caja.append(&acciones_nueva);

        let resena_grupo = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(6)
            .build();
        resena_grupo.append(
            &gtk::Label::builder()
                .label("RESEÑA")
                .xalign(0.0)
                .css_classes(["orbital-right-heading"])
                .build(),
        );
        let resena = gtk::TextView::builder()
            .wrap_mode(gtk::WrapMode::WordChar)
            .top_margin(8)
            .bottom_margin(8)
            .left_margin(8)
            .right_margin(8)
            .build();
        resena.update_property(&[gtk::accessible::Property::Label("Reseña")]);
        let resena_scroll = gtk::ScrolledWindow::builder()
            .child(&resena)
            .min_content_height(140)
            .hscrollbar_policy(gtk::PolicyType::Never)
            .css_classes(["card"])
            .build();
        resena_grupo.append(&resena_scroll);
        let resena_aviso = gtk::Label::builder()
            .xalign(0.0)
            .wrap(true)
            .visible(false)
            .css_classes(["dim-label"])
            .build();
        resena_grupo.append(&resena_aviso);
        caja.append(&resena_grupo);

        let scroll = gtk::ScrolledWindow::builder()
            .child(&caja)
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vexpand(true)
            .build();
        let widget = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .css_classes(["orbital-garden-ficha"])
            .build();
        widget.append(&scroll);
        widget.update_property(&[gtk::accessible::Property::Label("Ficha de la obra")]);
        widget.set_accessible_role(gtk::AccessibleRole::Region);

        Ficha {
            widget,
            titulo,
            detalle,
            portada,
            portada_vacia,
            portada_marco,
            estrellas,
            me_gusta,
            estado,
            registrar,
            tipo,
            tipo_fila,
            acciones_nueva,
            guardar,
            cancelar,
            cerrar,
            elegir_portada,
            quitar_portada,
            abrir_nota,
            aviso,
            grupos,
            resena,
            resena_grupo,
            resena_aviso,
            actual: RefCell::new(None),
            borrador: RefCell::new(None),
            poniendo: Cell::new(false),
            resena_cargada: RefCell::new(None),
            resena_pendiente: RefCell::new(None),
            scroll,
        }
    }

    /// Está mostrando una obra nueva sin guardar.
    pub fn es_nueva(&self) -> bool {
        self.borrador.borrow().is_some()
    }

    fn poner_estados(&self, medio: &Medio, actual: Option<Estado>) {
        let mut textos = vec![etiqueta_estado(None, medio)];
        textos.extend(Estado::TODOS.iter().map(|e| e.nombre(medio)));
        let refs: Vec<&str> = textos.iter().map(String::as_str).collect();
        self.estado.set_model(Some(&gtk::StringList::new(&refs)));
        let i = actual.and_then(|e| Estado::TODOS.iter().position(|x| *x == e));
        self.estado.set_selected(i.map_or(0, |i| i as u32 + 1));
    }

    fn vaciar_grupos(&self) {
        while let Some(h) = self.grupos.first_child() {
            self.grupos.remove(&h);
        }
    }
}

/// Un grupo de filas con título, como los de Preferencias.
fn grupo(titulo: &str) -> adw::PreferencesGroup {
    adw::PreferencesGroup::builder().title(titulo).build()
}

fn unir(v: &[Box<str>]) -> String {
    v.iter().map(|s| &**s).collect::<Vec<_>>().join(", ")
}

fn separar(t: &str) -> Vec<String> {
    t.split(',')
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .collect()
}

fn num<T: ToString>(v: Option<T>) -> String {
    v.map(|x| x.to_string()).unwrap_or_default()
}

/// Un cuerpo «simple» se puede editar como reseña sin perder nada: texto corrido, sin
/// encabezados, bloques, tablas, HTML ni incrustaciones.
pub fn cuerpo_simple(cuerpo: &str) -> bool {
    cuerpo.lines().all(|l| {
        let t = l.trim_start();
        !(t.starts_with('#')
            || t.starts_with("```")
            || t.starts_with("~~~")
            || t.starts_with('|')
            || t.starts_with('<')
            || t.starts_with("![[")
            || t.starts_with("$$")
            || t.starts_with("- [")
            || t.starts_with('>'))
    })
}

impl Medios {
    /// Conecta los controles fijos de la ficha.
    pub(super) fn conectar_ficha(&self) {
        let f = &self.0.ficha;
        let debil = Rc::downgrade(&self.0);
        let con = move |g: &dyn Fn(&Medios)| {
            if let Some(i) = debil.upgrade()
                && !i.ficha.poniendo.get()
            {
                g(&Medios(i));
            }
        };
        let con = Rc::new(con);
        {
            let con = con.clone();
            f.estrellas.connect_cambio(move |p| {
                con(&|m| m.cambio_de_ficha(Campo::Puntuacion(p)));
            });
        }
        {
            let con = con.clone();
            f.me_gusta.connect_toggled(move |b| {
                let on = b.is_active();
                con(&|m| m.cambio_de_ficha(Campo::MeGusta(on)));
            });
        }
        {
            let con = con.clone();
            f.estado.connect_selected_notify(move |d| {
                let e = (d.selected() as usize)
                    .checked_sub(1)
                    .and_then(|i| Estado::TODOS.get(i).copied());
                con(&|m| m.cambio_de_ficha(Campo::Estado(e)));
            });
        }
        {
            let con = con.clone();
            f.registrar.connect_clicked(move |_| {
                con(&|m| {
                    let Some(r) = m.0.ficha.actual.borrow().clone() else {
                        return;
                    };
                    let n = m.0.coleccion.borrow().indice_de(&r);
                    if let Some(n) = n {
                        m.registrar_hoy(n);
                    }
                });
            });
        }
        {
            let con = con.clone();
            f.tipo.connect_selected_notify(move |d| {
                let medio = Medio::TODOS
                    .get(d.selected() as usize)
                    .cloned()
                    .unwrap_or(Medio::Pelicula);
                con(&|m| {
                    let b = m.0.ficha.borrador.borrow_mut().as_mut().map(|b| {
                        b.medio = medio.clone();
                        b.propios = orbital_garden::escribir::propios_vacios(&medio);
                        b.estado
                    });
                    if let Some(e) = b {
                        m.0.ficha.poniendo.set(true);
                        m.0.ficha.poner_estados(&medio, e);
                        m.0.ficha.poniendo.set(false);
                        m.poner_grupos_nueva();
                    }
                });
            });
        }
        {
            let con = con.clone();
            f.cerrar
                .connect_clicked(move |_| con(&|m| m.cerrar_ficha()));
        }
        {
            let con = con.clone();
            f.cancelar
                .connect_clicked(move |_| con(&|m| m.cerrar_ficha()));
        }
        {
            let con = con.clone();
            f.guardar
                .connect_clicked(move |_| con(&|m| m.guardar_nueva()));
        }
        {
            let con = con.clone();
            f.abrir_nota.connect_clicked(move |_| {
                con(&|m| {
                    let r = m.0.ficha.actual.borrow().clone();
                    if let Some(r) = r {
                        m.0.anfitrion.abrir_nota(&r);
                    }
                });
            });
        }
        {
            let con = con.clone();
            f.elegir_portada
                .connect_clicked(move |_| con(&|m| m.elegir_portada()));
        }
        {
            let con = con.clone();
            f.quitar_portada.connect_clicked(move |_| {
                con(&|m| {
                    if let Some(b) = m.0.ficha.borrador.borrow_mut().as_mut() {
                        b.portada = None;
                    }
                    m.cambio_de_ficha(Campo::Portada(None));
                    m.0.ficha.portada_marco.set_visible_child_name("vacia");
                });
            });
        }
        // Escape cierra la ficha.
        let teclas = gtk::EventControllerKey::new();
        let debil = Rc::downgrade(&self.0);
        teclas.connect_key_pressed(move |_, k, _, _| {
            if k == gtk::gdk::Key::Escape
                && let Some(i) = debil.upgrade()
            {
                Medios(i).cerrar_ficha();
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        f.widget.add_controller(teclas);
        // Reseña: autoguardado con demora.
        let debil = Rc::downgrade(&self.0);
        f.resena.buffer().connect_changed(move |_| {
            let Some(i) = debil.upgrade() else { return };
            if i.ficha.poniendo.get() || i.ficha.es_nueva() {
                return;
            }
            if let Some(id) = i.ficha.resena_pendiente.borrow_mut().take() {
                id.remove();
            }
            let d = Rc::downgrade(&i);
            let id = glib::timeout_add_local_once(DEMORA_RESENA, move || {
                if let Some(i) = d.upgrade() {
                    i.ficha.resena_pendiente.borrow_mut().take();
                    Medios(i).guardar_resena();
                }
            });
            *i.ficha.resena_pendiente.borrow_mut() = Some(id);
        });
    }

    /// Un cambio hecho en la ficha: en una obra nueva va al borrador; si no, a la nota.
    fn cambio_de_ficha(&self, campo: Campo) {
        if let Some(b) = self.0.ficha.borrador.borrow_mut().as_mut() {
            match campo {
                Campo::Titulo(t) => b.titulo = t,
                Campo::TituloOriginal(t) => b.titulo_original = t,
                Campo::Anio(a) => b.anio = a,
                Campo::Creador(c) => b.creador = c,
                Campo::Generos(g) => b.generos = g,
                Campo::Estado(e) => b.estado = e,
                Campo::Puntuacion(p) => b.puntuacion = p,
                Campo::MeGusta(m) => b.me_gusta = m,
                Campo::Progreso(p) => b.progreso = p,
                _ => {}
            }
            return;
        }
        let r = self.0.ficha.actual.borrow().clone();
        if let Some(r) = r {
            if self
                .0
                .coleccion
                .borrow()
                .indice_de(&r)
                .is_some_and(|n| self.0.coleccion.borrow().obras[n as usize].solo_lectura())
            {
                self.0
                    .anfitrion
                    .aviso("Las notas de raw/ son de solo lectura");
                return;
            }
            self.escribir_campo(r, campo);
        }
    }

    /// Abre la ficha de la obra `n` de la colección.
    pub(super) fn abrir_ficha(&self, n: u32) {
        let ruta = self.0.coleccion.borrow().obras[n as usize].ruta.clone();
        let misma = self.0.ficha.actual.borrow().as_ref() == Some(&ruta);
        if !misma {
            self.guardar_resena_ya();
            *self.0.ficha.borrador.borrow_mut() = None;
            *self.0.ficha.actual.borrow_mut() = Some(ruta);
            self.0.ficha.scroll.vadjustment().set_value(0.0);
            self.poner_ficha(true);
        }
        self.0.split.set_show_sidebar(true);
        let f = &self.0.ficha;
        glib::idle_add_local_once({
            let e = f.estrellas.clone();
            move || {
                e.grab_focus();
            }
        });
    }

    /// Vuelve a poner la ficha abierta con los datos nuevos (tras rearmar la colección).
    pub(super) fn mostrar_ficha_actual(&self) {
        if !self.0.split.shows_sidebar() || self.0.ficha.es_nueva() {
            return;
        }
        let r = self.0.ficha.actual.borrow().clone();
        match r.and_then(|r| self.0.coleccion.borrow().indice_de(&r)) {
            Some(_) => self.poner_ficha(false),
            // La obra ya no está (se borró o dejó de ser obra).
            None => self.cerrar_ficha(),
        }
    }

    fn cerrar_ficha(&self) {
        self.guardar_resena_ya();
        let i = &self.0;
        i.split.set_show_sidebar(false);
        *i.ficha.borrador.borrow_mut() = None;
        *i.ficha.actual.borrow_mut() = None;
        // El foco vuelve a la colección.
        if i.barra.forma_lista.is_active() {
            i.lista.grab_focus();
        } else {
            i.grilla.grab_focus();
        }
    }

    /// Pone en la ficha la obra actual. `leer_resena`: además lee el cuerpo de la nota.
    fn poner_ficha(&self, leer_resena: bool) {
        let col = self.0.coleccion.borrow().clone();
        let Some(n) = self
            .0
            .ficha
            .actual
            .borrow()
            .as_ref()
            .and_then(|r| col.indice_de(r))
        else {
            return;
        };
        let o = &col.obras[n as usize];
        let f = &self.0.ficha;
        f.poniendo.set(true);
        f.tipo_fila.set_visible(false);
        f.acciones_nueva.set_visible(false);
        f.abrir_nota.set_visible(true);
        f.registrar.set_visible(true);
        f.resena_grupo.set_visible(true);
        f.registrar.set_label(o.medio.verbo_registro());
        f.titulo.set_label(&o.titulo);
        let mut detalle = Vec::new();
        if let Some(a) = o.anio {
            detalle.push(a.to_string());
        }
        detalle.push(o.medio.nombre().to_owned());
        if !o.creador.is_empty() {
            detalle.push(unir(&o.creador));
        }
        f.detalle.set_label(&detalle.join(" · "));
        let mut avisos = Vec::new();
        if let Some(p) = &o.puntuacion_invalida {
            avisos.push(format!(
                "La puntuación «{p}» no es válida: se conserva hasta que la cambies."
            ));
        }
        if o.portada.is_none() && o.portada_escrita.is_some() {
            avisos.push("No se encuentra la portada indicada en la nota.".to_owned());
        }
        if o.solo_lectura() {
            avisos.push("Nota de raw/: solo lectura.".to_owned());
        }
        f.aviso.set_label(&avisos.join("\n"));
        f.aviso.set_visible(!avisos.is_empty());
        f.estrellas.set_valor(o.puntuacion);
        f.me_gusta.set_active(o.me_gusta);
        f.poner_estados(&o.medio, o.estado);
        self.poner_portada(o.portada.as_ref(), &o.iniciales());
        f.quitar_portada.set_sensitive(o.portada_escrita.is_some());
        f.vaciar_grupos();
        self.grupos_de_obra(n, o);
        f.poniendo.set(false);
        if leer_resena {
            self.leer_resena(o.ruta.clone());
        }
    }

    fn poner_portada(&self, portada: Option<&RelPath>, iniciales: &str) {
        let f = &self.0.ficha;
        f.portada_vacia.set_label(iniciales);
        let Some((p, raiz)) = portada.zip(self.raiz_boveda()) else {
            f.portada_marco.set_visible_child_name("vacia");
            return;
        };
        f.portada_marco.set_visible_child_name("vacia");
        let ruta = p.to_path(&raiz);
        // Una portada «solo en Drive» sin copia: la ficha (no la grilla) la pide, y se vuelve a
        // poner al llegar si la ficha sigue en esa obra.
        let debil = Rc::downgrade(&self.0);
        let (rel, iniciales2) = (p.clone(), iniciales.to_owned());
        let pedida = crate::drive_remoto::traer(&ruta, move || {
            let Some(i) = debil.upgrade() else { return };
            let m = Medios(i);
            let sigue = m.0.ficha.actual.borrow().as_ref().is_some_and(|a| {
                let col = m.0.coleccion.borrow();
                col.indice_de(a)
                    .and_then(|n| col.obras[n as usize].portada.as_ref())
                    == Some(&rel)
            });
            if sigue {
                if let Some(raiz) = m.raiz_boveda() {
                    crate::imagenes::invalidar(&rel.to_path(&raiz));
                }
                m.poner_portada(Some(&rel), &iniciales2);
            }
        });
        if pedida {
            return;
        }
        let escala = f.widget.scale_factor().max(1);
        let pic = f.portada.clone();
        let marco = f.portada_marco.clone();
        crate::imagenes::pedir_con(
            &ruta,
            200 * escala,
            300 * escala,
            crate::imagenes::Ajuste::Cubrir,
            move |t| {
                if let Some(t) = t {
                    pic.set_paintable(Some(&t));
                    marco.set_visible_child_name("imagen");
                }
            },
        );
    }

    /// Una fila de texto que guarda al salir o con Intro.
    fn fila_texto(
        &self,
        g: &adw::PreferencesGroup,
        titulo: &str,
        valor: &str,
        campo: impl Fn(String) -> Option<Campo> + 'static,
    ) -> adw::EntryRow {
        self.fila_texto_con(g, titulo, valor, Rc::new(campo))
    }

    /// [`Medios::fila_texto`] sin genéricos: una sola copia del armado de la fila para las
    /// veinte que hay (con un cierre distinto cada una, se copiaba entero en cada lugar).
    #[inline(never)]
    fn fila_texto_con(
        &self,
        g: &adw::PreferencesGroup,
        titulo: &str,
        valor: &str,
        campo: Rc<dyn Fn(String) -> Option<Campo>>,
    ) -> adw::EntryRow {
        let fila = adw::EntryRow::builder()
            .title(titulo)
            .text(valor)
            .show_apply_button(true)
            .build();
        let ultimo = Rc::new(RefCell::new(valor.to_owned()));
        let debil = Rc::downgrade(&self.0);
        let guardar = Rc::new(move |f: &adw::EntryRow| {
            let t = f.text().to_string();
            if *ultimo.borrow() == t {
                return;
            }
            let Some(c) = campo(t.clone()) else {
                f.add_css_class("error");
                return;
            };
            f.remove_css_class("error");
            *ultimo.borrow_mut() = t;
            if let Some(i) = debil.upgrade() {
                Medios(i).cambio_de_ficha(c);
            }
        });
        {
            let guardar = guardar.clone();
            fila.connect_apply(move |f| guardar(f));
        }
        // En una obra nueva el borrador sigue cada cambio (no se escribe nada al disco): así
        // «Guardar» no depende de que el campo haya perdido el foco.
        {
            let guardar = guardar.clone();
            let debil = Rc::downgrade(&self.0);
            fila.connect_changed(move |f| {
                if debil.upgrade().is_some_and(|i| i.ficha.es_nueva()) {
                    guardar(f);
                }
            });
        }
        let foco = gtk::EventControllerFocus::new();
        let f2 = fila.downgrade();
        foco.connect_leave(move |_| {
            if let Some(f) = f2.upgrade() {
                guardar(&f);
            }
        });
        fila.add_controller(foco);
        g.add(&fila);
        fila
    }

    #[inline(never)]
    fn fila_interruptor(
        &self,
        g: &adw::PreferencesGroup,
        titulo: &str,
        valor: bool,
        campo: fn(bool) -> Campo,
    ) {
        let fila = adw::SwitchRow::builder()
            .title(titulo)
            .active(valor)
            .build();
        let debil = Rc::downgrade(&self.0);
        fila.connect_active_notify(move |f| {
            if let Some(i) = debil.upgrade() {
                Medios(i).cambio_de_ficha(campo(f.is_active()));
            }
        });
        g.add(&fila);
    }

    /// Los datos comunes (también en una obra nueva).
    #[allow(clippy::too_many_arguments)] // Los seis campos comunes, de una obra o del borrador.
    fn grupo_comun(
        &self,
        titulo: &str,
        original: &str,
        anio: Option<u16>,
        creador: &str,
        generos: &str,
        progreso: &str,
        medio: &Medio,
    ) -> adw::PreferencesGroup {
        let g = grupo("Datos");
        self.fila_texto(&g, "Título", titulo, |t| {
            (!t.trim().is_empty()).then_some(Campo::Titulo(t))
        });
        self.fila_texto(&g, "Título original", original, |t| {
            Some(Campo::TituloOriginal(Some(t)))
        });
        self.fila_texto(&g, "Año", &num(anio), |t| {
            let t = t.trim();
            if t.is_empty() {
                return Some(Campo::Anio(None));
            }
            t.parse::<u16>()
                .ok()
                .filter(|a| (1000..=2999).contains(a))
                .map(|a| Campo::Anio(Some(a)))
        });
        self.fila_texto(&g, medio.etiqueta_creador(), creador, |t| {
            Some(Campo::Creador(separar(&t)))
        });
        self.fila_texto(&g, "Géneros (separados por coma)", generos, |t| {
            Some(Campo::Generos(separar(&t)))
        });
        self.fila_texto(&g, "Progreso", progreso, |t| Some(Campo::Progreso(Some(t))));
        g
    }

    /// Los grupos de una obra guardada.
    fn grupos_de_obra(&self, n: u32, o: &Obra) {
        let f = &self.0.ficha;
        let g = self.grupo_comun(
            &o.titulo,
            o.titulo_original.as_deref().unwrap_or(""),
            o.anio,
            &unir(&o.creador),
            &unir(&o.generos),
            o.progreso.as_deref().unwrap_or(""),
            &o.medio,
        );
        f.grupos.append(&g);
        if let Some(g) = self.grupo_propio(&o.propios) {
            f.grupos.append(&g);
        }
        // Registros.
        let g = grupo("Registros");
        if o.registros.is_empty() {
            g.add(
                &adw::ActionRow::builder()
                    .title("Todavía sin registros")
                    .css_classes(["dim-label"])
                    .build(),
            );
        }
        for fecha in &o.registros {
            let fila = adw::ActionRow::builder().title(fecha.larga()).build();
            let quitar = crate::iconos::boton("cerrar", "Quitar el registro");
            quitar.update_property(&[gtk::accessible::Property::Label(&format!(
                "Quitar el registro del {}",
                fecha.larga()
            ))]);
            quitar.set_valign(gtk::Align::Center);
            let debil = Rc::downgrade(&self.0);
            let fe = *fecha;
            quitar.connect_clicked(move |_| {
                if let Some(i) = debil.upgrade() {
                    Medios(i).quitar_registro(n, fe);
                }
            });
            fila.add_suffix(&quitar);
            g.add(&fila);
        }
        let otra = adw::EntryRow::builder()
            .title("Agregar fecha (AAAA-MM-DD)")
            .show_apply_button(true)
            .build();
        let debil = Rc::downgrade(&self.0);
        otra.connect_apply(move |e| {
            let Some(i) = debil.upgrade() else { return };
            match Fecha::leer(e.text().trim()) {
                Some(fe) => {
                    e.remove_css_class("error");
                    e.set_text("");
                    Medios(i).registrar_fecha(n, fe);
                }
                None => e.add_css_class("error"),
            }
        });
        g.add(&otra);
        f.grupos.append(&g);
        // Listas.
        let col = self.0.coleccion.borrow().clone();
        let g = grupo("Listas");
        for k in col.listas_de(n) {
            let l = &col.listas[k];
            g.add(&adw::ActionRow::builder().title(&*l.titulo).build());
        }
        let agregar = gtk::Button::builder()
            .label("Agregar a una lista…")
            .css_classes(["flat"])
            .halign(gtk::Align::Start)
            .build();
        let debil = Rc::downgrade(&self.0);
        agregar.connect_clicked(move |_| {
            if let Some(i) = debil.upgrade() {
                Medios(i).elegir_lista_para(n);
            }
        });
        g.add(&agregar);
        f.grupos.append(&g);
        // Identificadores externos.
        let g = grupo("Identificadores externos");
        let ids = &o.ids;
        for (titulo, clave, v) in [
            ("TMDb", "id-tmdb", &ids.tmdb),
            ("IGDB", "id-igdb", &ids.igdb),
            ("MusicBrainz", "id-musicbrainz", &ids.musicbrainz),
            ("Open Library", "id-openlibrary", &ids.openlibrary),
            ("ISBN", "isbn", &ids.isbn),
        ] {
            self.fila_texto(&g, titulo, v.as_deref().unwrap_or(""), move |t| {
                Some(Campo::Texto(clave, Some(t)))
            });
        }
        f.grupos.append(&g);
    }

    fn grupo_propio(&self, p: &Propios) -> Option<adw::PreferencesGroup> {
        let g = grupo("Del tipo");
        let n = |titulo: &str, clave: &'static str, v: String| {
            self.fila_texto(&g, titulo, &v, move |t| Some(Campo::Numero(clave, Some(t))));
        };
        match p {
            Propios::Pelicula { duracion_min } => {
                n("Duración (minutos)", "duracion", num(*duracion_min))
            }
            Propios::Serie {
                temporadas,
                episodios,
                en_emision,
            } => {
                n("Temporadas", "temporadas", num(*temporadas));
                n("Episodios", "episodios", num(*episodios));
                self.fila_interruptor(&g, "En emisión", *en_emision, |b| {
                    Campo::Booleano("en-emision", b)
                });
            }
            Propios::Cancion { album, duracion } => {
                self.fila_texto(&g, "Álbum", album.as_deref().unwrap_or(""), |t| {
                    Some(Campo::Texto("album", Some(t)))
                });
                self.fila_texto(
                    &g,
                    "Duración (m:ss)",
                    duracion.as_deref().unwrap_or(""),
                    |t| Some(Campo::Texto("duracion", Some(t))),
                );
            }
            Propios::Videojuego { plataformas, horas } => {
                self.fila_texto(&g, "Plataformas", &unir(plataformas), |t| {
                    Some(Campo::Lista("plataformas", separar(&t)))
                });
                n(
                    "Horas jugadas",
                    "horas",
                    horas
                        .map(orbital_garden::escribir::texto_horas)
                        .unwrap_or_default(),
                );
            }
            Propios::Libro {
                paginas,
                editorial,
                fuente,
            } => {
                n("Páginas", "paginas", num(*paginas));
                self.fila_texto(&g, "Editorial", editorial.as_deref().unwrap_or(""), |t| {
                    Some(Campo::Texto("editorial", Some(t)))
                });
                self.fila_texto(
                    &g,
                    "Fuente bibliográfica",
                    fuente.as_deref().unwrap_or(""),
                    |t| Some(Campo::Texto("fuente", Some(t))),
                );
            }
            Propios::Ninguno => return None,
        }
        Some(g)
    }

    /// «Agregar obra»: la ficha en modo nueva.
    pub fn nueva_obra(&self) {
        self.guardar_resena_ya();
        let i = &self.0;
        i.vistas.set_visible_child_name("coleccion");
        let medio = i
            .consulta
            .borrow()
            .medio
            .clone()
            .filter(|m| !matches!(m, Medio::Otro(_)))
            .unwrap_or(Medio::Pelicula);
        let mut b = ObraNueva::vacia(medio.clone());
        b.agregada = Some(hoy());
        *i.ficha.borrador.borrow_mut() = Some(b);
        *i.ficha.actual.borrow_mut() = None;
        let f = &i.ficha;
        f.poniendo.set(true);
        f.tipo_fila.set_visible(true);
        f.tipo
            .set_selected(Medio::TODOS.iter().position(|m| *m == medio).unwrap_or(0) as u32);
        f.acciones_nueva.set_visible(true);
        f.abrir_nota.set_visible(false);
        f.registrar.set_visible(false);
        f.resena_grupo.set_visible(false);
        f.titulo.set_label("Obra nueva");
        f.detalle.set_label("Completá al menos el título.");
        f.aviso.set_visible(false);
        f.estrellas.set_valor(None);
        f.me_gusta.set_active(false);
        f.poner_estados(&medio, None);
        f.quitar_portada.set_sensitive(false);
        self.poner_portada(None, "");
        f.poniendo.set(false);
        self.poner_grupos_nueva();
        f.scroll.vadjustment().set_value(0.0);
        i.split.set_show_sidebar(true);
        let tipo = f.tipo.clone();
        glib::idle_add_local_once(move || {
            tipo.grab_focus();
        });
    }

    fn poner_grupos_nueva(&self) {
        let f = &self.0.ficha;
        let Some(b) = f.borrador.borrow().clone() else {
            return;
        };
        f.vaciar_grupos();
        let g = self.grupo_comun(
            &b.titulo,
            b.titulo_original.as_deref().unwrap_or(""),
            b.anio,
            &b.creador.join(", "),
            &b.generos.join(", "),
            b.progreso.as_deref().unwrap_or(""),
            &b.medio,
        );
        f.grupos.append(&g);
    }

    /// «Guardar» en una obra nueva: crea la nota en `<medios>/<tipo>/`.
    fn guardar_nueva(&self) {
        let i = &self.0;
        // El campo con foco todavía no guardó: se le saca el foco primero.
        i.ficha.guardar.grab_focus();
        let Some(b) = i.ficha.borrador.borrow().clone() else {
            return;
        };
        if b.titulo.trim().is_empty() {
            i.anfitrion.aviso("Falta el título");
            return;
        }
        let Some(vault) = i.anfitrion.boveda() else {
            return;
        };
        let this = self.clone();
        glib::spawn_future_local(async move {
            let res = gio::spawn_blocking(move || -> Result<RelPath, String> {
                let medios = vault.config().carpeta_medios().to_owned();
                let carpeta = orbital_garden::escribir::carpeta(&b.medio, &medios)
                    .ok_or("La carpeta de medios no es válida")?;
                let dir = carpeta.to_path(vault.root());
                let nombre = orbital_garden::escribir::nombre_archivo(&b, |n| {
                    dir.join(format!("{n}.md")).exists()
                });
                let rel = carpeta
                    .join(&format!("{nombre}.md"))
                    .map_err(|e| e.to_string())?;
                let texto = orbital_garden::escribir::texto_nota(&b, "", &medios);
                let ctx = crate::write_ctx::now(Some(vault.config()));
                orbital_vault::write::safe_write(vault.root(), &rel, texto.as_bytes(), None, &ctx)
                    .map_err(|e| e.to_string())?;
                Ok(rel)
            })
            .await
            .unwrap_or_else(|_| Err("No se pudo crear la obra".to_owned()));
            match res {
                Ok(rel) => {
                    *this.0.ficha.borrador.borrow_mut() = None;
                    // Sin obra actual: al elegirla, la ficha se vuelve a poner entera (con los
                    // controles de una obra, no los del borrador).
                    *this.0.ficha.actual.borrow_mut() = None;
                    this.0.split.set_show_sidebar(false);
                    this.0.anfitrion.escrito(&rel);
                    this.0.anfitrion.aviso("Obra agregada");
                    this.esperar_y_elegir(rel, 0);
                }
                Err(e) => this
                    .0
                    .anfitrion
                    .aviso(&format!("No se pudo crear la obra: {e}")),
            }
        });
    }

    /// Espera a que la obra recién creada esté en la colección y la elige.
    fn esperar_y_elegir(&self, rel: RelPath, intento: u32) {
        let this = self.clone();
        glib::timeout_add_local_once(Duration::from_millis(60), move || {
            this.refrescar();
            if this.0.coleccion.borrow().indice_de(&rel).is_some() {
                this.elegir_ruta(&rel);
            } else if intento < 50 {
                this.esperar_y_elegir(rel, intento + 1);
            }
        });
    }

    /// «Elegir portada…»: el selector, la copia reducida y el enlace en la nota.
    fn elegir_portada(&self) {
        self.portada_desde(None);
    }

    /// La copia reducida de `origen` (o de la imagen que se elija, si es `None`) como portada de
    /// la obra de la ficha, y el enlace en la nota.
    fn portada_desde(&self, origen: Option<std::path::PathBuf>) {
        let i = &self.0;
        let Some(vault) = i.anfitrion.boveda() else {
            return;
        };
        let (titulo, anio, anterior) = if let Some(b) = i.ficha.borrador.borrow().as_ref() {
            (b.titulo.clone(), b.anio, None)
        } else {
            let col = i.coleccion.borrow();
            let Some(n) = i
                .ficha
                .actual
                .borrow()
                .as_ref()
                .and_then(|r| col.indice_de(r))
            else {
                return;
            };
            let o = &col.obras[n as usize];
            (o.titulo.to_string(), o.anio, o.portada.clone())
        };
        let titulo = if titulo.trim().is_empty() {
            "portada".to_owned()
        } else {
            titulo
        };
        let ventana = i.anfitrion.ventana();
        let this = self.clone();
        glib::spawn_future_local(async move {
            let medios = vault.config().carpeta_medios().to_owned();
            let origen = match origen {
                Some(o) => o,
                None => match portada::elegir(&ventana).await {
                    Some(o) => o,
                    None => return,
                },
            };
            match portada::copiar_en_hilo(vault, origen, titulo, anio).await {
                Err(e) => this.0.anfitrion.aviso(&e),
                Ok(rel) => {
                    this.0.recientes.borrow_mut().push(rel.clone());
                    this.0.anfitrion.escrito(&rel);
                    let nueva = this.0.ficha.borrador.borrow_mut().as_mut().map(|b| {
                        b.portada = Some(rel.clone());
                    });
                    if nueva.is_none() {
                        let v = orbital_garden::escribir::enlace_portada(&rel, &medios);
                        this.cambio_de_ficha(Campo::Portada(Some(v)));
                        // La portada anterior de la carpeta de portadas va a la papelera
                        // (contrato §3); una imagen de otra carpeta queda donde estaba.
                        let portadas = orbital_garden::escribir::carpeta_portadas(&medios);
                        if let (Some(vieja), Some(p)) = (anterior, portadas)
                            && vieja != rel
                            && vieja.as_str().starts_with(&format!("{}/", p.as_str()))
                        {
                            this.0.anfitrion.papelera(vieja);
                        }
                    }
                    this.0.ficha.quitar_portada.set_sensitive(true);
                    this.poner_portada(Some(&rel), "");
                }
            }
        });
    }

    /// Lee el cuerpo de la nota para la reseña.
    fn leer_resena(&self, ruta: RelPath) {
        let Some(vault) = self.0.anfitrion.boveda() else {
            return;
        };
        let f = &self.0.ficha;
        f.poniendo.set(true);
        f.resena.buffer().set_text("");
        f.poniendo.set(false);
        f.resena.set_sensitive(false);
        *f.resena_cargada.borrow_mut() = None;
        let this = self.clone();
        glib::spawn_future_local(async move {
            let r = ruta.clone();
            let nota = gio::spawn_blocking(move || vault.read_note(&r).ok())
                .await
                .ok()
                .flatten();
            let f = &this.0.ficha;
            if f.actual.borrow().as_ref() != Some(&ruta) {
                return;
            }
            let Some(nota) = nota else { return };
            let cuerpo = &nota.source[orbital_garden::lista::inicio_cuerpo(&nota.source)..];
            let simple = cuerpo_simple(cuerpo) && !nota.read_only;
            f.poniendo.set(true);
            f.resena.buffer().set_text(cuerpo.trim());
            f.poniendo.set(false);
            f.resena.set_sensitive(simple);
            f.resena.set_editable(simple);
            f.resena_aviso.set_visible(!simple);
            f.resena_aviso.set_label(if nota.read_only {
                "Nota de solo lectura."
            } else {
                "La nota tiene más que una reseña (títulos, tablas o bloques): editala con «Abrir la nota»."
            });
            *f.resena_cargada.borrow_mut() = simple.then(|| nota.source.clone());
        });
    }

    /// Guarda la reseña pendiente ahora (al cambiar de obra o cerrar la ficha).
    fn guardar_resena_ya(&self) {
        let pendiente = self.0.ficha.resena_pendiente.borrow_mut().take();
        if let Some(id) = pendiente {
            id.remove();
            self.guardar_resena();
        }
    }

    fn guardar_resena(&self) {
        let f = &self.0.ficha;
        let (Some(ruta), Some(antes), Some(vault)) = (
            f.actual.borrow().clone(),
            f.resena_cargada.borrow().clone(),
            self.0.anfitrion.boveda(),
        ) else {
            return;
        };
        let b = f.resena.buffer();
        let texto = b.text(&b.start_iter(), &b.end_iter(), false).to_string();
        let this = self.clone();
        glib::spawn_future_local(async move {
            let r = ruta.clone();
            let res = gio::spawn_blocking(move || -> Result<Option<String>, String> {
                let nota = vault.read_note(&r).map_err(|e| e.to_string())?;
                if nota.source != antes {
                    // Cambió en otro lado mientras tanto: no se pisa.
                    return Ok(None);
                }
                let inicio = orbital_garden::lista::inicio_cuerpo(&nota.source);
                let mut nuevo = nota.source[..inicio].to_owned();
                let t = texto.trim();
                if !t.is_empty() {
                    nuevo.push_str(t);
                    nuevo.push('\n');
                }
                if nuevo == nota.source {
                    return Ok(Some(nuevo));
                }
                let ctx = crate::write_ctx::now(Some(vault.config()));
                vault
                    .save_note(&nota, &nuevo, &ctx)
                    .map_err(|e| e.to_string())?;
                Ok(Some(nuevo))
            })
            .await
            .unwrap_or_else(|_| Err("No se pudo guardar la reseña".to_owned()));
            match res {
                Ok(Some(nuevo)) => {
                    if this.0.ficha.actual.borrow().as_ref() == Some(&ruta) {
                        *this.0.ficha.resena_cargada.borrow_mut() = Some(nuevo);
                    }
                    this.0.anfitrion.escrito(&ruta);
                }
                Ok(None) => this
                    .0
                    .anfitrion
                    .aviso("La nota cambió en otro lado: la reseña no se guardó"),
                Err(e) => this
                    .0
                    .anfitrion
                    .aviso(&format!("No se pudo guardar la reseña: {e}")),
            }
        });
    }
}

/// Para las pruebas GTK (082): el borrador y la ficha como los usan los controles.
#[cfg(test)]
impl Medios {
    pub fn prueba_borrador(&self, f: impl FnOnce(&mut ObraNueva)) {
        if let Some(b) = self.0.ficha.borrador.borrow_mut().as_mut() {
            f(b);
        }
        self.poner_grupos_nueva();
    }

    /// «Guardar» de la obra nueva.
    pub fn prueba_guardar_nueva(&self) {
        self.0.ficha.guardar.emit_clicked();
    }

    /// La obra de la ficha, su título y su detalle.
    pub fn prueba_ficha(&self) -> (Option<RelPath>, String, String) {
        let f = &self.0.ficha;
        (
            f.actual.borrow().clone(),
            f.titulo.label().to_string(),
            f.detalle.label().to_string(),
        )
    }

    /// Las estrellas de la ficha, como un clic.
    pub fn prueba_estrellas(&self, medias: u8) {
        self.0.ficha.estrellas.elegir(medias);
    }

    /// Abre la ficha de la obra `n`.
    pub fn prueba_abrir_ficha(&self, n: u32) {
        self.abrir_ficha(n);
    }

    pub fn prueba_cerrar_ficha(&self) {
        self.cerrar_ficha();
    }

    /// «Elegir portada…» con la imagen `origen` (sin el selector).
    pub fn prueba_portada_desde(&self, origen: &std::path::Path) {
        self.portada_desde(Some(origen.to_path_buf()));
    }

    /// Si la ficha muestra la imagen de la portada (no el bloque de color).
    pub fn prueba_portada_visible(&self) -> bool {
        self.0.ficha.portada_marco.visible_child_name().as_deref() == Some("imagen")
    }

    /// El botón «Me gusta» de la ficha.
    pub fn prueba_me_gusta(&self, on: bool) {
        self.0.ficha.me_gusta.set_active(on);
    }
}

#[cfg(test)]
mod tests {
    use super::cuerpo_simple;

    #[test]
    fn cuerpo_simple_solo_con_texto_corrido() {
        assert!(cuerpo_simple(""));
        assert!(cuerpo_simple(
            "La sombra en la escalera.\n\nOtra idea, con **negrita**.\n"
        ));
        assert!(!cuerpo_simple("## Notas\n\ntexto"));
        assert!(!cuerpo_simple("texto\n\n```\ncódigo\n```\n"));
        assert!(!cuerpo_simple("| a | b |\n"));
    }
}
