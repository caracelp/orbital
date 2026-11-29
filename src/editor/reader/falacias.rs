//! Renderizado nativo en Lectura de bloques ```` ```argumento ````, ```` ```logica ```` y
//! ```` ```debate ```` (`022`).
//!
//! Puro texto con `GtkTextTag` (cero widgets anclados): muestra el puntaje de solidez (0–100),
//! cada oración con su insignia de Toulmin, los esquemas formales válidos reconocidos y las
//! falacias detectadas con su pregunta crítica.

use std::collections::HashSet;

use orbital_falacias::{Confianza, RolArgumentativo, analizar_bloque_argumento};

use super::*;

impl Reader {
    pub(super) fn render_argumento(
        &self,
        s: &RenderState,
        end: &mut gtk::TextIter,
        lang: &str,
        text: &str,
        base: &[gtk::TextTag],
    ) {
        let buf = &s.buffer;
        let table = buf.tag_table();
        let analisis = analizar_bloque_argumento(text, &HashSet::new());

        let mut cab_tags = base.to_vec();
        cab_tags.extend(table.lookup("arg-cab"));
        let cab_refs: Vec<&gtk::TextTag> = cab_tags.iter().collect();

        let titulo_bloque = match lang.trim().to_ascii_lowercase().as_str() {
            "logica" | "lógica" => "Lógica",
            "debate" => "Debate",
            _ => "Argumento",
        };
        let validos = analisis.esquemas_validos();
        let n_fal = analisis.hallazgos.len();
        let mut cab = format!(
            "{} · Solidez {}/100 ({})",
            titulo_bloque, analisis.solidez.total, analisis.solidez.etiqueta
        );
        if validos > 0 {
            cab.push_str(&format!(
                " · {} esquema{} válido{}",
                validos,
                if validos == 1 { "" } else { "s" },
                if validos == 1 { "" } else { "s" }
            ));
        }
        if n_fal > 0 {
            cab.push_str(&format!(
                " · {} aviso{}",
                n_fal,
                if n_fal == 1 { "" } else { "s" }
            ));
        }
        buf.insert_with_tags(end, &cab, &cab_refs);
        buf.insert(end, "\n");

        let mut cuerpo_tags = base.to_vec();
        cuerpo_tags.extend(table.lookup("arg-cuerpo"));
        let cuerpo_refs: Vec<&gtk::TextTag> = cuerpo_tags.iter().collect();

        let mut valido_tags = cuerpo_tags.clone();
        valido_tags.extend(table.lookup("arg-valido"));
        let valido_refs: Vec<&gtk::TextTag> = valido_tags.iter().collect();

        let mut meta_tags = cuerpo_tags.clone();
        meta_tags.extend(table.lookup("arg-meta"));
        let meta_refs: Vec<&gtk::TextTag> = meta_tags.iter().collect();

        // Oraciones con insignia de Toulmin y subrayado si tiene hallazgo.
        for oa in &analisis.oraciones {
            let rol_tag_name = match oa.rol {
                RolArgumentativo::Tesis => "arg-rol-tesis",
                RolArgumentativo::Evidencia => "arg-rol-evidencia",
                RolArgumentativo::Objecion => "arg-rol-objecion",
                RolArgumentativo::Conclusion => "arg-rol-conclusion",
                _ => "arg-rol-premisa",
            };
            let mut rtags = cuerpo_tags.clone();
            rtags.extend(table.lookup(rol_tag_name));
            let rrefs: Vec<&gtk::TextTag> = rtags.iter().collect();

            buf.insert_with_tags(end, &format!("[{}] ", oa.rol.insignia()), &rrefs);

            let hallazgo_linea = analisis
                .hallazgos
                .iter()
                .find(|h| h.linea == oa.oracion.linea && h.inicio_byte == oa.oracion.inicio_byte);
            if let Some(h) = hallazgo_linea {
                let mut ftags = cuerpo_tags.clone();
                let fname = match h.confianza {
                    Confianza::Alta => "arg-falacia-alta",
                    Confianza::Media => "arg-falacia-media",
                    Confianza::Posible => "arg-falacia-posible",
                };
                ftags.extend(table.lookup(fname));
                let frefs: Vec<&gtk::TextTag> = ftags.iter().collect();
                buf.insert_with_tags(end, &oa.oracion.texto, &frefs);
            } else {
                buf.insert_with_tags(end, &oa.oracion.texto, &cuerpo_refs);
            }
            buf.insert_with_tags(end, "\n", &cuerpo_refs);
        }

        // Esquemas formales válidos detectados.
        for e in analisis.esquemas.iter().filter(|e| e.tipo.es_valido()) {
            buf.insert_with_tags(
                end,
                &format!("✓ {} — {}\n", e.tipo.nombre(), e.detalle),
                &valido_refs,
            );
        }

        // Hallazgos de falacias con pregunta crítica.
        for h in &analisis.hallazgos {
            let info = h.info();
            let mut atags = cuerpo_tags.clone();
            let aname = match h.confianza {
                Confianza::Alta => "arg-aviso-alta",
                Confianza::Media => "arg-aviso-media",
                Confianza::Posible => "arg-aviso-posible",
            };
            atags.extend(table.lookup(aname));
            let arefs: Vec<&gtk::TextTag> = atags.iter().collect();
            buf.insert_with_tags(
                end,
                &format!(
                    "⚠ {} ({} · {}) — {}\n",
                    info.nombre,
                    h.confianza.etiqueta(),
                    h.eje.etiqueta(),
                    h.motivo
                ),
                &arefs,
            );
            buf.insert_with_tags(
                end,
                &format!("   Pregunta crítica: {}\n", info.pregunta_critica),
                &meta_refs,
            );
        }

        // Sugerencia principal si la solidez todavía tiene margen claro de mejora.
        if analisis.solidez.total < 85
            && let Some(sug) = analisis.solidez.sugerencias.first()
        {
            buf.insert_with_tags(end, &format!("Sugerencia: {sug}\n"), &meta_refs);
        }
        buf.insert(end, "\n");
    }
}
