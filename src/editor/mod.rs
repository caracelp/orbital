//! Editor de notas (especificación 002): sesión, guardado automático y vistas.
//!
//! El guardado nunca toca el buffer (no se mueve el cursor ni se pierde el deshacer) y la escritura
//! corre en otro hilo. Se guarda 2 s después de la última tecla, y antes de cambiar de nota, renombrar
//! o cerrar ([`Editor::flush`]).

pub mod arrastrar;
mod buscar_en_nota;
#[cfg(test)]
#[path = "carrusel_tests.rs"]
mod carrusel_tests;
pub mod code;
mod color_texto;
pub mod completion;
pub mod conflict;
mod cursores;
#[cfg(test)]
#[path = "diagramas_tests.rs"]
mod diagramas_tests;
mod ecuacion;
#[cfg(test)]
#[path = "ecuaciones_tests.rs"]
mod ecuaciones_tests;
mod edicion_visual;
mod enfoque;
pub mod falacias;
#[cfg(test)]
#[path = "falacias_tests.rs"]
mod falacias_tests;
pub mod find;
mod flechas;
#[cfg(test)]
#[path = "formulas_tests.rs"]
mod formulas_tests;
#[cfg(test)]
#[path = "galeria_tests.rs"]
mod galeria_tests;
#[cfg(test)]
#[path = "graficos3d_tests.rs"]
mod graficos3d_tests;
#[cfg(test)]
#[path = "graficos_tests.rs"]
mod graficos_tests;
mod guardado;
pub mod html;
mod ids_bloque;
#[cfg(test)]
#[path = "indice_tests.rs"]
mod indice_tests;
mod insertar_galeria;
mod insertar_indice;
mod insertar_toc;
mod medicion;
pub mod multi_cursor;
pub mod notas_al_pie;
mod numeros;
#[cfg(test)]
#[path = "numeros_tests.rs"]
mod numeros_tests;
pub mod ortografia;
#[cfg(test)]
#[path = "ortografia_tests.rs"]
mod ortografia_tests;
pub mod outliner;
pub mod pegar_url;
mod plegado;
pub mod poesia;
#[cfg(test)]
#[path = "poesia_tests.rs"]
mod poesia_tests;
pub(crate) mod posicion;
pub mod props;
pub mod reader;
pub mod right_sidebar;
mod sugerencias;
mod tablas;
#[cfg(test)]
#[path = "toc_tests.rs"]
mod toc_tests;
mod vista_previa;
mod vistas;

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gtk::prelude::*;
use gtk::{gio, glib};
use orbital_vault::session::{EditSession, ExternalAction, SaveOutcome, SessionState};
use orbital_vault::{EntryKind, Format, Note, RelPath, Vault, Zone};
use sourceview5::prelude::*;

use crate::write_ctx;

/// Segundos sin teclas antes de guardar (FR-002).
const AUTOSAVE: Duration = Duration::from_secs(2);
/// Reintentos después de un guardado fallido (research R4).
const RETRIES: [u64; 3] = [5, 15, 60];

/// Estado visible del guardado (FR-007).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    /// Todo guardado; con la hora del último guardado de esta sesión, si hubo.
    Saved(Option<String>),
    Pending,
    Saving,
    Conflict,
    Failed(String),
}

impl Status {
    /// Texto para la interfaz (no depende del color).
    pub fn label(&self) -> String {
        match self {
            Self::Saved(Some(at)) => format!("Guardado a las {at}"),
            Self::Saved(None) => String::new(),
            Self::Pending => "Cambios sin guardar".into(),
            Self::Saving => "Guardando…".into(),
            Self::Conflict => "Cambió en el disco: no se guarda solo".into(),
            Self::Failed(_) => "No se pudo guardar; reintentando".into(),
        }
    }
}

type StatusFn = Box<dyn Fn(&Status)>;
type ErrorFn = Box<dyn Fn(&str)>;
type SavedFn = Box<dyn Fn(&RelPath, u64)>;
type HeaderFn = Box<dyn Fn(&RelPath, &Header) -> Option<gtk::Widget>>;

/// Lo que se muestra arriba de la vista formateada: las propiedades de la nota.
pub struct Header {
    pub entries: Vec<orbital_vault::props::PropEntry>,
    /// Error de sintaxis del bloque (la lista no se edita).
    pub error: Option<orbital_vault::props::PropError>,
    pub read_only: bool,
}
type LinkFn = Box<dyn Fn(&RelPath, &str)>;
type ViewFn = Box<dyn Fn(Format, View)>;
/// Cambio del texto de la nota abierta (OnStage, 014).
type TextChangedFn = Box<dyn Fn()>;

/// Vistas de una nota `.md` (FR-008).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    Codigo,
    Lectura,
    Dividida,
    /// Edición directa de una nota `.html` (US4).
    Visual,
}

impl View {
    pub fn name(self) -> &'static str {
        match self {
            Self::Codigo => "codigo",
            Self::Lectura => "lectura",
            Self::Dividida => "dividida",
            Self::Visual => "visual",
        }
    }
    pub fn from_name(s: &str) -> Option<Self> {
        match s {
            "codigo" => Some(Self::Codigo),
            "lectura" => Some(Self::Lectura),
            "dividida" => Some(Self::Dividida),
            "visual" => Some(Self::Visual),
            _ => None,
        }
    }
}

/// Espera después de un cambio en la vista Visual antes de llevarlo al texto.
const VISUAL_SYNC: Duration = Duration::from_millis(300);

/// Actualización de la vista formateada después de la última tecla (research R3).
const RENDER_DELAY: Duration = Duration::from_millis(150);

/// Los bloques con id de una nota, para las sugerencias de `[[nota#^` (026).
type BloquesDeNota = Rc<Vec<orbital_vault::bloques::BloqueConId>>;

struct Inner {
    view: sourceview5::View,
    buffer: sourceview5::Buffer,
    code_scroller: gtk::ScrolledWindow,
    /// Scroller de Código con la capa de cursores extra encima (el hijo izquierdo del `Paned`).
    code_capa: gtk::Overlay,
    /// Cursores extra del multi-cursor (006): el principal sigue siendo la selección nativa.
    extra: RefCell<multi_cursor::ExtraCursors>,
    /// Selección nativa guardada durante un Alt+clic para reponerla al soltar.
    extra_base: Cell<Option<(i32, i32)>>,
    caren: multi_cursor::CarenOverlay,
    reader: reader::Reader,
    /// Contenedor responsivo de Lectura + Ficha Wiki (071).
    lectura_box: gtk::Box,
    /// Tarjeta wiki estilo Wikipedia anclada a la derecha en Lectura (071).
    ficha_panel: crate::ficha::PanelFicha,
    /// Esquemas de fichas cargados de `.orbital/fichas.yaml` (071).
    config_fichas: RefCell<orbital_vault::fichas::ConfigFichas>,
    /// Tipos de callout personalizados cargados de `.orbital/callouts.yaml` (078).
    config_callouts: RefCell<orbital_vault::callouts::ConfigCallouts>,
    root: gtk::Paned,
    /// `texto` (código y vista formateada) o `visual` (notas `.html`).
    stack: gtk::Stack,
    visual: html::Visual,
    format: Cell<Format>,
    /// Última vista usada por formato (FR-013).
    md_pref: Cell<View>,
    html_pref: Cell<View>,
    /// La nota `.html` tiene JavaScript en el cuerpo: sin vista Visual.
    html_scripts: Cell<bool>,
    /// Hay cambios de la vista Visual que todavía no pasaron al texto.
    visual_pending: Cell<bool>,
    visual_gen: Cell<u64>,
    /// Ignorar el cambio de vista del selector mientras se rearma.
    switching: Cell<bool>,
    switcher: adw::ToggleGroup,
    mode: Cell<View>,
    render_generation: Cell<u64>,
    /// La nota en pantalla tiene codeblocks generados: al llegar un snapshot de tags hay que
    /// volver a renderizar (005, T016).
    doc_has_generated: Cell<bool>,
    base_dir: RefCell<Option<std::path::PathBuf>>,
    on_header: RefCell<Option<HeaderFn>>,
    on_link: RefCell<Option<LinkFn>>,
    on_view: RefCell<Option<ViewFn>>,
    on_text_changed: RefCell<Option<TextChangedFn>>,
    session: RefCell<Option<EditSession>>,
    vault: RefCell<Option<Arc<Vault>>>,
    /// Ignorar `changed` mientras se carga un texto.
    loading: Cell<bool>,
    /// Cada cambio sube la generación; un temporizador viejo no guarda.
    generation: Cell<u64>,
    saving: Cell<bool>,
    /// Los cambios del buffer son ids de bloque que agrega el guardado (026): no son teclas.
    asignando_ids: Cell<bool>,
    edited_during_save: Cell<bool>,
    on_status: RefCell<Option<StatusFn>>,
    on_error: RefCell<Option<ErrorFn>>,
    on_saved: RefCell<Option<SavedFn>>,
    /// La nota abierta sin su texto (ruta, zona, formato): para editar propiedades sobre el texto
    /// del editor con `Note::reparse`.
    meta: RefCell<Option<Note>>,
    /// Cuenta los cambios del texto; sirve para saber si «Deshacer» sigue siendo lo último.
    edits: Cell<u64>,
    completion: completion::LinkCompletionPopover,
    completion_dismissed_at: Cell<Option<i32>>,
    completion_active_start: Cell<Option<i32>>,
    completion_is_tag: Cell<bool>,
    completion_is_marker: Cell<bool>,
    /// El autocompletado abierto es de tipos de relación (049).
    completion_is_relation: Cell<bool>,
    /// El autocompletado abierto es de íconos en línea `:nombre:` (062).
    completion_is_icon: Cell<bool>,
    /// El autocompletado abierto es de variables de plantilla `{{...}}` (066).
    completion_is_template: Cell<bool>,
    /// El autocompletado abierto es una clave de frontmatter YAML (069).
    completion_is_fm_key: Cell<bool>,
    /// El autocompletado abierto es palabra / valor de frontmatter / enlace al vuelo (069).
    completion_is_word: Cell<bool>,
    /// La sugerencia abierta es de citas (081).
    completion_is_cita: Cell<bool>,
    /// Marcas de saltos de cursor de una plantilla recién aplicada (066).
    template_marks: RefCell<Vec<gtk::TextMark>>,
    /// Bloques de la nota de `[[nota#^` (026): `(nota, bloques)`; `None` mientras se lee.
    completion_bloques: RefCell<Option<(String, Option<BloquesDeNota>)>>,
    /// Bóveda de la que salieron los candidatos de autocompletado. `Weak`: mientras exista, la
    /// dirección no se reutiliza, así que comparar punteros es seguro.
    completion_vault: RefCell<std::sync::Weak<Vault>>,
    /// Notas que incrusta la nota abierta (US5).
    embed_deps: RefCell<Vec<RelPath>>,
    /// Índice de búsqueda compartido con el panel, para los codeblocks `indice` (005).
    search_index: RefCell<Option<Arc<std::sync::RwLock<orbital_vault::SearchIndex>>>>,
    container: gtk::Box,
    find_bar: find::FindBar,
    search_ctx: sourceview5::SearchContext,
    search_settings: sourceview5::SearchSettings,
    reader_matches: RefCell<Vec<buscar_en_nota::Coincidencia>>,
    reader_current_idx: Cell<Option<usize>>,
    visual_matches: Cell<u32>,
    visual_current_idx: Cell<u32>,
    /// Outliner plegable (028): marcas al comienzo de la línea de cada elemento plegado.
    pliegues: RefCell<Vec<gtk::TextMark>>,
    /// Última pasada del árbol de plegables.
    arbol: RefCell<Option<plegado::Arbol>>,
    /// Sube con cada cambio del texto (también los del guardado y la carga).
    texto_gen: Cell<u64>,
    /// Reconciliación pendiente (300 ms después de la última tecla).
    plegado_gen: Cell<u64>,
    /// Ids del guardado y outliner: sus ediciones no despliegan (research R5).
    sin_desplegar: Cell<bool>,
    tag_plegado: gtk::TextTag,
    /// Lo que queda fuera del elemento enfocado (028, research R9).
    tag_fuera: gtk::TextTag,
    /// Marca al comienzo del elemento enfocado (gravedad derecha).
    enfoque: RefCell<Option<gtk::TextMark>>,
    /// Miga de pan del enfoque, arriba del editor.
    migas: enfoque::Migas,
    /// Barra contextual de tablas avanzadas (064): oculta fuera de tablas Markdown.
    barra_tabla: tablas::BarraTabla,
    on_enfoque: RefCell<Option<Box<dyn Fn()>>>,
    /// Canal de las flechitas (`flechas.rs`).
    flechas: sourceview5::GutterRendererPixbuf,
    /// Canal de los números de línea (`numeros.rs`, 054).
    numeros: sourceview5::GutterRendererText,
    /// Canal de manijas de arrastre de bloques (`arrastrar.rs`, 073).
    manijas: sourceview5::GutterRendererText,
    /// Indicador visual de línea de destino al arrastrar bloques (`arrastrar.rs`, 073).
    indicador_arrastre: gtk::DrawingArea,
    on_plegado: RefCell<Option<plegado::PlegadoFn>>,
    /// Últimas claves avisadas a la ventana.
    plegado_claves: RefCell<Vec<orbital_vault::Clave>>,
    /// Sube con cada cambio de lo plegado (el canal guarda lo oculto de cada cuadro).
    plegado_version: Cell<u64>,
    /// Globito con la fórmula bajo el cursor en Código (050); se arma con la primera.
    vista_previa: RefCell<Option<vista_previa::VistaPrevia>>,
    vista_previa_gen: Cell<u64>,
    /// Corrector ortográfico y análisis de sintaxis (018).
    ortografia_gen: Cell<u64>,
    ortografia_avisos: RefCell<Vec<ortografia::AvisoBuffer>>,
    ortografia_lector: RefCell<Vec<ortografia::AvisoLector>>,
    ortografia_ignoradas: RefCell<std::collections::HashSet<String>>,
    ortografia_terminos_boveda: RefCell<std::collections::HashSet<String>>,
    ortografia_popover: RefCell<Option<gtk::Popover>>,
    on_ortografia: RefCell<Option<ortografia::OrtografiaFn>>,
    /// Resaltado de rimas en vivo dentro de ` ```poema ` / ` ```letra ` (020a).
    poesia_gen: Cell<u64>,
    /// Subrayado opcional de falacias en Código (022, apagado por defecto).
    falacias_gen: Cell<u64>,
    falacias_rangos: RefCell<Vec<(i32, i32, String)>>,
    falacias_descartadas: RefCell<std::collections::HashSet<String>>,
}

/// El editor de la nota abierta.
#[derive(Clone)]
pub struct Editor(Rc<Inner>);

impl Default for Editor {
    fn default() -> Self {
        Self::new()
    }
}

impl Editor {
    pub fn new() -> Self {
        let (view, buffer) = code::new_view();
        // El editor va directo en la ventana con desplazamiento: así GTK solo calcula la parte
        // visible del texto. Dentro de un adw::Clamp calculaba todo el documento en cada tecla
        // (30 ms por tecla con 100 KB). El ancho de la columna se limita con márgenes.
        let caren = multi_cursor::CarenOverlay::new();
        // La vista va directo en su `ScrolledWindow` (si no, GTK dispone el documento entero en
        // cada tecla: 8 ms con 100 KB contra 2 ms). La capa de los cursores extra (006) envuelve el
        // scroller desde afuera y dibuja en coordenadas de lo visible.
        let code_scroller = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .child(&view)
            .build();
        let flechas = flechas::nuevo();
        let numeros = numeros::nuevo();
        let manijas = arrastrar::nuevo_renderer();
        let indicador_arrastre = arrastrar::nuevo_indicador();
        code::center_column(&code_scroller, &view, 860, Some(&flechas), Some(&numeros));
        // Números de línea (054): la preferencia vale para todas las ventanas.
        code::follow_line_numbers(&view, &numeros);
        let (tag_plegado, tag_fuera) = plegado::crear_etiquetas(&buffer);
        let capa_cursor = gtk::Overlay::new();
        capa_cursor.set_child(Some(&code_scroller));
        capa_cursor.add_overlay(&caren);
        capa_cursor.add_overlay(&indicador_arrastre);
        let reader = reader::Reader::new();
        reader.widget().set_hexpand(true);
        reader.widget().set_vexpand(true);
        let ficha_panel = crate::ficha::PanelFicha::new();
        let lectura_box = gtk::Box::builder()
            .orientation(gtk::Orientation::Horizontal)
            .spacing(0)
            .hexpand(true)
            .vexpand(true)
            .build();
        lectura_box.append(reader.widget());
        lectura_box.append(ficha_panel.widget());
        {
            // Colocación responsiva (071): al costado derecho en paneles anchos (≥ 840 px),
            // arriba del contenido en paneles angostos.
            let reader_w = reader.widget().clone();
            let ficha_p = ficha_panel.clone();
            let ultimo_angosto = Cell::new(false);
            lectura_box.add_tick_callback(move |bx, _| {
                let w = bx.width();
                if w > 0 {
                    let angosto = w < 840;
                    if angosto != ultimo_angosto.get() {
                        ultimo_angosto.set(angosto);
                        if angosto {
                            bx.set_orientation(gtk::Orientation::Vertical);
                            bx.reorder_child_after(&reader_w, Some(ficha_p.widget()));
                        } else {
                            bx.set_orientation(gtk::Orientation::Horizontal);
                            bx.reorder_child_after(ficha_p.widget(), Some(&reader_w));
                        }
                        ficha_p.set_modo_angosto(angosto);
                    }
                }
                glib::ControlFlow::Continue
            });
        }
        let root = gtk::Paned::builder()
            .orientation(gtk::Orientation::Horizontal)
            .start_child(&capa_cursor)
            .end_child(&lectura_box)
            .resize_start_child(true)
            .resize_end_child(true)
            .shrink_start_child(false)
            .shrink_end_child(false)
            .wide_handle(true)
            .build();
        // Dividida reparte el ancho según una proporción (la mitad, o la que deje el usuario al
        // arrastrar), y la vuelve a aplicar cuando cambia el ancho disponible.
        let ratio = Rc::new(Cell::new(0.5_f64));
        let applying = Rc::new(Cell::new(false));
        {
            let (ratio, applying) = (ratio.clone(), applying.clone());
            root.connect_max_position_notify(move |p| {
                let max = p.max_position();
                if max > 0 && p.start_child().is_some_and(|c| c.is_visible()) {
                    applying.set(true);
                    p.set_position((max as f64 * ratio.get()) as i32);
                    applying.set(false);
                }
            });
        }
        root.connect_position_notify(move |p| {
            let max = p.max_position();
            let both = p.start_child().is_some_and(|c| c.is_visible())
                && p.end_child().is_some_and(|c| c.is_visible());
            if !applying.get() && both && max > 0 {
                ratio.set((p.position() as f64 / max as f64).clamp(0.2, 0.8));
            }
        });
        let switcher = adw::ToggleGroup::new();
        fill_toggles(&switcher, Format::Md);
        let visual = html::Visual::new();
        // No homogénea (060): la Visual de `.html` no se mide mientras se ve el texto.
        let stack = gtk::Stack::builder()
            .hhomogeneous(false)
            .vhomogeneous(false)
            .build();
        stack.add_named(&root, Some("texto"));
        stack.add_named(visual.widget(), Some("visual"));
        switcher.add_css_class("round");
        switcher
            .upcast_ref::<gtk::Widget>()
            .update_property(&[gtk::accessible::Property::Label("Vista de la nota")]);

        let search_settings = sourceview5::SearchSettings::new();
        search_settings.set_case_sensitive(false);
        search_settings.set_wrap_around(true);
        // Buscar en la nota encuentra también lo plegado (028): al ir a la coincidencia, se
        // despliega.
        if search_settings.find_property("visible-only").is_some() {
            search_settings.set_property("visible-only", false);
        }
        let search_ctx = sourceview5::SearchContext::new(&buffer, Some(&search_settings));
        search_ctx.set_highlight(false);

        let find_bar = find::FindBar::new();
        let container = gtk::Box::new(gtk::Orientation::Vertical, 0);
        stack.set_vexpand(true);
        stack.set_hexpand(true);

        let completion = completion::LinkCompletionPopover::new(&view);
        let this = Self(Rc::new_cyclic(|weak| {
            let migas = enfoque::Migas::new(weak.clone());
            let barra_tabla = tablas::BarraTabla::new(weak.clone());
            container.append(find_bar.widget());
            container.append(migas.widget());
            container.append(barra_tabla.widget());
            container.append(&stack);
            Inner {
                view,
                buffer,
                code_scroller,
                code_capa: capa_cursor,
                extra: RefCell::new(multi_cursor::ExtraCursors::new()),
                extra_base: Cell::new(None),
                caren,
                reader,
                lectura_box,
                ficha_panel,
                config_fichas: RefCell::new(orbital_vault::fichas::ConfigFichas::default()),
                config_callouts: RefCell::new(orbital_vault::callouts::ConfigCallouts::default()),
                root,
                stack,
                visual,
                format: Cell::new(Format::Md),
                md_pref: Cell::new(View::Lectura),
                html_pref: Cell::new(View::Visual),
                html_scripts: Cell::new(false),
                visual_pending: Cell::new(false),
                visual_gen: Cell::new(0),
                switching: Cell::new(false),
                switcher,
                mode: Cell::new(View::Codigo),
                render_generation: Cell::new(0),
                doc_has_generated: Cell::new(false),
                base_dir: RefCell::new(None),
                on_header: RefCell::new(None),
                on_link: RefCell::new(None),
                on_view: RefCell::new(None),
                on_text_changed: RefCell::new(None),
                session: RefCell::new(None),
                vault: RefCell::new(None),
                loading: Cell::new(false),
                generation: Cell::new(0),
                saving: Cell::new(false),
                asignando_ids: Cell::new(false),
                edited_during_save: Cell::new(false),
                on_status: RefCell::new(None),
                on_error: RefCell::new(None),
                on_saved: RefCell::new(None),
                meta: RefCell::new(None),
                edits: Cell::new(0),
                completion,
                completion_dismissed_at: Cell::new(None),
                completion_active_start: Cell::new(None),
                completion_is_tag: Cell::new(false),
                completion_is_marker: Cell::new(false),
                completion_is_relation: Cell::new(false),
                completion_is_icon: Cell::new(false),
                completion_is_template: Cell::new(false),
                completion_is_fm_key: Cell::new(false),
                completion_is_word: Cell::new(false),
                completion_is_cita: Cell::new(false),
                template_marks: RefCell::new(Vec::new()),
                completion_bloques: RefCell::new(None),
                completion_vault: RefCell::new(std::sync::Weak::new()),
                embed_deps: RefCell::new(Vec::new()),
                search_index: RefCell::new(None),
                container,
                find_bar,
                search_ctx,
                search_settings,
                reader_matches: RefCell::new(Vec::new()),
                reader_current_idx: Cell::new(None),
                visual_matches: Cell::new(0),
                visual_current_idx: Cell::new(0),
                pliegues: RefCell::new(Vec::new()),
                arbol: RefCell::new(None),
                texto_gen: Cell::new(0),
                plegado_gen: Cell::new(0),
                sin_desplegar: Cell::new(false),
                tag_plegado,
                tag_fuera,
                enfoque: RefCell::new(None),
                migas,
                barra_tabla,
                on_enfoque: RefCell::new(None),
                flechas,
                numeros,
                manijas,
                indicador_arrastre,
                on_plegado: RefCell::new(None),
                plegado_claves: RefCell::new(Vec::new()),
                plegado_version: Cell::new(0),
                vista_previa: RefCell::new(None),
                vista_previa_gen: Cell::new(0),
                ortografia_gen: Cell::new(0),
                ortografia_avisos: RefCell::new(Vec::new()),
                ortografia_lector: RefCell::new(Vec::new()),
                ortografia_ignoradas: RefCell::new(std::collections::HashSet::new()),
                ortografia_terminos_boveda: RefCell::new(std::collections::HashSet::new()),
                ortografia_popover: RefCell::new(None),
                on_ortografia: RefCell::new(None),
                poesia_gen: Cell::new(0),
                falacias_gen: Cell::new(0),
                falacias_rangos: RefCell::new(Vec::new()),
                falacias_descartadas: RefCell::new(std::collections::HashSet::new()),
            }
        }));
        let key_ctrl = gtk::EventControllerKey::new();
        key_ctrl.set_name(Some("orbital-editor-shortcuts"));
        key_ctrl.set_propagation_phase(gtk::PropagationPhase::Capture);
        let weak = Rc::downgrade(&this.0);
        key_ctrl.connect_key_pressed(move |_, keyval, _keycode, state| {
            let Some(i) = weak.upgrade() else {
                return glib::Propagation::Proceed;
            };
            // El globito no toma foco: ampliar el Mermaid bajo el cursor con Ctrl+Intro.
            if state
                & (gtk::gdk::ModifierType::CONTROL_MASK
                    | gtk::gdk::ModifierType::SHIFT_MASK
                    | gtk::gdk::ModifierType::ALT_MASK
                    | gtk::gdk::ModifierType::SUPER_MASK)
                == gtk::gdk::ModifierType::CONTROL_MASK
                && matches!(keyval, gtk::gdk::Key::Return | gtk::gdk::Key::KP_Enter)
                && Editor(i.clone()).ampliar_diagrama_en_cursor()
            {
                return glib::Propagation::Stop;
            }
            // Pegado inteligente de URL/wikilink sobre selección con Ctrl+V (072).
            let mods = state
                & (gtk::gdk::ModifierType::CONTROL_MASK
                    | gtk::gdk::ModifierType::SHIFT_MASK
                    | gtk::gdk::ModifierType::ALT_MASK);
            if mods == gtk::gdk::ModifierType::CONTROL_MASK
                && matches!(keyval, gtk::gdk::Key::v | gtk::gdk::Key::V)
                && i.format.get() == Format::Md
                && pegar_url::activo()
                && (i.buffer.has_selection()
                    || pegar_url::modo_sin_seleccion() != pegar_url::ModoSinSeleccion::Nada)
                && i.view.clipboard().formats().contain_mime_type("text/plain")
            {
                let view = i.view.clone();
                let buf = i.buffer.clone();
                glib::spawn_future_local(async move {
                    if let Ok(Some(txt)) = view.clipboard().read_text_future().await {
                        let modo = pegar_url::modo_sin_seleccion();
                        if !pegar_url::aplicar_en_buffer(&buf, txt.as_str(), modo, false) {
                            buf.begin_user_action();
                            buf.delete_selection(true, true);
                            buf.insert_at_cursor(txt.as_str());
                            buf.end_user_action();
                        }
                    }
                });
                return glib::Propagation::Stop;
            }
            if i.completion.is_visible() {
                match keyval {
                    gtk::gdk::Key::Up => {
                        i.completion.select_prev();
                        return glib::Propagation::Stop;
                    }
                    gtk::gdk::Key::Down => {
                        i.completion.select_next();
                        return glib::Propagation::Stop;
                    }
                    gtk::gdk::Key::Escape => {
                        i.completion.popdown();
                        i.completion_dismissed_at
                            .set(i.completion_active_start.get());
                        return glib::Propagation::Stop;
                    }
                    gtk::gdk::Key::Return | gtk::gdk::Key::KP_Enter | gtk::gdk::Key::Tab
                        if i.completion.activate_selected() =>
                    {
                        return glib::Propagation::Stop;
                    }
                    _ => {}
                }
            } else if i.find_bar.is_search_mode() && keyval == gtk::gdk::Key::Escape {
                Editor(i.clone()).close_find();
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        this.0.view.add_controller(key_ctrl);

        let weak = Rc::downgrade(&this.0);
        this.0.find_bar.set_on_search(move |query| {
            if let Some(i) = weak.upgrade() {
                Editor(i).find_search(query);
            }
        });

        let weak = Rc::downgrade(&this.0);
        this.0.find_bar.set_on_next(move || {
            if let Some(i) = weak.upgrade() {
                Editor(i).find_next();
            }
        });

        let weak = Rc::downgrade(&this.0);
        this.0.find_bar.set_on_prev(move || {
            if let Some(i) = weak.upgrade() {
                Editor(i).find_prev();
            }
        });

        let weak = Rc::downgrade(&this.0);
        this.0.find_bar.set_on_replace(move |text| {
            if let Some(i) = weak.upgrade() {
                Editor(i).find_replace(text);
            }
        });

        let weak = Rc::downgrade(&this.0);
        this.0.find_bar.set_on_replace_all(move |text| {
            if let Some(i) = weak.upgrade() {
                Editor(i).find_replace_all(text);
            }
        });

        let weak = Rc::downgrade(&this.0);
        this.0.find_bar.set_on_close(move || {
            if let Some(i) = weak.upgrade() {
                Editor(i).close_find();
            }
        });

        let weak = Rc::downgrade(&this.0);
        this.0
            .search_ctx
            .connect_occurrences_count_notify(move |ctx| {
                let Some(i) = weak.upgrade() else { return };
                if !i.find_bar.is_search_mode()
                    || !matches!(i.mode.get(), View::Codigo | View::Dividida)
                {
                    return;
                }
                let query = i.find_bar.search_text();
                if query.is_empty() {
                    i.find_bar.set_counter(None, 0);
                    return;
                }
                let total = ctx.occurrences_count();
                if total < 0 {
                    return;
                }
                if total == 0 {
                    i.find_bar.set_counter(None, 0);
                    return;
                }
                let insert = i.buffer.get_insert();
                let sel = i.buffer.selection_bound();
                let mut iter1 = i.buffer.iter_at_mark(&insert);
                let mut iter2 = i.buffer.iter_at_mark(&sel);
                if iter1.offset() > iter2.offset() {
                    std::mem::swap(&mut iter1, &mut iter2);
                }
                let pos = ctx.occurrence_position(&iter1, &iter2);
                if pos > 0 {
                    i.find_bar.set_counter(Some(pos as usize), total as usize);
                } else if let Some((m_start, m_end, _)) = ctx.forward(&iter1) {
                    i.buffer.select_range(&m_start, &m_end);
                    let pos = ctx.occurrence_position(&m_start, &m_end);
                    let p = if pos > 0 { pos as usize } else { 1 };
                    i.find_bar.set_counter(Some(p), total as usize);
                } else {
                    i.find_bar.set_counter(Some(1), total as usize);
                }
            });

        let weak = Rc::downgrade(&this.0);
        this.0.visual.set_on_find_counted(move |count| {
            let Some(i) = weak.upgrade() else { return };
            if i.mode.get() == View::Visual && i.find_bar.is_search_mode() {
                i.visual_matches.set(count);
                if count == 0 {
                    i.find_bar.set_counter(None, 0);
                } else {
                    let curr = i.visual_current_idx.get();
                    let curr_opt = if curr > 0 { Some(curr as usize) } else { None };
                    i.find_bar.set_counter(curr_opt, count as usize);
                }
            }
        });

        let weak = Rc::downgrade(&this.0);
        this.0.visual.set_on_find_found(move |match_idx| {
            let Some(i) = weak.upgrade() else { return };
            if i.mode.get() == View::Visual && i.find_bar.is_search_mode() {
                i.visual_current_idx.set(match_idx);
                let total = i.visual_matches.get();
                if total > 0 && match_idx > 0 {
                    i.find_bar
                        .set_counter(Some(match_idx as usize), total as usize);
                }
            }
        });

        let weak = Rc::downgrade(&this.0);
        this.0.reader.set_on_rendered(move || {
            let Some(i) = weak.upgrade() else { return };
            let ed = Editor(i.clone());
            ed.refrescar_ortografia_en_lectura();
            if i.find_bar.is_search_mode() && matches!(i.mode.get(), View::Lectura | View::Dividida)
            {
                let query = i.find_bar.search_text();
                ed.find_search(&query);
            }
        });

        let weak = Rc::downgrade(&this.0);
        this.0.visual.set_on_ready(move || {
            let Some(i) = weak.upgrade() else { return };
            if i.find_bar.is_search_mode() && i.mode.get() == View::Visual {
                let query = i.find_bar.search_text();
                Editor(i).find_search(&query);
            }
        });

        let weak = Rc::downgrade(&this.0);
        this.0.completion.connect_selected(move |target| {
            let Some(i) = weak.upgrade() else { return };
            if let Some(start_offset) = i.completion_active_start.get() {
                // Cerrar el contexto antes de editar: los cambios del buffer disparan detección.
                let is_tag = i.completion_is_tag.get();
                let is_marker = i.completion_is_marker.get();
                let is_relation = i.completion_is_relation.get();
                let is_icon = i.completion_is_icon.get();
                let is_template = i.completion_is_template.get();
                let is_fm_key = i.completion_is_fm_key.get();
                let is_word = i.completion_is_word.get();
                let is_cita = i.completion_is_cita.get();
                i.completion_active_start.set(None);
                i.completion_dismissed_at.set(Some(start_offset));
                if is_cita {
                    code::insert_word_completion(&i.buffer, start_offset, &target);
                } else if is_tag {
                    code::insert_tag_completion(&i.buffer, start_offset, &target);
                } else if is_marker {
                    code::insert_marker_completion(&i.buffer, start_offset, &target);
                } else if is_relation {
                    code::insert_relation_completion(&i.buffer, start_offset, &target);
                } else if is_icon {
                    code::insert_icon_completion(&i.buffer, start_offset, &target);
                } else if is_template {
                    code::insert_template_completion(&i.buffer, start_offset, &target);
                } else if is_fm_key {
                    code::insert_frontmatter_key_completion(&i.buffer, start_offset, &target);
                } else if is_word {
                    code::insert_word_completion(&i.buffer, start_offset, &target);
                } else {
                    code::insert_link_completion(&i.buffer, &i.view, start_offset, &target);
                }
                i.completion.popdown();
                i.completion_dismissed_at.set(Some(start_offset));
            }
        });

        let weak = Rc::downgrade(&this.0);
        this.0.buffer.connect_cursor_position_notify(move |_| {
            if let Some(inner) = weak.upgrade() {
                let e = Editor(inner);
                e.check_link_completion();
                e.programar_vista_previa();
                e.actualizar_barra_tabla();
            }
        });

        let weak = Rc::downgrade(&this.0);
        this.0.buffer.connect_changed(move |_| {
            if let Some(inner) = weak.upgrade() {
                // Primero: cualquier otro manejador que pida el árbol de plegables ya lo ve viejo.
                inner.texto_gen.set(inner.texto_gen.get() + 1);
                Editor(inner).on_changed();
            }
        });
        let weak = Rc::downgrade(&this.0);
        this.0.switcher.connect_active_name_notify(move |g| {
            if let (Some(inner), Some(v)) = (
                weak.upgrade(),
                g.active_name().and_then(|n| View::from_name(&n)),
            ) && !inner.switching.get()
            {
                Editor(inner).set_view(v);
            }
        });
        let weak = Rc::downgrade(&this.0);
        this.0.visual.set_on_input(move || {
            if let Some(inner) = weak.upgrade() {
                Editor(inner).visual_changed();
            }
        });
        let weak = Rc::downgrade(&this.0);
        this.0.visual.set_on_error(move |msg| {
            if let Some(inner) = weak.upgrade() {
                Editor(inner).error(msg);
            }
        });
        let weak = Rc::downgrade(&this.0);
        this.0.reader.set_on_toggle(move |offset| {
            if let Some(inner) = weak.upgrade() {
                Editor(inner).toggle_task(offset);
            }
        });
        let weak_st = Rc::downgrade(&this.0);
        this.0.reader.set_on_set_task(move |offset, ch| {
            if let Some(inner) = weak_st.upgrade() {
                Editor(inner).set_task_state(offset, ch);
            }
        });
        let weak = Rc::downgrade(&this.0);
        this.0.reader.set_on_link(move |url| {
            if let Some(inner) = weak.upgrade()
                && let (Some(f), Some(path)) = (
                    inner.on_link.borrow().as_ref(),
                    Editor(inner.clone()).current_path(),
                )
            {
                f(&path, url);
            }
        });
        let weak = Rc::downgrade(&this.0);
        this.0.ficha_panel.set_on_link(move |url| {
            if let Some(inner) = weak.upgrade()
                && let (Some(f), Some(path)) = (
                    inner.on_link.borrow().as_ref(),
                    Editor(inner.clone()).current_path(),
                )
            {
                f(&path, url);
            }
        });
        let weak = Rc::downgrade(&this.0);
        this.0.visual.set_on_link(move |url| {
            if let Some(inner) = weak.upgrade()
                && let (Some(f), Some(path)) = (
                    inner.on_link.borrow().as_ref(),
                    Editor(inner.clone()).current_path(),
                )
            {
                f(&path, url);
            }
        });
        // En Dividida, la vista formateada sigue al código.
        let weak = Rc::downgrade(&this.0);
        this.0
            .code_scroller
            .vadjustment()
            .connect_value_changed(move |_| {
                if let Some(inner) = weak.upgrade()
                    && inner.mode.get() == View::Dividida
                {
                    let rect = inner.view.visible_rect();
                    let (it, _) = inner.view.line_at_y(rect.y());
                    inner.reader.scroll_to_line(it.line() as usize);
                }
            });
        this.setup_multi_cursor();
        this.setup_plegado();
        this.setup_arrastrar();
        this.setup_ortografia();
        this.setup_poesia();
        this.setup_falacias();
        let weak = Rc::downgrade(&this.0);
        this.0.reader.set_on_plegar(move |linea| {
            if let Some(i) = weak.upgrade() {
                Editor(i).alternar_plegado(linea);
            }
        });
        this.instalar_ecuaciones();
        this.apply_mode(View::Codigo);
        this
    }

    /// El widget del editor: barra de búsqueda arriba y el contenido abajo.
    pub fn widget(&self) -> &gtk::Box {
        &self.0.container
    }

    /// Barra de búsqueda en la nota abierta.
    #[allow(dead_code)]
    pub fn find_bar(&self) -> &find::FindBar {
        &self.0.find_bar
    }

    /// Pone el foco en la vista activa del editor.
    pub fn grab_focus(&self) {
        let i = &self.0;
        match i.mode.get() {
            View::Codigo | View::Dividida => {
                i.view.grab_focus();
            }
            View::Lectura => {
                i.reader.text_view().grab_focus();
            }
            View::Visual => {
                if let Some(w) = i.visual.web_view() {
                    w.grab_focus();
                }
            }
        }
    }

    /// Selector de vista para la cabecera.
    pub fn switcher(&self) -> &adw::ToggleGroup {
        &self.0.switcher
    }

    /// Construye el encabezado de la vista formateada (las propiedades).
    pub fn set_on_header(&self, f: impl Fn(&RelPath, &Header) -> Option<gtk::Widget> + 'static) {
        *self.0.on_header.borrow_mut() = Some(Box::new(f));
    }

    /// Clic en un enlace de la vista formateada.
    pub fn set_on_link(&self, f: impl Fn(&RelPath, &str) + 'static) {
        *self.0.on_link.borrow_mut() = Some(Box::new(f));
    }

    /// Cambio de vista elegido por el usuario (para recordarlo).
    pub fn set_on_view(&self, f: impl Fn(Format, View) + 'static) {
        *self.0.on_view.borrow_mut() = Some(Box::new(f));
    }

    /// Avisa cada cambio del texto de la nota abierta (edición en vivo de OnStage, 014).
    /// Va por tecla: el receptor aplica su propia pausa.
    pub fn set_on_text_changed(&self, f: impl Fn() + 'static) {
        *self.0.on_text_changed.borrow_mut() = Some(Box::new(f));
    }

    /// Índice de búsqueda para los codeblocks `indice` (005); se pasa junto con el del panel.
    pub fn set_search_index(
        &self,
        index: Option<Arc<std::sync::RwLock<orbital_vault::SearchIndex>>>,
    ) {
        *self.0.search_index.borrow_mut() = index;
        if self.0.mode.get() == View::Visual {
            self.visual_carruseles();
        }
    }

    /// La nota en pantalla tiene bloques generados (005).
    pub fn has_generated(&self) -> bool {
        self.0.doc_has_generated.get()
    }

    /// Avisos de estado del guardado.
    pub fn set_on_status(&self, f: impl Fn(&Status) + 'static) {
        *self.0.on_status.borrow_mut() = Some(Box::new(f));
    }

    /// Avisos de error para mostrar al usuario.
    pub fn set_on_error(&self, f: impl Fn(&str) + 'static) {
        *self.0.on_error.borrow_mut() = Some(Box::new(f));
    }

    /// Avisa cada escritura propia (ruta y hash), para que el monitor de archivos no la tome como
    /// un cambio externo.
    pub fn set_on_saved(&self, f: impl Fn(&RelPath, u64) + 'static) {
        *self.0.on_saved.borrow_mut() = Some(Box::new(f));
    }

    fn emit(&self, s: &Status) {
        if let Some(f) = self.0.on_status.borrow().as_ref() {
            f(s);
        }
    }

    fn error(&self, msg: &str) {
        if let Some(f) = self.0.on_error.borrow().as_ref() {
            f(msg);
        }
    }

    /// Ruta de la nota abierta, si hay una.
    pub fn current_path(&self) -> Option<RelPath> {
        self.0.session.borrow().as_ref().map(|s| s.path().clone())
    }

    /// El texto de la nota (para los contadores de la barra inferior).
    pub fn buffer(&self) -> &sourceview5::Buffer {
        &self.0.buffer
    }

    /// Línea del cursor en el texto (desde 1), para las pruebas.
    #[cfg(test)]
    pub fn cursor_line(&self) -> i32 {
        let b = &self.0.buffer;
        b.iter_at_mark(&b.get_insert()).line() + 1
    }

    /// Hay cambios que todavía no están en el disco.
    pub fn has_pending(&self) -> bool {
        self.0
            .session
            .borrow()
            .as_ref()
            .is_some_and(EditSession::has_pending)
            || self.0.saving.get()
            || self.0.visual_pending.get()
    }

    /// Texto actualmente seleccionado en el editor de Código (vacío si no hay selección).
    pub fn seleccion_actual(&self) -> String {
        let buf = &self.0.buffer;
        buf.selection_bounds()
            .map(|(a, b)| buf.text(&a, &b, true).to_string())
            .unwrap_or_default()
    }

    /// Inserta el texto ya renderizado de una plantilla en el cursor (reemplazando la selección
    /// si hay una), ubica el cursor en el primer `{{cursor}}` y guarda los siguientes huecos (066).
    pub fn insertar_texto_plantilla(&self, texto: &str, cursores: &[usize]) {
        if self.0.mode.get() == View::Lectura {
            self.set_view(View::Codigo);
        }
        let buf = &self.0.buffer;
        let base_char = if let Some((mut a, mut b)) = buf.selection_bounds() {
            let off = a.offset();
            buf.begin_user_action();
            buf.delete(&mut a, &mut b);
            let mut at = buf.iter_at_offset(off);
            buf.insert(&mut at, texto);
            buf.end_user_action();
            off
        } else {
            let off = buf.cursor_position();
            buf.begin_user_action();
            let mut at = buf.iter_at_offset(off);
            buf.insert(&mut at, texto);
            buf.end_user_action();
            off
        };
        let offsets: Vec<i32> = cursores
            .iter()
            .map(|&byte_off| {
                let b = byte_off.min(texto.len());
                let chars = texto
                    .get(..b)
                    .map_or_else(|| texto.chars().count(), |s| s.chars().count());
                base_char + chars as i32
            })
            .collect();
        self.registrar_huecos_char(&offsets);
        self.0.view.grab_focus();
    }

    /// Ubica el cursor en el primer `{{cursor}}` tras crear/abrir una nota desde plantilla y
    /// guarda los huecos restantes para saltar con `Alt+J` (066).
    pub fn ubicar_cursores_plantilla(&self, cursores: &[usize]) {
        if cursores.is_empty() {
            return;
        }
        if self.0.mode.get() == View::Lectura {
            self.set_view(View::Codigo);
        }
        let full = self.text();
        let offsets: Vec<i32> = cursores
            .iter()
            .map(|&byte_off| {
                let b = byte_off.min(full.len());
                full.get(..b)
                    .map_or_else(|| full.chars().count(), |s| s.chars().count())
                    as i32
            })
            .collect();
        self.registrar_huecos_char(&offsets);
        self.0.view.grab_focus();
    }

    fn registrar_huecos_char(&self, offsets: &[i32]) {
        let buf = &self.0.buffer;
        for m in self.0.template_marks.borrow_mut().drain(..) {
            buf.delete_mark(&m);
        }
        let Some((&primero, resto)) = offsets.split_first() else {
            return;
        };
        for &off in resto {
            let it = buf.iter_at_offset(off);
            let mark = buf.create_mark(None, &it, false);
            self.0.template_marks.borrow_mut().push(mark);
        }
        let mut it = buf.iter_at_offset(primero);
        buf.place_cursor(&it);
        self.0.view.scroll_to_iter(&mut it, 0.2, false, 0.0, 0.0);
    }

    /// Muestra u oculta todos los spoilers de la vista Lectura/Dividida (067).
    pub fn alternar_spoilers(&self) -> bool {
        self.0.reader.alternar_spoilers()
    }

    /// Inserta un bloque de columnas (`> [!col]` con `>> [!col-md]`) en el cursor (077).
    pub fn insertar_columnas(&self, cantidad: usize) {
        if self.0.format.get() != Format::Md {
            return;
        }
        let n = cantidad.clamp(2, 4);
        let mut texto = String::from("> [!col]\n");
        for i in 1..=n {
            texto.push_str(&format!(">> [!col-md]\n>> Columna {i}\n"));
            if i < n {
                texto.push_str(">\n");
            }
        }
        texto.push('\n');
        let buf = &self.0.buffer;
        let mut cursor = buf.iter_at_mark(&buf.get_insert());
        buf.begin_user_action();
        buf.insert(&mut cursor, &texto);
        buf.end_user_action();
    }

    /// Salta al ítem hermano anterior o siguiente con la misma sangría en Código (075).
    pub fn saltar_hermano_lista(&self, arriba: bool) -> bool {
        if self.0.format.get() != Format::Md {
            return false;
        }
        let ok = outliner::saltar_hermano(&self.0.buffer, arriba);
        if ok {
            let mut it = self.0.buffer.iter_at_mark(&self.0.buffer.get_insert());
            self.0.view.scroll_to_iter(&mut it, 0.15, false, 0.0, 0.0);
        }
        ok
    }

    /// Envuelve la selección actual con ofuscación Blur, Brick o Bone (074).
    /// Si es multilínea usa bloque cercado; si es una línea usa sintaxis en línea.
    pub fn ofuscar_seleccion(&self, modo: orbital_vault::spoilers::ModoOfuscado) {
        use orbital_vault::spoilers::ModoOfuscado;
        if self.0.format.get() != Format::Md {
            return;
        }
        let buf = &self.0.buffer;
        let (mut start, mut end, sel) = if let Some((a, z)) = buf.selection_bounds() {
            let txt = buf.text(&a, &z, true).to_string();
            (a, z, txt)
        } else {
            let c = buf.iter_at_mark(&buf.get_insert());
            (c, c, String::new())
        };
        let envuelto = if sel.contains('\n') {
            let lang = match modo {
                ModoOfuscado::Blur => "blur",
                ModoOfuscado::Brick => "blur-brick",
                ModoOfuscado::Bone => "blur-bone",
            };
            format!("```{lang}\n{sel}\n```")
        } else {
            let (abre, cierra) = match modo {
                ModoOfuscado::Blur => ("`~{", "}`"),
                ModoOfuscado::Brick => ("`~[", "]`"),
                ModoOfuscado::Bone => ("`~(", ")`"),
            };
            let contenido = if sel.is_empty() {
                "texto"
            } else {
                sel.as_str()
            };
            format!("{abre}{contenido}{cierra}")
        };
        buf.begin_user_action();
        buf.delete(&mut start, &mut end);
        buf.insert(&mut start, &envuelto);
        buf.end_user_action();
    }

    /// Pega la URL (o texto sobre URL) del portapapeles como enlace Markdown/wikilink (072).
    pub fn pegar_url_en_seleccion(&self) {
        if self.0.format.get() != Format::Md {
            return;
        }
        let view = self.0.view.clone();
        let buf = self.0.buffer.clone();
        glib::spawn_future_local(async move {
            if let Ok(Some(txt)) = view.clipboard().read_text_future().await {
                let modo = pegar_url::modo_sin_seleccion();
                if !pegar_url::aplicar_en_buffer(&buf, txt.as_str(), modo, true) {
                    buf.begin_user_action();
                    buf.delete_selection(true, true);
                    buf.insert_at_cursor(txt.as_str());
                    buf.end_user_action();
                }
            }
        });
    }

    /// Actualiza la configuración de esquemas de fichas wiki de la bóveda (071).
    pub fn set_config_fichas(&self, cfg: orbital_vault::fichas::ConfigFichas) {
        self.0.reader.set_esquemas_ficha(cfg.esquemas.clone());
        *self.0.config_fichas.borrow_mut() = cfg;
        self.0.ficha_panel.limpiar();
        self.render_now();
    }

    /// Configuración de fichas wiki activa en el editor (071).
    pub fn config_fichas(&self) -> orbital_vault::fichas::ConfigFichas {
        self.0.config_fichas.borrow().clone()
    }

    /// Actualiza los tipos de callout personalizados de `.orbital/callouts.yaml` (078).
    pub fn set_config_callouts(&self, cfg: orbital_vault::callouts::ConfigCallouts) {
        self.0.reader.set_config_callouts(cfg.clone());
        *self.0.config_callouts.borrow_mut() = cfg;
        self.render_now();
    }

    /// Actualiza las casillas de tarea personalizadas de `.orbital/casillas-carpetas.yaml` (079).
    pub fn set_config_casillas(
        &self,
        cfg: orbital_vault::casillas_carpetas::ConfigCasillasCarpetas,
    ) {
        self.0.reader.set_config_casillas(cfg);
        self.render_now();
    }

    /// Configuración de callouts personalizados activa en el editor (078).
    pub fn config_callouts(&self) -> orbital_vault::callouts::ConfigCallouts {
        self.0.config_callouts.borrow().clone()
    }

    /// Pliega o despliega todos los callouts plegables en Lectura (078).
    pub fn plegar_todos_callouts(&self, plegar: bool) -> usize {
        self.0.reader.plegar_todos_callouts(plegar)
    }

    /// Reemplaza la selección (o inserta en el cursor) como una acción deshacible.
    pub fn reemplazar_seleccion_o_insertar(&self, texto: &str) {
        if self.0.format.get() != Format::Md {
            return;
        }
        let b = &self.0.buffer;
        let (mut a, mut z) = b.selection_bounds().unwrap_or_else(|| {
            let c = b.iter_at_mark(&b.get_insert());
            (c, c)
        });
        b.begin_user_action();
        b.delete(&mut a, &mut z);
        b.insert(&mut a, texto);
        b.end_user_action();
    }

    /// Al pulsar «Editar ficha» en la tarjeta wiki (071).
    pub fn set_on_editar_ficha(&self, f: impl Fn() + 'static) {
        self.0.ficha_panel.set_on_editar(f);
    }

    /// Al pulsar «Cambiar imagen» en la tarjeta wiki (071).
    pub fn set_on_cambiar_imagen_ficha(&self, f: impl Fn() + 'static) {
        self.0.ficha_panel.set_on_cambiar_imagen(f);
    }

    /// Indica si la nota abierta tiene una ficha wiki renderizada en Lectura (071).
    #[cfg(test)]
    pub fn tiene_ficha_visible(&self) -> bool {
        self.0.ficha_panel.tiene_ficha()
    }

    /// Salta al siguiente marcador `{{cursor:N}}` de la última plantilla aplicada (066).
    pub fn siguiente_hueco_plantilla(&self) -> bool {
        let mark = {
            let mut marks = self.0.template_marks.borrow_mut();
            if marks.is_empty() {
                return false;
            }
            marks.remove(0)
        };
        let buf = &self.0.buffer;
        if mark.is_deleted() {
            return self.siguiente_hueco_plantilla();
        }
        if self.0.mode.get() == View::Lectura {
            self.set_view(View::Codigo);
        }
        let mut it = buf.iter_at_mark(&mark);
        buf.place_cursor(&it);
        buf.delete_mark(&mark);
        self.0.view.scroll_to_iter(&mut it, 0.2, false, 0.0, 0.0);
        self.0.view.grab_focus();
        true
    }

    /// Obtiene el texto actual del buffer de edición.
    pub fn text(&self) -> String {
        let b = &self.0.buffer;
        b.text(&b.start_iter(), &b.end_iter(), true).to_string()
    }

    /// Formato de la nota abierta.
    pub fn format(&self) -> Format {
        self.0.format.get()
    }
}

/// Reemplaza en el buffer solo la parte que difiere entre `old` y `new`, como una sola acción
/// del usuario (se puede deshacer y el resto del texto, con el cursor, queda donde estaba).
fn replace_changed(b: &sourceview5::Buffer, old: &str, new: &str) {
    let prefix = old
        .chars()
        .zip(new.chars())
        .take_while(|(a, b)| a == b)
        .count();
    let old_rest: Vec<char> = old.chars().skip(prefix).collect();
    let new_rest: Vec<char> = new.chars().skip(prefix).collect();
    let suffix = old_rest
        .iter()
        .rev()
        .zip(new_rest.iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    let inserted: String = new_rest[..new_rest.len() - suffix].iter().collect();
    let start = prefix as i32;
    let end = (prefix + old_rest.len() - suffix) as i32;
    b.begin_user_action();
    let mut from = b.iter_at_offset(start);
    let mut to = b.iter_at_offset(end);
    b.delete(&mut from, &mut to);
    let mut at = b.iter_at_offset(start);
    b.insert(&mut at, &inserted);
    b.end_user_action();
}

/// Las vistas del selector según el formato de la nota.
fn fill_toggles(group: &adw::ToggleGroup, format: Format) {
    group.remove_all();
    let toggles: &[(&str, &str, &str)] = match format {
        Format::Md => &[
            ("codigo", "Código", "Código (Ctrl+1)"),
            ("lectura", "Lectura", "Lectura (Ctrl+2)"),
            ("dividida", "Dividida", "Dividida (Ctrl+3)"),
        ],
        Format::Html => &[
            ("codigo", "Código", "Código (Ctrl+1)"),
            ("visual", "Visual", "Visual (Ctrl+2)"),
        ],
    };
    for (name, label, tip) in toggles {
        group.add(
            adw::Toggle::builder()
                .name(*name)
                .label(*label)
                .tooltip(*tip)
                .build(),
        );
    }
}

/// Ruta de `target` (relativa a la bóveda) vista desde la carpeta `dir`, con `/` y espacios
/// codificados: el `href` de una tarjeta de transclusión en una nota `.html`.
fn relative_href(dir: &str, target: &str) -> String {
    let a: Vec<&str> = dir.split('/').filter(|p| !p.is_empty()).collect();
    let b: Vec<&str> = target.split('/').collect();
    let common = a
        .iter()
        .zip(&b[..b.len().saturating_sub(1)])
        .take_while(|(x, y)| x == y)
        .count();
    let mut parts: Vec<&str> = vec![".."; a.len() - common];
    parts.extend(&b[common..]);
    parts.join("/").replace(' ', "%20")
}
