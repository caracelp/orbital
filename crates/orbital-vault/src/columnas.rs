//! Columnas en notas (077, compatible con *Obsidian Columns*).
//!
//! Soporta las tres sintaxis del plugin sin JavaScript:
//! 1. **Callouts**: `> [!col]` + `>> [!col-md]` / `>> [!col-md-2.5]` (anidable).
//! 2. **Codeblocks**: ` ````col ` + ` ```col-md ` con cabecera opcional arriba de `===`
//!    (`flexGrow`, `textAlign`, `height`, `border*`) y filas múltiples separadas por `===`.
//! 3. **Listas**: `- !!!col` con pesos numéricos por columna.

use crate::render::{Block, BlockKind, CalloutKind, Inline, ListItem, plain_text, render_markdown};

/// Alineación horizontal del texto dentro de una columna o grupo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AlineacionColumna {
    Inicio,
    Centro,
    Fin,
    Justificado,
}

/// Altura máxima de una columna o fila.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AlturaColumna {
    /// Altura fija en píxeles (ej. `200px`).
    Px(u16),
    /// Igual a la columna más corta del grupo (`height=shortest`).
    MasCorta,
}

/// Borde opcional de un grupo o columna (`borderColor`, `borderStyle`, `borderWidth`, etc.).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BordeColumna {
    pub color: Option<String>,
    pub estilo: Option<String>,
    pub ancho_px: Option<u16>,
    pub radio_px: Option<u16>,
    pub relleno_px: Option<u16>,
}

/// Opciones de un bloque `col` o `col-md`.
#[derive(Clone, Debug, PartialEq)]
pub struct OpcionesColumna {
    pub flex_grow: f32,
    pub altura: Option<AlturaColumna>,
    pub alineacion: Option<AlineacionColumna>,
    pub borde: Option<BordeColumna>,
}

impl Default for OpcionesColumna {
    fn default() -> Self {
        Self {
            flex_grow: 1.0,
            altura: None,
            alineacion: None,
            borde: None,
        }
    }
}

/// Una columna individual dentro de una fila.
#[derive(Clone, Debug, PartialEq)]
pub struct Columna {
    pub opciones: OpcionesColumna,
    pub bloques: Vec<Block>,
}

/// Grupo de columnas (con una o más filas).
#[derive(Clone, Debug, PartialEq)]
pub struct GrupoColumnas {
    pub opciones: OpcionesColumna,
    pub filas: Vec<Vec<Columna>>,
}

/// Reconoce un callout `> [!col]` y convierte sus hijos (incluidos `>> [!col-md]` y
/// `>> [!col-md-2.5]`) en un [`GrupoColumnas`].
pub fn desde_callout(kind: &CalloutKind, body: &[Block]) -> Option<GrupoColumnas> {
    let CalloutKind::Otro(nombre) = kind else {
        return None;
    };
    if !nombre.eq_ignore_ascii_case("col") {
        return None;
    }
    let mut cols = Vec::new();
    for b in body {
        if let BlockKind::Callout {
            kind: CalloutKind::Otro(sub),
            body: sub_body,
            ..
        } = &b.kind
            && let Some(peso) = parsear_peso_col_md(sub)
        {
            cols.push(Columna {
                opciones: OpcionesColumna {
                    flex_grow: peso,
                    ..Default::default()
                },
                bloques: sub_body.clone(),
            });
            continue;
        }
        cols.push(Columna {
            opciones: OpcionesColumna::default(),
            bloques: vec![b.clone()],
        });
    }
    if cols.is_empty() {
        return None;
    }
    Some(GrupoColumnas {
        opciones: OpcionesColumna::default(),
        filas: vec![cols],
    })
}

/// Reconoce una lista `- !!!col` y la convierte en un [`GrupoColumnas`].
pub fn desde_lista(items: &[ListItem]) -> Option<GrupoColumnas> {
    let primero = items.first()?;
    let texto_raiz = primero.blocks.first().and_then(|b| match &b.kind {
        BlockKind::Paragraph(inls) => Some(plain_text(inls)),
        _ => None,
    })?;
    if texto_raiz.trim() != "!!!col" {
        return None;
    }
    let mut cols = Vec::new();
    for sub in &primero.blocks[1..] {
        if let BlockKind::List {
            items: sub_items, ..
        } = &sub.kind
        {
            for col_item in sub_items {
                let mut peso = 1.0f32;
                let mut bloques = Vec::new();
                for (idx, b) in col_item.blocks.iter().enumerate() {
                    if idx == 0
                        && let BlockKind::Paragraph(inls) = &b.kind
                        && let Ok(p) = plain_text(inls).trim().parse::<f32>()
                        && p > 0.0
                    {
                        peso = p.clamp(0.2, 12.0);
                        continue;
                    }
                    bloques.push(b.clone());
                }
                if !bloques.is_empty() {
                    cols.push(Columna {
                        opciones: OpcionesColumna {
                            flex_grow: peso,
                            ..Default::default()
                        },
                        bloques,
                    });
                }
            }
        }
    }
    if cols.is_empty() {
        return None;
    }
    Some(GrupoColumnas {
        opciones: OpcionesColumna::default(),
        filas: vec![cols],
    })
}

/// Parsea un bloque cercado ```` ```col ```` / ````` ````col ````` (con cabecera opcional arriba de
/// `===`, filas separadas por `===`, y subbloques `col-md` o Markdown libre).
pub fn desde_codeblock(raw: &str) -> Option<GrupoColumnas> {
    let secciones = dividir_secciones_top(raw);
    if secciones.is_empty() {
        return None;
    }
    let (opciones_grupo, filas_raw) =
        if secciones.len() > 1 && parece_cabecera_opciones(&secciones[0]) {
            (parsear_opciones(&secciones[0]), &secciones[1..])
        } else if secciones.len() > 1 && secciones[0].trim().is_empty() {
            (OpcionesColumna::default(), &secciones[1..])
        } else {
            (OpcionesColumna::default(), &secciones[..])
        };

    let mut filas = Vec::new();
    for fila_txt in filas_raw {
        let cols = parsear_fila_codeblock(fila_txt, &opciones_grupo);
        if !cols.is_empty() {
            filas.push(cols);
        }
    }
    if filas.is_empty() {
        return None;
    }
    Some(GrupoColumnas {
        opciones: opciones_grupo,
        filas,
    })
}

/// Exporta un [`GrupoColumnas`] a HTML autónomo usando Flexbox responsivo.
pub fn columnas_a_html(g: &GrupoColumnas) -> String {
    let estilo_grupo = estilo_contenedor_html(&g.opciones, false);
    let mut out = format!("<div class=\"orbital-columnas\"{estilo_grupo}>");
    for fila in &g.filas {
        out.push_str("<div class=\"orbital-columnas-fila\">");
        for col in fila {
            let mut opts = col.opciones.clone();
            if opts.alineacion.is_none() {
                opts.alineacion = g.opciones.alineacion;
            }
            if opts.altura.is_none() {
                opts.altura = g.opciones.altura;
            }
            let st = estilo_contenedor_html(&opts, true);
            out.push_str(&format!("<div class=\"orbital-columna\"{st}>"));
            bloques_a_html(&mut out, &col.bloques);
            out.push_str("</div>");
        }
        out.push_str("</div>");
    }
    out.push_str("</div>");
    out
}

/// Si un bloque Markdown crudo es un callout `> [!col]`, devuelve su HTML Flexbox.
pub fn exportar_callout_col_si_aplica(raw_blockquote: &str) -> Option<String> {
    let doc = render_markdown(raw_blockquote);
    let Block {
        kind: BlockKind::Callout { kind, body, .. },
        ..
    } = doc.blocks.first()?
    else {
        return None;
    };
    let g = desde_callout(kind, body)?;
    Some(columnas_a_html(&g))
}

// ---------------------------------------------------------------------------
// Helpers de parsing y render HTML
// ---------------------------------------------------------------------------

fn parsear_peso_col_md(nombre: &str) -> Option<f32> {
    let lower = nombre.to_ascii_lowercase();
    if lower == "col-md" {
        return Some(1.0);
    }
    let suf = lower.strip_prefix("col-md-")?;
    let p: f32 = suf.parse().ok()?;
    (p > 0.0).then_some(p.clamp(0.2, 12.0))
}

/// Divide `raw` por líneas `===` que NO estén dentro de un bloque cercado de código anidado.
fn dividir_secciones_top(raw: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut actual = String::new();
    let mut cerca_abierta: Option<(u8, usize)> = None;
    for linea in raw.lines() {
        let trim = linea.trim();
        if let Some((ch, n)) = cerca_abierta {
            let count = trim.bytes().take_while(|&b| b == ch).count();
            if count >= n && trim[count..].trim().is_empty() {
                cerca_abierta = None;
            }
            actual.push_str(linea);
            actual.push('\n');
            continue;
        }
        if trim == "===" {
            out.push(std::mem::take(&mut actual));
            continue;
        }
        if let Some(&b) = trim.as_bytes().first()
            && (b == b'`' || b == b'~')
        {
            let count = trim.bytes().take_while(|&c| c == b).count();
            if count >= 3 {
                cerca_abierta = Some((b, count));
            }
        }
        actual.push_str(linea);
        actual.push('\n');
    }
    if !actual.trim().is_empty() || out.is_empty() {
        out.push(actual);
    }
    out
}

fn parece_cabecera_opciones(sec: &str) -> bool {
    let lineas: Vec<&str> = sec
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    if lineas.is_empty() {
        return false;
    }
    lineas.iter().all(|l| {
        let Some((k, _)) = l.split_once('=') else {
            return false;
        };
        let kl = k.trim().to_ascii_lowercase();
        matches!(
            kl.as_str(),
            "height"
                | "textalign"
                | "flexgrow"
                | "bordercolor"
                | "borderstyle"
                | "borderwidth"
                | "borderradius"
                | "borderpadding"
        )
    })
}

fn parsear_opciones(sec: &str) -> OpcionesColumna {
    let mut opts = OpcionesColumna::default();
    let mut borde = BordeColumna::default();
    let mut tiene_borde = false;

    for linea in sec.lines() {
        let Some((k, v)) = linea.split_once('=') else {
            continue;
        };
        let kl = k.trim().to_ascii_lowercase();
        let val = v.trim();
        match kl.as_str() {
            "flexgrow" => {
                if let Ok(p) = val.parse::<f32>()
                    && p > 0.0
                {
                    opts.flex_grow = p.clamp(0.2, 12.0);
                }
            }
            "height" => {
                if val.eq_ignore_ascii_case("shortest") {
                    opts.altura = Some(AlturaColumna::MasCorta);
                } else if let Some(px) = parsear_px(val) {
                    opts.altura = Some(AlturaColumna::Px(px));
                }
            }
            "textalign" => {
                opts.alineacion = match val.to_ascii_lowercase().as_str() {
                    "center" => Some(AlineacionColumna::Centro),
                    "end" | "right" => Some(AlineacionColumna::Fin),
                    "justify" => Some(AlineacionColumna::Justificado),
                    "start" | "left" => Some(AlineacionColumna::Inicio),
                    _ => None,
                };
            }
            "bordercolor" => {
                tiene_borde = true;
                borde.color = Some(val.to_owned());
            }
            "borderstyle" => {
                tiene_borde = true;
                borde.estilo = Some(val.to_owned());
            }
            "borderwidth" => {
                tiene_borde = true;
                borde.ancho_px = parsear_px(val);
            }
            "borderradius" => {
                tiene_borde = true;
                borde.radio_px = parsear_px(val);
            }
            "borderpadding" => {
                tiene_borde = true;
                borde.relleno_px = parsear_px(val);
            }
            _ => {}
        }
    }
    if tiene_borde {
        opts.borde = Some(borde);
    }
    opts
}

fn parsear_px(val: &str) -> Option<u16> {
    let s = val.trim().to_ascii_lowercase();
    let num = s
        .strip_suffix("px")
        .or_else(|| s.strip_suffix("em"))
        .unwrap_or(&s)
        .trim();
    let f: f32 = num.parse().ok()?;
    let px = if s.ends_with("em") { f * 16.0 } else { f };
    (px >= 0.0).then_some(px.round().clamp(0.0, 2000.0) as u16)
}

fn parsear_fila_codeblock(fila_txt: &str, defaults: &OpcionesColumna) -> Vec<Columna> {
    let doc = render_markdown(fila_txt);
    let mut cols = Vec::new();
    for b in doc.blocks {
        match &b.kind {
            BlockKind::Code { lang, text } if lang.eq_ignore_ascii_case("col-md") => {
                let secs = dividir_secciones_top(text);
                let (mut opts, md_body) = if secs.len() > 1 && parece_cabecera_opciones(&secs[0]) {
                    (parsear_opciones(&secs[0]), secs[1..].join("===\n"))
                } else {
                    (OpcionesColumna::default(), text.clone())
                };
                if opts.alineacion.is_none() {
                    opts.alineacion = defaults.alineacion;
                }
                let sub = render_markdown(&md_body);
                cols.push(Columna {
                    opciones: opts,
                    bloques: sub.blocks,
                });
            }
            BlockKind::Code { lang, .. } if lang.eq_ignore_ascii_case("col") => {
                // Grupo `col` anidado directo como una columna propia.
                cols.push(Columna {
                    opciones: OpcionesColumna {
                        alineacion: defaults.alineacion,
                        ..Default::default()
                    },
                    bloques: vec![b],
                });
            }
            _ => {
                cols.push(Columna {
                    opciones: OpcionesColumna {
                        alineacion: defaults.alineacion,
                        ..Default::default()
                    },
                    bloques: vec![b],
                });
            }
        }
    }
    cols
}

fn estilo_contenedor_html(opts: &OpcionesColumna, es_col: bool) -> String {
    let mut css = String::new();
    if es_col {
        css.push_str(&format!("flex:{} 1 180px;", opts.flex_grow));
    }
    if let Some(a) = opts.alineacion {
        let v = match a {
            AlineacionColumna::Inicio => "left",
            AlineacionColumna::Centro => "center",
            AlineacionColumna::Fin => "right",
            AlineacionColumna::Justificado => "justify",
        };
        css.push_str(&format!("text-align:{v};"));
    }
    if let Some(AlturaColumna::Px(px)) = opts.altura {
        css.push_str(&format!("max-height:{px}px;overflow-y:auto;"));
    }
    if let Some(b) = &opts.borde {
        let w = b.ancho_px.unwrap_or(1);
        let st = b.estilo.as_deref().unwrap_or("solid");
        let col = b.color.as_deref().unwrap_or("currentColor");
        css.push_str(&format!("border:{w}px {} {};", esc_css(st), esc_css(col)));
        if let Some(r) = b.radio_px {
            css.push_str(&format!("border-radius:{r}px;"));
        }
        let pad = b.relleno_px.unwrap_or(8);
        css.push_str(&format!("padding:{pad}px;"));
    }
    if css.is_empty() {
        String::new()
    } else {
        format!(" style=\"{css}\"")
    }
}

fn bloques_a_html(out: &mut String, bloques: &[Block]) {
    for b in bloques {
        match &b.kind {
            BlockKind::Heading { level, inlines } => {
                let l = (*level).clamp(1, 6);
                out.push_str(&format!("<h{l}>"));
                inlines_a_html(out, inlines);
                out.push_str(&format!("</h{l}>"));
            }
            BlockKind::Paragraph(inls) => {
                out.push_str("<p>");
                inlines_a_html(out, inls);
                out.push_str("</p>");
            }
            BlockKind::List { start, items } => {
                if let Some(g) = desde_lista(items) {
                    out.push_str(&columnas_a_html(&g));
                    continue;
                }
                let tag = if start.is_some() { "ol" } else { "ul" };
                out.push_str(&format!("<{tag}>"));
                for it in items {
                    out.push_str("<li>");
                    bloques_a_html(out, &it.blocks);
                    out.push_str("</li>");
                }
                out.push_str(&format!("</{tag}>"));
            }
            BlockKind::Callout {
                kind, title, body, ..
            } => {
                if let Some(g) = desde_callout(kind, body) {
                    out.push_str(&columnas_a_html(&g));
                } else {
                    out.push_str(&format!("<blockquote><strong>{}</strong>", esc_html(title)));
                    bloques_a_html(out, body);
                    out.push_str("</blockquote>");
                }
            }
            BlockKind::Quote(body) => {
                out.push_str("<blockquote>");
                bloques_a_html(out, body);
                out.push_str("</blockquote>");
            }
            BlockKind::Code { lang, text } => {
                if lang.eq_ignore_ascii_case("col")
                    && let Some(g) = desde_codeblock(text)
                {
                    out.push_str(&columnas_a_html(&g));
                    continue;
                }
                out.push_str("<pre><code>");
                out.push_str(&esc_html(text));
                out.push_str("</code></pre>");
            }
            BlockKind::Rule => out.push_str("<hr>"),
            _ => {}
        }
    }
}

fn inlines_a_html(out: &mut String, inlines: &[Inline]) {
    for inl in inlines {
        match inl {
            Inline::Text(t) => out.push_str(&esc_html(t)),
            Inline::Code(c) => {
                out.push_str("<code>");
                out.push_str(&esc_html(c));
                out.push_str("</code>");
            }
            Inline::Strong(c) => {
                out.push_str("<strong>");
                inlines_a_html(out, c);
                out.push_str("</strong>");
            }
            Inline::Emph(c) => {
                out.push_str("<em>");
                inlines_a_html(out, c);
                out.push_str("</em>");
            }
            Inline::Strike(c) => {
                out.push_str("<del>");
                inlines_a_html(out, c);
                out.push_str("</del>");
            }
            Inline::Link { url, children } => {
                out.push_str(&format!("<a href=\"{}\">", esc_html(url)));
                inlines_a_html(out, children);
                out.push_str("</a>");
            }
            Inline::SoftBreak | Inline::HardBreak => out.push_str("<br>"),
            _ => {}
        }
    }
}

fn esc_css(s: &str) -> String {
    s.chars()
        .filter(|c| !matches!(c, '"' | '\'' | ';' | '<' | '>'))
        .collect()
}

fn esc_html(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parsea_columnas_por_callout_codeblock_y_lista() {
        // 1. Callout con proporción col-md-2.5
        let md_call =
            "> [!col]\n> Columna 1\n>\n>> [!col-md-2.5]\n>> Columna 2\n>>\n>> Más texto\n";
        let doc = render_markdown(md_call);
        let BlockKind::Callout { kind, body, .. } = &doc.blocks[0].kind else {
            panic!("esperaba callout");
        };
        let g = desde_callout(kind, body).expect("grupo columnas");
        assert_eq!(g.filas.len(), 1);
        assert_eq!(g.filas[0].len(), 2);
        assert!((g.filas[0][1].opciones.flex_grow - 2.5).abs() < 0.01);

        // 2. Codeblock con opciones, bordes y dos filas
        let raw_cb = "borderColor=#ff8cc6\nborderPadding=10\n===\n```col-md\nflexGrow=1\n===\nA\n```\n```col-md\nflexGrow=2\n===\nB\n```\n===\n```col-md\nFila 2\n```\n";
        let g2 = desde_codeblock(raw_cb).expect("codeblock col");
        assert_eq!(g2.filas.len(), 2);
        assert_eq!(g2.filas[0].len(), 2);
        assert_eq!(g2.filas[1].len(), 1);
        assert_eq!(
            g2.opciones.borde.as_ref().and_then(|b| b.color.as_deref()),
            Some("#ff8cc6")
        );

        let html = columnas_a_html(&g2);
        assert!(html.contains("orbital-columnas"));
        assert!(html.contains("flex:2 1 180px;"));

        // 3. Lista `- !!!col`
        let md_list = "- !!!col\n  - 1\n    - Izquierda\n  - 2\n    - Derecha\n";
        let doc_l = render_markdown(md_list);
        let BlockKind::List { items, .. } = &doc_l.blocks[0].kind else {
            panic!("esperaba lista");
        };
        let g3 = desde_lista(items).expect("lista columnas");
        assert_eq!(g3.filas[0].len(), 2);
        assert!((g3.filas[0][1].opciones.flex_grow - 2.0).abs() < 0.01);
    }
}
