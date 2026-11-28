//! Panel lateral derecho «Poesía y Rap» (`020a`): se construye de forma perezosa al abrir su
//! modo por primera vez (0 ms al arranque).
//!
//! Analiza los bloques ` ```poema ` y ` ```letra ` de la nota abierta, muestra escansión / barras
//! clicables (saltan a la línea exacta en Código), recursos literarios o métricas de rap, control
//! de seseo/yeísmo rioplatense, interruptor de resaltado en Código y un buscador de rimas 100 %
//! offline (consonantes, asonantes y multisilábicas).

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use gtk::glib;
use orbital_poesia::{
    AnalisisLirico, BloqueLirico, ModoLirico, analizar_bloque, buscador::buscar_rimas,
    extraer_bloques_markdown,
};

type IrLineaFn = Box<dyn Fn(usize)>;
type InsertarFn = Box<dyn Fn(ModoLirico)>;
type CambioConfigFn = Box<dyn Fn()>;
type CopiarFn = Box<dyn Fn(&str)>;

struct Inner {
    root: gtk::Box,
    estado_vacio: gtk::Box,
    contenido: gtk::Box,
    selector_bloques: gtk::DropDown,
    cambiando_selector: Cell<bool>,
    bloques: RefCell<Vec<BloqueLirico>>,
    vocabulario_boveda: RefCell<Vec<String>>,
    resumen_titulo: gtk::Label,
    resumen_detalle: gtk::Label,
    lista_versos: gtk::ListBox,
    titulo_extra: gtk::Label,
    lista_extra: gtk::ListBox,
    buscador_entrada: gtk::SearchEntry,
    buscador_info: gtk::Label,
    buscador_resultados: gtk::Box,
    al_ir_linea: RefCell<Option<IrLineaFn>>,
    al_insertar: RefCell<Option<InsertarFn>>,
    al_cambiar_config: RefCell<Option<CambioConfigFn>>,
    al_copiar: RefCell<Option<CopiarFn>>,
}

#[derive(Clone)]
pub struct PanelPoesia(Rc<Inner>);

fn titulo_seccion(texto: &str) -> gtk::Label {
    gtk::Label::builder()
        .label(texto)
        .xalign(0.0)
        .css_classes(["orbital-right-heading"])
        .margin_top(6)
        .build()
}

impl PanelPoesia {
    pub fn new() -> Self {
        let caja_scroll = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(10)
            .margin_top(10)
            .margin_bottom(16)
            .margin_start(12)
            .margin_end(12)
            .build();

        let titulo = titulo_seccion("POESÍA Y RAP");
        caja_scroll.append(&titulo);

        // Interruptores rápidos (seseo/yeísmo rioplatense y resaltado en Código).
        let controles = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(4)
            .build();
        let sw_resaltar = gtk::CheckButton::builder()
            .label("Resaltar rimas en Código")
            .active(crate::editor::poesia::resaltado_activo())
            .build();
        let sw_seseo = gtk::CheckButton::builder()
            .label("Seseo / yeísmo (rioplatense)")
            .active(crate::editor::poesia::seseo_activo())
            .build();
        controles.append(&sw_resaltar);
        controles.append(&sw_seseo);
        caja_scroll.append(&controles);

        // Estado vacío cuando la nota no tiene todavía un bloque ```poema ni ```letra.
        let estado_vacio = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(8)
            .margin_top(6)
            .build();
        let msg_vacio = gtk::Label::builder()
            .label(
                "Esta nota todavía no tiene un bloque ```poema ni ```letra. Insertá uno para ver la métrica, las rimas multisilábicas y los recursos literarios.",
            )
            .wrap(true)
            .xalign(0.0)
            .css_classes(["orbital-context-empty"])
            .build();
        let fila_btns = gtk::Box::builder()
            .orientation(gtk::Orientation::Horizontal)
            .spacing(6)
            .build();
        let btn_poema = gtk::Button::builder()
            .label("+ Poema")
            .css_classes(["pill"])
            .build();
        let btn_letra = gtk::Button::builder()
            .label("+ Letra / Rap")
            .css_classes(["pill", "suggested-action"])
            .build();
        fila_btns.append(&btn_poema);
        fila_btns.append(&btn_letra);
        estado_vacio.append(&msg_vacio);
        estado_vacio.append(&fila_btns);
        caja_scroll.append(&estado_vacio);

        // Contenido activo cuando hay al menos un bloque lírico.
        let contenido = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(8)
            .visible(false)
            .build();

        let selector_bloques = gtk::DropDown::from_strings(&[]);
        selector_bloques.set_visible(false);
        selector_bloques.update_property(&[gtk::accessible::Property::Label(
            "Bloque de poema o letra a analizar",
        )]);
        contenido.append(&selector_bloques);

        let resumen_titulo = gtk::Label::builder()
            .xalign(0.0)
            .wrap(true)
            .css_classes(["heading"])
            .build();
        let resumen_detalle = gtk::Label::builder()
            .xalign(0.0)
            .wrap(true)
            .css_classes(["dim-label", "caption"])
            .build();
        contenido.append(&resumen_titulo);
        contenido.append(&resumen_detalle);

        let lista_versos = gtk::ListBox::builder()
            .selection_mode(gtk::SelectionMode::None)
            .css_classes(["boxed-list"])
            .build();
        lista_versos.update_property(&[gtk::accessible::Property::Label(
            "Escansión verso por verso",
        )]);
        contenido.append(&titulo_seccion("VERSOS Y MÉTRICA"));
        contenido.append(&lista_versos);

        let titulo_extra = titulo_seccion("RECURSOS LITERARIOS");
        let lista_extra = gtk::ListBox::builder()
            .selection_mode(gtk::SelectionMode::None)
            .css_classes(["boxed-list"])
            .build();
        contenido.append(&titulo_extra);
        contenido.append(&lista_extra);

        caja_scroll.append(&contenido);

        // Buscador de rimas offline (siempre disponible, incluso sin bloque abierto).
        caja_scroll.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        caja_scroll.append(&titulo_seccion("BUSCADOR DE RIMAS (OFFLINE)"));
        let buscador_entrada = gtk::SearchEntry::builder()
            .placeholder_text("Palabra o frase (ej. corazón, fuego lento)…")
            .build();
        buscador_entrada.update_property(&[gtk::accessible::Property::Label(
            "Buscar rimas consonantes, asonantes y multisilábicas",
        )]);
        let buscador_info = gtk::Label::builder()
            .xalign(0.0)
            .wrap(true)
            .css_classes(["dim-label", "caption"])
            .visible(false)
            .build();
        let buscador_resultados = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(6)
            .build();
        caja_scroll.append(&buscador_entrada);
        caja_scroll.append(&buscador_info);
        caja_scroll.append(&buscador_resultados);

        let scroller = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vexpand(true)
            .child(&caja_scroll)
            .build();
        let root = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .vexpand(true)
            .build();
        root.append(&scroller);

        let this = Self(Rc::new(Inner {
            root,
            estado_vacio,
            contenido,
            selector_bloques,
            cambiando_selector: Cell::new(false),
            bloques: RefCell::new(Vec::new()),
            vocabulario_boveda: RefCell::new(Vec::new()),
            resumen_titulo,
            resumen_detalle,
            lista_versos,
            titulo_extra,
            lista_extra,
            buscador_entrada,
            buscador_info,
            buscador_resultados,
            al_ir_linea: RefCell::new(None),
            al_insertar: RefCell::new(None),
            al_cambiar_config: RefCell::new(None),
            al_copiar: RefCell::new(None),
        }));

        // Señales de controles.
        {
            let weak = Rc::downgrade(&this.0);
            btn_poema.connect_clicked(move |_| {
                if let Some(i) = weak.upgrade()
                    && let Some(f) = i.al_insertar.borrow().as_ref()
                {
                    f(ModoLirico::Poema);
                }
            });
            let weak2 = Rc::downgrade(&this.0);
            btn_letra.connect_clicked(move |_| {
                if let Some(i) = weak2.upgrade()
                    && let Some(f) = i.al_insertar.borrow().as_ref()
                {
                    f(ModoLirico::Letra);
                }
            });
        }
        {
            let weak = Rc::downgrade(&this.0);
            sw_resaltar.connect_toggled(move |cb| {
                let on = cb.is_active();
                crate::editor::poesia::set_resaltado_activo(on);
                glib::spawn_future_local(async move {
                    let _ = gtk::gio::spawn_blocking(move || {
                        let mut s = crate::state::AppState::load();
                        s.disable_lyric_highlight = !on;
                        s.save()
                    })
                    .await;
                });
                if let Some(i) = weak.upgrade()
                    && let Some(f) = i.al_cambiar_config.borrow().as_ref()
                {
                    f();
                }
            });
            let weak2 = Rc::downgrade(&this.0);
            sw_seseo.connect_toggled(move |cb| {
                let on = cb.is_active();
                crate::editor::poesia::set_seseo_activo(on);
                glib::spawn_future_local(async move {
                    let _ = gtk::gio::spawn_blocking(move || {
                        let mut s = crate::state::AppState::load();
                        s.disable_lyric_seseo = !on;
                        s.save()
                    })
                    .await;
                });
                if let Some(i) = weak2.upgrade() {
                    let p = PanelPoesia(i.clone());
                    p.mostrar_bloque_actual();
                    p.ejecutar_busqueda_rimas();
                    if let Some(f) = i.al_cambiar_config.borrow().as_ref() {
                        f();
                    }
                }
            });
        }
        {
            let weak = Rc::downgrade(&this.0);
            this.0.selector_bloques.connect_selected_notify(move |_| {
                if let Some(i) = weak.upgrade()
                    && !i.cambiando_selector.get()
                {
                    PanelPoesia(i).mostrar_bloque_actual();
                }
            });
        }
        {
            let weak = Rc::downgrade(&this.0);
            this.0.buscador_entrada.connect_search_changed(move |_| {
                if let Some(i) = weak.upgrade() {
                    PanelPoesia(i).ejecutar_busqueda_rimas();
                }
            });
        }

        this
    }

    pub fn widget(&self) -> &gtk::Box {
        &self.0.root
    }

    pub fn connect_ir_linea(&self, f: impl Fn(usize) + 'static) {
        *self.0.al_ir_linea.borrow_mut() = Some(Box::new(f));
    }

    pub fn connect_insertar(&self, f: impl Fn(ModoLirico) + 'static) {
        *self.0.al_insertar.borrow_mut() = Some(Box::new(f));
    }

    pub fn connect_cambiar_config(&self, f: impl Fn() + 'static) {
        *self.0.al_cambiar_config.borrow_mut() = Some(Box::new(f));
    }

    pub fn connect_copiar(&self, f: impl Fn(&str) + 'static) {
        *self.0.al_copiar.borrow_mut() = Some(Box::new(f));
    }

    /// Vocabulario extra de la bóveda para enriquecer el buscador de rimas offline.
    pub fn set_vocabulario(&self, palabras: Vec<String>) {
        *self.0.vocabulario_boveda.borrow_mut() = palabras;
    }

    /// Actualiza el panel a partir del texto de la nota abierta y la línea actual del cursor.
    pub fn actualizar(&self, texto_nota: &str, linea_cursor: usize) {
        let bloques = extraer_bloques_markdown(texto_nota);
        let i = &self.0;
        if bloques.is_empty() {
            i.bloques.borrow_mut().clear();
            i.estado_vacio.set_visible(true);
            i.contenido.set_visible(false);
            return;
        }
        i.estado_vacio.set_visible(false);
        i.contenido.set_visible(true);

        // Elegir el bloque que contiene `linea_cursor` (o el primero si el cursor está afuera).
        let activo = bloques
            .iter()
            .position(|b| {
                let cant_lineas = b.texto.lines().count().max(1);
                linea_cursor >= b.linea_inicio.saturating_sub(1)
                    && linea_cursor <= b.linea_inicio + cant_lineas + 1
            })
            .unwrap_or(0);

        let etiquetas: Vec<String> = bloques
            .iter()
            .enumerate()
            .map(|(idx, b)| {
                format!(
                    "{} #{} (línea {})",
                    b.modo.etiqueta(),
                    idx + 1,
                    b.linea_inicio
                )
            })
            .collect();
        let refs: Vec<&str> = etiquetas.iter().map(String::as_str).collect();
        i.cambiando_selector.set(true);
        i.selector_bloques
            .set_model(Some(&gtk::StringList::new(&refs)));
        i.selector_bloques.set_selected(activo as u32);
        i.selector_bloques.set_visible(bloques.len() > 1);
        i.cambiando_selector.set(false);

        *i.bloques.borrow_mut() = bloques;
        self.mostrar_bloque_actual();
    }

    fn mostrar_bloque_actual(&self) {
        let i = &self.0;
        let idx = i.selector_bloques.selected() as usize;
        let bloque = i.bloques.borrow().get(idx).cloned();
        let Some(bloque) = bloque else {
            return;
        };
        let analisis = analizar_bloque(
            &bloque.texto,
            bloque.modo,
            crate::editor::poesia::config_actual(),
        );
        self.poblar_analisis(&bloque, &analisis);
    }

    fn poblar_analisis(&self, bloque: &BloqueLirico, a: &AnalisisLirico) {
        let i = &self.0;
        i.resumen_titulo
            .set_label(&format!("{} · {}", a.modo.etiqueta(), a.forma_general));

        let detalle = match a.modo {
            ModoLirico::Poema => {
                let mut partes = Vec::new();
                if !a.esquema_completo.is_empty() {
                    partes.push(format!("Esquema: {}", a.esquema_completo));
                }
                partes.push(format!("Rima: {}", a.tipo_rima_predominante.etiqueta()));
                if a.metro_dominante > 0 {
                    partes.push(format!(
                        "Metro: {} ({} síl.)",
                        a.nombre_metro_dominante, a.metro_dominante
                    ));
                }
                partes.join(" · ")
            }
            ModoLirico::Letra => {
                format!(
                    "Densidad de rima: {:.0} % · Multi máx.: {} síl. · Promedio: {:.1} síl./barra · Variedad léxica: {:.0} %{}",
                    a.rap.densidad_rima_pct,
                    a.rap.multi_mas_larga,
                    a.rap.promedio_silabas,
                    a.rap.variedad_lexica_pct,
                    if a.rap.barras_desbalanceadas > 0 {
                        format!(" · {} barra(s) fuera de flow", a.rap.barras_desbalanceadas)
                    } else {
                        String::new()
                    }
                )
            }
        };
        i.resumen_detalle.set_label(&detalle);

        while let Some(c) = i.lista_versos.first_child() {
            i.lista_versos.remove(&c);
        }
        for l in &a.lineas {
            if let Some(sec) = &l.seccion {
                let lbl = gtk::Label::builder()
                    .label(format!("[{sec}]"))
                    .xalign(0.0)
                    .css_classes(["orbital-pink", "caption-heading"])
                    .margin_top(6)
                    .margin_bottom(2)
                    .margin_start(8)
                    .margin_end(8)
                    .build();
                i.lista_versos.append(&lbl);
                continue;
            }
            let Some(m) = &l.metrica else {
                continue;
            };
            let linea_doc = bloque.linea_inicio + l.indice_linea;
            let mut sub = format!("{} síl.", m.silabas_metricas);
            if m.sinalefas > 0 {
                sub.push_str(&format!(" ({}‿)", m.sinalefas));
            }
            if let Some(ac) = m.acento_final
                && ac.ajuste_final() != 0
            {
                sub.push_str(&format!(" · {}", ac.etiqueta()));
            }
            if !l.letra_rima.is_empty() && l.letra_rima != "-" {
                sub.push_str(&format!(" · rima {}", l.letra_rima));
            }
            if let Some(rit) = &l.ritmo {
                sub.push_str(&format!(" · {rit}"));
            }
            if let Some(av) = l.balance_flow.aviso() {
                sub.push_str(&format!(" · ⚠ {av}"));
            }
            let texto_corto = if m.sinalefas > 0 && a.modo == ModoLirico::Poema {
                &m.texto_escandido
            } else {
                &l.texto
            };
            let btn = gtk::Button::builder()
                .css_classes(["flat"])
                .halign(gtk::Align::Fill)
                .build();
            let row_box = gtk::Box::builder()
                .orientation(gtk::Orientation::Vertical)
                .spacing(2)
                .margin_top(4)
                .margin_bottom(4)
                .build();
            let l1 = gtk::Label::builder()
                .label(format!("{:>2}. {texto_corto}", l.numero_verso.unwrap_or(0)))
                .xalign(0.0)
                .ellipsize(gtk::pango::EllipsizeMode::End)
                .build();
            let l2 = gtk::Label::builder()
                .label(&sub)
                .xalign(0.0)
                .wrap(true)
                .css_classes(["dim-label", "caption"])
                .build();
            row_box.append(&l1);
            row_box.append(&l2);
            btn.set_child(Some(&row_box));
            btn.update_property(&[gtk::accessible::Property::Label(&format!(
                "Ir al verso {}: {texto_corto}. {sub}",
                l.numero_verso.unwrap_or(0)
            ))]);
            let weak = Rc::downgrade(&self.0);
            btn.connect_clicked(move |_| {
                if let Some(inner) = weak.upgrade()
                    && let Some(f) = inner.al_ir_linea.borrow().as_ref()
                {
                    f(linea_doc);
                }
            });
            i.lista_versos.append(&btn);
        }

        // Sección inferior: recursos literarios (y estrofas/patrones detectados).
        while let Some(c) = i.lista_extra.first_child() {
            i.lista_extra.remove(&c);
        }
        i.titulo_extra.set_label(match a.modo {
            ModoLirico::Poema => "RECURSOS LITERARIOS",
            ModoLirico::Letra => "RECURSOS Y CADENAS MULTISILÁBICAS",
        });

        // En modo Rap, resumir primero las cadenas multisilábicas encontradas (≥2 sílabas).
        let mut hay_extra = false;
        if a.modo == ModoLirico::Letra {
            let mut cadenas: Vec<(usize, String, usize)> = Vec::new();
            for l in &a.lineas {
                for t in &l.tramos_rima {
                    if t.longitud_silabas >= 2
                        && let Some(frag) = l.texto.get(t.rango.clone())
                    {
                        cadenas.push((
                            t.longitud_silabas,
                            format!("«{frag}» ({})", t.patron),
                            bloque.linea_inicio + l.indice_linea,
                        ));
                    }
                }
            }
            cadenas.sort_by_key(|a| std::cmp::Reverse(a.0));
            for (len_s, desc, linea_doc) in cadenas.into_iter().take(8) {
                hay_extra = true;
                let btn = self.boton_salto(&format!("Multi {len_s} síl."), &desc, linea_doc);
                i.lista_extra.append(&btn);
            }
        }

        for r in a.recursos.iter().take(16) {
            hay_extra = true;
            let linea_doc = bloque.linea_inicio + r.linea_bloque.saturating_sub(1);
            let btn = self.boton_salto(r.tipo.nombre(), &r.detalle, linea_doc);
            i.lista_extra.append(&btn);
        }
        if !hay_extra {
            let vacio = gtk::Label::builder()
                .label("Sin recursos destacados todavía.")
                .xalign(0.0)
                .margin_top(6)
                .margin_bottom(6)
                .margin_start(8)
                .css_classes(["orbital-context-empty"])
                .build();
            i.lista_extra.append(&vacio);
        }
    }

    fn boton_salto(&self, titulo: &str, detalle: &str, linea_doc: usize) -> gtk::Button {
        let btn = gtk::Button::builder()
            .css_classes(["flat"])
            .halign(gtk::Align::Fill)
            .build();
        let b = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(2)
            .margin_top(4)
            .margin_bottom(4)
            .build();
        b.append(
            &gtk::Label::builder()
                .label(titulo)
                .xalign(0.0)
                .css_classes(["caption-heading"])
                .build(),
        );
        b.append(
            &gtk::Label::builder()
                .label(detalle)
                .xalign(0.0)
                .wrap(true)
                .css_classes(["dim-label", "caption"])
                .build(),
        );
        btn.set_child(Some(&b));
        let weak = Rc::downgrade(&self.0);
        btn.connect_clicked(move |_| {
            if let Some(inner) = weak.upgrade()
                && let Some(f) = inner.al_ir_linea.borrow().as_ref()
            {
                f(linea_doc);
            }
        });
        btn
    }

    fn ejecutar_busqueda_rimas(&self) {
        let i = &self.0;
        let consulta = i.buscador_entrada.text().trim().to_owned();
        while let Some(c) = i.buscador_resultados.first_child() {
            i.buscador_resultados.remove(&c);
        }
        if consulta.is_empty() {
            i.buscador_info.set_visible(false);
            return;
        }
        let seseo = crate::editor::poesia::seseo_activo();
        let vocab = i.vocabulario_boveda.borrow().clone();
        let weak = Rc::downgrade(&self.0);
        glib::spawn_future_local(async move {
            let res = gtk::gio::spawn_blocking(move || buscar_rimas(&consulta, &vocab, seseo, 18))
                .await
                .unwrap_or_default();
            let Some(inner) = weak.upgrade() else {
                return;
            };
            // Descartar si el usuario siguió escribiendo.
            if inner.buscador_entrada.text().trim() != res.consulta {
                return;
            }
            let panel = PanelPoesia(inner.clone());
            inner.buscador_info.set_label(&format!(
                "Patrón vocálico: {} · Terminación: -{}",
                res.patron_vocalico, res.terminacion_fonetica
            ));
            inner.buscador_info.set_visible(true);
            while let Some(c) = inner.buscador_resultados.first_child() {
                inner.buscador_resultados.remove(&c);
            }
            panel.agregar_grupo_rimas("Consonantes", &res.consonantes);
            panel.agregar_grupo_rimas("Multisilábicas", &res.multisilabicas);
            panel.agregar_grupo_rimas("Asonantes", &res.asonantes);
            if res.consonantes.is_empty()
                && res.multisilabicas.is_empty()
                && res.asonantes.is_empty()
            {
                inner.buscador_resultados.append(
                    &gtk::Label::builder()
                        .label("No se encontraron rimas en el léxico local.")
                        .xalign(0.0)
                        .css_classes(["orbital-context-empty"])
                        .build(),
                );
            }
        });
    }

    fn agregar_grupo_rimas(&self, titulo: &str, palabras: &[String]) {
        if palabras.is_empty() {
            return;
        }
        let i = &self.0;
        i.buscador_resultados.append(
            &gtk::Label::builder()
                .label(titulo)
                .xalign(0.0)
                .css_classes(["caption-heading", "dim-label"])
                .build(),
        );
        let flow = gtk::FlowBox::builder()
            .selection_mode(gtk::SelectionMode::None)
            .column_spacing(5)
            .row_spacing(5)
            .max_children_per_line(4)
            .homogeneous(false)
            .build();
        for p in palabras {
            let btn = gtk::Button::builder()
                .label(p)
                .css_classes(["pill", "flat"])
                .tooltip_text("Copiar rima al portapapeles")
                .build();
            let palabra = p.clone();
            let weak = Rc::downgrade(&self.0);
            btn.connect_clicked(move |_| {
                if let Some(inner) = weak.upgrade()
                    && let Some(f) = inner.al_copiar.borrow().as_ref()
                {
                    f(&palabra);
                }
            });
            flow.append(&btn);
        }
        i.buscador_resultados.append(&flow);
    }
}
