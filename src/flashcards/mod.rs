//! Vista perezosa de **Estudio / Flashcards** (`024a`):
//! - Mazos automáticos (Carpetas / Etiquetas / Notas / Todas) + filtros + Cram + Topo-SRS + Interleaving.
//! - Planificador de Examen con cuenta regresiva y preparación proyectada por FSRS-5.
//! - Sesión de repaso completa estilo Anki (`Espacio`, `1–4`, `Ctrl+Z`, `H` pista, `B` enterrar,
//!   `S` suspender, `C` contexto vivo de la nota) renderizando las caras con `Reader` nativo
//!   (LaTeX RaTeX, química `\ce`, Mermaid, código, imágenes y audio).
//! - Tipos interactivos: Básica, Bidireccional, Cloze, Escribir (con diff carácter por carácter) y
//!   Feynman (checklist de puntos clave con recomendación automática de calificación).
//! - Estadísticas nativas con Cairo (heatmap + pronóstico 30 días + retención + madurez).

mod estadisticas_ui;
pub mod oclusion_ui;
#[cfg(test)]
mod tests;

use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Instant;

use adw::prelude::*;
use gtk::glib;
use orbital_flashcards::{
    AgrupacionMazo, AlgoritmoSrs, AlmacenSrs, Calificacion, ObjetivoExamen, PrerrequisitoNota,
    ProgramacionTarjeta, SegmentoDiff, Tarjeta, TipoTarjeta, calcular_estadisticas, calificar,
    comparar_respuesta_escrita, construir_cola_estudio, construir_mazos, dia_actual_unix,
    evaluar_examen, recomendar_calificacion_feynman, tarjetas_prerrequisito_refuerzo,
    vista_previa_intervalos,
};

use crate::editor::reader::{Prepared, Reader};
use estadisticas_ui::VistaEstadisticas;

type GuardarAlmacenFn = Box<dyn Fn(AlmacenSrs)>;
type AbrirNotaFn = Box<dyn Fn(&str, usize)>;
type SimpleFn = Box<dyn Fn()>;

/// Instantánea para poder deshacer (`Ctrl+Z`) la última calificación en la sesión.
#[derive(Clone)]
struct PasoDeshacer {
    id_tarjeta: String,
    prog_anterior: ProgramacionTarjeta,
    indice_cola: usize,
    habia_registro: bool,
}

struct Inner {
    root: gtk::Box,
    stack: gtk::Stack,
    btn_tab_mazos: gtk::ToggleButton,
    btn_tab_repaso: gtk::ToggleButton,
    // Datos de la bóveda
    raiz_boveda: RefCell<Option<PathBuf>>,
    tarjetas: RefCell<Vec<Tarjeta>>,
    prereqs: RefCell<Vec<PrerrequisitoNota>>,
    almacen: RefCell<AlmacenSrs>,
    // Mazos y planificador
    agrupacion: Cell<AgrupacionMazo>,
    filtro_busqueda: gtk::SearchEntry,
    sw_topo: gtk::CheckButton,
    sw_intercalar: gtk::CheckButton,
    sw_sm2: gtk::CheckButton,
    lista_examenes: gtk::Box,
    lista_mazos: gtk::ListBox,
    resumen_boveda: gtk::Label,
    // Sesión de repaso
    mazo_actual: RefCell<String>,
    modo_cram: Cell<bool>,
    tope_examen_activo: Cell<Option<u32>>,
    cola: RefCell<Vec<Tarjeta>>,
    indice: Cell<usize>,
    revelada: Cell<bool>,
    pista_visible: Cell<bool>,
    inicio_tarjeta: RefCell<Instant>,
    ultimo_deshacer: RefCell<Option<PasoDeshacer>>,
    lbl_sesion: gtk::Label,
    lbl_aviso_topo: gtk::Label,
    lbl_meta_tarjeta: gtk::Label,
    reader_anverso: Reader,
    visor_oclusion: oclusion_ui::VisorOclusion,
    caja_pista: gtk::Box,
    btn_pista: gtk::Button,
    lbl_pista: gtk::Label,
    caja_escribir: gtk::Box,
    entrada_escribir: gtk::Entry,
    lbl_diff_escribir: gtk::Label,
    caja_feynman_borrador: gtk::Box,
    texto_feynman: gtk::TextView,
    caja_feynman_check: gtk::Box,
    lbl_feynman_rec: gtk::Label,
    caja_reverso: gtk::Box,
    reader_reverso: Reader,
    btn_mostrar: gtk::Button,
    caja_calificar: gtk::Box,
    botones_cal: [gtk::Button; 4],
    btn_deshacer: gtk::Button,
    btn_contexto: gtk::ToggleButton,
    panel_contexto: gtk::Box,
    lbl_contexto: gtk::Label,
    // Estadísticas
    stats: VistaEstadisticas,
    // Callbacks
    al_guardar: RefCell<Option<GuardarAlmacenFn>>,
    al_abrir_nota: RefCell<Option<AbrirNotaFn>>,
    al_refrescar: RefCell<Option<SimpleFn>>,
    al_cerrar: RefCell<Option<SimpleFn>>,
    al_importar: RefCell<Option<SimpleFn>>,
    al_exportar: RefCell<Option<SimpleFn>>,
    al_resumen_diario: RefCell<Option<SimpleFn>>,
}

#[derive(Clone)]
pub struct VistaFlashcards(Rc<Inner>);

fn preparar_markdown_cara(md: &str) -> Prepared {
    let doc = orbital_vault::render::render_markdown(md);
    let hashes = doc
        .blocks
        .iter()
        .enumerate()
        .map(|(idx, b)| {
            let mut h = (idx as u64).wrapping_mul(0x9e3779b97f4a7c15);
            for byte in md.get(b.source.clone()).unwrap_or("").as_bytes() {
                h ^= u64::from(*byte);
                h = h.wrapping_mul(0x100000001b3);
            }
            h
        })
        .collect();
    Prepared {
        doc,
        hashes,
        header: 0,
        deps: Vec::new(),
        plegables: Vec::new(),
    }
}

impl VistaFlashcards {
    pub fn new() -> Self {
        // Cabecera superior con navegación Mazos / Repaso / Estadísticas.
        let header = adw::HeaderBar::new();
        let switcher = gtk::Box::builder()
            .orientation(gtk::Orientation::Horizontal)
            .spacing(4)
            .css_classes(["linked"])
            .build();
        let btn_tab_mazos = gtk::ToggleButton::builder()
            .label("Mazos")
            .active(true)
            .build();
        let btn_tab_repaso = gtk::ToggleButton::builder()
            .label("Repaso")
            .group(&btn_tab_mazos)
            .build();
        let btn_tab_stats = gtk::ToggleButton::builder()
            .label("Estadísticas")
            .group(&btn_tab_mazos)
            .build();
        switcher.append(&btn_tab_mazos);
        switcher.append(&btn_tab_repaso);
        switcher.append(&btn_tab_stats);
        header.set_title_widget(Some(&switcher));

        let btn_refrescar = gtk::Button::builder()
            .icon_name("view-refresh-symbolic")
            .tooltip_text("Reescanear tarjetas de la bóveda")
            .css_classes(["flat"])
            .build();
        btn_refrescar.update_property(&[gtk::accessible::Property::Label(
            "Reescanear tarjetas de la bóveda",
        )]);
        let btn_cerrar = gtk::Button::builder()
            .icon_name("window-close-symbolic")
            .tooltip_text("Cerrar Flashcards")
            .css_classes(["flat"])
            .build();
        btn_cerrar.update_property(&[gtk::accessible::Property::Label("Cerrar Flashcards")]);
        let btn_importar = gtk::Button::builder()
            .label("Importar")
            .tooltip_text("Importar mazo de Anki (.apkg) o CSV/TSV")
            .css_classes(["flat"])
            .build();
        let btn_exportar = gtk::Button::builder()
            .label("Exportar TSV")
            .tooltip_text("Exportar todas las tarjetas en formato TSV compatible con Anki")
            .css_classes(["flat"])
            .build();
        let btn_diario = gtk::Button::builder()
            .label("Al Diario")
            .tooltip_text("Agregar el resumen de estudio de hoy al Diario")
            .css_classes(["flat"])
            .build();
        header.pack_start(&btn_importar);
        header.pack_start(&btn_exportar);
        header.pack_start(&btn_diario);
        header.pack_end(&btn_cerrar);
        header.pack_end(&btn_refrescar);

        // ── Página 1: Mazos y Planificador de Examen ──
        let pag_mazos_inner = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(12)
            .margin_top(16)
            .margin_bottom(24)
            .margin_start(20)
            .margin_end(20)
            .build();

        let resumen_boveda = gtk::Label::builder()
            .label("Escaneando tarjetas de la bóveda…")
            .xalign(0.0)
            .wrap(true)
            .css_classes(["heading"])
            .build();

        // Agrupación + búsqueda.
        let barra_filtros = gtk::Box::builder()
            .orientation(gtk::Orientation::Horizontal)
            .spacing(8)
            .build();
        let b_carp = gtk::ToggleButton::builder()
            .label("Carpetas")
            .active(true)
            .css_classes(["flat"])
            .build();
        let b_tag = gtk::ToggleButton::builder()
            .label("Etiquetas")
            .group(&b_carp)
            .css_classes(["flat"])
            .build();
        let b_nota = gtk::ToggleButton::builder()
            .label("Notas")
            .group(&b_carp)
            .css_classes(["flat"])
            .build();
        let b_todas = gtk::ToggleButton::builder()
            .label("Todas")
            .group(&b_carp)
            .css_classes(["flat"])
            .build();
        let filtro_busqueda = gtk::SearchEntry::builder()
            .placeholder_text("Filtrar mazos o buscar tema…")
            .hexpand(true)
            .build();
        filtro_busqueda.update_property(&[gtk::accessible::Property::Label("Filtrar mazos")]);
        barra_filtros.append(&b_carp);
        barra_filtros.append(&b_tag);
        barra_filtros.append(&b_nota);
        barra_filtros.append(&b_todas);
        barra_filtros.append(&filtro_busqueda);

        // Interruptores SRS originales de Orbital.
        let fila_opciones = gtk::Box::builder()
            .orientation(gtk::Orientation::Horizontal)
            .spacing(14)
            .build();
        let sw_topo = gtk::CheckButton::builder()
            .label("Topo-SRS (prerrequisitos del grafo)")
            .active(true)
            .build();
        let sw_intercalar = gtk::CheckButton::builder()
            .label("Intercalar temas")
            .active(false)
            .build();
        let sw_sm2 = gtk::CheckButton::builder()
            .label("Usar SM-2 clásico (en lugar de FSRS-5)")
            .active(false)
            .build();
        fila_opciones.append(&sw_topo);
        fila_opciones.append(&sw_intercalar);
        fila_opciones.append(&sw_sm2);

        // Planificador de examen.
        let cab_examen = gtk::Box::builder()
            .orientation(gtk::Orientation::Horizontal)
            .spacing(8)
            .margin_top(4)
            .build();
        let lbl_ex = gtk::Label::builder()
            .label("PLANIFICADOR DE EXAMEN (CUENTA REGRESIVA FSRS)")
            .xalign(0.0)
            .hexpand(true)
            .css_classes(["orbital-right-heading"])
            .build();
        let btn_nuevo_examen = gtk::Button::builder()
            .label("+ Nuevo examen")
            .css_classes(["pill"])
            .build();
        cab_examen.append(&lbl_ex);
        cab_examen.append(&btn_nuevo_examen);
        let lista_examenes = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(6)
            .build();

        let lbl_mazos = gtk::Label::builder()
            .label("MAZOS DE ESTUDIO")
            .xalign(0.0)
            .css_classes(["orbital-right-heading"])
            .margin_top(4)
            .build();
        let lista_mazos = gtk::ListBox::builder()
            .selection_mode(gtk::SelectionMode::None)
            .css_classes(["boxed-list"])
            .build();
        lista_mazos.update_property(&[gtk::accessible::Property::Label(
            "Mazos de tarjetas disponibles",
        )]);

        pag_mazos_inner.append(&resumen_boveda);
        pag_mazos_inner.append(&barra_filtros);
        pag_mazos_inner.append(&fila_opciones);
        pag_mazos_inner.append(&cab_examen);
        pag_mazos_inner.append(&lista_examenes);
        pag_mazos_inner.append(&lbl_mazos);
        pag_mazos_inner.append(&lista_mazos);

        let pag_mazos = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vexpand(true)
            .child(
                &adw::Clamp::builder()
                    .maximum_size(900)
                    .child(&pag_mazos_inner)
                    .build(),
            )
            .build();

        // ── Página 2: Sesión de Repaso ──
        let barra_sesion = gtk::Box::builder()
            .orientation(gtk::Orientation::Horizontal)
            .spacing(6)
            .margin_top(10)
            .margin_bottom(6)
            .margin_start(16)
            .margin_end(16)
            .build();
        let lbl_sesion = gtk::Label::builder()
            .label("Elegí un mazo para comenzar a estudiar.")
            .xalign(0.0)
            .hexpand(true)
            .css_classes(["caption", "heading"])
            .build();
        let btn_contexto = gtk::ToggleButton::builder()
            .label("Contexto (C)")
            .tooltip_text("Ver contexto vivo de la nota madre (C)")
            .css_classes(["flat", "caption"])
            .build();
        let btn_deshacer = gtk::Button::builder()
            .label("Deshacer")
            .tooltip_text("Deshacer última calificación (Ctrl+Z)")
            .sensitive(false)
            .css_classes(["flat", "caption"])
            .build();
        let btn_enterrar = gtk::Button::builder()
            .label("Enterrar (B)")
            .tooltip_text("Posponer esta tarjeta y sus hermanas hasta mañana (B)")
            .css_classes(["flat", "caption"])
            .build();
        let btn_suspender = gtk::Button::builder()
            .label("Suspender (S)")
            .tooltip_text("Excluir esta tarjeta del repaso futuro (S)")
            .css_classes(["flat", "caption"])
            .build();
        let btn_abrir_nota = gtk::Button::builder()
            .label("Abrir nota")
            .tooltip_text("Abrir la nota original en la línea de esta tarjeta")
            .css_classes(["flat", "caption"])
            .build();
        barra_sesion.append(&lbl_sesion);
        barra_sesion.append(&btn_contexto);
        barra_sesion.append(&btn_deshacer);
        barra_sesion.append(&btn_enterrar);
        barra_sesion.append(&btn_suspender);
        barra_sesion.append(&btn_abrir_nota);

        let lbl_aviso_topo = gtk::Label::builder()
            .xalign(0.0)
            .wrap(true)
            .margin_start(16)
            .margin_end(16)
            .css_classes(["caption", "orbital-pink"])
            .visible(false)
            .build();

        // Área central de tarjeta + panel lateral «Contexto vivo» (C).
        let tarjeta_box = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(10)
            .margin_top(8)
            .margin_bottom(16)
            .margin_start(18)
            .margin_end(18)
            .hexpand(true)
            .vexpand(true)
            .build();

        let lbl_meta_tarjeta = gtk::Label::builder()
            .xalign(0.0)
            .wrap(true)
            .css_classes(["dim-label", "caption"])
            .build();
        tarjeta_box.append(&lbl_meta_tarjeta);

        let reader_anverso = Reader::new();
        reader_anverso.widget().set_vexpand(true);
        reader_anverso.widget().set_height_request(150);
        let marco_anverso = gtk::Frame::builder()
            .child(reader_anverso.widget())
            .vexpand(true)
            .build();
        tarjeta_box.append(&marco_anverso);

        let visor_oclusion = oclusion_ui::VisorOclusion::new();
        tarjeta_box.append(visor_oclusion.widget());

        // Pista progresiva (`???`).
        let caja_pista = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(4)
            .visible(false)
            .build();
        let btn_pista = gtk::Button::builder()
            .label("Mostrar pista (H)")
            .halign(gtk::Align::Start)
            .css_classes(["pill"])
            .build();
        let lbl_pista = gtk::Label::builder()
            .xalign(0.0)
            .wrap(true)
            .css_classes(["dim-label"])
            .visible(false)
            .build();
        caja_pista.append(&btn_pista);
        caja_pista.append(&lbl_pista);
        tarjeta_box.append(&caja_pista);

        // Modo Escribir (`tipo=escribir`).
        let caja_escribir = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(6)
            .visible(false)
            .build();
        let entrada_escribir = gtk::Entry::builder()
            .placeholder_text("Escribí tu respuesta y presioná Enter…")
            .build();
        entrada_escribir.update_property(&[gtk::accessible::Property::Label(
            "Escribir respuesta de la flashcard",
        )]);
        let lbl_diff_escribir = gtk::Label::builder()
            .xalign(0.0)
            .wrap(true)
            .use_markup(true)
            .visible(false)
            .build();
        caja_escribir.append(&entrada_escribir);
        caja_escribir.append(&lbl_diff_escribir);
        tarjeta_box.append(&caja_escribir);

        // Modo Feynman (borrador libre + checklist de puntos clave al revelar).
        let caja_feynman_borrador = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(4)
            .visible(false)
            .build();
        caja_feynman_borrador.append(
            &gtk::Label::builder()
                .label("Explicá con tus palabras antes de revelar (Modo Feynman):")
                .xalign(0.0)
                .css_classes(["dim-label", "caption"])
                .build(),
        );
        let texto_feynman = gtk::TextView::builder()
            .wrap_mode(gtk::WrapMode::WordChar)
            .height_request(76)
            .build();
        texto_feynman.update_property(&[gtk::accessible::Property::Label(
            "Explicación libre en modo Feynman",
        )]);
        caja_feynman_borrador.append(&gtk::Frame::builder().child(&texto_feynman).build());
        tarjeta_box.append(&caja_feynman_borrador);

        // Reverso + checklist Feynman.
        let caja_reverso = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(8)
            .vexpand(true)
            .visible(false)
            .build();
        let reader_reverso = Reader::new();
        reader_reverso.widget().set_vexpand(true);
        reader_reverso.widget().set_height_request(150);
        caja_reverso.append(
            &gtk::Label::builder()
                .label("RESPUESTA")
                .xalign(0.0)
                .css_classes(["orbital-right-heading"])
                .build(),
        );
        caja_reverso.append(
            &gtk::Frame::builder()
                .child(reader_reverso.widget())
                .vexpand(true)
                .build(),
        );
        let caja_feynman_check = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(4)
            .visible(false)
            .build();
        let lbl_feynman_rec = gtk::Label::builder()
            .xalign(0.0)
            .wrap(true)
            .css_classes(["caption", "orbital-pink"])
            .visible(false)
            .build();
        caja_reverso.append(&caja_feynman_check);
        caja_reverso.append(&lbl_feynman_rec);
        tarjeta_box.append(&caja_reverso);

        // Controles inferiores: Mostrar respuesta o 4 botones Anki.
        let btn_mostrar = gtk::Button::builder()
            .label("Mostrar respuesta (Espacio)")
            .css_classes(["pill", "suggested-action"])
            .halign(gtk::Align::Center)
            .build();
        let caja_calificar = gtk::Box::builder()
            .orientation(gtk::Orientation::Horizontal)
            .spacing(8)
            .halign(gtk::Align::Center)
            .visible(false)
            .build();
        let b1 = gtk::Button::builder()
            .label("1 · Otra vez")
            .css_classes(["pill", "destructive-action"])
            .build();
        let b2 = gtk::Button::builder()
            .label("2 · Difícil")
            .css_classes(["pill"])
            .build();
        let b3 = gtk::Button::builder()
            .label("3 · Bien")
            .css_classes(["pill", "suggested-action"])
            .build();
        let b4 = gtk::Button::builder()
            .label("4 · Fácil")
            .css_classes(["pill"])
            .build();
        caja_calificar.append(&b1);
        caja_calificar.append(&b2);
        caja_calificar.append(&b3);
        caja_calificar.append(&b4);
        let botones_cal = [b1, b2, b3, b4];
        tarjeta_box.append(&btn_mostrar);
        tarjeta_box.append(&caja_calificar);

        // Panel lateral derecho «Contexto vivo» (`C`).
        let panel_contexto = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(8)
            .width_request(280)
            .margin_top(10)
            .margin_bottom(16)
            .margin_start(12)
            .margin_end(16)
            .visible(false)
            .build();
        panel_contexto.append(
            &gtk::Label::builder()
                .label("CONTEXTO VIVO DE LA NOTA")
                .xalign(0.0)
                .css_classes(["orbital-right-heading"])
                .build(),
        );
        let lbl_contexto = gtk::Label::builder()
            .xalign(0.0)
            .yalign(0.0)
            .wrap(true)
            .selectable(true)
            .css_classes(["caption"])
            .build();
        panel_contexto.append(
            &gtk::ScrolledWindow::builder()
                .hscrollbar_policy(gtk::PolicyType::Never)
                .vexpand(true)
                .child(&lbl_contexto)
                .build(),
        );

        let cuerpo_repaso = gtk::Box::builder()
            .orientation(gtk::Orientation::Horizontal)
            .vexpand(true)
            .build();
        cuerpo_repaso.append(&tarjeta_box);
        cuerpo_repaso.append(&panel_contexto);

        let pag_repaso = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .vexpand(true)
            .build();
        pag_repaso.append(&barra_sesion);
        pag_repaso.append(&lbl_aviso_topo);
        pag_repaso.append(&cuerpo_repaso);

        // ── Página 3: Estadísticas ──
        let stats = VistaEstadisticas::new();
        let pag_stats = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vexpand(true)
            .child(
                &adw::Clamp::builder()
                    .maximum_size(900)
                    .child(stats.widget())
                    .build(),
            )
            .build();

        let stack = gtk::Stack::builder()
            .transition_type(gtk::StackTransitionType::Crossfade)
            .hhomogeneous(false)
            .vhomogeneous(false)
            .vexpand(true)
            .build();
        stack.add_named(&pag_mazos, Some("mazos"));
        stack.add_named(&pag_repaso, Some("repaso"));
        stack.add_named(&pag_stats, Some("stats"));

        let root = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .vexpand(true)
            .build();
        root.append(&header);
        root.append(&stack);

        let this = Self(Rc::new(Inner {
            root,
            stack,
            btn_tab_mazos: btn_tab_mazos.clone(),
            btn_tab_repaso: btn_tab_repaso.clone(),
            raiz_boveda: RefCell::new(None),
            tarjetas: RefCell::new(Vec::new()),
            prereqs: RefCell::new(Vec::new()),
            almacen: RefCell::new(AlmacenSrs::default()),
            agrupacion: Cell::new(AgrupacionMazo::Carpeta),
            filtro_busqueda: filtro_busqueda.clone(),
            sw_topo: sw_topo.clone(),
            sw_intercalar: sw_intercalar.clone(),
            sw_sm2: sw_sm2.clone(),
            lista_examenes,
            lista_mazos,
            resumen_boveda,
            mazo_actual: RefCell::new("todas".into()),
            modo_cram: Cell::new(false),
            tope_examen_activo: Cell::new(None),
            cola: RefCell::new(Vec::new()),
            indice: Cell::new(0),
            revelada: Cell::new(false),
            pista_visible: Cell::new(false),
            inicio_tarjeta: RefCell::new(Instant::now()),
            ultimo_deshacer: RefCell::new(None),
            lbl_sesion,
            lbl_aviso_topo,
            lbl_meta_tarjeta,
            reader_anverso,
            visor_oclusion,
            caja_pista,
            btn_pista: btn_pista.clone(),
            lbl_pista,
            caja_escribir,
            entrada_escribir: entrada_escribir.clone(),
            lbl_diff_escribir,
            caja_feynman_borrador,
            texto_feynman,
            caja_feynman_check,
            lbl_feynman_rec,
            caja_reverso,
            reader_reverso,
            btn_mostrar: btn_mostrar.clone(),
            caja_calificar,
            botones_cal,
            btn_deshacer: btn_deshacer.clone(),
            btn_contexto: btn_contexto.clone(),
            panel_contexto,
            lbl_contexto,
            stats,
            al_guardar: RefCell::new(None),
            al_abrir_nota: RefCell::new(None),
            al_refrescar: RefCell::new(None),
            al_cerrar: RefCell::new(None),
            al_importar: RefCell::new(None),
            al_exportar: RefCell::new(None),
            al_resumen_diario: RefCell::new(None),
        }));

        // Pestañas superiores.
        for (btn, pag) in [
            (btn_tab_mazos, "mazos"),
            (btn_tab_repaso, "repaso"),
            (btn_tab_stats, "stats"),
        ] {
            let weak = Rc::downgrade(&this.0);
            btn.connect_toggled(move |b| {
                if b.is_active()
                    && let Some(i) = weak.upgrade()
                {
                    let v = VistaFlashcards(i);
                    if pag == "stats" {
                        v.refrescar_estadisticas();
                    } else if pag == "mazos" {
                        v.refrescar_mazos_y_examenes();
                    }
                    v.0.stack.set_visible_child_name(pag);
                }
            });
        }

        // Agrupaciones de mazos.
        for (btn, agr) in [
            (b_carp, AgrupacionMazo::Carpeta),
            (b_tag, AgrupacionMazo::Etiqueta),
            (b_nota, AgrupacionMazo::Nota),
            (b_todas, AgrupacionMazo::Todas),
        ] {
            let weak = Rc::downgrade(&this.0);
            btn.connect_toggled(move |b| {
                if b.is_active()
                    && let Some(i) = weak.upgrade()
                {
                    i.agrupacion.set(agr);
                    VistaFlashcards(i).refrescar_mazos_y_examenes();
                }
            });
        }

        {
            let weak = Rc::downgrade(&this.0);
            filtro_busqueda.connect_search_changed(move |_| {
                if let Some(i) = weak.upgrade() {
                    VistaFlashcards(i).refrescar_mazos_y_examenes();
                }
            });
        }
        {
            let weak = Rc::downgrade(&this.0);
            sw_topo.connect_toggled(move |cb| {
                if let Some(i) = weak.upgrade() {
                    i.almacen.borrow_mut().config.topo_srs = cb.is_active();
                    VistaFlashcards(i).persistir();
                }
            });
            let weak2 = Rc::downgrade(&this.0);
            sw_intercalar.connect_toggled(move |cb| {
                if let Some(i) = weak2.upgrade() {
                    i.almacen.borrow_mut().config.intercalar = cb.is_active();
                    VistaFlashcards(i).persistir();
                }
            });
            let weak3 = Rc::downgrade(&this.0);
            sw_sm2.connect_toggled(move |cb| {
                if let Some(i) = weak3.upgrade() {
                    i.almacen.borrow_mut().config.algoritmo = if cb.is_active() {
                        AlgoritmoSrs::Sm2
                    } else {
                        AlgoritmoSrs::Fsrs5
                    };
                    VistaFlashcards(i).persistir();
                }
            });
        }

        // Nuevo examen (diálogo nativo compacto).
        {
            let weak = Rc::downgrade(&this.0);
            btn_nuevo_examen.connect_clicked(move |_| {
                if let Some(i) = weak.upgrade() {
                    VistaFlashcards(i).dialogo_nuevo_examen();
                }
            });
        }

        // Botones de sesión.
        {
            let weak = Rc::downgrade(&this.0);
            btn_mostrar.connect_clicked(move |_| {
                if let Some(i) = weak.upgrade() {
                    VistaFlashcards(i).revelar_respuesta();
                }
            });
            let weak_ent = Rc::downgrade(&this.0);
            entrada_escribir.connect_activate(move |_| {
                if let Some(i) = weak_ent.upgrade() {
                    VistaFlashcards(i).revelar_respuesta();
                }
            });
            let weak_p = Rc::downgrade(&this.0);
            btn_pista.connect_clicked(move |_| {
                if let Some(i) = weak_p.upgrade() {
                    VistaFlashcards(i).mostrar_pista();
                }
            });
            let weak_c = Rc::downgrade(&this.0);
            btn_contexto.connect_toggled(move |cb| {
                if let Some(i) = weak_c.upgrade() {
                    i.panel_contexto.set_visible(cb.is_active());
                }
            });
            let weak_u = Rc::downgrade(&this.0);
            btn_deshacer.connect_clicked(move |_| {
                if let Some(i) = weak_u.upgrade() {
                    VistaFlashcards(i).deshacer_ultima();
                }
            });
            let weak_b = Rc::downgrade(&this.0);
            btn_enterrar.connect_clicked(move |_| {
                if let Some(i) = weak_b.upgrade() {
                    VistaFlashcards(i).enterrar_actual();
                }
            });
            let weak_s = Rc::downgrade(&this.0);
            btn_suspender.connect_clicked(move |_| {
                if let Some(i) = weak_s.upgrade() {
                    VistaFlashcards(i).suspender_actual();
                }
            });
            let weak_o = Rc::downgrade(&this.0);
            btn_abrir_nota.connect_clicked(move |_| {
                if let Some(i) = weak_o.upgrade() {
                    VistaFlashcards(i).abrir_nota_actual();
                }
            });
            let weak_r = Rc::downgrade(&this.0);
            btn_refrescar.connect_clicked(move |_| {
                if let Some(i) = weak_r.upgrade()
                    && let Some(f) = i.al_refrescar.borrow().as_ref()
                {
                    f();
                }
            });
            let weak_x = Rc::downgrade(&this.0);
            btn_cerrar.connect_clicked(move |_| {
                if let Some(i) = weak_x.upgrade()
                    && let Some(f) = i.al_cerrar.borrow().as_ref()
                {
                    f();
                }
            });
            let weak_imp = Rc::downgrade(&this.0);
            btn_importar.connect_clicked(move |_| {
                if let Some(i) = weak_imp.upgrade()
                    && let Some(f) = i.al_importar.borrow().as_ref()
                {
                    f();
                }
            });
            let weak_exp = Rc::downgrade(&this.0);
            btn_exportar.connect_clicked(move |_| {
                if let Some(i) = weak_exp.upgrade()
                    && let Some(f) = i.al_exportar.borrow().as_ref()
                {
                    f();
                }
            });
            let weak_dia = Rc::downgrade(&this.0);
            btn_diario.connect_clicked(move |_| {
                if let Some(i) = weak_dia.upgrade()
                    && let Some(f) = i.al_resumen_diario.borrow().as_ref()
                {
                    f();
                }
            });
        }

        // Los 4 botones de calificación Anki.
        let cals = [
            Calificacion::OtraVez,
            Calificacion::Dificil,
            Calificacion::Bien,
            Calificacion::Facil,
        ];
        for (idx, cal) in cals.into_iter().enumerate() {
            let weak = Rc::downgrade(&this.0);
            this.0.botones_cal[idx].connect_clicked(move |_| {
                if let Some(i) = weak.upgrade() {
                    VistaFlashcards(i).calificar_actual(cal);
                }
            });
        }

        // Atajos de teclado estilo Anki en la sesión de repaso.
        let key_ctrl = gtk::EventControllerKey::new();
        let weak = Rc::downgrade(&this.0);
        key_ctrl.connect_key_pressed(move |_, keyval, _, state| {
            let Some(i) = weak.upgrade() else {
                return glib::Propagation::Proceed;
            };
            if i.stack.visible_child_name().as_deref() != Some("repaso") {
                return glib::Propagation::Proceed;
            }
            // Si la usuaria está escribiendo en la caja de respuesta o en el borrador Feynman, no interceptar letras.
            if i.entrada_escribir.has_focus() || i.texto_feynman.has_focus() {
                return glib::Propagation::Proceed;
            }
            let v = VistaFlashcards(i.clone());
            if state.contains(gtk::gdk::ModifierType::CONTROL_MASK)
                && matches!(keyval, gtk::gdk::Key::z | gtk::gdk::Key::Z)
            {
                v.deshacer_ultima();
                return glib::Propagation::Stop;
            }
            match keyval {
                gtk::gdk::Key::space | gtk::gdk::Key::Return if !i.revelada.get() => {
                    v.revelar_respuesta();
                    glib::Propagation::Stop
                }
                gtk::gdk::Key::_1 | gtk::gdk::Key::KP_1 if i.revelada.get() => {
                    v.calificar_actual(Calificacion::OtraVez);
                    glib::Propagation::Stop
                }
                gtk::gdk::Key::_2 | gtk::gdk::Key::KP_2 if i.revelada.get() => {
                    v.calificar_actual(Calificacion::Dificil);
                    glib::Propagation::Stop
                }
                gtk::gdk::Key::_3 | gtk::gdk::Key::KP_3 | gtk::gdk::Key::space
                    if i.revelada.get() =>
                {
                    v.calificar_actual(Calificacion::Bien);
                    glib::Propagation::Stop
                }
                gtk::gdk::Key::_4 | gtk::gdk::Key::KP_4 if i.revelada.get() => {
                    v.calificar_actual(Calificacion::Facil);
                    glib::Propagation::Stop
                }
                gtk::gdk::Key::h | gtk::gdk::Key::H => {
                    v.mostrar_pista();
                    glib::Propagation::Stop
                }
                gtk::gdk::Key::c | gtk::gdk::Key::C => {
                    i.btn_contexto.set_active(!i.btn_contexto.is_active());
                    glib::Propagation::Stop
                }
                gtk::gdk::Key::b | gtk::gdk::Key::B => {
                    v.enterrar_actual();
                    glib::Propagation::Stop
                }
                gtk::gdk::Key::s | gtk::gdk::Key::S => {
                    v.suspender_actual();
                    glib::Propagation::Stop
                }
                gtk::gdk::Key::Escape => {
                    i.btn_tab_mazos.set_active(true);
                    glib::Propagation::Stop
                }
                _ => glib::Propagation::Proceed,
            }
        });
        this.0.root.add_controller(key_ctrl);

        this
    }

    pub fn widget(&self) -> &gtk::Box {
        &self.0.root
    }

    pub fn connect_guardar(&self, f: impl Fn(AlmacenSrs) + 'static) {
        *self.0.al_guardar.borrow_mut() = Some(Box::new(f));
    }

    pub fn connect_abrir_nota(&self, f: impl Fn(&str, usize) + 'static) {
        *self.0.al_abrir_nota.borrow_mut() = Some(Box::new(f));
    }

    pub fn connect_refrescar(&self, f: impl Fn() + 'static) {
        *self.0.al_refrescar.borrow_mut() = Some(Box::new(f));
    }

    pub fn connect_cerrar(&self, f: impl Fn() + 'static) {
        *self.0.al_cerrar.borrow_mut() = Some(Box::new(f));
    }

    pub fn connect_importar(&self, f: impl Fn() + 'static) {
        *self.0.al_importar.borrow_mut() = Some(Box::new(f));
    }

    pub fn connect_exportar(&self, f: impl Fn() + 'static) {
        *self.0.al_exportar.borrow_mut() = Some(Box::new(f));
    }

    pub fn connect_resumen_diario(&self, f: impl Fn() + 'static) {
        *self.0.al_resumen_diario.borrow_mut() = Some(Box::new(f));
    }

    /// Instantánea de todas las tarjetas cargadas (para exportar TSV).
    pub fn tarjetas_actuales(&self) -> Vec<Tarjeta> {
        self.0.tarjetas.borrow().clone()
    }

    /// Estadísticas del día actual + lista de IDs sanguijuelas (para el Diario).
    pub fn resumen_diario_markdown(&self) -> String {
        let hoy = dia_actual_unix();
        let tarjetas = self.0.tarjetas.borrow();
        let almacen = self.0.almacen.borrow();
        let stats = calcular_estadisticas(&tarjetas, &almacen, hoy, 30);
        let sang: Vec<String> = tarjetas
            .iter()
            .filter(|t| almacen.programacion(&t.id).sanguijuela)
            .map(|t| format!("`{}` ({})", t.id_local(), t.ruta_nota))
            .collect();
        orbital_flashcards::formatear_resumen_diario(&stats, &sang)
    }

    /// Carga el índice de tarjetas de la bóveda, el grafo de prerrequisitos y el almacén SRS.
    pub fn cargar_datos(
        &self,
        raiz_boveda: Option<PathBuf>,
        tarjetas: Vec<Tarjeta>,
        prereqs: Vec<PrerrequisitoNota>,
        almacen: AlmacenSrs,
    ) {
        *self.0.raiz_boveda.borrow_mut() = raiz_boveda;
        *self.0.tarjetas.borrow_mut() = tarjetas;
        *self.0.prereqs.borrow_mut() = prereqs;
        self.0.sw_topo.set_active(almacen.config.topo_srs);
        self.0.sw_intercalar.set_active(almacen.config.intercalar);
        self.0
            .sw_sm2
            .set_active(almacen.config.algoritmo == AlgoritmoSrs::Sm2);
        *self.0.almacen.borrow_mut() = almacen;
        self.refrescar_mazos_y_examenes();
        self.refrescar_estadisticas();
    }

    /// Si los datos cargados son de la bóveda con raíz `raiz`.
    pub fn es_de_boveda(&self, raiz: &std::path::Path) -> bool {
        self.0.raiz_boveda.borrow().as_deref() == Some(raiz)
    }

    /// Una nota o carpeta cambió de ruta: el almacén en memoria sigue a sus tarjetas y se guarda
    /// (si no, el próximo guardado de la vista pisaría el archivo con las claves viejas). Las
    /// tarjetas cargadas, la cola de la sesión y el deshacer también toman la ruta nueva, para
    /// que calificar después del renombre no escriba con la clave vieja.
    pub fn renombrar_ruta(&self, desde: &str, hasta: &str) {
        let i = &self.0;
        for t in i.tarjetas.borrow_mut().iter_mut() {
            t.renombrar_ruta(desde, hasta);
        }
        for t in i.cola.borrow_mut().iter_mut() {
            t.renombrar_ruta(desde, hasta);
        }
        if let Some(paso) = i.ultimo_deshacer.borrow_mut().as_mut()
            && let Some(id) = orbital_flashcards::clave_renombrada(&paso.id_tarjeta, desde, hasta)
        {
            paso.id_tarjeta = id;
        }
        if i.almacen.borrow_mut().renombrar_ruta(desde, hasta) {
            self.persistir();
        }
    }

    fn persistir(&self) {
        if let Some(f) = self.0.al_guardar.borrow().as_ref() {
            f(self.0.almacen.borrow().clone());
        }
    }

    fn refrescar_estadisticas(&self) {
        let hoy = dia_actual_unix();
        let st = calcular_estadisticas(
            &self.0.tarjetas.borrow(),
            &self.0.almacen.borrow(),
            hoy,
            182,
        );
        self.0.stats.actualizar(st);
    }

    fn refrescar_mazos_y_examenes(&self) {
        let hoy = dia_actual_unix();
        let tarjetas = self.0.tarjetas.borrow();
        let almacen = self.0.almacen.borrow();

        let pendientes: usize = tarjetas
            .iter()
            .filter(|t| {
                let p = almacen.programacion(&t.id);
                p.esta_vencida(hoy) || p.esta_disponible_nueva(hoy)
            })
            .count();
        self.0.resumen_boveda.set_label(&format!(
            "{} tarjetas en la bóveda  ·  {} pendientes hoy  ·  Algoritmo: {}",
            tarjetas.len(),
            pendientes,
            almacen.config.algoritmo.etiqueta()
        ));

        // Planificador de exámenes.
        while let Some(ch) = self.0.lista_examenes.first_child() {
            self.0.lista_examenes.remove(&ch);
        }
        if almacen.examenes.is_empty() {
            self.0.lista_examenes.append(
                &gtk::Label::builder()
                    .label("Sin exámenes programados. Creá uno para ajustar los intervalos FSRS antes de tu parcial.")
                    .xalign(0.0)
                    .wrap(true)
                    .css_classes(["orbital-context-empty"])
                    .build(),
            );
        } else {
            for ex in &almacen.examenes {
                let est = evaluar_examen(ex, &tarjetas, &almacen, hoy);
                let fila = gtk::Box::builder()
                    .orientation(gtk::Orientation::Horizontal)
                    .spacing(8)
                    .build();
                let info = gtk::Label::builder()
                    .label(format!(
                        "{} · faltan {} d · Preparación estimada: {} % · Sugerido: {} nuevas/día ({} tarjetas)",
                        ex.nombre,
                        est.dias_restantes,
                        est.preparacion_pct,
                        est.nuevas_sugeridas_por_dia,
                        est.total_tarjetas
                    ))
                    .xalign(0.0)
                    .hexpand(true)
                    .wrap(true)
                    .css_classes(["caption"])
                    .build();
                let b_est = gtk::Button::builder()
                    .label("Estudiar para examen")
                    .css_classes(["pill", "suggested-action"])
                    .build();
                let b_del = gtk::Button::builder()
                    .icon_name("user-trash-symbolic")
                    .tooltip_text("Quitar examen")
                    .css_classes(["flat"])
                    .build();
                b_del.update_property(&[gtk::accessible::Property::Label(&format!(
                    "Quitar examen {}",
                    ex.nombre
                ))]);

                let weak = Rc::downgrade(&self.0);
                let filtro = ex.filtro_mazo.clone();
                let fecha = ex.fecha_examen_dia;
                b_est.connect_clicked(move |_| {
                    if let Some(inner) = weak.upgrade() {
                        VistaFlashcards(inner).iniciar_sesion(&filtro, false, Some(fecha));
                    }
                });
                let weak_d = Rc::downgrade(&self.0);
                let id_ex = ex.id.clone();
                b_del.connect_clicked(move |_| {
                    if let Some(inner) = weak_d.upgrade() {
                        inner
                            .almacen
                            .borrow_mut()
                            .examenes
                            .retain(|e| e.id != id_ex);
                        let v = VistaFlashcards(inner);
                        v.persistir();
                        v.refrescar_mazos_y_examenes();
                    }
                });
                fila.append(&info);
                fila.append(&b_est);
                fila.append(&b_del);
                self.0.lista_examenes.append(&fila);
            }
        }

        // Lista de mazos virtuales.
        while let Some(ch) = self.0.lista_mazos.first_child() {
            self.0.lista_mazos.remove(&ch);
        }
        let consulta = self.0.filtro_busqueda.text().to_lowercase();
        let mazos = construir_mazos(&tarjetas, &almacen, hoy, self.0.agrupacion.get());
        let filtrados: Vec<_> = mazos
            .into_iter()
            .filter(|m| {
                consulta.is_empty()
                    || m.nombre.to_lowercase().contains(&consulta)
                    || m.clave.to_lowercase().contains(&consulta)
            })
            .collect();

        if filtrados.is_empty() {
            let msg = gtk::Label::builder()
                .label("No se encontraron tarjetas. Escribí un bloque :::flashcard, un hueco {{c1::texto}} o un par Pregunta :: Respuesta en cualquier nota.")
                .xalign(0.0)
                .wrap(true)
                .margin_top(12)
                .margin_bottom(12)
                .margin_start(12)
                .margin_end(12)
                .css_classes(["orbital-context-empty"])
                .build();
            let row = gtk::ListBoxRow::builder()
                .activatable(false)
                .selectable(false)
                .child(&msg)
                .build();
            self.0.lista_mazos.append(&row);
            return;
        }

        for m in filtrados {
            let fila = gtk::Box::builder()
                .orientation(gtk::Orientation::Horizontal)
                .spacing(10)
                .margin_top(8)
                .margin_bottom(8)
                .margin_start(12)
                .margin_end(12)
                .build();
            let textos = gtk::Box::builder()
                .orientation(gtk::Orientation::Vertical)
                .spacing(2)
                .hexpand(true)
                .build();
            textos.append(
                &gtk::Label::builder()
                    .label(&m.nombre)
                    .xalign(0.0)
                    .css_classes(["heading"])
                    .build(),
            );
            let sang = if m.sanguijuelas > 0 {
                format!(" · ⚠ {} sanguijuela(s)", m.sanguijuelas)
            } else {
                String::new()
            };
            textos.append(
                &gtk::Label::builder()
                    .label(format!(
                        "{} totales · {} nuevas · {} aprendiendo · {} vencidas{}",
                        m.total, m.nuevas, m.aprendiendo, m.vencidas, sang
                    ))
                    .xalign(0.0)
                    .css_classes(["dim-label", "caption"])
                    .build(),
            );

            let b_est = gtk::Button::builder()
                .label("Estudiar")
                .css_classes(["pill", "suggested-action"])
                .build();
            let b_cram = gtk::Button::builder()
                .label("Cram")
                .tooltip_text("Repaso libre de todo el mazo sin alterar las fechas FSRS")
                .css_classes(["pill"])
                .build();

            let weak = Rc::downgrade(&self.0);
            let clave1 = m.clave.clone();
            b_est.connect_clicked(move |_| {
                if let Some(inner) = weak.upgrade() {
                    VistaFlashcards(inner).iniciar_sesion(&clave1, false, None);
                }
            });
            let weak2 = Rc::downgrade(&self.0);
            let clave2 = m.clave.clone();
            b_cram.connect_clicked(move |_| {
                if let Some(inner) = weak2.upgrade() {
                    VistaFlashcards(inner).iniciar_sesion(&clave2, true, None);
                }
            });

            fila.append(&textos);
            fila.append(&b_cram);
            fila.append(&b_est);
            let row = gtk::ListBoxRow::builder()
                .activatable(false)
                .selectable(false)
                .child(&fila)
                .build();
            self.0.lista_mazos.append(&row);
        }
    }

    /// Inicia una sesión de repaso sobre `filtro_mazo` (`modo_cram = true` no altera FSRS).
    pub fn iniciar_sesion(&self, filtro_mazo: &str, modo_cram: bool, tope_examen: Option<u32>) {
        let hoy = dia_actual_unix();
        let cola = {
            let tarjetas = self.0.tarjetas.borrow();
            let almacen = self.0.almacen.borrow();
            let prereqs = self.0.prereqs.borrow();
            construir_cola_estudio(
                &tarjetas,
                &almacen,
                filtro_mazo,
                hoy,
                &almacen.config,
                &prereqs,
                modo_cram,
            )
        };
        *self.0.mazo_actual.borrow_mut() = filtro_mazo.to_owned();
        self.0.modo_cram.set(modo_cram);
        self.0.tope_examen_activo.set(tope_examen);
        *self.0.cola.borrow_mut() = cola;
        self.0.indice.set(0);
        *self.0.ultimo_deshacer.borrow_mut() = None;
        self.0.btn_deshacer.set_sensitive(false);
        self.0.lbl_aviso_topo.set_visible(false);

        self.0.btn_tab_repaso.set_active(true);
        self.0.stack.set_visible_child_name("repaso");
        self.mostrar_tarjeta_actual();
    }

    fn mostrar_tarjeta_actual(&self) {
        let i = &self.0;
        let cola = i.cola.borrow();
        let idx = i.indice.get();
        i.revelada.set(false);
        i.pista_visible.set(false);
        *i.inicio_tarjeta.borrow_mut() = Instant::now();

        if idx >= cola.len() {
            i.lbl_sesion.set_label("¡Sesión completada por hoy!");
            i.lbl_meta_tarjeta.set_label("");
            i.reader_anverso.reset();
            i.reader_anverso.render(
                preparar_markdown_cara(
                    "## ¡Al día!\n\nNo quedan más tarjetas pendientes en este mazo. Podés volver a **Mazos** o probar el modo **Cram**.",
                ),
                || None,
                None,
            );
            i.caja_pista.set_visible(false);
            i.visor_oclusion.limpiar();
            i.caja_escribir.set_visible(false);
            i.caja_feynman_borrador.set_visible(false);
            i.caja_reverso.set_visible(false);
            i.btn_mostrar.set_visible(false);
            i.caja_calificar.set_visible(false);
            return;
        }

        let t = &cola[idx];
        let restantes = cola.len() - idx;
        let modo_txt = if i.modo_cram.get() {
            " · Modo Cram (sin alterar FSRS)"
        } else if i.tope_examen_activo.get().is_some() {
            " · Modo Examen"
        } else {
            ""
        };
        i.lbl_sesion.set_label(&format!(
            "Tarjeta {} de {} (quedan {}){}",
            idx + 1,
            cola.len(),
            restantes,
            modo_txt
        ));

        let prog = i.almacen.borrow().programacion(&t.id);
        let sang = if prog.sanguijuela {
            " · ⚠ Sanguijuela"
        } else {
            ""
        };
        let tags_txt = if t.etiquetas.is_empty() {
            String::new()
        } else {
            format!(
                " · {}",
                t.etiquetas
                    .iter()
                    .take(4)
                    .map(|e| format!("#{e}"))
                    .collect::<Vec<_>>()
                    .join(" ")
            )
        };
        i.lbl_meta_tarjeta.set_label(&format!(
            "{} · {} · {} (L{}){}{}",
            t.tipo.etiqueta(),
            prog.estado.etiqueta(),
            t.ruta_nota,
            t.linea,
            tags_txt,
            sang
        ));

        let base_dir = i
            .raiz_boveda
            .borrow()
            .as_ref()
            .and_then(|r| r.join(&t.ruta_nota).parent().map(PathBuf::from));
        i.reader_anverso.reset();
        i.reader_anverso.render(
            preparar_markdown_cara(&t.anverso),
            || None,
            base_dir.clone(),
        );

        // Oclusión de imagen (`024b`).
        if let Some(oc) = &t.oclusion {
            let img_abs = i.raiz_boveda.borrow().as_ref().map(|raiz| {
                let directa = raiz.join(&oc.imagen);
                if directa.is_file() {
                    directa
                } else {
                    base_dir
                        .as_ref()
                        .map(|d| d.join(&oc.imagen))
                        .unwrap_or(directa)
                }
            });
            i.visor_oclusion.cargar(img_abs.as_deref(), oc.clone());
        } else {
            i.visor_oclusion.limpiar();
        }

        // Contexto vivo (`C`).
        let ctx_txt = if t.contexto.is_empty() {
            format!("Nota: {} (línea {})", t.ruta_nota, t.linea)
        } else {
            format!("{} (línea {})\n\n{}", t.ruta_nota, t.linea, t.contexto)
        };
        i.lbl_contexto.set_label(&ctx_txt);

        // Pista progresiva.
        if let Some(pista) = &t.pista {
            i.lbl_pista.set_label(&format!("Pista: {pista}"));
            i.lbl_pista.set_visible(false);
            i.btn_pista.set_visible(true);
            i.caja_pista.set_visible(true);
        } else {
            i.caja_pista.set_visible(false);
        }

        // Modo Escribir.
        i.entrada_escribir.set_text("");
        i.lbl_diff_escribir.set_visible(false);
        i.caja_escribir.set_visible(t.tipo == TipoTarjeta::Escribir);

        // Modo Feynman.
        i.texto_feynman.buffer().set_text("");
        i.caja_feynman_borrador
            .set_visible(t.tipo == TipoTarjeta::Feynman);
        i.caja_feynman_check.set_visible(false);
        i.lbl_feynman_rec.set_visible(false);

        i.caja_reverso.set_visible(false);
        i.btn_mostrar.set_visible(true);
        i.caja_calificar.set_visible(false);
    }

    fn mostrar_pista(&self) {
        let i = &self.0;
        if i.caja_pista.is_visible() && !i.pista_visible.get() {
            i.pista_visible.set(true);
            i.lbl_pista.set_visible(true);
            i.btn_pista.set_visible(false);
        }
    }

    pub fn revelar_respuesta(&self) {
        let i = &self.0;
        if i.revelada.get() {
            return;
        }
        let cola = i.cola.borrow();
        let idx = i.indice.get();
        let Some(t) = cola.get(idx) else { return };

        i.revelada.set(true);
        if t.tipo == TipoTarjeta::Oclusion {
            i.visor_oclusion.set_revelada(true);
        }
        let base_dir = i
            .raiz_boveda
            .borrow()
            .as_ref()
            .and_then(|r| r.join(&t.ruta_nota).parent().map(PathBuf::from));
        i.reader_reverso.reset();
        i.reader_reverso
            .render(preparar_markdown_cara(&t.reverso), || None, base_dir);
        i.caja_reverso.set_visible(true);
        i.btn_mostrar.set_visible(false);
        i.caja_calificar.set_visible(true);

        // Diff visual para `tipo=escribir`.
        if t.tipo == TipoTarjeta::Escribir {
            let res = comparar_respuesta_escrita(i.entrada_escribir.text().as_str(), &t.reverso);
            let mut markup = format!("<b>Coincidencia: {:.0} %</b>  —  ", res.similitud * 100.0);
            for seg in &res.segmentos {
                match seg {
                    SegmentoDiff::Igual(s) => markup.push_str(&glib::markup_escape_text(s)),
                    SegmentoDiff::Sobra(s) => {
                        markup.push_str(&format!(
                            "<span foreground=\"#ff6b8b\"><s>{}</s></span>",
                            glib::markup_escape_text(s)
                        ));
                    }
                    SegmentoDiff::Falta(s) => {
                        markup.push_str(&format!(
                            "<span foreground=\"#69db7c\"><b>{}</b></span>",
                            glib::markup_escape_text(s)
                        ));
                    }
                }
            }
            i.lbl_diff_escribir.set_markup(&markup);
            i.lbl_diff_escribir.set_visible(true);
        }

        // Checklist Feynman con recomendación automática.
        while let Some(ch) = i.caja_feynman_check.first_child() {
            i.caja_feynman_check.remove(&ch);
        }
        if !t.puntos_clave.is_empty() {
            i.caja_feynman_check.append(
                &gtk::Label::builder()
                    .label("Tildá los puntos clave que cubriste:")
                    .xalign(0.0)
                    .css_classes(["dim-label", "caption"])
                    .build(),
            );
            let total = t.puntos_clave.len();
            let cont = Rc::new(Cell::new(0usize));
            i.lbl_feynman_rec.set_label(&format!(
                "Sugerencia Feynman: {} (0/{total} puntos cubiertos)",
                recomendar_calificacion_feynman(0, total).etiqueta()
            ));
            i.lbl_feynman_rec.set_visible(true);
            for punto in &t.puntos_clave {
                let cb = gtk::CheckButton::builder().label(punto).build();
                let cont_cl = cont.clone();
                let lbl = i.lbl_feynman_rec.clone();
                cb.connect_toggled(move |b| {
                    let n = if b.is_active() {
                        cont_cl.get() + 1
                    } else {
                        cont_cl.get().saturating_sub(1)
                    };
                    cont_cl.set(n);
                    let rec = recomendar_calificacion_feynman(n, total);
                    lbl.set_label(&format!(
                        "Sugerencia Feynman: {} ({n}/{total} puntos cubiertos)",
                        rec.etiqueta()
                    ));
                });
                i.caja_feynman_check.append(&cb);
            }
            i.caja_feynman_check.set_visible(true);
        }

        // Vista previa de intervalos FSRS-5 / SM-2 en los 4 botones.
        if i.modo_cram.get() {
            let textos = ["1 · Otra vez", "2 · Difícil", "3 · Bien", "4 · Fácil"];
            for (b, txt) in i.botones_cal.iter().zip(textos) {
                b.set_label(txt);
            }
        } else {
            let hoy = dia_actual_unix();
            let almacen = i.almacen.borrow();
            let prog = almacen.programacion(&t.id);
            let prev = vista_previa_intervalos(
                &prog,
                hoy,
                &almacen.config,
                &t.id,
                i.tope_examen_activo.get(),
            );
            let nombres = ["1 · Otra vez", "2 · Difícil", "3 · Bien", "4 · Fácil"];
            for idx_b in 0..4 {
                i.botones_cal[idx_b].set_label(&format!("{} ({})", nombres[idx_b], prev[idx_b]));
            }
        }
    }

    pub fn calificar_actual(&self, cal: Calificacion) {
        let i = &self.0;
        let idx = i.indice.get();
        let tarjeta_opt = i.cola.borrow().get(idx).cloned();
        let Some(tarjeta) = tarjeta_opt else { return };

        i.lbl_aviso_topo.set_visible(false);
        let dur_ms = i.inicio_tarjeta.borrow().elapsed().as_millis().min(600_000) as u32;
        let hoy = dia_actual_unix();

        if !i.modo_cram.get() {
            let (prog_ant, nuevo_topo) = {
                let mut alm = i.almacen.borrow_mut();
                let ant = alm.programacion(&tarjeta.id);
                let cfg = alm.config.clone();
                let (sig, reg) = calificar(
                    &ant,
                    cal,
                    hoy,
                    &cfg,
                    dur_ms,
                    &tarjeta.id,
                    i.tope_examen_activo.get(),
                );
                alm.tarjetas.insert(tarjeta.id.clone(), sig);
                alm.historial.push(reg);

                // Enterrar hermanas si corresponde.
                if cfg.enterrar_hermanas {
                    let grupo = &tarjeta.grupo_hermanas;
                    let hermanas: Vec<String> = i
                        .tarjetas
                        .borrow()
                        .iter()
                        .filter(|t| &t.grupo_hermanas == grupo && t.id != tarjeta.id)
                        .map(|t| t.id.clone())
                        .collect();
                    for hid in hermanas {
                        let mut hp = alm.programacion(&hid);
                        hp.enterrada_hasta_dia = hoy + 1;
                        alm.tarjetas.insert(hid, hp);
                    }
                }

                // Topo-SRS reactivo si falló (`OtraVez`).
                let refuerzo = if cal == Calificacion::OtraVez && cfg.topo_srs {
                    let ya: HashSet<String> =
                        i.cola.borrow().iter().map(|t| t.id.clone()).collect();
                    tarjetas_prerrequisito_refuerzo(
                        &tarjeta.ruta_nota,
                        &i.tarjetas.borrow(),
                        &alm,
                        &i.prereqs.borrow(),
                        &ya,
                        hoy,
                        2,
                    )
                } else {
                    Vec::new()
                };
                (ant, refuerzo)
            };

            *i.ultimo_deshacer.borrow_mut() = Some(PasoDeshacer {
                id_tarjeta: tarjeta.id.clone(),
                prog_anterior: prog_ant,
                indice_cola: idx,
                habia_registro: true,
            });
            i.btn_deshacer.set_sensitive(true);
            self.persistir();

            if !nuevo_topo.is_empty() {
                let n_ref = nuevo_topo.len();
                let mut cola = i.cola.borrow_mut();
                for (k, t_ref) in nuevo_topo.into_iter().enumerate() {
                    let pos = (idx + 1 + k).min(cola.len());
                    cola.insert(pos, t_ref);
                }
                i.lbl_aviso_topo.set_label(&format!(
                    "Topo-SRS: se agregaron {n_ref} tarjeta(s) de una nota prerrequisito para reforzar la base."
                ));
                i.lbl_aviso_topo.set_visible(true);
            }
        }

        // Si respondió `OtraVez`, reencolar la tarjeta al final para volver a practicarla hoy.
        if cal == Calificacion::OtraVez {
            i.cola.borrow_mut().push(tarjeta);
        }
        i.indice.set(idx + 1);
        self.mostrar_tarjeta_actual();
    }

    fn deshacer_ultima(&self) {
        let i = &self.0;
        let Some(paso) = i.ultimo_deshacer.borrow_mut().take() else {
            return;
        };
        {
            let mut alm = i.almacen.borrow_mut();
            alm.tarjetas
                .insert(paso.id_tarjeta.clone(), paso.prog_anterior);
            if paso.habia_registro {
                alm.historial.pop();
            }
        }
        self.persistir();
        i.indice.set(paso.indice_cola);
        i.btn_deshacer.set_sensitive(false);
        self.mostrar_tarjeta_actual();
    }

    fn enterrar_actual(&self) {
        let i = &self.0;
        let idx = i.indice.get();
        let Some(t) = i.cola.borrow().get(idx).cloned() else {
            return;
        };
        let hoy = dia_actual_unix();
        {
            let mut alm = i.almacen.borrow_mut();
            let mut p = alm.programacion(&t.id);
            p.enterrada_hasta_dia = hoy + 1;
            alm.tarjetas.insert(t.id.clone(), p);
        }
        self.persistir();
        i.indice.set(idx + 1);
        self.mostrar_tarjeta_actual();
    }

    fn suspender_actual(&self) {
        let i = &self.0;
        let idx = i.indice.get();
        let Some(t) = i.cola.borrow().get(idx).cloned() else {
            return;
        };
        {
            let mut alm = i.almacen.borrow_mut();
            let mut p = alm.programacion(&t.id);
            p.suspendida = true;
            alm.tarjetas.insert(t.id.clone(), p);
        }
        self.persistir();
        i.indice.set(idx + 1);
        self.mostrar_tarjeta_actual();
    }

    fn abrir_nota_actual(&self) {
        let i = &self.0;
        let idx = i.indice.get();
        if let Some(t) = i.cola.borrow().get(idx)
            && let Some(f) = i.al_abrir_nota.borrow().as_ref()
        {
            f(&t.ruta_nota, t.linea);
        }
    }

    fn dialogo_nuevo_examen(&self) {
        let nombre_ent = gtk::Entry::builder()
            .placeholder_text("Nombre (ej. Parcial de Álgebra)")
            .build();
        let filtro_ent = gtk::Entry::builder()
            .placeholder_text("Filtro de mazo (vacío = toda la bóveda, o tag:algebra)")
            .build();
        let dias_spin = gtk::SpinButton::with_range(1.0, 365.0, 1.0);
        dias_spin.set_value(14.0);

        let form = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(8)
            .build();
        form.append(&nombre_ent);
        form.append(&filtro_ent);
        let fila_dias = gtk::Box::builder()
            .orientation(gtk::Orientation::Horizontal)
            .spacing(8)
            .build();
        fila_dias.append(
            &gtk::Label::builder()
                .label("Días hasta el examen:")
                .xalign(0.0)
                .hexpand(true)
                .build(),
        );
        fila_dias.append(&dias_spin);
        form.append(&fila_dias);

        let dialog = adw::AlertDialog::builder()
            .heading("Nuevo objetivo de examen")
            .body("FSRS-5 ajustará los intervalos para que las tarjetas lleguen repasadas antes de la fecha.")
            .extra_child(&form)
            .default_response("crear")
            .close_response("cancelar")
            .build();
        dialog.add_response("cancelar", "Cancelar");
        dialog.add_response("crear", "Crear");
        dialog.set_response_appearance("crear", adw::ResponseAppearance::Suggested);

        let weak = Rc::downgrade(&self.0);
        let parent = self.0.root.root().map(|r| r.upcast::<gtk::Widget>());
        dialog.choose(
            parent.as_ref(),
            None::<&gtk::gio::Cancellable>,
            move |resp| {
                if resp != "crear" {
                    return;
                }
                let Some(i) = weak.upgrade() else { return };
                let nombre = nombre_ent.text().trim().to_owned();
                if nombre.is_empty() {
                    return;
                }
                let filtro = filtro_ent.text().trim().to_owned();
                let dias = dias_spin.value() as u32;
                let hoy = dia_actual_unix();
                let ex = ObjetivoExamen {
                    id: format!("ex-{hoy}-{}", i.almacen.borrow().examenes.len() + 1),
                    nombre,
                    filtro_mazo: if filtro.is_empty() {
                        "todas".to_owned()
                    } else {
                        filtro
                    },
                    fecha_examen_dia: hoy + dias,
                    retencion_objetivo: 0.92,
                };
                i.almacen.borrow_mut().examenes.push(ex);
                let v = VistaFlashcards(i);
                v.persistir();
                v.refrescar_mazos_y_examenes();
            },
        );
    }

    #[cfg(test)]
    pub fn estado_sesion_texto(&self) -> String {
        self.0.lbl_sesion.label().to_string()
    }

    #[cfg(test)]
    pub fn conteo_mazos(&self) -> usize {
        let mut n = 0;
        let mut ch = self.0.lista_mazos.first_child();
        while let Some(w) = ch {
            n += 1;
            ch = w.next_sibling();
        }
        n
    }
}
