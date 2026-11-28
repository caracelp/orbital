//! Interfaz GTK4/libadwaita de Fichas Wiki (Infobox unificada, 071).
//!
//! - [`PanelFicha`]: tarjeta estilo Wikipedia anclada a la derecha en Lectura (o arriba en paneles
//!   angostos), plegable, con galería de imágenes con pestañas, wikilinks clicables, badges con
//!   contraste WCAG AA, muestras de color y colores opcionales por ficha.
//! - [`elegir_imagen_boveda`]: selector buscable de imágenes de la bóveda.
//! - [`abrir_editor_ficha`]: editor visual unificado para editar una ficha existente o crear una
//!   nota nueva desde un esquema.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use adw::prelude::*;
use gtk::gdk;
use orbital_vault::Vault;
use orbital_vault::fichas::{
    CampoEsquema, ColoresFicha, ConfigFichas, EsquemaFicha, FichaWiki, ImagenFicha, ItemFicha,
    OrigenFicha, SegmentoTexto, TipoCampoFicha, ValorEstructurado, analizar_valor,
    limpiar_ruta_imagen, parsear_segmentos, texto_contraste_hex, texto_visible,
};

type LinkCb = Rc<dyn Fn(&str)>;
type SimpleCb = Rc<dyn Fn()>;
type RefrescoSlot = Rc<RefCell<Option<Rc<dyn Fn()>>>>;

struct PanelInner {
    root: gtk::Box,
    scroller: gtk::ScrolledWindow,
    card_slot: gtk::Box,
    plegada_btn: gtk::Button,
    css_provider: gtk::CssProvider,
    plegada: Cell<bool>,
    actual: RefCell<Option<FichaWiki>>,
    on_link: RefCell<Option<LinkCb>>,
    on_editar: RefCell<Option<SimpleCb>>,
    on_cambiar_imagen: RefCell<Option<SimpleCb>>,
}

/// Panel contenedor de la tarjeta wiki en la vista Lectura.
#[derive(Clone)]
pub struct PanelFicha(Rc<PanelInner>);

impl Default for PanelFicha {
    fn default() -> Self {
        Self::new()
    }
}

impl PanelFicha {
    pub fn new() -> Self {
        let root = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .visible(false)
            .build();

        let card_slot = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .margin_top(16)
            .margin_bottom(16)
            .margin_start(8)
            .margin_end(16)
            .build();

        let scroller = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vscrollbar_policy(gtk::PolicyType::Automatic)
            .vexpand(true)
            .child(&card_slot)
            .build();
        scroller.set_size_request(308, -1);

        let plegada_btn = gtk::Button::builder()
            .label("Ficha")
            .icon_name("pan-start-symbolic")
            .tooltip_text("Mostrar ficha wiki")
            .halign(gtk::Align::End)
            .valign(gtk::Align::Start)
            .css_classes(["pill", "orbital-ficha-plegada"])
            .visible(false)
            .build();

        root.append(&plegada_btn);
        root.append(&scroller);

        let css_provider = gtk::CssProvider::new();
        if let Some(display) = gdk::Display::default() {
            gtk::style_context_add_provider_for_display(
                &display,
                &css_provider,
                gtk::STYLE_PROVIDER_PRIORITY_APPLICATION + 1,
            );
        }

        let this = Self(Rc::new(PanelInner {
            root,
            scroller,
            card_slot,
            plegada_btn,
            css_provider,
            plegada: Cell::new(false),
            actual: RefCell::new(None),
            on_link: RefCell::new(None),
            on_editar: RefCell::new(None),
            on_cambiar_imagen: RefCell::new(None),
        }));

        {
            let weak = Rc::downgrade(&this.0);
            this.0.plegada_btn.connect_clicked(move |_| {
                if let Some(i) = weak.upgrade() {
                    PanelFicha(i).set_plegada(false);
                }
            });
        }

        this
    }

    pub fn widget(&self) -> &gtk::Box {
        &self.0.root
    }

    #[cfg(test)]
    pub fn tiene_ficha(&self) -> bool {
        self.0.actual.borrow().is_some()
    }

    pub fn set_on_link(&self, f: impl Fn(&str) + 'static) {
        *self.0.on_link.borrow_mut() = Some(Rc::new(f));
    }

    pub fn set_on_editar(&self, f: impl Fn() + 'static) {
        *self.0.on_editar.borrow_mut() = Some(Rc::new(f));
    }

    pub fn set_on_cambiar_imagen(&self, f: impl Fn() + 'static) {
        *self.0.on_cambiar_imagen.borrow_mut() = Some(Rc::new(f));
    }

    /// Ajusta el modo visual según si el panel va al costado (`false`) o arriba en ventanas
    /// angostas (`true`).
    pub fn set_modo_angosto(&self, angosto: bool) {
        let sc = &self.0.scroller;
        if angosto {
            sc.set_size_request(-1, -1);
            sc.set_vexpand(false);
            sc.set_propagate_natural_height(true);
            sc.set_max_content_height(420);
        } else {
            sc.set_size_request(308, -1);
            sc.set_vexpand(true);
            sc.set_propagate_natural_height(false);
            sc.set_max_content_height(-1);
        }
    }

    pub fn set_plegada(&self, plegada: bool) {
        self.0.plegada.set(plegada);
        let hay = self.0.actual.borrow().is_some();
        self.0.root.set_visible(hay);
        self.0.scroller.set_visible(hay && !plegada);
        self.0.plegada_btn.set_visible(hay && plegada);
    }

    /// Limpia la tarjeta (al cerrar nota o cuando la nota no tiene ficha).
    pub fn limpiar(&self) {
        *self.0.actual.borrow_mut() = None;
        limpiar_hijos(&self.0.card_slot);
        self.0.css_provider.load_from_string("");
        self.0.root.set_visible(false);
    }

    /// Actualiza la tarjeta si la ficha cambió respecto de la ya mostrada.
    pub fn mostrar(
        &self,
        ficha: Option<FichaWiki>,
        esquema: Option<&EsquemaFicha>,
        vault: Option<&Vault>,
        base_dir: Option<&Path>,
        solo_lectura: bool,
    ) {
        if *self.0.actual.borrow() == ficha {
            return;
        }
        let Some(f) = ficha else {
            self.limpiar();
            return;
        };
        *self.0.actual.borrow_mut() = Some(f.clone());
        limpiar_hijos(&self.0.card_slot);

        let mut css_extra = String::new();
        let card =
            self.construir_tarjeta(&f, esquema, vault, base_dir, solo_lectura, &mut css_extra);
        self.0.css_provider.load_from_string(&css_extra);
        self.0.card_slot.append(&card);

        let plegada = self.0.plegada.get();
        self.0.root.set_visible(true);
        self.0.scroller.set_visible(!plegada);
        self.0.plegada_btn.set_visible(plegada);
    }

    fn construir_tarjeta(
        &self,
        ficha: &FichaWiki,
        esquema: Option<&EsquemaFicha>,
        vault: Option<&Vault>,
        base_dir: Option<&Path>,
        solo_lectura: bool,
        css_extra: &mut String,
    ) -> gtk::Box {
        let card = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .css_classes(["orbital-ficha", "orbital-ficha-activa"])
            .build();
        card.update_property(&[gtk::accessible::Property::Label("Ficha wiki de la nota")]);

        // Colores propios de esta ficha (tienen prioridad sobre los del tema).
        if !ficha.colores.esta_vacio() {
            let mut reglas = String::new();
            if let Some(bg) = &ficha.colores.fondo {
                reglas.push_str(&format!("background: {bg};"));
            }
            if let Some(fg) = &ficha.colores.texto {
                reglas.push_str(&format!("color: {fg};"));
            }
            if let Some(bd) = &ficha.colores.borde {
                reglas.push_str(&format!("border-color: {bd};"));
            }
            if !reglas.is_empty() {
                css_extra.push_str(&format!(".orbital-ficha-activa {{ {reglas} }}\n"));
            }
            let mut sec_reglas = String::new();
            if let Some(sb) = &ficha.colores.seccion {
                sec_reglas.push_str(&format!("background: {sb};"));
            }
            if let Some(st) = &ficha.colores.texto_seccion {
                sec_reglas.push_str(&format!("color: {st};"));
            }
            if !sec_reglas.is_empty() {
                css_extra.push_str(&format!(
                    ".orbital-ficha-activa .orbital-ficha-seccion {{ {sec_reglas} }}\n"
                ));
            }
        }

        // Barra superior compacta: acciones de la ficha.
        let barra = gtk::Box::builder()
            .orientation(gtk::Orientation::Horizontal)
            .spacing(4)
            .margin_top(6)
            .margin_start(8)
            .margin_end(6)
            .build();
        let espaciador = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        espaciador.set_hexpand(true);
        barra.append(&espaciador);

        if !solo_lectura {
            let btn_img = gtk::Button::builder()
                .icon_name("image-x-generic-symbolic")
                .tooltip_text("Cambiar imagen de la ficha")
                .css_classes(["flat", "circular"])
                .build();
            let on_img = self.0.on_cambiar_imagen.borrow().clone();
            btn_img.connect_clicked(move |_| {
                if let Some(cb) = &on_img {
                    cb();
                }
            });
            barra.append(&btn_img);

            let btn_edit = gtk::Button::builder()
                .icon_name("document-edit-symbolic")
                .tooltip_text("Editar ficha wiki (Ctrl+Alt+F)")
                .css_classes(["flat", "circular"])
                .build();
            let on_ed = self.0.on_editar.borrow().clone();
            btn_edit.connect_clicked(move |_| {
                if let Some(cb) = &on_ed {
                    cb();
                }
            });
            barra.append(&btn_edit);
        }

        let btn_plegar = gtk::Button::builder()
            .icon_name("pan-end-symbolic")
            .tooltip_text("Plegar ficha")
            .css_classes(["flat", "circular"])
            .build();
        {
            let weak = Rc::downgrade(&self.0);
            btn_plegar.connect_clicked(move |_| {
                if let Some(i) = weak.upgrade() {
                    PanelFicha(i).set_plegada(true);
                }
            });
        }
        barra.append(&btn_plegar);
        card.append(&barra);

        let on_link = self.0.on_link.borrow().clone();

        // Encabezado (sobretítulo, título, subtítulo).
        if !ficha.sobretitulo.trim().is_empty()
            || !ficha.titulo.trim().is_empty()
            || !ficha.subtitulo.trim().is_empty()
        {
            let cab = gtk::Box::builder()
                .orientation(gtk::Orientation::Vertical)
                .spacing(2)
                .halign(gtk::Align::Fill)
                .css_classes(["orbital-ficha-cabecera"])
                .build();
            if !ficha.sobretitulo.trim().is_empty() {
                let w = texto_con_enlaces(&ficha.sobretitulo, &on_link, true);
                w.add_css_class("orbital-ficha-sobretitulo");
                cab.append(&w);
            }
            if !ficha.titulo.trim().is_empty() {
                let w = texto_con_enlaces(&ficha.titulo, &on_link, true);
                w.add_css_class("orbital-ficha-titulo");
                cab.append(&w);
            }
            if !ficha.subtitulo.trim().is_empty() {
                let w = texto_con_enlaces(&ficha.subtitulo, &on_link, true);
                w.add_css_class("orbital-ficha-subtitulo");
                cab.append(&w);
            }
            card.append(&cab);
        }

        // Imagen única o galería multi-imagen con pestañas.
        let imgs = ficha.imagenes_efectivas();
        if !imgs.is_empty() {
            card.append(&construir_galeria_imagen(imgs, vault, base_dir, &on_link));
        }

        // Cuerpo de secciones y campos.
        let cuerpo = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(6)
            .margin_top(8)
            .margin_bottom(10)
            .margin_start(10)
            .margin_end(10)
            .build();

        let mut color_idx = 0usize;
        for item in &ficha.items {
            match item {
                ItemFicha::Seccion(sec) => {
                    let lbl = gtk::Label::builder()
                        .label(texto_visible(sec))
                        .xalign(0.5)
                        .wrap(true)
                        .css_classes(["orbital-ficha-seccion"])
                        .build();
                    cuerpo.append(&lbl);
                }
                ItemFicha::Campo { clave, valor } => {
                    let def = esquema.and_then(|e| e.buscar_campo(clave));
                    if def.is_some_and(|c| !c.visible) || valor.trim().is_empty() {
                        continue;
                    }
                    let etiqueta = def.map(|c| c.etiqueta.as_str()).unwrap_or(clave.as_str());
                    let tipo = def.map(|c| c.tipo).unwrap_or(TipoCampoFicha::Texto);

                    let fila = gtk::Box::builder()
                        .orientation(gtk::Orientation::Horizontal)
                        .spacing(8)
                        .build();
                    let lbl_k = gtk::Label::builder()
                        .label(etiqueta)
                        .xalign(0.0)
                        .yalign(0.0)
                        .wrap(true)
                        .width_chars(11)
                        .max_width_chars(12)
                        .css_classes(["orbital-ficha-clave"])
                        .build();
                    fila.append(&lbl_k);

                    let val_widget = construir_valor_campo(
                        valor,
                        tipo,
                        def,
                        &on_link,
                        css_extra,
                        &mut color_idx,
                    );
                    val_widget.set_hexpand(true);
                    fila.append(&val_widget);
                    cuerpo.append(&fila);
                }
            }
        }
        card.append(&cuerpo);

        // Tags integrados.
        if ficha.mostrar_tags && !ficha.tags.is_empty() {
            let flow = gtk::FlowBox::builder()
                .selection_mode(gtk::SelectionMode::None)
                .row_spacing(4)
                .column_spacing(4)
                .margin_start(10)
                .margin_end(10)
                .margin_bottom(10)
                .build();
            for t in &ficha.tags {
                let lbl = gtk::Label::builder()
                    .label(format!("#{}", t.trim_start_matches('#')))
                    .css_classes(["orbital-ficha-tag"])
                    .build();
                flow.insert(&lbl, -1);
            }
            card.append(&flow);
        }

        card
    }
}

fn construir_galeria_imagen(
    imgs: &[ImagenFicha],
    vault: Option<&Vault>,
    base_dir: Option<&Path>,
    on_link: &Option<LinkCb>,
) -> gtk::Box {
    let cont = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(4)
        .margin_top(6)
        .margin_start(8)
        .margin_end(8)
        .build();

    let stack = gtk::Stack::builder()
        .transition_type(gtk::StackTransitionType::Crossfade)
        .vhomogeneous(false)
        .build();

    let mut nombres_pags = Vec::with_capacity(imgs.len());
    for (idx, im) in imgs.iter().enumerate() {
        let pag_nombre = format!("img-{idx}");
        let pag = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(4)
            .build();
        let ruta_limpia = limpiar_ruta_imagen(&im.imagen);
        if let Some(abs) = resolver_ruta_imagen(&ruta_limpia, vault, base_dir) {
            let pic = gtk::Picture::for_filename(&abs);
            pic.set_content_fit(gtk::ContentFit::Contain);
            pic.set_can_shrink(true);
            pic.set_size_request(-1, 180);
            pag.append(&pic);
        } else {
            let falta = gtk::Label::builder()
                .label(format!("Imagen no encontrada: {ruta_limpia}"))
                .wrap(true)
                .css_classes(["dim-label", "caption"])
                .margin_top(8)
                .margin_bottom(8)
                .build();
            pag.append(&falta);
        }
        if !im.epigrafe.trim().is_empty() {
            let cap = texto_con_enlaces(&im.epigrafe, on_link, true);
            cap.add_css_class("orbital-ficha-epigrafe");
            pag.append(&cap);
        }
        stack.add_named(&pag, Some(&pag_nombre));
        nombres_pags.push(pag_nombre);
    }

    if imgs.len() > 1 {
        let tabs = gtk::Box::builder()
            .orientation(gtk::Orientation::Horizontal)
            .spacing(4)
            .halign(gtk::Align::Center)
            .build();
        let mut grupo: Option<gtk::ToggleButton> = None;
        for (idx, im) in imgs.iter().enumerate() {
            let label = if im.etiqueta.trim().is_empty() {
                format!("{}", idx + 1)
            } else {
                im.etiqueta.clone()
            };
            let tb = gtk::ToggleButton::builder()
                .label(&label)
                .active(idx == 0)
                .css_classes(["flat", "orbital-ficha-tab"])
                .build();
            if let Some(g) = &grupo {
                tb.set_group(Some(g));
            } else {
                grupo = Some(tb.clone());
            }
            let st = stack.clone();
            let pname = nombres_pags[idx].clone();
            tb.connect_toggled(move |b| {
                if b.is_active() {
                    st.set_visible_child_name(&pname);
                }
            });
            tabs.append(&tb);
        }
        cont.append(&tabs);
    }

    cont.append(&stack);
    cont
}

fn construir_valor_campo(
    valor: &str,
    tipo: TipoCampoFicha,
    def: Option<&CampoEsquema>,
    on_link: &Option<LinkCb>,
    css_extra: &mut String,
    color_idx: &mut usize,
) -> gtk::Widget {
    match tipo {
        TipoCampoFicha::Color => {
            let hex = orbital_vault::iconos_catalogo::normalizar_color(valor)
                .unwrap_or_else(|| valor.trim().to_owned());
            let fila = gtk::Box::new(gtk::Orientation::Horizontal, 6);
            let clase = format!("orbital-ficha-swatch-c-{}", *color_idx);
            *color_idx += 1;
            css_extra.push_str(&format!(".{clase} {{ background: {hex}; }}\n"));
            let swatch = gtk::Box::builder()
                .css_classes(["orbital-ficha-swatch", clase.as_str()])
                .valign(gtk::Align::Center)
                .build();
            fila.append(&swatch);
            let lbl = gtk::Label::builder()
                .label(&hex)
                .xalign(0.0)
                .selectable(true)
                .css_classes(["orbital-ficha-valor", "monospace"])
                .build();
            fila.append(&lbl);
            fila.upcast()
        }
        TipoCampoFicha::Eleccion => {
            if let Some(col) = def.and_then(|c| c.color_para(valor)) {
                return construir_badge(
                    texto_visible(valor).trim(),
                    Some(col),
                    css_extra,
                    color_idx,
                );
            }
            construir_valor_estructurado(valor, false, on_link)
        }
        TipoCampoFicha::Insignias => {
            let items = match analizar_valor(valor, true) {
                ValorEstructurado::Lista(v) => v,
                ValorEstructurado::Simple(s) => vec![s],
                ValorEstructurado::Subgrupos(g) => g.into_iter().flat_map(|(_, v)| v).collect(),
            };
            let flow = gtk::FlowBox::builder()
                .selection_mode(gtk::SelectionMode::None)
                .row_spacing(4)
                .column_spacing(4)
                .build();
            for it in items {
                let vis = texto_visible(&it);
                let col = def.and_then(|c| c.color_para(&vis));
                let badge = construir_badge(vis.trim(), col, css_extra, color_idx);
                flow.insert(&badge, -1);
            }
            flow.upcast()
        }
        TipoCampoFicha::Lista => construir_valor_estructurado(valor, true, on_link),
        TipoCampoFicha::Texto | TipoCampoFicha::Multilinea => {
            construir_valor_estructurado(valor, false, on_link)
        }
    }
}

fn construir_badge(
    texto: &str,
    color_hex: Option<&str>,
    css_extra: &mut String,
    color_idx: &mut usize,
) -> gtk::Widget {
    let lbl = gtk::Label::builder()
        .label(texto)
        .halign(gtk::Align::Start)
        .css_classes(["orbital-ficha-badge"])
        .build();
    if let Some(hex) = color_hex {
        let clase = format!("orbital-ficha-badge-c-{}", *color_idx);
        *color_idx += 1;
        let fg = texto_contraste_hex(hex);
        css_extra.push_str(&format!(".{clase} {{ background: {hex}; color: {fg}; }}\n"));
        lbl.add_css_class(&clase);
    }
    lbl.upcast()
}

fn construir_valor_estructurado(
    valor: &str,
    forzar_lista: bool,
    on_link: &Option<LinkCb>,
) -> gtk::Widget {
    match analizar_valor(valor, forzar_lista) {
        ValorEstructurado::Simple(s) => texto_con_enlaces(&s, on_link, false),
        ValorEstructurado::Lista(items) => {
            let col = gtk::Box::new(gtk::Orientation::Vertical, 2);
            for it in items {
                let fila = gtk::Box::new(gtk::Orientation::Horizontal, 4);
                let bullet = gtk::Label::builder()
                    .label("•")
                    .yalign(0.0)
                    .css_classes(["dim-label"])
                    .build();
                fila.append(&bullet);
                let w = texto_con_enlaces(&it, on_link, false);
                w.set_hexpand(true);
                fila.append(&w);
                col.append(&fila);
            }
            col.upcast()
        }
        ValorEstructurado::Subgrupos(grupos) => {
            let col = gtk::Box::new(gtk::Orientation::Vertical, 3);
            for (tit, items) in grupos {
                if !tit.is_empty() {
                    let h = gtk::Label::builder()
                        .label(texto_visible(&tit))
                        .xalign(0.0)
                        .wrap(true)
                        .css_classes(["orbital-ficha-subgrupo"])
                        .build();
                    col.append(&h);
                }
                for it in items {
                    let fila = gtk::Box::new(gtk::Orientation::Horizontal, 4);
                    let bullet = gtk::Label::builder()
                        .label("•")
                        .yalign(0.0)
                        .css_classes(["dim-label"])
                        .build();
                    fila.append(&bullet);
                    let w = texto_con_enlaces(&it, on_link, false);
                    w.set_hexpand(true);
                    fila.append(&w);
                    col.append(&fila);
                }
            }
            col.upcast()
        }
    }
}

/// Construye un widget con texto y wikilinks / URLs clicables usando Pango Markup `<a href>`.
fn texto_con_enlaces(texto: &str, on_link: &Option<LinkCb>, centrado: bool) -> gtk::Widget {
    let segs = parsear_segmentos(texto);
    let mut markup = String::new();
    let mut tiene_enlace = false;
    for seg in segs {
        match seg {
            SegmentoTexto::Texto(t) => {
                markup.push_str(gtk::glib::markup_escape_text(&t).as_str());
            }
            SegmentoTexto::Wikilink { destino, mostrar } => {
                tiene_enlace = true;
                markup.push_str(&format!(
                    "<a href=\"wiki:{}\">{}</a>",
                    gtk::glib::markup_escape_text(&destino),
                    gtk::glib::markup_escape_text(&mostrar)
                ));
            }
            SegmentoTexto::Enlace { texto: t, url } => {
                tiene_enlace = true;
                markup.push_str(&format!(
                    "<a href=\"{}\">{}</a>",
                    gtk::glib::markup_escape_text(&url),
                    gtk::glib::markup_escape_text(&t)
                ));
            }
        }
    }
    let lbl = gtk::Label::builder()
        .use_markup(true)
        .label(&markup)
        .wrap(true)
        .wrap_mode(gtk::pango::WrapMode::WordChar)
        .xalign(if centrado { 0.5 } else { 0.0 })
        .yalign(0.0)
        .selectable(true)
        .css_classes(["orbital-ficha-valor"])
        .build();
    if centrado {
        lbl.set_justify(gtk::Justification::Center);
    }
    if tiene_enlace && let Some(cb) = on_link.clone() {
        lbl.connect_activate_link(move |_, uri| {
            let destino = uri.strip_prefix("wiki:").unwrap_or(uri);
            cb(destino);
            gtk::glib::Propagation::Stop
        });
    }
    lbl.upcast()
}

fn resolver_ruta_imagen(
    ruta: &str,
    vault: Option<&Vault>,
    base_dir: Option<&Path>,
) -> Option<PathBuf> {
    if ruta.is_empty() || ruta.starts_with("http://") || ruta.starts_with("https://") {
        return None;
    }
    if let Some(v) = vault {
        if let orbital_vault::Resolution::Found(rel) = v.resolve_wikilink(ruta) {
            let p = rel.to_path(v.root());
            if p.is_file() {
                return Some(p);
            }
        }
        let directa = v.root().join(ruta);
        if directa.is_file() {
            return Some(directa);
        }
    }
    if let Some(dir) = base_dir {
        let p = dir.join(ruta);
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

fn limpiar_hijos(box_: &gtk::Box) {
    while let Some(c) = box_.first_child() {
        box_.remove(&c);
    }
}

/// Lista las rutas relativas de todas las imágenes existentes en la bóveda.
pub fn listar_imagenes_boveda(vault: &Vault) -> Vec<String> {
    let mut out: Vec<String> = vault
        .entries()
        .iter()
        .filter(|e| {
            let ext = e
                .path
                .file_name()
                .rsplit_once('.')
                .map(|(_, x)| x.to_ascii_lowercase())
                .unwrap_or_default();
            matches!(
                ext.as_str(),
                "png" | "jpg" | "jpeg" | "webp" | "gif" | "svg" | "avif" | "bmp"
            )
        })
        .map(|e| e.path.as_str().to_owned())
        .collect();
    out.sort();
    out
}

/// Selector modal buscable de imágenes de la bóveda.
pub fn elegir_imagen_boveda(
    parent: &impl IsA<gtk::Widget>,
    vault: &Vault,
    on_elegir: impl Fn(String) + 'static,
) {
    let imgs = Rc::new(listar_imagenes_boveda(vault));
    let dialog = adw::Dialog::builder()
        .title("Elegir imagen de la bóveda")
        .content_width(460)
        .content_height(480)
        .build();

    let bar = adw::HeaderBar::new();
    let search = gtk::SearchEntry::builder()
        .placeholder_text("Filtrar imágenes por nombre o carpeta…")
        .margin_start(12)
        .margin_end(12)
        .margin_top(8)
        .build();
    let list = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .css_classes(["boxed-list"])
        .margin_start(12)
        .margin_end(12)
        .margin_top(8)
        .margin_bottom(12)
        .build();
    let scroller = gtk::ScrolledWindow::builder()
        .vexpand(true)
        .child(&list)
        .build();

    let on_elegir = Rc::new(on_elegir);
    let poblar = {
        let imgs = imgs.clone();
        let list = list.clone();
        let dlg = dialog.clone();
        let on_elegir = on_elegir.clone();
        move |filtro: &str| {
            while let Some(c) = list.first_child() {
                list.remove(&c);
            }
            let q = orbital_vault::fold(filtro.trim());
            let mut mostradas = 0usize;
            for ruta in imgs.iter() {
                if !q.is_empty() && !orbital_vault::fold(ruta).contains(&q) {
                    continue;
                }
                let nombre = ruta.rsplit('/').next().unwrap_or(ruta);
                let row = adw::ActionRow::builder()
                    .title(nombre)
                    .subtitle(ruta)
                    .activatable(true)
                    .build();
                row.add_prefix(&gtk::Image::from_icon_name("image-x-generic-symbolic"));
                let r = ruta.clone();
                let d = dlg.clone();
                let cb = on_elegir.clone();
                row.connect_activated(move |_| {
                    cb(r.clone());
                    d.close();
                });
                list.append(&row);
                mostradas += 1;
                if mostradas >= 80 {
                    break;
                }
            }
            if mostradas == 0 {
                let row = adw::ActionRow::builder()
                    .title("Sin imágenes coincidentes")
                    .subtitle("Podés copiar o pegar imágenes en tu bóveda y volver a abrir este selector.")
                    .build();
                list.append(&row);
            }
        }
    };
    poblar("");
    search.connect_search_changed(move |s| poblar(s.text().as_str()));

    let vbox = gtk::Box::new(gtk::Orientation::Vertical, 0);
    vbox.append(&bar);
    vbox.append(&search);
    vbox.append(&scroller);
    dialog.set_child(Some(&vbox));
    dialog.present(Some(parent));
    search.grab_focus();
}

/// Modo de apertura del editor visual de fichas.
pub enum ModoEditorFicha {
    /// Editar o agregar ficha en la nota abierta.
    EditarNota {
        ficha: Box<FichaWiki>,
        existente: bool,
    },
    /// Crear una nueva nota a partir de un esquema de ficha.
    NuevaNota { esquema_inicial: Option<String> },
}

/// Resultado que devuelve el editor visual al confirmar una acción.
pub enum AccionEditorFicha {
    GuardarEnNota(FichaWiki, Option<EsquemaFicha>),
    CrearNota(EsquemaFicha, FichaWiki),
    QuitarFicha(OrigenFicha),
    GuardarComoEsquema(EsquemaFicha),
}

/// Abre el Editor Visual Unificado de Fichas Wiki (edición en nota o creación desde esquema).
pub fn abrir_editor_ficha(
    parent: &impl IsA<gtk::Widget>,
    vault: Option<Arc<Vault>>,
    config: ConfigFichas,
    modo: ModoEditorFicha,
    on_accion: impl Fn(AccionEditorFicha) + 'static,
) {
    let es_nueva = matches!(modo, ModoEditorFicha::NuevaNota { .. });
    let existente = matches!(
        modo,
        ModoEditorFicha::EditarNota {
            existente: true,
            ..
        }
    );
    let ficha_inicial = match modo {
        ModoEditorFicha::EditarNota { ficha, .. } => *ficha,
        ModoEditorFicha::NuevaNota { esquema_inicial } => {
            let esq = esquema_inicial
                .as_deref()
                .and_then(|id| config.esquema(id))
                .or_else(|| config.esquemas.first());
            match esq {
                Some(e) => FichaWiki::desde_esquema(e, ""),
                None => FichaWiki::default(),
            }
        }
    };

    let estado = Rc::new(RefCell::new(ficha_inicial));
    let config = Rc::new(config);
    let on_accion = Rc::new(on_accion);

    let dialog = adw::Dialog::builder()
        .title(if es_nueva {
            "Nueva ficha wiki"
        } else {
            "Editor de ficha wiki"
        })
        .content_width(600)
        .content_height(680)
        .build();

    let bar = adw::HeaderBar::builder()
        .show_end_title_buttons(false)
        .build();
    let btn_cancel = gtk::Button::with_label("Cancelar");
    {
        let d = dialog.clone();
        btn_cancel.connect_clicked(move |_| {
            d.close();
        });
    }
    let btn_ok = gtk::Button::builder()
        .label(if es_nueva {
            "Crear nota"
        } else {
            "Guardar ficha"
        })
        .css_classes(["suggested-action"])
        .build();
    bar.pack_start(&btn_cancel);
    bar.pack_end(&btn_ok);

    let contenido = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(16)
        .margin_top(12)
        .margin_bottom(16)
        .margin_start(16)
        .margin_end(16)
        .build();

    // 1. Selector de esquema.
    let g_esq = adw::PreferencesGroup::builder().title("Esquema").build();
    let mut nombres_esq: Vec<String> = Vec::new();
    if !es_nueva {
        nombres_esq.push("Libre (sin esquema)".into());
    }
    for e in &config.esquemas {
        nombres_esq.push(e.nombre.clone());
    }
    let refs_esq: Vec<&str> = nombres_esq.iter().map(String::as_str).collect();
    let sel_inicial = {
        let cur = estado.borrow().esquema.clone();
        let offset = usize::from(!es_nueva);
        cur.as_deref()
            .and_then(|id| config.esquemas.iter().position(|e| e.id == id))
            .map_or(0, |idx| (idx + offset) as u32)
    };
    let combo_esq = adw::ComboRow::builder()
        .title("Tipo de ficha")
        .model(&gtk::StringList::new(&refs_esq))
        .selected(sel_inicial)
        .build();
    g_esq.add(&combo_esq);
    contenido.append(&g_esq);

    // 2. Encabezado.
    let g_cab = adw::PreferencesGroup::builder().title("Encabezado").build();
    let e_sobre = adw::EntryRow::builder()
        .title("Sobretítulo")
        .text(&estado.borrow().sobretitulo)
        .build();
    let e_titulo = adw::EntryRow::builder()
        .title("Título")
        .text(&estado.borrow().titulo)
        .build();
    let e_sub = adw::EntryRow::builder()
        .title("Subtítulo")
        .text(&estado.borrow().subtitulo)
        .build();
    {
        let est = estado.clone();
        e_sobre.connect_changed(move |r| est.borrow_mut().sobretitulo = r.text().to_string());
    }
    {
        let est = estado.clone();
        e_titulo.connect_changed(move |r| est.borrow_mut().titulo = r.text().to_string());
    }
    {
        let est = estado.clone();
        e_sub.connect_changed(move |r| est.borrow_mut().subtitulo = r.text().to_string());
    }
    g_cab.add(&e_sobre);
    g_cab.add(&e_titulo);
    g_cab.add(&e_sub);
    contenido.append(&g_cab);

    // 3. Imágenes (única o galería con pestañas).
    let g_img = adw::PreferencesGroup::builder()
        .title("Imágenes")
        .description("Una imagen sola o varias pestañas. También puede leer desde una propiedad (ej. cover).")
        .build();
    let imgs_box = gtk::Box::new(gtk::Orientation::Vertical, 6);
    g_img.add(&imgs_box);

    let reconstruir_imgs: RefrescoSlot = Rc::new(RefCell::new(None));
    {
        let est = estado.clone();
        let imgs_box_c = imgs_box.clone();
        let vault_c = vault.clone();
        let dlg_c = dialog.clone();
        let rec = reconstruir_imgs.clone();
        let f: Rc<dyn Fn()> = Rc::new(move || {
            limpiar_hijos(&imgs_box_c);
            let len = est.borrow().imagenes.len();
            for idx in 0..len {
                let im = est.borrow().imagenes[idx].clone();
                let fila = gtk::Box::builder()
                    .orientation(gtk::Orientation::Vertical)
                    .spacing(4)
                    .css_classes(["card"])
                    .build();
                fila.set_margin_bottom(4);

                let top = gtk::Box::builder()
                    .orientation(gtk::Orientation::Horizontal)
                    .spacing(6)
                    .margin_top(6)
                    .margin_start(8)
                    .margin_end(8)
                    .build();
                let entry_ruta = gtk::Entry::builder()
                    .placeholder_text("Ruta de imagen o [[archivo.png]]")
                    .text(&im.imagen)
                    .hexpand(true)
                    .build();
                {
                    let est = est.clone();
                    entry_ruta.connect_changed(move |e| {
                        if let Some(slot) = est.borrow_mut().imagenes.get_mut(idx) {
                            slot.imagen = e.text().to_string();
                        }
                    });
                }
                top.append(&entry_ruta);

                if let Some(v) = &vault_c {
                    let btn_pick = gtk::Button::builder()
                        .icon_name("folder-pictures-symbolic")
                        .tooltip_text("Elegir imagen de la bóveda")
                        .build();
                    let v = v.clone();
                    let d = dlg_c.clone();
                    let er = entry_ruta.clone();
                    btn_pick.connect_clicked(move |_| {
                        let er = er.clone();
                        elegir_imagen_boveda(&d, &v, move |ruta| {
                            er.set_text(&ruta);
                        });
                    });
                    top.append(&btn_pick);
                }

                let btn_del = gtk::Button::builder()
                    .icon_name("user-trash-symbolic")
                    .tooltip_text("Quitar imagen")
                    .css_classes(["flat"])
                    .build();
                {
                    let est = est.clone();
                    let rec = rec.clone();
                    btn_del.connect_clicked(move |_| {
                        let mut g = est.borrow_mut();
                        if idx < g.imagenes.len() {
                            g.imagenes.remove(idx);
                        }
                        drop(g);
                        if let Some(cb) = rec.borrow().as_ref() {
                            cb();
                        }
                    });
                }
                top.append(&btn_del);
                fila.append(&top);

                let bot = gtk::Box::builder()
                    .orientation(gtk::Orientation::Horizontal)
                    .spacing(6)
                    .margin_bottom(6)
                    .margin_start(8)
                    .margin_end(8)
                    .build();
                let entry_tab = gtk::Entry::builder()
                    .placeholder_text("Pestaña (opcional)")
                    .text(&im.etiqueta)
                    .width_chars(14)
                    .build();
                {
                    let est = est.clone();
                    entry_tab.connect_changed(move |e| {
                        if let Some(slot) = est.borrow_mut().imagenes.get_mut(idx) {
                            slot.etiqueta = e.text().to_string();
                        }
                    });
                }
                let entry_cap = gtk::Entry::builder()
                    .placeholder_text("Epígrafe (opcional)")
                    .text(&im.epigrafe)
                    .hexpand(true)
                    .build();
                {
                    let est = est.clone();
                    entry_cap.connect_changed(move |e| {
                        if let Some(slot) = est.borrow_mut().imagenes.get_mut(idx) {
                            slot.epigrafe = e.text().to_string();
                        }
                    });
                }
                bot.append(&entry_tab);
                bot.append(&entry_cap);
                fila.append(&bot);
                imgs_box_c.append(&fila);
            }
        });
        f();
        *reconstruir_imgs.borrow_mut() = Some(f);
    }

    let btn_add_img = gtk::Button::builder()
        .label("Agregar imagen")
        .icon_name("list-add-symbolic")
        .halign(gtk::Align::Start)
        .margin_top(4)
        .build();
    {
        let est = estado.clone();
        let rec = reconstruir_imgs.clone();
        btn_add_img.connect_clicked(move |_| {
            est.borrow_mut().imagenes.push(ImagenFicha::default());
            if let Some(cb) = rec.borrow().as_ref() {
                cb();
            }
        });
    }
    g_img.add(&btn_add_img);

    let e_img_prop = adw::EntryRow::builder()
        .title("Propiedad de imagen de respaldo (ej. cover)")
        .text(estado.borrow().propiedad_imagen.as_deref().unwrap_or(""))
        .build();
    {
        let est = estado.clone();
        e_img_prop.connect_changed(move |r| {
            let t = r.text().trim().to_owned();
            est.borrow_mut().propiedad_imagen = (!t.is_empty()).then_some(t);
        });
    }
    g_img.add(&e_img_prop);
    contenido.append(&g_img);

    // 4. Campos y secciones (reordenables ↑/↓).
    let g_campos = adw::PreferencesGroup::builder()
        .title("Campos y secciones")
        .description("Reordená con ↑/↓. Podés usar [[wikilinks]], listas separadas por | o comas, y subgrupos ####.")
        .build();
    let campos_box = gtk::Box::new(gtk::Orientation::Vertical, 6);
    g_campos.add(&campos_box);

    let reconstruir_campos: RefrescoSlot = Rc::new(RefCell::new(None));
    {
        let est = estado.clone();
        let cfg = config.clone();
        let cbox = campos_box.clone();
        let rec = reconstruir_campos.clone();
        let f: Rc<dyn Fn()> = Rc::new(move || {
            limpiar_hijos(&cbox);
            let esq_actual = est
                .borrow()
                .esquema
                .as_deref()
                .and_then(|id| cfg.esquema(id))
                .cloned();
            let len = est.borrow().items.len();
            for idx in 0..len {
                let item = est.borrow().items[idx].clone();
                let row = gtk::Box::builder()
                    .orientation(gtk::Orientation::Horizontal)
                    .spacing(6)
                    .build();

                match item {
                    ItemFicha::Seccion(sec) => {
                        let tag = gtk::Label::builder()
                            .label("Sección")
                            .css_classes(["dim-label", "caption"])
                            .width_chars(9)
                            .xalign(0.0)
                            .build();
                        let e_sec = gtk::Entry::builder()
                            .placeholder_text("Título de sección")
                            .text(&sec)
                            .hexpand(true)
                            .build();
                        {
                            let est = est.clone();
                            e_sec.connect_changed(move |e| {
                                if let Some(ItemFicha::Seccion(s)) =
                                    est.borrow_mut().items.get_mut(idx)
                                {
                                    *s = e.text().to_string();
                                }
                            });
                        }
                        row.append(&tag);
                        row.append(&e_sec);
                    }
                    ItemFicha::Campo { clave, valor } => {
                        let def = esq_actual.as_ref().and_then(|e| e.buscar_campo(&clave));
                        let e_k = gtk::Entry::builder()
                            .placeholder_text("Clave")
                            .text(&clave)
                            .width_chars(13)
                            .build();
                        {
                            let est = est.clone();
                            e_k.connect_changed(move |e| {
                                if let Some(ItemFicha::Campo { clave: k, .. }) =
                                    est.borrow_mut().items.get_mut(idx)
                                {
                                    *k = e.text().to_string();
                                }
                            });
                        }
                        let mut pista = def
                            .map(|c| c.pista.clone())
                            .filter(|p| !p.is_empty())
                            .unwrap_or_else(|| "Valor".into());
                        if let Some(d) = def {
                            if !d.visible {
                                pista.push_str(" · oculto en tarjeta");
                            }
                            if let Some(p) = &d.propiedad {
                                pista.push_str(&format!(" · → {p}"));
                            }
                        }
                        let e_v = gtk::Entry::builder()
                            .placeholder_text(&pista)
                            .text(valor.replace('\n', " | "))
                            .hexpand(true)
                            .build();
                        {
                            let est = est.clone();
                            e_v.connect_changed(move |e| {
                                if let Some(ItemFicha::Campo { valor: v, .. }) =
                                    est.borrow_mut().items.get_mut(idx)
                                {
                                    *v = e.text().to_string();
                                }
                            });
                        }
                        row.append(&e_k);
                        row.append(&e_v);
                    }
                }

                let btn_up = gtk::Button::builder()
                    .icon_name("go-up-symbolic")
                    .tooltip_text("Subir")
                    .sensitive(idx > 0)
                    .css_classes(["flat"])
                    .build();
                {
                    let est = est.clone();
                    let rec = rec.clone();
                    btn_up.connect_clicked(move |_| {
                        if idx > 0 {
                            est.borrow_mut().items.swap(idx - 1, idx);
                            if let Some(cb) = rec.borrow().as_ref() {
                                cb();
                            }
                        }
                    });
                }
                let btn_dn = gtk::Button::builder()
                    .icon_name("go-down-symbolic")
                    .tooltip_text("Bajar")
                    .sensitive(idx + 1 < len)
                    .css_classes(["flat"])
                    .build();
                {
                    let est = est.clone();
                    let rec = rec.clone();
                    btn_dn.connect_clicked(move |_| {
                        let mut g = est.borrow_mut();
                        if idx + 1 < g.items.len() {
                            g.items.swap(idx, idx + 1);
                        }
                        drop(g);
                        if let Some(cb) = rec.borrow().as_ref() {
                            cb();
                        }
                    });
                }
                let btn_rm = gtk::Button::builder()
                    .icon_name("window-close-symbolic")
                    .tooltip_text("Quitar")
                    .css_classes(["flat"])
                    .build();
                {
                    let est = est.clone();
                    let rec = rec.clone();
                    btn_rm.connect_clicked(move |_| {
                        let mut g = est.borrow_mut();
                        if idx < g.items.len() {
                            g.items.remove(idx);
                        }
                        drop(g);
                        if let Some(cb) = rec.borrow().as_ref() {
                            cb();
                        }
                    });
                }
                row.append(&btn_up);
                row.append(&btn_dn);
                row.append(&btn_rm);
                cbox.append(&row);
            }
        });
        f();
        *reconstruir_campos.borrow_mut() = Some(f);
    }

    let botones_campos = gtk::Box::builder()
        .orientation(gtk::Orientation::Horizontal)
        .spacing(8)
        .margin_top(6)
        .build();
    let btn_add_campo = gtk::Button::builder()
        .label("Agregar campo")
        .icon_name("list-add-symbolic")
        .build();
    {
        let est = estado.clone();
        let rec = reconstruir_campos.clone();
        btn_add_campo.connect_clicked(move |_| {
            est.borrow_mut().items.push(ItemFicha::Campo {
                clave: String::new(),
                valor: String::new(),
            });
            if let Some(cb) = rec.borrow().as_ref() {
                cb();
            }
        });
    }
    let btn_add_sec = gtk::Button::builder()
        .label("Agregar sección")
        .icon_name("insert-object-symbolic")
        .build();
    {
        let est = estado.clone();
        let rec = reconstruir_campos.clone();
        btn_add_sec.connect_clicked(move |_| {
            est.borrow_mut()
                .items
                .push(ItemFicha::Seccion("Nueva sección".into()));
            if let Some(cb) = rec.borrow().as_ref() {
                cb();
            }
        });
    }
    botones_campos.append(&btn_add_campo);
    botones_campos.append(&btn_add_sec);
    g_campos.add(&botones_campos);
    contenido.append(&g_campos);

    // Al cambiar de esquema, agrega los campos del esquema elegido que todavía no existan.
    {
        let est = estado.clone();
        let cfg = config.clone();
        let rec = reconstruir_campos.clone();
        let e_sobre_c = e_sobre.clone();
        combo_esq.connect_selected_notify(move |row| {
            let sel = row.selected() as usize;
            let offset = usize::from(!es_nueva);
            let nuevo_esq = if sel < offset {
                None
            } else {
                cfg.esquemas.get(sel - offset)
            };
            {
                let mut g = est.borrow_mut();
                g.esquema = nuevo_esq.map(|e| e.id.clone());
                if let Some(e) = nuevo_esq {
                    if g.sobretitulo.trim().is_empty() && !e.titulo_ficha.is_empty() {
                        g.sobretitulo = e.titulo_ficha.clone();
                        e_sobre_c.set_text(&g.sobretitulo);
                    }
                    for c in &e.campos {
                        let existe = g.items.iter().any(|it| match it {
                            ItemFicha::Campo { clave, .. } => {
                                orbital_vault::fold(clave) == orbital_vault::fold(&c.clave)
                            }
                            _ => false,
                        });
                        if !existe {
                            g.items.push(ItemFicha::Campo {
                                clave: c.clave.clone(),
                                valor: String::new(),
                            });
                        }
                    }
                }
            }
            if let Some(cb) = rec.borrow().as_ref() {
                cb();
            }
        });
    }

    // 5. Etiquetas y colores por ficha.
    let g_extra = adw::PreferencesGroup::builder()
        .title("Etiquetas y colores")
        .build();
    let e_tags = adw::EntryRow::builder()
        .title("Etiquetas (separadas por coma)")
        .text(estado.borrow().tags.join(", "))
        .build();
    {
        let est = estado.clone();
        e_tags.connect_changed(move |r| {
            est.borrow_mut().tags = r
                .text()
                .split(',')
                .map(|s| s.trim().trim_start_matches('#').to_owned())
                .filter(|s| !s.is_empty())
                .collect();
        });
    }
    let sw_tags = adw::SwitchRow::builder()
        .title("Mostrar etiquetas en la tarjeta")
        .active(estado.borrow().mostrar_tags)
        .build();
    {
        let est = estado.clone();
        sw_tags.connect_active_notify(move |r| {
            est.borrow_mut().mostrar_tags = r.is_active();
        });
    }
    let exp_col = adw::ExpanderRow::builder()
        .title("Colores de esta ficha (opcional)")
        .subtitle("Hex #rrggbb; vacío usa los colores del tema")
        .build();
    for (titulo, leer, escribir) in [
        (
            "Fondo",
            Box::new(|c: &ColoresFicha| c.fondo.clone())
                as Box<dyn Fn(&ColoresFicha) -> Option<String>>,
            Box::new(|c: &mut ColoresFicha, v: Option<String>| c.fondo = v)
                as Box<dyn Fn(&mut ColoresFicha, Option<String>)>,
        ),
        (
            "Texto",
            Box::new(|c: &ColoresFicha| c.texto.clone()),
            Box::new(|c: &mut ColoresFicha, v: Option<String>| c.texto = v),
        ),
        (
            "Fondo de sección",
            Box::new(|c: &ColoresFicha| c.seccion.clone()),
            Box::new(|c: &mut ColoresFicha, v: Option<String>| c.seccion = v),
        ),
        (
            "Texto de sección",
            Box::new(|c: &ColoresFicha| c.texto_seccion.clone()),
            Box::new(|c: &mut ColoresFicha, v: Option<String>| c.texto_seccion = v),
        ),
        (
            "Borde",
            Box::new(|c: &ColoresFicha| c.borde.clone()),
            Box::new(|c: &mut ColoresFicha, v: Option<String>| c.borde = v),
        ),
    ] {
        let er = adw::EntryRow::builder()
            .title(titulo)
            .text(leer(&estado.borrow().colores).as_deref().unwrap_or(""))
            .build();
        let est = estado.clone();
        er.connect_changed(move |r| {
            let t = r.text().trim().to_owned();
            let val = if t.is_empty() {
                None
            } else {
                orbital_vault::iconos_catalogo::normalizar_color(&t)
            };
            if t.is_empty() || val.is_some() {
                escribir(&mut est.borrow_mut().colores, val);
            }
        });
        exp_col.add_row(&er);
    }
    g_extra.add(&e_tags);
    g_extra.add(&sw_tags);
    g_extra.add(&exp_col);
    contenido.append(&g_extra);

    // 6. Pie: Guardar como esquema / Quitar ficha.
    let pie = gtk::Box::builder()
        .orientation(gtk::Orientation::Horizontal)
        .spacing(8)
        .build();
    let btn_save_schema = gtk::Button::builder()
        .label("Guardar como esquema")
        .tooltip_text("Guarda esta estructura como esquema reutilizable en .orbital/fichas.yaml")
        .build();
    {
        let est = estado.clone();
        let cb = on_accion.clone();
        btn_save_schema.connect_clicked(move |_| {
            let f = est.borrow().clone();
            let nombre = if !f.sobretitulo.trim().is_empty() {
                f.sobretitulo.trim().to_owned()
            } else if !f.titulo.trim().is_empty() {
                f.titulo.trim().to_owned()
            } else {
                "Ficha personalizada".to_owned()
            };
            let id = orbital_vault::fold(&nombre).replace(' ', "-");
            let mut ultima_sec = String::new();
            let mut campos = Vec::new();
            for it in &f.items {
                match it {
                    ItemFicha::Seccion(s) => ultima_sec = s.clone(),
                    ItemFicha::Campo { clave, .. } if !clave.trim().is_empty() => {
                        let mut c =
                            CampoEsquema::nuevo(clave.trim(), clave.trim(), TipoCampoFicha::Texto);
                        c.seccion = std::mem::take(&mut ultima_sec);
                        campos.push(c);
                    }
                    _ => {}
                }
            }
            let esq = EsquemaFicha {
                id,
                nombre: nombre.clone(),
                carpeta: "wiki".into(),
                patron_archivo: "{nombre}".into(),
                etiqueta: orbital_vault::fold(&nombre).replace(' ', "-"),
                titulo_ficha: nombre,
                propiedades_imagen: vec!["cover".into()],
                secciones_cuerpo: vec!["Resumen".into(), "Notas".into()],
                campos,
                colores: f.colores.clone(),
            };
            cb(AccionEditorFicha::GuardarComoEsquema(esq));
        });
    }
    pie.append(&btn_save_schema);

    if existente && !es_nueva {
        let esp = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        esp.set_hexpand(true);
        pie.append(&esp);
        let btn_del = gtk::Button::builder()
            .label("Quitar ficha")
            .css_classes(["destructive-action"])
            .build();
        let est = estado.clone();
        let cb = on_accion.clone();
        let d = dialog.clone();
        btn_del.connect_clicked(move |_| {
            let origen = est.borrow().origen.clone();
            cb(AccionEditorFicha::QuitarFicha(origen));
            d.close();
        });
        pie.append(&btn_del);
    }
    contenido.append(&pie);

    // Acción principal (Guardar / Crear nota).
    {
        let est = estado.clone();
        let cfg = config.clone();
        let cb = on_accion.clone();
        let d = dialog.clone();
        btn_ok.connect_clicked(move |_| {
            let mut f = est.borrow().clone();
            // Limpiar filas vacías sin clave e imágenes vacías.
            f.imagenes.retain(|im| !im.imagen.trim().is_empty());
            f.items.retain(|it| match it {
                ItemFicha::Seccion(s) => !s.trim().is_empty(),
                ItemFicha::Campo { clave, .. } => !clave.trim().is_empty(),
            });
            let esq = f.esquema.as_deref().and_then(|id| cfg.esquema(id)).cloned();
            if es_nueva {
                let esq_uso = esq
                    .or_else(|| cfg.esquemas.first().cloned())
                    .unwrap_or_else(|| EsquemaFicha {
                        id: "articulo".into(),
                        nombre: "Artículo".into(),
                        carpeta: "wiki".into(),
                        patron_archivo: "{nombre}".into(),
                        etiqueta: "articulo".into(),
                        titulo_ficha: String::new(),
                        propiedades_imagen: vec!["cover".into()],
                        secciones_cuerpo: vec!["Resumen".into()],
                        campos: Vec::new(),
                        colores: ColoresFicha::default(),
                    });
                cb(AccionEditorFicha::CrearNota(esq_uso, f));
            } else {
                cb(AccionEditorFicha::GuardarEnNota(f, esq));
            }
            d.close();
        });
    }

    let scroller = gtk::ScrolledWindow::builder()
        .vexpand(true)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .child(&contenido)
        .build();
    let vbox = gtk::Box::new(gtk::Orientation::Vertical, 0);
    vbox.append(&bar);
    vbox.append(&scroller);
    dialog.set_child(Some(&vbox));
    dialog.present(Some(parent));
    e_titulo.grab_focus();
}
