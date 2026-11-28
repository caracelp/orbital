//! Renderizado nativo en Lectura de bloques ` ```poema ` y ` ```letra ` (`020a`).
//!
//! Puro texto con `GtkTextTag` (cero widgets anclados), mostrando cabecera con la forma detectada,
//! rimas multisilábicas/internas/finales coloreadas, métricas discretas por verso/barra y un
//! resumen compacto al pie.

use orbital_poesia::{ModoLirico, analizar_bloque};

use super::*;

impl Reader {
    pub(super) fn render_lirica(
        &self,
        s: &RenderState,
        end: &mut gtk::TextIter,
        modo: ModoLirico,
        text: &str,
        base: &[gtk::TextTag],
    ) {
        let buf = &s.buffer;
        let table = buf.tag_table();
        let cfg = crate::editor::poesia::config_actual();
        let analisis = analizar_bloque(text, modo, cfg);

        // Cabecera de tarjeta lírica.
        let mut cab_tags = base.to_vec();
        cab_tags.extend(table.lookup("lirica-cab"));
        let cab_refs: Vec<&gtk::TextTag> = cab_tags.iter().collect();

        let cabecera = match modo {
            ModoLirico::Poema => {
                let mut h = format!("{} · {}", modo.etiqueta(), analisis.forma_general);
                if !analisis.esquema_completo.is_empty() {
                    h.push_str(&format!(" · {}", analisis.esquema_completo));
                }
                h.push_str(&format!(
                    " ({})",
                    analisis.tipo_rima_predominante.etiqueta()
                ));
                h
            }
            ModoLirico::Letra => format!(
                "{} · {} · Densidad de rima {:.0} % · Multi máx. {} síl.",
                modo.etiqueta(),
                analisis.forma_general,
                analisis.rap.densidad_rima_pct,
                analisis.rap.multi_mas_larga
            ),
        };
        buf.insert_with_tags(end, &cabecera, &cab_refs);
        buf.insert(end, "\n");

        let mut cuerpo_tags = base.to_vec();
        cuerpo_tags.extend(table.lookup("lirica-cuerpo"));
        let cuerpo_refs: Vec<&gtk::TextTag> = cuerpo_tags.iter().collect();

        let mut sec_tags = base.to_vec();
        sec_tags.extend(table.lookup("lirica-seccion"));
        let sec_refs: Vec<&gtk::TextTag> = sec_tags.iter().collect();

        let mut meta_tags = cuerpo_tags.clone();
        meta_tags.extend(table.lookup("lirica-meta"));
        let meta_refs: Vec<&gtk::TextTag> = meta_tags.iter().collect();

        let mut aviso_tags = cuerpo_tags.clone();
        aviso_tags.extend(table.lookup("lirica-aviso"));
        let aviso_refs: Vec<&gtk::TextTag> = aviso_tags.iter().collect();

        // Versos / barras con rimas coloreadas.
        for l in &analisis.lineas {
            if let Some(sec) = &l.seccion {
                buf.insert_with_tags(end, &format!("[{sec}]\n"), &sec_refs);
                continue;
            }
            if l.texto.trim().is_empty() {
                buf.insert_with_tags(end, "\n", &cuerpo_refs);
                continue;
            }
            let mut cursor = 0usize;
            for t in &l.tramos_rima {
                let ini = t.rango.start.min(l.texto.len());
                let fin = t.rango.end.min(l.texto.len());
                if ini > cursor && l.texto.is_char_boundary(cursor) && l.texto.is_char_boundary(ini)
                {
                    buf.insert_with_tags(end, &l.texto[cursor..ini], &cuerpo_refs);
                }
                if ini < fin && l.texto.is_char_boundary(ini) && l.texto.is_char_boundary(fin) {
                    let mut rtags = cuerpo_tags.clone();
                    let nombre = format!("rima-{}", t.familia % crate::style::RIMA_COLORES.len());
                    rtags.extend(table.lookup(&nombre));
                    let rrefs: Vec<&gtk::TextTag> = rtags.iter().collect();
                    buf.insert_with_tags(end, &l.texto[ini..fin], &rrefs);
                    cursor = fin;
                }
            }
            if cursor < l.texto.len() && l.texto.is_char_boundary(cursor) {
                buf.insert_with_tags(end, &l.texto[cursor..], &cuerpo_refs);
            }

            // Insignia métrica discreta al final del renglón.
            if let Some(m) = &l.metrica {
                let mut badge = format!("   · {}", m.silabas_metricas);
                if modo == ModoLirico::Poema && !l.letra_rima.is_empty() && l.letra_rima != "-" {
                    badge.push(' ');
                    badge.push_str(&l.letra_rima);
                }
                if m.sinalefas > 0 && modo == ModoLirico::Poema {
                    badge.push_str(&format!(" ({}‿)", m.sinalefas));
                }
                if let Some(ac) = m.acento_final
                    && ac.ajuste_final() != 0
                    && modo == ModoLirico::Poema
                {
                    badge.push_str(if ac.ajuste_final() > 0 {
                        " +1"
                    } else {
                        " −1"
                    });
                }
                if l.balance_flow.aviso().is_some() {
                    buf.insert_with_tags(end, &format!("{badge} ⚠"), &aviso_refs);
                } else {
                    buf.insert_with_tags(end, &badge, &meta_refs);
                }
            }
            buf.insert_with_tags(end, "\n", &cuerpo_refs);
        }

        // Pie compacto con recursos literarios o métricas de rap.
        if !analisis.recursos.is_empty() {
            let mut nombres: Vec<&'static str> = Vec::new();
            for r in &analisis.recursos {
                let n = r.tipo.nombre();
                if !nombres.contains(&n) {
                    nombres.push(n);
                }
            }
            let pie = format!("Recursos: {}\n", nombres.join(" · "));
            buf.insert_with_tags(end, &pie, &meta_refs);
        }
        buf.insert(end, "\n");
    }
}
