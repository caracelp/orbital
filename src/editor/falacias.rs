//! Subrayado opcional de falacias en Código (apagado por defecto) e inserción de bloques
//! ```` ```argumento ```` (`022`).
//!
//! Costo cero por defecto: mientras `subrayado_activo()` sea `false`, no lanza ningún hilo ni
//! toca las etiquetas del buffer.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use gtk::prelude::*;
use gtk::{glib, pango};
use orbital_falacias::{Confianza, analizar_documento};

use super::*;

pub(super) const DELAY_EDICION: Duration = Duration::from_millis(350);
pub(super) const DELAY_CARGA: Duration = Duration::from_millis(120);

/// Subrayado en Código: **apagado por defecto** (solo se activa cuando la usuaria lo enciende).
static SUBRAYADO_ACTIVO: AtomicBool = AtomicBool::new(false);

pub fn subrayado_activo() -> bool {
    SUBRAYADO_ACTIVO.load(Ordering::Relaxed)
}

pub fn set_subrayado_activo(on: bool) {
    SUBRAYADO_ACTIVO.store(on, Ordering::Relaxed);
}

struct TramoFalacia {
    inicio: i32,
    fin: i32,
    confianza: Confianza,
    tooltip: String,
}

fn calcular_tramos(texto: &str, descartados: &HashSet<String>) -> Vec<TramoFalacia> {
    let analisis = analizar_documento(texto, descartados);
    if analisis.hallazgos.is_empty() {
        return Vec::new();
    }

    let mut puntos: Vec<usize> = Vec::with_capacity(analisis.hallazgos.len() * 2);
    for h in &analisis.hallazgos {
        if h.inicio_byte < h.fin_byte && h.fin_byte <= texto.len() {
            puntos.push(h.inicio_byte);
            puntos.push(h.fin_byte);
        }
    }
    if puntos.is_empty() {
        return Vec::new();
    }
    puntos.sort_unstable();
    puntos.dedup();

    let mut mapa: HashMap<usize, i32> = HashMap::with_capacity(puntos.len());
    let mut idx_p = 0usize;
    let mut ch_off = 0i32;
    for (byte_pos, _) in texto.char_indices() {
        while idx_p < puntos.len() && puntos[idx_p] == byte_pos {
            mapa.insert(byte_pos, ch_off);
            idx_p += 1;
        }
        ch_off += 1;
    }
    while idx_p < puntos.len() {
        if puntos[idx_p] == texto.len() {
            mapa.insert(texto.len(), ch_off);
        }
        idx_p += 1;
    }

    analisis
        .hallazgos
        .into_iter()
        .filter_map(|h| {
            let (&ini, &fin) = (mapa.get(&h.inicio_byte)?, mapa.get(&h.fin_byte)?);
            if ini >= fin {
                return None;
            }
            let info = h.info();
            let cita = if h.en_cita { " [En cita]" } else { "" };
            let tooltip = format!(
                "{} ({} · {}){}\n{}\nPregunta crítica: {}",
                info.nombre,
                h.confianza.etiqueta(),
                h.eje.etiqueta(),
                cita,
                h.motivo,
                info.pregunta_critica
            );
            Some(TramoFalacia {
                inicio: ini,
                fin,
                confianza: h.confianza,
                tooltip,
            })
        })
        .collect()
}

impl Editor {
    /// Crea las 3 etiquetas permanentes de confianza y el tooltip al pasar el puntero.
    pub(super) fn setup_falacias(&self) {
        let table = self.0.buffer.tag_table();
        let defs = [
            (
                "falacia-alta",
                crate::style::FALACIA_ALTA,
                pango::Underline::Error,
            ),
            (
                "falacia-media",
                crate::style::FALACIA_MEDIA,
                pango::Underline::Error,
            ),
            (
                "falacia-posible",
                crate::style::FALACIA_POSIBLE,
                pango::Underline::Single,
            ),
        ];
        for (name, color, underline) in defs {
            if table.lookup(name).is_none() {
                let tag = gtk::TextTag::builder()
                    .name(name)
                    .background_rgba(&color.rgba(0.11))
                    .underline(underline)
                    .underline_rgba(&color.rgba(0.95))
                    .build();
                table.add(&tag);
            }
        }

        // Tooltip contextual sobre subrayados de falacias en vista Código.
        let view = self.0.view.clone();
        let view_cl = view.clone();
        let weak = Rc::downgrade(&self.0);
        view.set_has_tooltip(true);
        view.connect_query_tooltip(move |_, x, y, _keyboard, tooltip| {
            if !subrayado_activo() {
                return false;
            }
            let Some(i) = weak.upgrade() else {
                return false;
            };
            let rangos = i.falacias_rangos.borrow();
            if rangos.is_empty() {
                return false;
            }
            let (tx, ty) = view_cl.window_to_buffer_coords(gtk::TextWindowType::Widget, x, y);
            let Some(it) = super::posicion::iter_en(view_cl.upcast_ref(), tx, ty) else {
                return false;
            };
            let off = it.offset();
            if let Some((_, _, tip)) = rangos.iter().find(|(a, b, _)| off >= *a && off < *b) {
                tooltip.set_text(Some(tip));
                return true;
            }
            false
        });
    }

    pub(super) fn limpiar_falacias(&self) {
        self.0.falacias_gen.set(self.0.falacias_gen.get() + 1);
        self.0.falacias_descartadas.borrow_mut().clear();
        self.quitar_tags_falacias();
    }

    fn quitar_tags_falacias(&self) {
        self.0.falacias_rangos.borrow_mut().clear();
        let b = &self.0.buffer;
        let (a, z) = b.bounds();
        for name in ["falacia-alta", "falacia-media", "falacia-posible"] {
            b.remove_tag_by_name(name, &a, &z);
        }
    }

    /// Re-aplica (o limpia si está apagado) el subrayado de falacias en Código.
    pub fn refrescar_falacias(&self) {
        self.programar_falacias(Duration::from_millis(20));
    }

    /// Firma de hallazgos descartados en la nota abierta.
    pub fn falacias_descartadas(&self) -> HashSet<String> {
        self.0.falacias_descartadas.borrow().clone()
    }

    /// Marca una firma de hallazgo como falso positivo descartado para esta nota.
    pub fn descartar_falacia(&self, firma: String) {
        self.0.falacias_descartadas.borrow_mut().insert(firma);
        if subrayado_activo() {
            self.refrescar_falacias();
        }
    }

    /// Programa el subrayado opcional de falacias en segundo plano (0 trabajo si está apagado).
    pub(super) fn programar_falacias(&self, delay: Duration) {
        let i = &self.0;
        let generacion = i.falacias_gen.get() + 1;
        i.falacias_gen.set(generacion);

        if i.session.borrow().is_none() || i.format.get() != Format::Md || !subrayado_activo() {
            self.quitar_tags_falacias();
            return;
        }

        let this = self.clone();
        glib::timeout_add_local_once(delay, move || {
            if this.0.falacias_gen.get() != generacion || !subrayado_activo() {
                return;
            }
            let texto = this
                .0
                .buffer
                .text(&this.0.buffer.start_iter(), &this.0.buffer.end_iter(), true)
                .to_string();
            let descartados = this.0.falacias_descartadas.borrow().clone();
            let this_async = this.clone();
            glib::spawn_future_local(async move {
                let tramos = gio::spawn_blocking(move || calcular_tramos(&texto, &descartados))
                    .await
                    .unwrap_or_default();
                if this_async.0.falacias_gen.get() != generacion || !subrayado_activo() {
                    return;
                }
                this_async.quitar_tags_falacias();
                let b = &this_async.0.buffer;
                let max = b.char_count();
                let mut rangos = Vec::with_capacity(tramos.len());
                for t in tramos {
                    if t.inicio >= 0 && t.fin <= max && t.inicio < t.fin {
                        let a = b.iter_at_offset(t.inicio);
                        let z = b.iter_at_offset(t.fin);
                        let tag = match t.confianza {
                            Confianza::Alta => "falacia-alta",
                            Confianza::Media => "falacia-media",
                            Confianza::Posible => "falacia-posible",
                        };
                        b.apply_tag_by_name(tag, &a, &z);
                        rangos.push((t.inicio, t.fin, t.tooltip));
                    }
                }
                *this_async.0.falacias_rangos.borrow_mut() = rangos;
            });
        });
    }

    /// Inserta un bloque ```` ```argumento ```` en el cursor (envolviendo la selección si existe).
    pub fn insertar_bloque_argumento(&self) {
        let i = &self.0;
        if i.session.borrow().is_none() || i.format.get() != Format::Md {
            self.error("Abrí una nota Markdown para insertar un bloque de argumento");
            return;
        }
        if i.mode.get() == View::Lectura {
            self.set_view(View::Codigo);
        }
        let b = &i.buffer;
        let seleccion = self.seleccion_actual();
        let cuerpo = if !seleccion.trim().is_empty() {
            seleccion
        } else {
            "Tesis: \nPremisa: \nEvidencia: \nObjeción: \nConclusión: ".to_owned()
        };
        let bloque = format!("\n```argumento\n{cuerpo}\n```\n");
        let inicio_rel = "\n```argumento\nTesis: ".chars().count() as i32;

        b.begin_user_action();
        let base_off = if let Some((mut a, mut z)) = b.selection_bounds() {
            let off = a.offset();
            b.delete(&mut a, &mut z);
            off
        } else {
            b.cursor_position()
        };
        let mut at = b.iter_at_offset(base_off);
        b.insert(&mut at, &bloque);
        let max = b.char_count();
        let cursor_it = b.iter_at_offset((base_off + inicio_rel).min(max));
        b.place_cursor(&cursor_it);
        b.end_user_action();
        i.view.grab_focus();
        if subrayado_activo() {
            self.refrescar_falacias();
        }
    }

    /// Revela y selecciona en Código el fragmento de un hallazgo (por bytes o por línea).
    pub fn seleccionar_hallazgo_falacia(&self, linea: usize, inicio_byte: usize, fin_byte: usize) {
        if self.0.mode.get() == View::Lectura {
            self.set_view(View::Codigo);
        }
        let texto = self.text();
        if inicio_byte < fin_byte
            && fin_byte <= texto.len()
            && texto.is_char_boundary(inicio_byte)
            && texto.is_char_boundary(fin_byte)
        {
            let ini_c = texto[..inicio_byte].chars().count() as i32;
            let fin_c = ini_c + texto[inicio_byte..fin_byte].chars().count() as i32;
            let b = &self.0.buffer;
            let a = b.iter_at_offset(ini_c);
            let z = b.iter_at_offset(fin_c);
            b.select_range(&a, &z);
            let mut at = a;
            self.0.view.scroll_to_iter(&mut at, 0.15, true, 0.0, 0.35);
            self.0.view.grab_focus();
            return;
        }
        self.reveal_line(linea);
        self.grab_focus();
    }

    /// Indica si hay al menos un subrayado de falacia aplicado en Código (para pruebas).
    #[cfg(test)]
    pub fn tiene_subrayado_falacia_en_codigo(&self) -> bool {
        let b = &self.0.buffer;
        let table = b.tag_table();
        let tags: Vec<_> = ["falacia-alta", "falacia-media", "falacia-posible"]
            .iter()
            .filter_map(|n| table.lookup(n))
            .collect();
        let mut it = b.start_iter();
        loop {
            if tags.iter().any(|t| it.has_tag(t)) {
                return true;
            }
            if !it.forward_char() {
                break;
            }
        }
        false
    }
}
