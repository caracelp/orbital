//! Interoperabilidad con Anki y texto plano (`024b`):
//! - Exportar a **TSV compatible con Anki** (`#separator:tab`, `#tags column:3`).
//! - Importar desde **CSV / TSV**.
//! - Importar mazos **`.apkg` de Anki** 100 % en Rust puro (ZIP + lector binario de tabla `notes`
//!   SQLite3, sin requerir `sqlite3` instalado en el sistema).
//! - Generar **resumen diario** en Markdown listo para agregar al *Diario de hoy*.

use std::io::{Cursor, Read};

use crate::estadisticas::EstadisticasEstudio;
use crate::parser::Tarjeta;

/// Tarjeta importada lista para volcar a Markdown.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TarjetaImportada {
    pub anverso: String,
    pub reverso: String,
    pub etiquetas: Vec<String>,
}

/// Exporta una lista de tarjetas en formato **TSV nativo de Anki** (importable con 1 clic).
pub fn exportar_tsv_anki(tarjetas: &[Tarjeta]) -> String {
    let mut out = String::from("#separator:tab\n#html:false\n#tags column:3\n");
    for t in tarjetas {
        let a = limpiar_campo_tsv(&t.anverso);
        let r = limpiar_campo_tsv(&t.reverso);
        let tags = t.etiquetas.join(" ");
        out.push_str(&format!("{a}\t{r}\t{tags}\n"));
    }
    out
}

fn limpiar_campo_tsv(s: &str) -> String {
    s.replace('\t', "    ")
        .replace('\r', "")
        .replace('\n', "<br>")
}

/// Convierte tarjetas importadas en una nota Markdown limpia de Orbital.
pub fn tarjetas_importadas_a_markdown(titulo: &str, items: &[TarjetaImportada]) -> String {
    let mut out = format!("# {titulo}\n\n");
    for (idx, it) in items.iter().enumerate() {
        let tags_attr = if it.etiquetas.is_empty() {
            String::new()
        } else {
            format!(" tags=\"{}\"", it.etiquetas.join(","))
        };
        out.push_str(&format!(
            ":::flashcard id=imp-{:04}{tags_attr}\n{}\n---\n{}\n:::\n\n",
            idx + 1,
            it.anverso.trim(),
            it.reverso.trim()
        ));
    }
    out
}

/// Importa tarjetas desde un archivo **CSV** o **TSV** (autodetecta separador `\t`, `;` o `,`).
pub fn importar_csv_tsv(contenido: &str) -> Vec<TarjetaImportada> {
    let mut sep = '\t';
    for l in contenido.lines() {
        let t = l.trim();
        if t.is_empty() {
            continue;
        }
        if let Some(s) = t.strip_prefix("#separator:") {
            sep = match s.trim().to_ascii_lowercase().as_str() {
                "comma" | "," => ',',
                "semicolon" | ";" => ';',
                _ => '\t',
            };
            break;
        }
        if !t.starts_with('#') {
            if t.contains('\t') {
                sep = '\t';
            } else if t.contains(';') {
                sep = ';';
            } else {
                sep = ',';
            }
            break;
        }
    }

    let mut out = Vec::new();
    for raw in contenido.lines() {
        let t = raw.trim();
        if t.is_empty() || t.starts_with('#') {
            continue;
        }
        let cols = parsear_fila_delimitada(raw, sep);
        if cols.len() < 2 {
            continue;
        }
        let anv = limpiar_html_anki(&cols[0]);
        let rev = limpiar_html_anki(&cols[1]);
        if anv.is_empty() || rev.is_empty() {
            continue;
        }
        let etiquetas = cols
            .get(2)
            .map(|c| {
                c.split(|ch: char| ch.is_whitespace() || ch == ',')
                    .map(|s| s.trim().trim_start_matches('#').to_lowercase())
                    .filter(|s| !s.is_empty())
                    .collect()
            })
            .unwrap_or_default();
        out.push(TarjetaImportada {
            anverso: anv,
            reverso: rev,
            etiquetas,
        });
    }
    out
}

fn parsear_fila_delimitada(linea: &str, sep: char) -> Vec<String> {
    let mut cols = Vec::new();
    let mut cur = String::new();
    let mut en_comillas = false;
    let mut chars = linea.chars().peekable();
    while let Some(c) = chars.next() {
        if en_comillas {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    cur.push('"');
                } else {
                    en_comillas = false;
                }
            } else {
                cur.push(c);
            }
        } else if c == '"' && cur.is_empty() {
            en_comillas = true;
        } else if c == sep {
            cols.push(std::mem::take(&mut cur));
        } else {
            cur.push(c);
        }
    }
    cols.push(cur);
    cols
}

/// Convierte HTML básico de campos de Anki (`<br>`, `<b>`, `<i>`, entidades) en Markdown limpio.
fn limpiar_html_anki(raw: &str) -> String {
    let mut s = raw
        .replace("<br>", "\n")
        .replace("<br/>", "\n")
        .replace("<br />", "\n")
        .replace("<BR>", "\n")
        .replace("</div>", "\n")
        .replace("</p>", "\n")
        .replace("<b>", "**")
        .replace("</b>", "**")
        .replace("<strong>", "**")
        .replace("</strong>", "**")
        .replace("<i>", "*")
        .replace("</i>", "*")
        .replace("<em>", "*")
        .replace("</em>", "*")
        .replace("&nbsp;", " ")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
        .replace("&quot;", "\"");
    // Quitar etiquetas HTML remanentes simples (`<div ...>`, `<span ...>`).
    let mut limpio = String::with_capacity(s.len());
    let mut en_tag = false;
    for ch in s.drain(..) {
        match ch {
            '<' => en_tag = true,
            '>' => en_tag = false,
            _ if !en_tag => limpio.push(ch),
            _ => {}
        }
    }
    limpio.trim().to_owned()
}

/// Importa tarjetas desde un archivo `.apkg` de Anki (ZIP con `collection.anki2` / `collection.anki21`).
pub fn importar_apkg_bytes(bytes: &[u8]) -> Result<Vec<TarjetaImportada>, String> {
    let reader = Cursor::new(bytes);
    let mut archive = zip::ZipArchive::new(reader)
        .map_err(|e| format!("El archivo no es un ZIP/.apkg válido: {e}"))?;

    let nombre_db = ["collection.anki21", "collection.anki2"]
        .into_iter()
        .find(|n| archive.by_name(n).is_ok())
        .ok_or_else(|| {
            "No se encontró collection.anki2 ni collection.anki21 dentro del .apkg (los .apkg v21b comprimidos con zstd se exportan desde Anki como «Paquete compatible con versiones antiguas» o TSV).".to_owned()
        })?;

    let mut db_bytes = Vec::new();
    archive
        .by_name(nombre_db)
        .map_err(|e| e.to_string())?
        .read_to_end(&mut db_bytes)
        .map_err(|e| format!("No se pudo leer la base de Anki: {e}"))?;

    leer_notas_sqlite_anki(&db_bytes)
}

// ── Lector mínimo en Rust puro de tablas B-tree SQLite3 (solo lectura, 0 deps) ──────────────

fn leer_varint(buf: &[u8], pos: &mut usize) -> Option<u64> {
    let mut val = 0u64;
    for i in 0..9 {
        let b = *buf.get(*pos)?;
        *pos += 1;
        if i == 8 {
            val = (val << 8) | u64::from(b);
            return Some(val);
        }
        val = (val << 7) | u64::from(b & 0x7f);
        if b & 0x80 == 0 {
            return Some(val);
        }
    }
    Some(val)
}

#[derive(Debug)]
enum ValorSqlite {
    Null,
    Int(i64),
    Text(String),
    Otro,
}

fn decodificar_registro(payload: &[u8]) -> Option<Vec<ValorSqlite>> {
    let mut pos = 0usize;
    let hdr_len = leer_varint(payload, &mut pos)? as usize;
    if hdr_len > payload.len() || hdr_len < pos {
        return None;
    }
    let mut tipos = Vec::new();
    while pos < hdr_len {
        tipos.push(leer_varint(payload, &mut pos)?);
    }
    let mut dpos = hdr_len;
    let mut vals = Vec::with_capacity(tipos.len());
    for st in tipos {
        match st {
            0 => vals.push(ValorSqlite::Null),
            1 => {
                let v = *payload.get(dpos)? as i8;
                dpos += 1;
                vals.push(ValorSqlite::Int(i64::from(v)));
            }
            2 => {
                let b: [u8; 2] = payload.get(dpos..dpos + 2)?.try_into().ok()?;
                dpos += 2;
                vals.push(ValorSqlite::Int(i64::from(i16::from_be_bytes(b))));
            }
            3 => {
                let s = payload.get(dpos..dpos + 3)?;
                dpos += 3;
                let sign = if s[0] & 0x80 != 0 { 0xff } else { 0x00 };
                let v = i32::from_be_bytes([sign, s[0], s[1], s[2]]);
                vals.push(ValorSqlite::Int(i64::from(v)));
            }
            4 => {
                let b: [u8; 4] = payload.get(dpos..dpos + 4)?.try_into().ok()?;
                dpos += 4;
                vals.push(ValorSqlite::Int(i64::from(i32::from_be_bytes(b))));
            }
            5 => {
                let s = payload.get(dpos..dpos + 6)?;
                dpos += 6;
                let sign = if s[0] & 0x80 != 0 { 0xff } else { 0x00 };
                let v = i64::from_be_bytes([sign, sign, s[0], s[1], s[2], s[3], s[4], s[5]]);
                vals.push(ValorSqlite::Int(v));
            }
            6 => {
                let b: [u8; 8] = payload.get(dpos..dpos + 8)?.try_into().ok()?;
                dpos += 8;
                vals.push(ValorSqlite::Int(i64::from_be_bytes(b)));
            }
            7 => {
                dpos += 8;
                vals.push(ValorSqlite::Otro);
            }
            8 => vals.push(ValorSqlite::Int(0)),
            9 => vals.push(ValorSqlite::Int(1)),
            n if n >= 12 && n % 2 == 0 => {
                let len = ((n - 12) / 2) as usize;
                dpos = dpos.saturating_add(len);
                vals.push(ValorSqlite::Otro);
            }
            n if n >= 13 && n % 2 == 1 => {
                let len = ((n - 13) / 2) as usize;
                let fin = dpos.saturating_add(len).min(payload.len());
                let txt = String::from_utf8_lossy(&payload[dpos..fin]).into_owned();
                dpos = fin;
                vals.push(ValorSqlite::Text(txt));
            }
            _ => vals.push(ValorSqlite::Otro),
        }
    }
    Some(vals)
}

fn leer_pagina(db: &[u8], page_size: usize, page_num: u32) -> Option<&[u8]> {
    if page_num == 0 {
        return None;
    }
    let ini = (page_num as usize - 1).checked_mul(page_size)?;
    let fin = ini.checked_add(page_size)?;
    db.get(ini..fin)
}

/// Recorre un árbol B-tree de tabla SQLite3 (hojas `0x0d` e internos `0x05`) y recoge registros.
fn recorrer_tabla_sqlite(
    db: &[u8],
    page_size: usize,
    page_num: u32,
    salida: &mut Vec<Vec<ValorSqlite>>,
    profundidad: u8,
) {
    if profundidad > 16 {
        return;
    }
    let Some(page) = leer_pagina(db, page_size, page_num) else {
        return;
    };
    let hdr_off = if page_num == 1 { 100 } else { 0 };
    let Some(&tipo) = page.get(hdr_off) else {
        return;
    };
    let n_celdas = page
        .get(hdr_off + 3..hdr_off + 5)
        .map(|b| u16::from_be_bytes([b[0], b[1]]) as usize)
        .unwrap_or(0);

    match tipo {
        0x0d => {
            // Hoja de tabla.
            let ptrs_ini = hdr_off + 8;
            for k in 0..n_celdas {
                let Some(pb) = page.get(ptrs_ini + k * 2..ptrs_ini + k * 2 + 2) else {
                    break;
                };
                let mut cpos = u16::from_be_bytes([pb[0], pb[1]]) as usize;
                let Some(payload_len) = leer_varint(page, &mut cpos) else {
                    continue;
                };
                let Some(_rowid) = leer_varint(page, &mut cpos) else {
                    continue;
                };
                let plen = payload_len as usize;
                // Si el registro cabe íntegro en la página (caso habitual en notas de Anki),
                // lo decodificamos directo; si tiene overflow, decodificamos el tramo local.
                let usable = page_size;
                let max_local = usable.saturating_sub(35);
                let local_len = if plen <= max_local {
                    plen
                } else {
                    let min_local = ((usable.saturating_sub(12)) * 32 / 255).saturating_sub(23);
                    let k_val = min_local + ((plen - min_local) % usable.saturating_sub(4));
                    if k_val <= max_local { k_val } else { min_local }
                };
                let mut payload = Vec::with_capacity(plen.min(65_536));
                let fin_local = cpos.saturating_add(local_len).min(page.len());
                payload.extend_from_slice(&page[cpos..fin_local]);
                if plen > local_len && fin_local + 4 <= page.len() {
                    let mut next_ov = u32::from_be_bytes([
                        page[fin_local],
                        page[fin_local + 1],
                        page[fin_local + 2],
                        page[fin_local + 3],
                    ]);
                    let mut pasos = 0;
                    while next_ov != 0 && payload.len() < plen && pasos < 32 {
                        let Some(ov_page) = leer_pagina(db, page_size, next_ov) else {
                            break;
                        };
                        next_ov =
                            u32::from_be_bytes([ov_page[0], ov_page[1], ov_page[2], ov_page[3]]);
                        let falta = plen - payload.len();
                        let tomar = falta.min(ov_page.len().saturating_sub(4));
                        payload.extend_from_slice(&ov_page[4..4 + tomar]);
                        pasos += 1;
                    }
                }
                if let Some(reg) = decodificar_registro(&payload) {
                    salida.push(reg);
                }
            }
        }
        0x05 => {
            // Página interior de tabla.
            let ptrs_ini = hdr_off + 12;
            for k in 0..n_celdas {
                let Some(pb) = page.get(ptrs_ini + k * 2..ptrs_ini + k * 2 + 2) else {
                    break;
                };
                let cpos = u16::from_be_bytes([pb[0], pb[1]]) as usize;
                if let Some(child_b) = page.get(cpos..cpos + 4) {
                    let child =
                        u32::from_be_bytes([child_b[0], child_b[1], child_b[2], child_b[3]]);
                    recorrer_tabla_sqlite(db, page_size, child, salida, profundidad + 1);
                }
            }
            if let Some(rb) = page.get(hdr_off + 8..hdr_off + 12) {
                let right = u32::from_be_bytes([rb[0], rb[1], rb[2], rb[3]]);
                recorrer_tabla_sqlite(db, page_size, right, salida, profundidad + 1);
            }
        }
        _ => {}
    }
}

/// Lee la tabla `notes` de una base SQLite3 de Anki (`collection.anki2` / `collection.anki21`).
pub fn leer_notas_sqlite_anki(db: &[u8]) -> Result<Vec<TarjetaImportada>, String> {
    if db.len() < 100 || &db[..16] != b"SQLite format 3\0" {
        return Err("La base dentro del .apkg no tiene cabecera SQLite3 válida.".into());
    }
    let raw_ps = u16::from_be_bytes([db[16], db[17]]) as usize;
    let page_size = if raw_ps == 1 { 65_536 } else { raw_ps };
    if page_size < 512 {
        return Err("Tamaño de página SQLite3 inválido.".into());
    }

    // Buscar el `rootpage` de la tabla `notes` en `sqlite_master` (página 1).
    let mut master_rows = Vec::new();
    recorrer_tabla_sqlite(db, page_size, 1, &mut master_rows, 0);
    let mut root_notes: Option<u32> = None;
    for row in master_rows {
        // sqlite_master: [type, name, tbl_name, rootpage, sql]
        if let (
            Some(ValorSqlite::Text(tipo)),
            Some(ValorSqlite::Text(nombre)),
            Some(ValorSqlite::Int(rp)),
        ) = (row.first(), row.get(1), row.get(3))
            && tipo == "table"
            && nombre == "notes"
            && *rp > 0
        {
            root_notes = Some(*rp as u32);
            break;
        }
    }
    let root_page = root_notes
        .ok_or_else(|| "No se encontró la tabla `notes` en la base de Anki.".to_owned())?;

    let mut note_rows = Vec::new();
    recorrer_tabla_sqlite(db, page_size, root_page, &mut note_rows, 0);

    let mut out = Vec::new();
    for row in note_rows {
        // En Anki `notes`: col 5 = `tags`, col 6 = `flds` (separados por `\x1f`).
        // También aceptamos tablas simplificadas donde haya algún campo con `\x1f`.
        let flds = match row.get(6) {
            Some(ValorSqlite::Text(s)) if s.contains('\x1f') => Some(s.as_str()),
            _ => row.iter().find_map(|v| match v {
                ValorSqlite::Text(s) if s.contains('\x1f') => Some(s.as_str()),
                _ => None,
            }),
        };
        let Some(flds) = flds else { continue };
        let partes: Vec<&str> = flds.split('\x1f').collect();
        if partes.len() < 2 {
            continue;
        }
        let anv = limpiar_html_anki(partes[0]);
        let rev = limpiar_html_anki(partes[1]);
        if anv.is_empty() || rev.is_empty() {
            continue;
        }
        let etiquetas = match row.get(5) {
            Some(ValorSqlite::Text(ts)) => ts
                .split_whitespace()
                .map(|s| s.trim().trim_start_matches('#').to_lowercase())
                .filter(|s| !s.is_empty())
                .collect(),
            _ => Vec::new(),
        };
        out.push(TarjetaImportada {
            anverso: anv,
            reverso: rev,
            etiquetas,
        });
    }
    Ok(out)
}

/// Formatea un bloque Markdown para pegar/anexar en el *Diario de hoy*.
pub fn formatear_resumen_diario(stats: &EstadisticasEstudio, sanguijuelas: &[String]) -> String {
    let mut out = String::from("\n> [!summary] Repaso de Flashcards\n");
    out.push_str(&format!(
        "> - **Repasos hoy**: {} · **Racha**: {} día(s)\n",
        stats.repasos_hoy, stats.racha_actual
    ));
    out.push_str(&format!(
        "> - **Retención real**: {:.1} % · **Maduras**: {} / {}\n",
        stats.tasa_retencion_pct, stats.distribucion.maduras, stats.total_tarjetas
    ));
    if !sanguijuelas.is_empty() {
        out.push_str(&format!(
            "> - **Sanguijuelas a reformular**: {}\n",
            sanguijuelas
                .iter()
                .take(5)
                .cloned()
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    out
}
