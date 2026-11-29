//! Gráficos nativos con Cairo para las estadísticas de Flashcards (`024a`, cero WebKit):
//! - Mapa de calor de actividad (últimos 182 días / 26 semanas).
//! - Pronóstico de vencimientos para los próximos 30 días.

use std::cell::RefCell;
use std::rc::Rc;

use gtk::prelude::*;
use orbital_flashcards::EstadisticasEstudio;

/// Panel de estadísticas con métricas clave, heatmap y pronóstico de 30 días.
#[derive(Clone)]
pub struct VistaEstadisticas {
    root: gtk::Box,
    resumen: gtk::Label,
    madurez: gtk::Label,
    datos: Rc<RefCell<Option<EstadisticasEstudio>>>,
    heatmap: gtk::DrawingArea,
    pronostico: gtk::DrawingArea,
}

impl VistaEstadisticas {
    pub fn new() -> Self {
        let root = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(14)
            .margin_top(16)
            .margin_bottom(24)
            .margin_start(20)
            .margin_end(20)
            .build();

        let titulo = gtk::Label::builder()
            .label("ESTADÍSTICAS DE ESTUDIO")
            .xalign(0.0)
            .css_classes(["orbital-right-heading"])
            .build();
        let resumen = gtk::Label::builder()
            .label("Todavía no hay repasos registrados en esta bóveda.")
            .xalign(0.0)
            .wrap(true)
            .css_classes(["heading"])
            .build();
        let madurez = gtk::Label::builder()
            .xalign(0.0)
            .wrap(true)
            .css_classes(["dim-label", "caption"])
            .build();

        let datos: Rc<RefCell<Option<EstadisticasEstudio>>> = Rc::new(RefCell::new(None));

        let lbl_heat = gtk::Label::builder()
            .label("ACTIVIDAD DIARIA (ÚLTIMAS 26 SEMANAS)")
            .xalign(0.0)
            .css_classes(["orbital-right-heading"])
            .margin_top(6)
            .build();
        let heatmap = gtk::DrawingArea::builder()
            .content_height(126)
            .hexpand(true)
            .build();
        heatmap.update_property(&[gtk::accessible::Property::Label(
            "Mapa de calor de repasos diarios de las últimas 26 semanas",
        )]);
        {
            let d = datos.clone();
            heatmap.set_draw_func(move |_, cr, w, h| {
                let guard = d.borrow();
                dibujar_heatmap(cr, w as f64, h as f64, guard.as_ref());
            });
        }

        let lbl_pron = gtk::Label::builder()
            .label("PRONÓSTICO DE VENCIMIENTOS (PRÓXIMOS 30 DÍAS)")
            .xalign(0.0)
            .css_classes(["orbital-right-heading"])
            .margin_top(6)
            .build();
        let pronostico = gtk::DrawingArea::builder()
            .content_height(150)
            .hexpand(true)
            .build();
        pronostico.update_property(&[gtk::accessible::Property::Label(
            "Gráfico de barras con las tarjetas que vencen en los próximos 30 días",
        )]);
        {
            let d = datos.clone();
            pronostico.set_draw_func(move |_, cr, w, h| {
                let guard = d.borrow();
                dibujar_pronostico(cr, w as f64, h as f64, guard.as_ref());
            });
        }

        root.append(&titulo);
        root.append(&resumen);
        root.append(&madurez);
        root.append(&lbl_heat);
        root.append(&heatmap);
        root.append(&lbl_pron);
        root.append(&pronostico);

        Self {
            root,
            resumen,
            madurez,
            datos,
            heatmap,
            pronostico,
        }
    }

    pub fn widget(&self) -> &gtk::Box {
        &self.root
    }

    pub fn actualizar(&self, stats: EstadisticasEstudio) {
        let seg = stats.tiempo_medio_ms as f64 / 1000.0;
        self.resumen.set_label(&format!(
            "Hoy: {} repasos  ·  Racha: {} d (mejor: {} d)  ·  Retención real: {:.1} %  ·  Tiempo medio: {:.1} s",
            stats.repasos_hoy,
            stats.racha_actual,
            stats.mejor_racha,
            stats.tasa_retencion_pct,
            seg
        ));
        let d = &stats.distribucion;
        self.madurez.set_label(&format!(
            "Total: {} tarjetas  ·  Nuevas: {}  ·  Aprendiendo: {}  ·  Jóvenes (<21 d): {}  ·  Maduras (≥21 d): {}  ·  Suspendidas: {}  ·  Sanguijuelas: {}",
            stats.total_tarjetas,
            d.nuevas,
            d.aprendiendo,
            d.jovenes,
            d.maduras,
            d.suspendidas,
            d.sanguijuelas
        ));
        *self.datos.borrow_mut() = Some(stats);
        self.heatmap.queue_draw();
        self.pronostico.queue_draw();
    }
}

fn dibujar_heatmap(cr: &gtk::cairo::Context, w: f64, h: f64, stats: Option<&EstadisticasEstudio>) {
    cr.set_source_rgb(0.118, 0.118, 0.133);
    let _ = cr.paint();

    let Some(st) = stats else { return };
    if st.mapa_calor.is_empty() {
        return;
    }
    let max_val = st
        .mapa_calor
        .iter()
        .map(|(_, c)| *c)
        .max()
        .unwrap_or(1)
        .max(1);
    let cols = st.mapa_calor.len().div_ceil(7).max(1);
    let pad = 10.0;
    let gap = 3.0;
    let cell = (((w - 2.0 * pad) / cols as f64) - gap)
        .min(((h - 2.0 * pad) / 7.0) - gap)
        .clamp(6.0, 16.0);

    for (idx, &(_, count)) in st.mapa_calor.iter().enumerate() {
        let col = idx / 7;
        let row = idx % 7;
        let x = pad + col as f64 * (cell + gap);
        let y = pad + row as f64 * (cell + gap);
        let (r, g, b) = if count == 0 {
            (0.16, 0.15, 0.18)
        } else {
            let ratio = count as f64 / max_val as f64;
            if ratio < 0.25 {
                (0.32, 0.15, 0.25)
            } else if ratio < 0.55 {
                (0.55, 0.22, 0.40)
            } else if ratio < 0.80 {
                (0.76, 0.31, 0.54)
            } else {
                (1.0, 0.55, 0.78)
            }
        };
        cr.set_source_rgb(r, g, b);
        cr.rectangle(x, y, cell, cell);
        let _ = cr.fill();
    }
}

fn dibujar_pronostico(
    cr: &gtk::cairo::Context,
    w: f64,
    h: f64,
    stats: Option<&EstadisticasEstudio>,
) {
    cr.set_source_rgb(0.118, 0.118, 0.133);
    let _ = cr.paint();

    let Some(st) = stats else { return };
    if st.pronostico_30d.is_empty() {
        return;
    }
    let max_val = st
        .pronostico_30d
        .iter()
        .map(|(_, c)| *c)
        .max()
        .unwrap_or(1)
        .max(1);
    let n = st.pronostico_30d.len();
    let pad_x = 14.0;
    let pad_top = 14.0;
    let pad_bot = 22.0;
    let usable_w = (w - 2.0 * pad_x).max(60.0);
    let usable_h = (h - pad_top - pad_bot).max(30.0);
    let bar_slot = usable_w / n as f64;
    let bar_w = (bar_slot - 3.0).max(3.0);

    // Línea base
    cr.set_source_rgba(1.0, 1.0, 1.0, 0.16);
    cr.set_line_width(1.0);
    cr.move_to(pad_x, h - pad_bot);
    cr.line_to(w - pad_x, h - pad_bot);
    let _ = cr.stroke();

    for (idx, &(_, count)) in st.pronostico_30d.iter().enumerate() {
        let x = pad_x + idx as f64 * bar_slot;
        let bh = if count == 0 {
            2.0
        } else {
            ((count as f64 / max_val as f64) * usable_h).max(4.0)
        };
        if idx == 0 {
            cr.set_source_rgb(1.0, 0.55, 0.78);
        } else if count == 0 {
            cr.set_source_rgba(1.0, 1.0, 1.0, 0.10);
        } else {
            cr.set_source_rgb(0.72, 0.27, 0.49);
        }
        cr.rectangle(x, h - pad_bot - bh, bar_w, bh);
        let _ = cr.fill();

        if idx % 5 == 0 {
            cr.set_source_rgb(0.65, 0.63, 0.68);
            cr.set_font_size(10.0);
            cr.move_to(x, h - 6.0);
            let lbl = if idx == 0 {
                "Hoy".to_owned()
            } else {
                format!("+{idx}d")
            };
            let _ = cr.show_text(&lbl);
        }
    }
}
