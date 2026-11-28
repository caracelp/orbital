//! Resaltado en vivo de rimas multisilábicas, internas y finales dentro de bloques ` ```poema `
//! y ` ```letra ` en la vista Código (`020a`).
//!
//! Costo cero en notas sin bloques líricos: sale enseguida sin lanzar hilos ni tocar etiquetas.
//! Usa únicamente 8 `GtkTextTag` permanentes con contraste WCAG AA sobre fondo oscuro.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use gtk::prelude::*;
use gtk::{glib, pango};
use orbital_poesia::{ConfigLirica, ModoLirico, analizar_bloque, extraer_bloques_markdown};

use super::*;

pub(super) const DELAY_EDICION: Duration = Duration::from_millis(250);
pub(super) const DELAY_CARGA: Duration = Duration::from_millis(70);

static RESALTADO_ACTIVO: AtomicBool = AtomicBool::new(true);
static SESEO_ACTIVO: AtomicBool = AtomicBool::new(true);

pub fn resaltado_activo() -> bool {
    RESALTADO_ACTIVO.load(Ordering::Relaxed)
}

pub fn set_resaltado_activo(on: bool) {
    RESALTADO_ACTIVO.store(on, Ordering::Relaxed);
}

pub fn seseo_activo() -> bool {
    SESEO_ACTIVO.load(Ordering::Relaxed)
}

pub fn set_seseo_activo(on: bool) {
    SESEO_ACTIVO.store(on, Ordering::Relaxed);
}

pub fn config_actual() -> ConfigLirica {
    ConfigLirica {
        seseo_yeismo: seseo_activo(),
    }
}

/// Rango coloreable en offsets de caracteres del buffer de Código.
struct TramoBuffer {
    inicio: i32,
    fin: i32,
    /// `Some(0..8)` para familia de rima, `None` para cabecera `[Verso 1]`.
    familia: Option<usize>,
}

fn calcular_tramos(texto: &str, cfg: ConfigLirica) -> Vec<TramoBuffer> {
    let bloques = extraer_bloques_markdown(texto);
    if bloques.is_empty() {
        return Vec::new();
    }
    let mut rangos_bytes: Vec<(usize, usize, Option<usize>)> = Vec::new();
    for b in bloques {
        let base = b.rango_cuerpo.start;
        let analisis = analizar_bloque(&b.texto, b.modo, cfg);
        for l in &analisis.lineas {
            let l_base = base + l.rango_en_bloque.start;
            if l.seccion.is_some() {
                let l_fin = base + l.rango_en_bloque.end;
                if l_base < l_fin && l_fin <= texto.len() {
                    rangos_bytes.push((l_base, l_fin, None));
                }
                continue;
            }
            for t in &l.tramos_rima {
                let ini = l_base + t.rango.start;
                let fin = l_base + t.rango.end;
                if ini < fin && fin <= texto.len() {
                    rangos_bytes.push((
                        ini,
                        fin,
                        Some(t.familia % crate::style::RIMA_COLORES.len()),
                    ));
                }
            }
        }
    }
    if rangos_bytes.is_empty() {
        return Vec::new();
    }

    // Conversión de bytes a offsets de caracteres en una sola pasada O(n).
    let mut puntos: Vec<usize> = Vec::with_capacity(rangos_bytes.len() * 2);
    for &(a, z, _) in &rangos_bytes {
        puntos.push(a);
        puntos.push(z);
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

    rangos_bytes
        .into_iter()
        .filter_map(|(a, z, fam)| {
            let (&ini, &fin) = (mapa.get(&a)?, mapa.get(&z)?);
            (ini < fin).then_some(TramoBuffer {
                inicio: ini,
                fin,
                familia: fam,
            })
        })
        .collect()
}

impl Editor {
    /// Crea las etiquetas de colores de rima y cabeceras `[Sección]` en el buffer de Código.
    pub(super) fn setup_poesia(&self) {
        let table = self.0.buffer.tag_table();
        for (idx, color) in crate::style::RIMA_COLORES.iter().enumerate() {
            let name = format!("rima-{idx}");
            if table.lookup(&name).is_none() {
                let tag = gtk::TextTag::builder()
                    .name(&name)
                    .background_rgba(&color.rgba(0.18))
                    .underline(pango::Underline::Single)
                    .underline_rgba(&color.rgba(0.95))
                    .build();
                table.add(&tag);
            }
        }
        if table.lookup("rima-seccion").is_none() {
            let tag = gtk::TextTag::builder()
                .name("rima-seccion")
                .foreground(crate::style::ACCENT_TEXT.hex())
                .weight(700)
                .build();
            table.add(&tag);
        }
    }

    pub(super) fn limpiar_poesia(&self) {
        self.0.poesia_gen.set(self.0.poesia_gen.get() + 1);
        self.quitar_tags_poesia();
    }

    fn quitar_tags_poesia(&self) {
        let b = &self.0.buffer;
        let (a, z) = b.bounds();
        for idx in 0..crate::style::RIMA_COLORES.len() {
            b.remove_tag_by_name(&format!("rima-{idx}"), &a, &z);
        }
        b.remove_tag_by_name("rima-seccion", &a, &z);
    }

    /// Re-aplica el resaltado lírico en Código (al cambiar preferencias o desde el panel).
    pub fn refrescar_poesia(&self) {
        self.programar_poesia(Duration::from_millis(20));
    }

    /// Programa el análisis de bloques ` ```poema ` / ` ```letra ` en segundo plano.
    pub(super) fn programar_poesia(&self, delay: Duration) {
        let i = &self.0;
        let generacion = i.poesia_gen.get() + 1;
        i.poesia_gen.set(generacion);

        if i.session.borrow().is_none() || i.format.get() != Format::Md || !resaltado_activo() {
            self.quitar_tags_poesia();
            return;
        }

        let this = self.clone();
        glib::timeout_add_local_once(delay, move || {
            if this.0.poesia_gen.get() != generacion {
                return;
            }
            let texto = this
                .0
                .buffer
                .text(&this.0.buffer.start_iter(), &this.0.buffer.end_iter(), true)
                .to_string();
            // Salida rápida: si no hay cercas en la nota, cero trabajo.
            if !texto.contains("```") && !texto.contains("~~~") {
                this.quitar_tags_poesia();
                return;
            }
            let cfg = config_actual();
            let this_async = this.clone();
            glib::spawn_future_local(async move {
                let tramos = gio::spawn_blocking(move || calcular_tramos(&texto, cfg))
                    .await
                    .unwrap_or_default();
                if this_async.0.poesia_gen.get() != generacion {
                    return;
                }
                this_async.quitar_tags_poesia();
                let b = &this_async.0.buffer;
                let max = b.char_count();
                for t in tramos {
                    if t.inicio >= 0 && t.fin <= max && t.inicio < t.fin {
                        let a = b.iter_at_offset(t.inicio);
                        let z = b.iter_at_offset(t.fin);
                        let tag = match t.familia {
                            Some(idx) => format!("rima-{idx}"),
                            None => "rima-seccion".to_owned(),
                        };
                        b.apply_tag_by_name(&tag, &a, &z);
                    }
                }
            });
        });
    }

    /// Inserta un bloque ` ```poema ` o ` ```letra ` en la posición del cursor (envolviendo la
    /// selección si hay una).
    pub fn insertar_bloque_lirico(&self, modo: ModoLirico) {
        let i = &self.0;
        if i.session.borrow().is_none() || i.format.get() != Format::Md {
            self.error("Abrí una nota Markdown para insertar un bloque de poesía o letra");
            return;
        }
        if i.mode.get() == View::Lectura {
            self.set_view(View::Codigo);
        }
        let b = &i.buffer;
        let lang = match modo {
            ModoLirico::Poema => "poema",
            ModoLirico::Letra => "letra",
        };
        let seleccion = self.seleccion_actual();
        let cuerpo = if !seleccion.trim().is_empty() {
            seleccion
        } else {
            match modo {
                ModoLirico::Poema => "Primer verso aquí\nsegundo verso aquí".to_owned(),
                ModoLirico::Letra => "[Verso 1]\nPrimera barra aquí\nsegunda barra aquí".to_owned(),
            }
        };
        let bloque = format!("\n```{lang}\n{cuerpo}\n```\n");
        let inicio_cuerpo_rel = format!("\n```{lang}\n").chars().count() as i32;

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
        let cursor_it = b.iter_at_offset(base_off + inicio_cuerpo_rel);
        b.place_cursor(&cursor_it);
        b.end_user_action();
        i.view.grab_focus();
        self.programar_poesia(Duration::from_millis(20));
    }

    /// Devuelve la línea 1-based actual del cursor en el buffer (para ubicar el bloque lírico
    /// activo en el panel lateral).
    pub fn linea_cursor_actual(&self) -> usize {
        let b = &self.0.buffer;
        (b.iter_at_mark(&b.get_insert()).line() + 1).max(1) as usize
    }

    /// Cantidad de tramos de rima actualmente pintados en Código (para pruebas).
    #[cfg(test)]
    pub fn tiene_resaltado_rima_en_codigo(&self) -> bool {
        let b = &self.0.buffer;
        let table = b.tag_table();
        let tags: Vec<_> = (0..crate::style::RIMA_COLORES.len())
            .filter_map(|idx| table.lookup(&format!("rima-{idx}")))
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
