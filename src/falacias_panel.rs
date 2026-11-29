//! Panel lateral derecho «Lógica y Falacias» (`022`): se construye de forma perezosa al abrir su
//! modo por primera vez (0 ms al arranque).
//!
//! Analiza cualquier nota abierta (y sus bloques ```` ```argumento ````) con:
//! - Puntaje de solidez argumentativa (`0..=100`) y desglose Toulmin (Tesis, Premisas, Evidencias,
//!   Objeciones, Matices, Conclusiones).
//! - Esquemas de lógica proposicional formal válidos (Modus Ponens, Modus Tollens, Silogismos).
//! - Falacias detectadas con filtro de confianza (*Todas* / *Alta y media*), salto directo a la
//!   oración en Código, pregunta crítica, reformulación y botón «Descartar» por nota.
//! - Interruptor «Subrayar falacias en Código» (**apagado por defecto**).
//! - Guía rápida offline y buscable con las 23 falacias de los 3 ejes MAFALDA.

use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::rc::Rc;

use adw::prelude::*;
use orbital_falacias::{
    AnalisisArgumentativo, Confianza, EjeFalacia, analizar_documento, buscar_catalogo,
};

type SaltarFn = Box<dyn Fn(usize, usize, usize)>;
type DescartarFn = Box<dyn Fn(String)>;
type SimpleFn = Box<dyn Fn()>;

struct Inner {
    root: gtk::Box,
    sw_subrayar: gtk::CheckButton,
    solo_alta_media: Cell<bool>,
    ultimo_texto: RefCell<String>,
    ultimos_descartados: RefCell<HashSet<String>>,
    solidez_titulo: gtk::Label,
    solidez_desglose: gtk::Label,
    toulmin_resumen: gtk::Label,
    sugerencias_label: gtk::Label,
    titulo_esquemas: gtk::Label,
    lista_esquemas: gtk::ListBox,
    titulo_hallazgos: gtk::Label,
    lista_hallazgos: gtk::ListBox,
    guia_entrada: gtk::SearchEntry,
    guia_eje: Cell<Option<EjeFalacia>>,
    guia_resultados: gtk::Box,
    al_saltar: RefCell<Option<SaltarFn>>,
    al_descartar: RefCell<Option<DescartarFn>>,
    al_insertar: RefCell<Option<SimpleFn>>,
    al_cambiar_subrayado: RefCell<Option<SimpleFn>>,
    al_refrescar: RefCell<Option<SimpleFn>>,
}

#[derive(Clone)]
pub struct PanelFalacias(Rc<Inner>);

fn titulo_seccion(texto: &str) -> gtk::Label {
    gtk::Label::builder()
        .label(texto)
        .xalign(0.0)
        .css_classes(["orbital-right-heading"])
        .margin_top(6)
        .build()
}

impl PanelFalacias {
    pub fn new() -> Self {
        let caja_scroll = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(10)
            .margin_top(10)
            .margin_bottom(16)
            .margin_start(12)
            .margin_end(12)
            .build();

        caja_scroll.append(&titulo_seccion("LÓGICA Y FALACIAS"));

        // Controles principales.
        let sw_subrayar = gtk::CheckButton::builder()
            .label("Subrayar falacias en Código")
            .active(crate::editor::falacias::subrayado_activo())
            .build();
        let sw_filtro = gtk::CheckButton::builder()
            .label("Solo confianza alta y media")
            .active(false)
            .build();

        let fila_btns = gtk::Box::builder()
            .orientation(gtk::Orientation::Horizontal)
            .spacing(6)
            .build();
        let btn_insertar = gtk::Button::builder()
            .label("+ Bloque argumento")
            .css_classes(["pill", "suggested-action"])
            .build();
        let btn_refrescar = gtk::Button::builder()
            .label("Analizar")
            .tooltip_text("Volver a analizar la nota abierta")
            .css_classes(["pill"])
            .build();
        fila_btns.append(&btn_insertar);
        fila_btns.append(&btn_refrescar);

        caja_scroll.append(&sw_subrayar);
        caja_scroll.append(&sw_filtro);
        caja_scroll.append(&fila_btns);

        // Resumen de solidez y Toulmin.
        let solidez_titulo = gtk::Label::builder()
            .label("Abrí una nota para analizar su argumentación.")
            .xalign(0.0)
            .wrap(true)
            .css_classes(["heading"])
            .build();
        let solidez_desglose = gtk::Label::builder()
            .xalign(0.0)
            .wrap(true)
            .css_classes(["dim-label", "caption"])
            .visible(false)
            .build();
        let toulmin_resumen = gtk::Label::builder()
            .xalign(0.0)
            .wrap(true)
            .css_classes(["caption"])
            .visible(false)
            .build();
        let sugerencias_label = gtk::Label::builder()
            .xalign(0.0)
            .wrap(true)
            .css_classes(["dim-label", "caption"])
            .visible(false)
            .build();

        caja_scroll.append(&solidez_titulo);
        caja_scroll.append(&solidez_desglose);
        caja_scroll.append(&toulmin_resumen);
        caja_scroll.append(&sugerencias_label);

        // Esquemas formales válidos.
        let titulo_esquemas = titulo_seccion("ESQUEMAS FORMALES VÁLIDOS");
        titulo_esquemas.set_visible(false);
        let lista_esquemas = gtk::ListBox::builder()
            .selection_mode(gtk::SelectionMode::None)
            .css_classes(["boxed-list"])
            .visible(false)
            .build();
        lista_esquemas.update_property(&[gtk::accessible::Property::Label(
            "Esquemas de lógica formal válidos detectados",
        )]);
        caja_scroll.append(&titulo_esquemas);
        caja_scroll.append(&lista_esquemas);

        // Falacias detectadas.
        let titulo_hallazgos = titulo_seccion("FALACIAS Y ALERTAS LÓGICAS");
        let lista_hallazgos = gtk::ListBox::builder()
            .selection_mode(gtk::SelectionMode::None)
            .css_classes(["boxed-list"])
            .build();
        lista_hallazgos.update_property(&[gtk::accessible::Property::Label(
            "Falacias y alertas lógicas detectadas en la nota",
        )]);
        caja_scroll.append(&titulo_hallazgos);
        caja_scroll.append(&lista_hallazgos);

        // Guía rápida offline (MAFALDA 3 ejes).
        caja_scroll.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        caja_scroll.append(&titulo_seccion("GUÍA RÁPIDA DE FALACIAS (OFFLINE)"));
        let guia_entrada = gtk::SearchEntry::builder()
            .placeholder_text("Buscar (ej. ad hominem, dilema, circular)…")
            .build();
        guia_entrada.update_property(&[gtk::accessible::Property::Label(
            "Buscar en la guía offline de falacias",
        )]);

        let filtros_eje = gtk::Box::builder()
            .orientation(gtk::Orientation::Horizontal)
            .spacing(4)
            .build();
        let b_todos = gtk::ToggleButton::builder()
            .label("Todas")
            .active(true)
            .css_classes(["flat", "caption"])
            .build();
        let b_log = gtk::ToggleButton::builder()
            .label("Lógica")
            .css_classes(["flat", "caption"])
            .build();
        let b_cred = gtk::ToggleButton::builder()
            .label("Credib.")
            .tooltip_text("Credibilidad y ataques")
            .css_classes(["flat", "caption"])
            .build();
        let b_emo = gtk::ToggleButton::builder()
            .label("Emoción")
            .css_classes(["flat", "caption"])
            .build();
        b_log.set_group(Some(&b_todos));
        b_cred.set_group(Some(&b_todos));
        b_emo.set_group(Some(&b_todos));
        filtros_eje.append(&b_todos);
        filtros_eje.append(&b_log);
        filtros_eje.append(&b_cred);
        filtros_eje.append(&b_emo);

        let guia_resultados = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(6)
            .build();

        caja_scroll.append(&guia_entrada);
        caja_scroll.append(&filtros_eje);
        caja_scroll.append(&guia_resultados);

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
            sw_subrayar: sw_subrayar.clone(),
            solo_alta_media: Cell::new(false),
            ultimo_texto: RefCell::new(String::new()),
            ultimos_descartados: RefCell::new(HashSet::new()),
            solidez_titulo,
            solidez_desglose,
            toulmin_resumen,
            sugerencias_label,
            titulo_esquemas,
            lista_esquemas,
            titulo_hallazgos,
            lista_hallazgos,
            guia_entrada: guia_entrada.clone(),
            guia_eje: Cell::new(None),
            guia_resultados,
            al_saltar: RefCell::new(None),
            al_descartar: RefCell::new(None),
            al_insertar: RefCell::new(None),
            al_cambiar_subrayado: RefCell::new(None),
            al_refrescar: RefCell::new(None),
        }));

        // Señales.
        {
            let weak = Rc::downgrade(&this.0);
            sw_subrayar.connect_toggled(move |cb| {
                crate::editor::falacias::set_subrayado_activo(cb.is_active());
                if let Some(i) = weak.upgrade()
                    && let Some(f) = i.al_cambiar_subrayado.borrow().as_ref()
                {
                    f();
                }
            });
        }
        {
            let weak = Rc::downgrade(&this.0);
            sw_filtro.connect_toggled(move |cb| {
                if let Some(i) = weak.upgrade() {
                    i.solo_alta_media.set(cb.is_active());
                    let p = PanelFalacias(i);
                    let txt = p.0.ultimo_texto.borrow().clone();
                    let desc = p.0.ultimos_descartados.borrow().clone();
                    p.actualizar(&txt, &desc);
                }
            });
        }
        {
            let weak = Rc::downgrade(&this.0);
            btn_insertar.connect_clicked(move |_| {
                if let Some(i) = weak.upgrade()
                    && let Some(f) = i.al_insertar.borrow().as_ref()
                {
                    f();
                }
            });
        }
        {
            let weak = Rc::downgrade(&this.0);
            btn_refrescar.connect_clicked(move |_| {
                if let Some(i) = weak.upgrade()
                    && let Some(f) = i.al_refrescar.borrow().as_ref()
                {
                    f();
                }
            });
        }
        {
            let weak = Rc::downgrade(&this.0);
            guia_entrada.connect_search_changed(move |_| {
                if let Some(i) = weak.upgrade() {
                    PanelFalacias(i).refrescar_guia();
                }
            });
        }
        for (btn, eje) in [
            (b_todos, None),
            (b_log, Some(EjeFalacia::Logica)),
            (b_cred, Some(EjeFalacia::Credibilidad)),
            (b_emo, Some(EjeFalacia::Emocion)),
        ] {
            let weak = Rc::downgrade(&this.0);
            btn.connect_toggled(move |b| {
                if b.is_active()
                    && let Some(i) = weak.upgrade()
                {
                    i.guia_eje.set(eje);
                    PanelFalacias(i).refrescar_guia();
                }
            });
        }

        this.refrescar_guia();
        this
    }

    pub fn widget(&self) -> &gtk::Box {
        &self.0.root
    }

    pub fn sincronizar_toggle_subrayado(&self) {
        let on = crate::editor::falacias::subrayado_activo();
        if self.0.sw_subrayar.is_active() != on {
            self.0.sw_subrayar.set_active(on);
        }
    }

    pub fn connect_saltar(&self, f: impl Fn(usize, usize, usize) + 'static) {
        *self.0.al_saltar.borrow_mut() = Some(Box::new(f));
    }

    pub fn connect_descartar(&self, f: impl Fn(String) + 'static) {
        *self.0.al_descartar.borrow_mut() = Some(Box::new(f));
    }

    pub fn connect_insertar(&self, f: impl Fn() + 'static) {
        *self.0.al_insertar.borrow_mut() = Some(Box::new(f));
    }

    pub fn connect_cambiar_subrayado(&self, f: impl Fn() + 'static) {
        *self.0.al_cambiar_subrayado.borrow_mut() = Some(Box::new(f));
    }

    pub fn connect_refrescar(&self, f: impl Fn() + 'static) {
        *self.0.al_refrescar.borrow_mut() = Some(Box::new(f));
    }

    /// Analiza el texto completo de la nota y actualiza tarjetas, puntajes y esquemas.
    pub fn actualizar(&self, texto: &str, descartados: &HashSet<String>) {
        *self.0.ultimo_texto.borrow_mut() = texto.to_owned();
        *self.0.ultimos_descartados.borrow_mut() = descartados.clone();
        self.sincronizar_toggle_subrayado();
        let analisis = analizar_documento(texto, descartados);
        self.mostrar_analisis(&analisis);
    }

    fn mostrar_analisis(&self, a: &AnalisisArgumentativo) {
        let i = &self.0;
        if a.oraciones.is_empty() {
            i.solidez_titulo
                .set_label("Sin texto argumentativo todavía");
            i.solidez_desglose.set_visible(false);
            i.toulmin_resumen.set_visible(false);
            i.sugerencias_label.set_visible(false);
        } else {
            i.solidez_titulo.set_label(&format!(
                "Solidez: {}/100 · {}",
                a.solidez.total, a.solidez.etiqueta
            ));
            i.solidez_desglose.set_label(&format!(
                "Estructura {}/30 · Evidencia {}/25 · Balance {}/20 · Limpieza {}/25",
                a.solidez.estructura, a.solidez.evidencia, a.solidez.balance, a.solidez.limpieza
            ));
            i.solidez_desglose.set_visible(true);

            let t = &a.toulmin;
            i.toulmin_resumen.set_label(&format!(
                "Toulmin: {} tesis · {} prem. · {} evid. · {} objec. · {} matiz · {} concl.",
                t.tesis, t.premisas, t.evidencias, t.objeciones, t.matices, t.conclusiones
            ));
            i.toulmin_resumen.set_visible(true);

            if a.solidez.sugerencias.is_empty() {
                i.sugerencias_label.set_visible(false);
            } else {
                let texto_sug: String = a
                    .solidez
                    .sugerencias
                    .iter()
                    .take(2)
                    .map(|s| format!("• {s}"))
                    .collect::<Vec<_>>()
                    .join("\n");
                i.sugerencias_label.set_label(&texto_sug);
                i.sugerencias_label.set_visible(true);
            }
        }

        // Esquemas formales válidos.
        limpiar_lista(&i.lista_esquemas);
        let validos: Vec<_> = a.esquemas.iter().filter(|e| e.tipo.es_valido()).collect();
        i.titulo_esquemas.set_visible(!validos.is_empty());
        i.lista_esquemas.set_visible(!validos.is_empty());
        for e in validos {
            let fila = gtk::Box::builder()
                .orientation(gtk::Orientation::Vertical)
                .spacing(2)
                .margin_top(6)
                .margin_bottom(6)
                .margin_start(8)
                .margin_end(8)
                .build();
            let tit = gtk::Label::builder()
                .label(format!("✓ {} (L{})", e.tipo.nombre(), e.linea))
                .xalign(0.0)
                .wrap(true)
                .css_classes(["caption", "heading"])
                .build();
            let det = gtk::Label::builder()
                .label(&e.detalle)
                .xalign(0.0)
                .wrap(true)
                .css_classes(["dim-label", "caption"])
                .build();
            fila.append(&tit);
            fila.append(&det);
            let row = gtk::ListBoxRow::builder()
                .activatable(false)
                .selectable(false)
                .child(&fila)
                .build();
            i.lista_esquemas.append(&row);
        }

        // Hallazgos de falacias.
        limpiar_lista(&i.lista_hallazgos);
        let min_conf = if i.solo_alta_media.get() {
            Confianza::Media
        } else {
            Confianza::Posible
        };
        let visibles = a.hallazgos_con_confianza(min_conf);
        i.titulo_hallazgos
            .set_label(&format!("FALACIAS Y ALERTAS ({})", visibles.len()));

        if visibles.is_empty() {
            let msg = gtk::Label::builder()
                .label("No se detectaron falacias con el filtro actual.")
                .xalign(0.0)
                .wrap(true)
                .margin_top(8)
                .margin_bottom(8)
                .margin_start(10)
                .margin_end(10)
                .css_classes(["orbital-context-empty"])
                .build();
            let row = gtk::ListBoxRow::builder()
                .activatable(false)
                .selectable(false)
                .child(&msg)
                .build();
            i.lista_hallazgos.append(&row);
            return;
        }

        for h in visibles {
            let info = h.info();
            let card = gtk::Box::builder()
                .orientation(gtk::Orientation::Vertical)
                .spacing(4)
                .margin_top(6)
                .margin_bottom(6)
                .margin_start(8)
                .margin_end(8)
                .build();

            let cita = if h.en_cita { " · En cita" } else { "" };
            let cab = gtk::Label::builder()
                .label(format!(
                    "{} ({}) · L{}{}",
                    info.nombre,
                    h.confianza.etiqueta(),
                    h.linea,
                    cita
                ))
                .xalign(0.0)
                .wrap(true)
                .css_classes(["caption", "heading"])
                .build();
            let sub = gtk::Label::builder()
                .label(format!("{} · {}", h.eje.etiqueta(), info.nombre_latino))
                .xalign(0.0)
                .wrap(true)
                .css_classes(["dim-label", "caption"])
                .build();
            let frag = gtk::Label::builder()
                .label(format!("«{}»", h.fragmento))
                .xalign(0.0)
                .wrap(true)
                .css_classes(["caption"])
                .build();
            let motivo = gtk::Label::builder()
                .label(&h.motivo)
                .xalign(0.0)
                .wrap(true)
                .css_classes(["dim-label", "caption"])
                .build();
            let pregunta = gtk::Label::builder()
                .label(format!("Pregunta crítica: {}", info.pregunta_critica))
                .xalign(0.0)
                .wrap(true)
                .css_classes(["caption"])
                .build();
            let mejora = gtk::Label::builder()
                .label(format!("Cómo mejorar: {}", info.como_mejorar))
                .xalign(0.0)
                .wrap(true)
                .css_classes(["dim-label", "caption"])
                .build();

            let acciones = gtk::Box::builder()
                .orientation(gtk::Orientation::Horizontal)
                .spacing(6)
                .margin_top(2)
                .build();
            let btn_ir = gtk::Button::builder()
                .label("Ir a la frase")
                .css_classes(["flat", "caption"])
                .build();
            btn_ir.update_property(&[gtk::accessible::Property::Label(&format!(
                "Ir a {} en línea {}",
                info.nombre, h.linea
            ))]);
            let btn_desc = gtk::Button::builder()
                .label("Descartar")
                .tooltip_text("Ocultar este aviso en la nota abierta")
                .css_classes(["flat", "caption"])
                .build();
            btn_desc.update_property(&[gtk::accessible::Property::Label(&format!(
                "Descartar aviso de {} en línea {}",
                info.nombre, h.linea
            ))]);

            {
                let weak = Rc::downgrade(&self.0);
                let (linea, ini, fin) = (h.linea, h.inicio_byte, h.fin_byte);
                btn_ir.connect_clicked(move |_| {
                    if let Some(inner) = weak.upgrade()
                        && let Some(f) = inner.al_saltar.borrow().as_ref()
                    {
                        f(linea, ini, fin);
                    }
                });
            }
            {
                let weak = Rc::downgrade(&self.0);
                let firma = h.firma_descarte.clone();
                btn_desc.connect_clicked(move |_| {
                    if let Some(inner) = weak.upgrade()
                        && let Some(f) = inner.al_descartar.borrow().as_ref()
                    {
                        f(firma.clone());
                    }
                });
            }

            acciones.append(&btn_ir);
            acciones.append(&btn_desc);

            card.append(&cab);
            card.append(&sub);
            card.append(&frag);
            card.append(&motivo);
            card.append(&pregunta);
            card.append(&mejora);
            card.append(&acciones);

            let row = gtk::ListBoxRow::builder()
                .activatable(false)
                .selectable(false)
                .child(&card)
                .build();
            i.lista_hallazgos.append(&row);
        }
    }

    fn refrescar_guia(&self) {
        let i = &self.0;
        while let Some(child) = i.guia_resultados.first_child() {
            i.guia_resultados.remove(&child);
        }
        let consulta = i.guia_entrada.text();
        let items = buscar_catalogo(consulta.as_str(), i.guia_eje.get());
        if items.is_empty() {
            i.guia_resultados.append(
                &gtk::Label::builder()
                    .label("No se encontraron falacias con ese filtro.")
                    .xalign(0.0)
                    .wrap(true)
                    .css_classes(["orbital-context-empty"])
                    .build(),
            );
            return;
        }
        for f in items.into_iter().take(12) {
            let exp = gtk::Expander::builder()
                .label(format!("{} ({})", f.nombre, f.eje.etiqueta()))
                .build();
            let cuerpo = gtk::Box::builder()
                .orientation(gtk::Orientation::Vertical)
                .spacing(3)
                .margin_top(4)
                .margin_bottom(6)
                .margin_start(10)
                .build();
            cuerpo.append(
                &gtk::Label::builder()
                    .label(f.nombre_latino)
                    .xalign(0.0)
                    .wrap(true)
                    .css_classes(["dim-label", "caption"])
                    .build(),
            );
            cuerpo.append(
                &gtk::Label::builder()
                    .label(f.explicacion)
                    .xalign(0.0)
                    .wrap(true)
                    .css_classes(["caption"])
                    .build(),
            );
            cuerpo.append(
                &gtk::Label::builder()
                    .label(format!("Ejemplo: «{}»", f.ejemplo))
                    .xalign(0.0)
                    .wrap(true)
                    .css_classes(["dim-label", "caption"])
                    .build(),
            );
            cuerpo.append(
                &gtk::Label::builder()
                    .label(format!("Pregunta crítica: {}", f.pregunta_critica))
                    .xalign(0.0)
                    .wrap(true)
                    .css_classes(["caption"])
                    .build(),
            );
            exp.set_child(Some(&cuerpo));
            i.guia_resultados.append(&exp);
        }
    }
}

fn limpiar_lista(list: &gtk::ListBox) {
    while let Some(child) = list.first_child() {
        list.remove(&child);
    }
}
