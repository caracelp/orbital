//! Corrector ortográfico multilingüe (Hunspell) y análisis offline de sintaxis en el editor (018).
//!
//! - Carga perezosa: el motor `orbital-ortografia` (y `dlopen(libhunspell)`) nunca se inicializa al
//!   arrancar la app; se crea recién en segundo plano al analizar la primera nota.
//! - Nunca bloquea el hilo principal de GTK: el análisis corre con *debounce* (350 ms) dentro de
//!   `gio::spawn_blocking` y solo aplica tres `GtkTextTag` permanentes al volver.
//! - Vista Lectura: apagada por defecto, activable desde Preferencias o la paleta de comandos.
//! - Diccionario personal por usuario en `$XDG_CONFIG_HOME/orbital/diccionario.txt`.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use gtk::prelude::*;
use gtk::{glib, pango};
use orbital_ortografia::{
    ConfigAnalisis, Diagnostico, IdiomaDisponible, MotorOrtografia, ResultadoAnalisis,
    TipoDiagnostico,
};

use super::*;

/// Espera tras la última tecla antes de volver a analizar la nota.
pub(super) const DELAY_EDICION: Duration = Duration::from_millis(350);
/// Espera breve al abrir una nota (deja pintar el primer cuadro primero).
pub(super) const DELAY_CARGA: Duration = Duration::from_millis(80);

static ORTOGRAFIA_ACTIVA: AtomicBool = AtomicBool::new(true);
static SINTAXIS_ACTIVA: AtomicBool = AtomicBool::new(true);
/// En Lectura queda apagado por defecto (decisión de la usuaria, 2026-11-28).
static LECTURA_ACTIVA: AtomicBool = AtomicBool::new(false);
static IDIOMAS: OnceLock<Mutex<Vec<String>>> = OnceLock::new();
static MOTOR: OnceLock<Mutex<MotorOrtografia>> = OnceLock::new();

fn idiomas_lock() -> &'static Mutex<Vec<String>> {
    IDIOMAS.get_or_init(|| Mutex::new(Vec::new()))
}

fn motor_lock() -> &'static Mutex<MotorOrtografia> {
    MOTOR.get_or_init(|| Mutex::new(MotorOrtografia::nuevo()))
}

pub fn ortografia_activa() -> bool {
    ORTOGRAFIA_ACTIVA.load(Ordering::Relaxed)
}

pub fn set_ortografia_activa(on: bool) {
    ORTOGRAFIA_ACTIVA.store(on, Ordering::Relaxed);
}

pub fn sintaxis_activa() -> bool {
    SINTAXIS_ACTIVA.load(Ordering::Relaxed)
}

pub fn set_sintaxis_activa(on: bool) {
    SINTAXIS_ACTIVA.store(on, Ordering::Relaxed);
}

pub fn lectura_activa() -> bool {
    LECTURA_ACTIVA.load(Ordering::Relaxed)
}

pub fn set_lectura_activa(on: bool) {
    LECTURA_ACTIVA.store(on, Ordering::Relaxed);
}

pub fn idiomas_configurados() -> Vec<String> {
    idiomas_lock().lock().map(|g| g.clone()).unwrap_or_default()
}

pub fn set_idiomas_configurados(idiomas: Vec<String>) {
    if let Ok(mut g) = idiomas_lock().lock() {
        *g = idiomas;
    }
}

/// Descubre los diccionarios Hunspell disponibles en el sistema y en las carpetas del usuario.
pub fn disponibles() -> Vec<IdiomaDisponible> {
    if let Some(m) = MOTOR.get()
        && let Ok(mut g) = m.lock()
    {
        g.redescubrir();
        return g.disponibles().to_vec();
    }
    orbital_ortografia::descubrir_diccionarios()
}

/// Idiomas efectivos si el usuario no eligió ninguno explícitamente.
pub fn idiomas_efectivos(disp: &[IdiomaDisponible]) -> Vec<String> {
    let cfg = idiomas_configurados();
    if cfg.is_empty() {
        orbital_ortografia::idiomas_por_defecto(disp)
    } else {
        cfg
    }
}

/// Indica si `libhunspell` está disponible en el sistema.
pub fn hunspell_disponible() -> bool {
    orbital_ortografia::hunspell::disponible()
}

/// Palabras guardadas en el diccionario personal por usuario.
pub fn palabras_personales() -> Vec<String> {
    if let Some(m) = MOTOR.get()
        && let Ok(g) = m.lock()
    {
        return g.personal().palabras().to_vec();
    }
    orbital_ortografia::DiccionarioPersonal::cargar_usuario()
        .palabras()
        .to_vec()
}

/// Agrega una palabra al diccionario personal por usuario (`$XDG_CONFIG_HOME/orbital/diccionario.txt`).
pub fn agregar_palabra_personal(palabra: &str) -> Result<bool, String> {
    let mut g = motor_lock()
        .lock()
        .map_err(|_| "No se pudo acceder al motor de ortografía".to_owned())?;
    g.agregar_al_personal(palabra).map_err(|e| e.to_string())
}

/// Quita una palabra del diccionario personal por usuario.
pub fn quitar_palabra_personal(palabra: &str) -> Result<bool, String> {
    let mut g = motor_lock()
        .lock()
        .map_err(|_| "No se pudo acceder al motor de ortografía".to_owned())?;
    g.quitar_del_personal(palabra).map_err(|e| e.to_string())
}

/// Sugerencias bajo demanda para una sola palabra (corre en hilo de fondo al abrir el popover).
fn sugerir_en_motor(palabra: &str, idiomas_nota: &[String]) -> Vec<String> {
    let Ok(mut g) = motor_lock().lock() else {
        return Vec::new();
    };
    let idiomas = if !idiomas_nota.is_empty() {
        idiomas_nota.to_vec()
    } else {
        idiomas_configurados()
    };
    g.sugerir(palabra, &idiomas, 6)
}

/// Resumen para la barra inferior.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ResumenOrtografia {
    pub activo: bool,
    pub total: usize,
    pub ortografia: usize,
    pub sintaxis: usize,
    pub idiomas: Vec<String>,
    pub sin_diccionarios: bool,
}

/// Diagnóstico proyectado a offsets de caracteres del buffer de Código.
#[derive(Clone, Debug)]
pub(super) struct AvisoBuffer {
    pub inicio: i32,
    pub fin: i32,
    pub diagnostico: Diagnostico,
    pub texto_original: String,
}

/// Diagnóstico preparado para subrayar en la vista Lectura cuando está activada.
#[derive(Clone, Debug)]
pub struct AvisoLector {
    pub fuente_inicio: usize,
    pub texto: String,
    pub tipo: TipoDiagnostico,
    pub tooltip: String,
}

pub type OrtografiaFn = Box<dyn Fn(&ResumenOrtografia)>;

fn ejecutar_analisis(
    texto: &str,
    terminos_boveda: HashSet<String>,
    ignoradas_nota: HashSet<String>,
) -> ResultadoAnalisis {
    let cfg = ConfigAnalisis {
        ortografia: ortografia_activa(),
        sintaxis: sintaxis_activa(),
        idiomas: idiomas_configurados(),
        terminos_boveda,
        ignoradas_nota,
    };
    if !cfg.ortografia && !cfg.sintaxis {
        return ResultadoAnalisis::default();
    }
    let Ok(mut motor) = motor_lock().lock() else {
        return ResultadoAnalisis::default();
    };
    motor.analizar(texto, &cfg)
}

/// Convierte los offsets en bytes de los diagnósticos a offsets de caracteres en una sola pasada O(n).
fn proyectar_a_buffer(texto: &str, diagnosticos: Vec<Diagnostico>) -> Vec<AvisoBuffer> {
    if diagnosticos.is_empty() {
        return Vec::new();
    }
    let mut puntos: Vec<usize> = Vec::with_capacity(diagnosticos.len() * 2);
    for d in &diagnosticos {
        puntos.push(d.rango.start);
        puntos.push(d.rango.end);
    }
    puntos.sort_unstable();
    puntos.dedup();

    let mut mapa: HashMap<usize, i32> = HashMap::with_capacity(puntos.len());
    let mut idx_p = 0usize;
    let mut char_off = 0i32;
    for (byte_pos, _) in texto.char_indices() {
        while idx_p < puntos.len() && puntos[idx_p] == byte_pos {
            mapa.insert(byte_pos, char_off);
            idx_p += 1;
        }
        char_off += 1;
    }
    while idx_p < puntos.len() {
        if puntos[idx_p] == texto.len() {
            mapa.insert(texto.len(), char_off);
        }
        idx_p += 1;
    }

    let mut out = Vec::with_capacity(diagnosticos.len());
    for d in diagnosticos {
        if let (Some(&ini), Some(&fin)) = (mapa.get(&d.rango.start), mapa.get(&d.rango.end))
            && ini < fin
        {
            let texto_original = texto.get(d.rango.clone()).unwrap_or_default().to_owned();
            out.push(AvisoBuffer {
                inicio: ini,
                fin,
                diagnostico: d,
                texto_original,
            });
        }
    }
    out
}

fn tag_de_tipo(tipo: TipoDiagnostico) -> &'static str {
    match tipo {
        TipoDiagnostico::Ortografia => "ortografia-error",
        TipoDiagnostico::Sintaxis => "sintaxis-aviso",
        TipoDiagnostico::Estilo => "estilo-aviso",
    }
}

fn rotulo_tipo(tipo: TipoDiagnostico) -> &'static str {
    match tipo {
        TipoDiagnostico::Ortografia => "Ortografía",
        TipoDiagnostico::Sintaxis => "Sintaxis",
        TipoDiagnostico::Estilo => "Estilo",
    }
}

impl Editor {
    /// Registra las etiquetas de subrayado, el tooltip y el menú contextual de corrección rápida.
    pub(super) fn setup_ortografia(&self) {
        let i = &self.0;
        let table = i.buffer.tag_table();
        let add_tag = |name: &str, underline: pango::Underline, color: crate::style::Rgb| {
            if table.lookup(name).is_none() {
                let tag = gtk::TextTag::builder()
                    .name(name)
                    .underline(underline)
                    .underline_rgba(&color.rgba(1.0))
                    .build();
                table.add(&tag);
            }
        };
        add_tag(
            "ortografia-error",
            pango::Underline::Error,
            crate::style::SPELL_ERROR,
        );
        add_tag(
            "sintaxis-aviso",
            pango::Underline::Error,
            crate::style::SYNTAX_WARN,
        );
        add_tag(
            "estilo-aviso",
            pango::Underline::Single,
            crate::style::STYLE_HINT,
        );

        // Tooltip al pasar el mouse sobre un aviso en Código.
        let weak = Rc::downgrade(&self.0);
        let view = i.view.clone();
        i.view.set_has_tooltip(true);
        i.view
            .connect_query_tooltip(move |_, x, y, _keyboard, tooltip| {
                let Some(inner) = weak.upgrade() else {
                    return false;
                };
                let avisos = inner.ortografia_avisos.borrow();
                if avisos.is_empty() {
                    return false;
                }
                let (bx, by) = view.window_to_buffer_coords(gtk::TextWindowType::Widget, x, y);
                let Some(it) = view.iter_at_location(bx, by) else {
                    return false;
                };
                let off = it.offset();
                if let Some(aviso) = avisos.iter().find(|a| off >= a.inicio && off < a.fin) {
                    let mut texto = aviso.diagnostico.mensaje.clone();
                    if aviso.diagnostico.tipo != TipoDiagnostico::Ortografia
                        && let Some(sug) = aviso.diagnostico.sugerencias.first()
                    {
                        texto.push_str(&format!(" Sugerencia: «{sug}»."));
                    }
                    texto.push_str(" (Clic derecho o Ctrl+. para corregir)");
                    tooltip.set_text(Some(&texto));
                    return true;
                }
                false
            });

        // Clic derecho sobre un aviso subrayado abre el popover de corrección rápida.
        let click = gtk::GestureClick::new();
        click.set_button(gtk::gdk::BUTTON_SECONDARY);
        click.set_propagation_phase(gtk::PropagationPhase::Capture);
        let weak_click = Rc::downgrade(&self.0);
        click.connect_pressed(move |g, _, x, y| {
            let Some(inner) = weak_click.upgrade() else {
                return;
            };
            let (bx, by) =
                inner
                    .view
                    .window_to_buffer_coords(gtk::TextWindowType::Widget, x as i32, y as i32);
            let Some(it) = inner.view.iter_at_location(bx, by) else {
                return;
            };
            let off = it.offset();
            let encontrado = inner
                .ortografia_avisos
                .borrow()
                .iter()
                .find(|a| off >= a.inicio && off < a.fin)
                .cloned();
            if let Some(aviso) = encontrado {
                g.set_state(gtk::EventSequenceState::Claimed);
                Editor(inner).mostrar_popover_diagnostico(&aviso);
            }
        });
        i.view.add_controller(click);
    }

    /// Conecta un callback para actualizar el contador de avisos en la barra inferior.
    pub fn set_on_ortografia(&self, f: impl Fn(&ResumenOrtografia) + 'static) {
        *self.0.on_ortografia.borrow_mut() = Some(Box::new(f));
    }

    /// Limpia avisos, subrayados e ignoradas de la nota actual (al cerrar o cambiar de nota).
    pub(super) fn limpiar_ortografia(&self) {
        let i = &self.0;
        i.ortografia_gen.set(i.ortografia_gen.get() + 1);
        i.ortografia_avisos.borrow_mut().clear();
        i.ortografia_lector.borrow_mut().clear();
        i.ortografia_ignoradas.borrow_mut().clear();
        self.cerrar_popover_ortografia();
        self.quitar_tags_ortografia_codigo();
        i.reader.limpiar_ortografia();
        if let Some(f) = i.on_ortografia.borrow().as_ref() {
            f(&ResumenOrtografia::default());
        }
    }

    fn quitar_tags_ortografia_codigo(&self) {
        let b = &self.0.buffer;
        let (a, z) = b.bounds();
        for name in ["ortografia-error", "sintaxis-aviso", "estilo-aviso"] {
            b.remove_tag_by_name(name, &a, &z);
        }
    }

    fn cerrar_popover_ortografia(&self) {
        if let Some(pop) = self.0.ortografia_popover.borrow_mut().take() {
            pop.popdown();
            pop.unparent();
        }
    }

    /// Reanaliza la nota abierta enseguida (tras cambiar preferencias o el diccionario personal).
    pub fn reanalizar_ortografia(&self) {
        if self.0.session.borrow().is_none() {
            return;
        }
        if !lectura_activa() {
            self.0.reader.limpiar_ortografia();
        }
        self.programar_ortografia(Duration::from_millis(20));
    }

    /// Vuelve a proyectar los avisos actuales sobre la vista Lectura cuando termina de renderizar.
    pub(super) fn refrescar_ortografia_en_lectura(&self) {
        let i = &self.0;
        if !lectura_activa()
            || i.format.get() != Format::Md
            || (!ortografia_activa() && !sintaxis_activa())
        {
            i.reader.limpiar_ortografia();
            return;
        }
        let avisos = i.ortografia_lector.borrow().clone();
        i.reader.aplicar_ortografia(&avisos);
    }

    /// Programa un análisis en segundo plano con *debounce* `delay`.
    pub(super) fn programar_ortografia(&self, delay: Duration) {
        let i = &self.0;
        let generacion = i.ortografia_gen.get() + 1;
        i.ortografia_gen.set(generacion);

        if i.session.borrow().is_none()
            || i.format.get() != Format::Md
            || (!ortografia_activa() && !sintaxis_activa())
        {
            i.ortografia_avisos.borrow_mut().clear();
            i.ortografia_lector.borrow_mut().clear();
            self.quitar_tags_ortografia_codigo();
            i.reader.limpiar_ortografia();
            if let Some(f) = i.on_ortografia.borrow().as_ref() {
                f(&ResumenOrtografia::default());
            }
            return;
        }

        let this = self.clone();
        glib::timeout_add_local_once(delay, move || {
            if this.0.ortografia_gen.get() != generacion {
                return;
            }
            let texto = this
                .0
                .buffer
                .text(&this.0.buffer.start_iter(), &this.0.buffer.end_iter(), true)
                .to_string();
            let terminos = this.0.ortografia_terminos_boveda.borrow().clone();
            let ignoradas = this.0.ortografia_ignoradas.borrow().clone();
            let this_async = this.clone();
            glib::spawn_future_local(async move {
                let resultado = gio::spawn_blocking(move || {
                    let res = ejecutar_analisis(&texto, terminos, ignoradas);
                    let proyectados = proyectar_a_buffer(&texto, res.diagnosticos);
                    (proyectados, res.idiomas_activos, res.sin_diccionarios)
                })
                .await;
                let Ok((avisos, idiomas, sin_diccionarios)) = resultado else {
                    return;
                };
                if this_async.0.ortografia_gen.get() != generacion {
                    return;
                }
                this_async.aplicar_resultados_ortografia(avisos, idiomas, sin_diccionarios);
            });
        });
    }

    fn aplicar_resultados_ortografia(
        &self,
        avisos: Vec<AvisoBuffer>,
        idiomas: Vec<String>,
        sin_diccionarios: bool,
    ) {
        let i = &self.0;
        self.quitar_tags_ortografia_codigo();
        let b = &i.buffer;
        let max_off = b.char_count();
        let mut n_orto = 0usize;
        let mut n_sint = 0usize;
        let mut lector = Vec::with_capacity(avisos.len());

        for a in &avisos {
            if a.inicio >= 0 && a.fin <= max_off && a.inicio < a.fin {
                let s = b.iter_at_offset(a.inicio);
                let e = b.iter_at_offset(a.fin);
                b.apply_tag_by_name(tag_de_tipo(a.diagnostico.tipo), &s, &e);
            }
            match a.diagnostico.tipo {
                TipoDiagnostico::Ortografia => n_orto += 1,
                TipoDiagnostico::Sintaxis | TipoDiagnostico::Estilo => n_sint += 1,
            }
            let mut tip = a.diagnostico.mensaje.clone();
            if a.diagnostico.tipo != TipoDiagnostico::Ortografia
                && let Some(sug) = a.diagnostico.sugerencias.first()
            {
                tip.push_str(&format!(" Sugerencia: «{sug}»."));
            }
            lector.push(AvisoLector {
                fuente_inicio: a.diagnostico.rango.start,
                texto: a.texto_original.clone(),
                tipo: a.diagnostico.tipo,
                tooltip: tip,
            });
        }

        let resumen = ResumenOrtografia {
            activo: true,
            total: avisos.len(),
            ortografia: n_orto,
            sintaxis: n_sint,
            idiomas,
            sin_diccionarios,
        };
        *i.ortografia_avisos.borrow_mut() = avisos;
        *i.ortografia_lector.borrow_mut() = lector;

        if lectura_activa() && matches!(i.mode.get(), View::Lectura | View::Dividida) {
            self.refrescar_ortografia_en_lectura();
        } else {
            i.reader.limpiar_ortografia();
        }

        if let Some(f) = i.on_ortografia.borrow().as_ref() {
            f(&resumen);
        }
    }

    /// Abre el menú de corrección rápida sobre el aviso bajo el cursor (`Ctrl+.`).
    /// Devuelve `false` si no hay ningún aviso en la posición actual.
    pub fn corregir_aviso_en_cursor(&self) -> bool {
        let i = &self.0;
        if i.session.borrow().is_none() || i.format.get() != Format::Md {
            return false;
        }
        if i.mode.get() == View::Lectura {
            self.set_view(View::Codigo);
        }
        let off = i.buffer.cursor_position();
        let encontrado = i
            .ortografia_avisos
            .borrow()
            .iter()
            .find(|a| off >= a.inicio && off <= a.fin)
            .cloned();
        if let Some(aviso) = encontrado {
            self.mostrar_popover_diagnostico(&aviso);
            true
        } else {
            false
        }
    }

    /// Salta al siguiente (`siguiente == true`, `F8`) o anterior (`Shift+F8`) aviso en Código.
    /// Devuelve un mensaje breve para el toast / lector de pantalla.
    pub fn ir_a_aviso(&self, siguiente: bool) -> Option<String> {
        let i = &self.0;
        if i.session.borrow().is_none() || i.format.get() != Format::Md {
            return None;
        }
        let avisos = i.ortografia_avisos.borrow();
        if avisos.is_empty() {
            return Some("No hay avisos de ortografía ni sintaxis en esta nota".into());
        }
        if i.mode.get() == View::Lectura {
            drop(avisos);
            self.set_view(View::Codigo);
            return self.ir_a_aviso(siguiente);
        }
        let b = &i.buffer;
        let sel = b.selection_bounds().map(|(a, z)| (a.offset(), z.offset()));
        let cur = b.cursor_position();
        let elegido = if siguiente {
            if let Some((s_ini, s_fin)) = sel {
                avisos
                    .iter()
                    .enumerate()
                    .find(|(_, a)| a.inicio > s_ini && !(a.inicio == s_ini && a.fin == s_fin))
                    .or_else(|| avisos.first().map(|a| (0, a)))
            } else {
                avisos
                    .iter()
                    .enumerate()
                    .find(|(_, a)| a.inicio >= cur)
                    .or_else(|| avisos.first().map(|a| (0, a)))
            }
        } else {
            let limite = sel.map_or(cur, |(s_ini, _)| s_ini);
            avisos
                .iter()
                .enumerate()
                .rev()
                .find(|(_, a)| a.inicio < limite)
                .or_else(|| avisos.last().map(|a| (avisos.len() - 1, a)))
        };
        let (idx, aviso) = elegido?;
        let total = avisos.len();
        let aviso = aviso.clone();
        drop(avisos);

        let b = &i.buffer;
        let mut s = b.iter_at_offset(aviso.inicio);
        let e = b.iter_at_offset(aviso.fin);
        self.revelar_linea(s.line() as u32);
        b.select_range(&s, &e);
        i.view.scroll_to_iter(&mut s, 0.2, false, 0.0, 0.0);
        i.view.grab_focus();
        Some(format!(
            "Aviso {} de {}: {}",
            idx + 1,
            total,
            aviso.diagnostico.mensaje
        ))
    }

    fn mostrar_popover_diagnostico(&self, aviso: &AvisoBuffer) {
        if aviso.diagnostico.tipo == TipoDiagnostico::Ortografia
            && aviso.diagnostico.sugerencias.is_empty()
            && !aviso.texto_original.is_empty()
        {
            let this = self.clone();
            let mut aviso_con_sugs = aviso.clone();
            let palabra = aviso.texto_original.clone();
            let texto = self
                .0
                .buffer
                .text(&self.0.buffer.start_iter(), &self.0.buffer.end_iter(), true)
                .to_string();
            let idiomas_nota = orbital_ortografia::markdown::idiomas_frontmatter(&texto);
            glib::spawn_future_local(async move {
                let sugs = gio::spawn_blocking(move || sugerir_en_motor(&palabra, &idiomas_nota))
                    .await
                    .unwrap_or_default();
                aviso_con_sugs.diagnostico.sugerencias = sugs;
                this.mostrar_popover_con_sugerencias(&aviso_con_sugs);
            });
            return;
        }
        self.mostrar_popover_con_sugerencias(aviso);
    }

    fn mostrar_popover_con_sugerencias(&self, aviso: &AvisoBuffer) {
        self.cerrar_popover_ortografia();
        let i = &self.0;
        let start_iter = i.buffer.iter_at_offset(aviso.inicio);
        let loc = i.view.iter_location(&start_iter);
        let (wx, wy) =
            i.view
                .buffer_to_window_coords(gtk::TextWindowType::Widget, loc.x(), loc.y());
        let rect = gtk::gdk::Rectangle::new(wx, wy, loc.width().max(8), loc.height().max(16));

        let caja = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(4)
            .margin_top(6)
            .margin_bottom(6)
            .margin_start(6)
            .margin_end(6)
            .width_request(260)
            .build();

        let titulo = gtk::Label::builder()
            .label(rotulo_tipo(aviso.diagnostico.tipo))
            .xalign(0.0)
            .css_classes(["caption-heading", "dim-label"])
            .build();
        let desc = gtk::Label::builder()
            .label(&aviso.diagnostico.mensaje)
            .xalign(0.0)
            .wrap(true)
            .max_width_chars(38)
            .margin_bottom(4)
            .build();
        caja.append(&titulo);
        caja.append(&desc);

        let popover = gtk::Popover::builder()
            .child(&caja)
            .pointing_to(&rect)
            .position(gtk::PositionType::Bottom)
            .autohide(true)
            .build();
        popover.set_parent(&i.view);
        popover.update_property(&[gtk::accessible::Property::Label(
            "Sugerencias de ortografía y sintaxis",
        )]);

        let editable = i.view.is_editable();
        if editable && !aviso.diagnostico.sugerencias.is_empty() {
            let sep = gtk::Separator::new(gtk::Orientation::Horizontal);
            caja.append(&sep);
            for sug in aviso.diagnostico.sugerencias.iter().take(6) {
                let etiqueta = if sug == " " {
                    "Reemplazar por un espacio".to_owned()
                } else {
                    format!("Cambiar a «{sug}»")
                };
                let btn = gtk::Button::builder()
                    .label(&etiqueta)
                    .css_classes(["flat"])
                    .halign(gtk::Align::Fill)
                    .build();
                if let Some(child) = btn.child().and_downcast::<gtk::Label>() {
                    child.set_xalign(0.0);
                }
                let this = self.clone();
                let ini = aviso.inicio;
                let fin = aviso.fin;
                let texto_sug = sug.clone();
                btn.connect_clicked(move |_| {
                    this.cerrar_popover_ortografia();
                    let b = &this.0.buffer;
                    if ini >= 0 && fin <= b.char_count() && ini < fin {
                        b.begin_user_action();
                        let mut a = b.iter_at_offset(ini);
                        let mut z = b.iter_at_offset(fin);
                        b.delete(&mut a, &mut z);
                        let mut en = b.iter_at_offset(ini);
                        b.insert(&mut en, &texto_sug);
                        b.end_user_action();
                        this.0.view.grab_focus();
                        this.programar_ortografia(Duration::from_millis(20));
                    }
                });
                caja.append(&btn);
            }
        }

        let sep2 = gtk::Separator::new(gtk::Orientation::Horizontal);
        caja.append(&sep2);

        if aviso.diagnostico.tipo == TipoDiagnostico::Ortografia && !aviso.texto_original.is_empty()
        {
            let palabra = aviso.texto_original.clone();
            let btn_add = gtk::Button::builder()
                .label(format!("Agregar «{palabra}» al diccionario"))
                .css_classes(["flat"])
                .halign(gtk::Align::Fill)
                .build();
            if let Some(child) = btn_add.child().and_downcast::<gtk::Label>() {
                child.set_xalign(0.0);
            }
            let this = self.clone();
            btn_add.connect_clicked(move |_| {
                this.cerrar_popover_ortografia();
                let p = palabra.clone();
                let this_async = this.clone();
                glib::spawn_future_local(async move {
                    let res = gio::spawn_blocking(move || agregar_palabra_personal(&p)).await;
                    match res {
                        Ok(Ok(_)) => this_async.reanalizar_ortografia(),
                        Ok(Err(e)) => this_async.error(&format!(
                            "No se pudo guardar en el diccionario personal: {e}"
                        )),
                        Err(_) => {}
                    }
                });
                this.0.view.grab_focus();
            });
            caja.append(&btn_add);
        }

        let palabra_ignorar = aviso.texto_original.clone();
        if !palabra_ignorar.is_empty() {
            let btn_ign = gtk::Button::builder()
                .label("Ignorar en esta nota")
                .css_classes(["flat"])
                .halign(gtk::Align::Fill)
                .build();
            if let Some(child) = btn_ign.child().and_downcast::<gtk::Label>() {
                child.set_xalign(0.0);
            }
            let this = self.clone();
            btn_ign.connect_clicked(move |_| {
                this.cerrar_popover_ortografia();
                this.0
                    .ortografia_ignoradas
                    .borrow_mut()
                    .insert(palabra_ignorar.clone());
                this.0.view.grab_focus();
                this.reanalizar_ortografia();
            });
            caja.append(&btn_ign);
        }

        let weak = Rc::downgrade(&self.0);
        popover.connect_closed(move |p| {
            if let Some(inner) = weak.upgrade() {
                let mut slot = inner.ortografia_popover.borrow_mut();
                if slot.as_ref() == Some(p)
                    && let Some(old) = slot.take()
                {
                    old.unparent();
                }
            }
        });

        *i.ortografia_popover.borrow_mut() = Some(popover.clone());
        popover.popup();
    }

    /// Cantidad de avisos actualmente detectados en el editor (para pruebas).
    #[cfg(test)]
    pub fn cantidad_avisos_ortografia(&self) -> usize {
        self.0.ortografia_avisos.borrow().len()
    }
}
