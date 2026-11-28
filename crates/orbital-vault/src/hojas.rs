//! Tablas extendidas y bloques `sheet` (076, sobre 064-tablas-avanzadas).
//!
//! Inspirado en *Obsidian Sheets / Advanced Table XT*:
//! - Combinación de celdas: `<` fusiona con la izquierda (`colspan`), `^` fusiona hacia arriba
//!   (`rowspan`), apilándose incluso en bloques rectangulares.
//! - Cabeceras verticales: una columna compuesta por guiones (`-`, `---`) marca las columnas a su
//!   izquierda como encabezados verticales y se oculta como separador.
//! - Estilos inline (`texto ~ { color: "#ff8cc6", text-align: "right" }`) y bloques ` ```sheet `
//!   con mapa de `classes` arriba de `---`, estilos de tabla (`--- ~ { ... }`), de columna (en el
//!   separador horizontal) y de fila (en el separador vertical).

use std::collections::HashMap;

use crate::render::{Align, Inline, plain_text};
use crate::tablas::dividir_celdas;

/// Estilo visual de una celda, fila, columna o tabla completa.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EstiloCelda {
    pub color: Option<String>,
    pub fondo: Option<String>,
    pub alineacion: Option<Align>,
    pub negrita: bool,
    pub cursiva: bool,
    pub extra: Vec<(String, String)>,
}

impl EstiloCelda {
    pub fn esta_vacio(&self) -> bool {
        self.color.is_none()
            && self.fondo.is_none()
            && self.alineacion.is_none()
            && !self.negrita
            && !self.cursiva
            && self.extra.is_empty()
    }

    /// Superpone las propiedades definidas en `otro` encima de `self`.
    pub fn mezclar(&mut self, otro: &Self) {
        if let Some(c) = &otro.color {
            self.color = Some(c.clone());
        }
        if let Some(bg) = &otro.fondo {
            self.fondo = Some(bg.clone());
        }
        if let Some(a) = otro.alineacion {
            self.alineacion = Some(a);
        }
        if otro.negrita {
            self.negrita = true;
        }
        if otro.cursiva {
            self.cursiva = true;
        }
        for (k, v) in &otro.extra {
            if let Some(slot) = self.extra.iter_mut().find(|(ek, _)| ek == k) {
                slot.1 = v.clone();
            } else {
                self.extra.push((k.clone(), v.clone()));
            }
        }
    }

    /// Convierte el estilo a una cadena CSS inline segura para HTML.
    pub fn a_css_inline(&self) -> String {
        let mut s = String::new();
        if let Some(c) = &self.color {
            s.push_str(&format!("color:{};", esc_css(c)));
        }
        if let Some(bg) = &self.fondo {
            s.push_str(&format!("background-color:{};", esc_css(bg)));
        }
        if let Some(a) = self.alineacion {
            let v = match a {
                Align::None | Align::Left => "left",
                Align::Center => "center",
                Align::Right => "right",
            };
            s.push_str(&format!("text-align:{v};"));
        }
        if self.negrita {
            s.push_str("font-weight:700;");
        }
        if self.cursiva {
            s.push_str("font-style:italic;");
        }
        for (k, v) in &self.extra {
            s.push_str(&format!("{}:{};", esc_css(k), esc_css(v)));
        }
        s
    }
}

/// Celda resuelta lista para dibujar en grilla GTK4 o exportar a HTML.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CeldaExtendida {
    pub fila: usize,
    pub col: usize,
    pub colspan: usize,
    pub rowspan: usize,
    pub texto: String,
    pub es_cabecera: bool,
    pub alineacion: Align,
    pub estilo: EstiloCelda,
}

/// Tabla extendida con celdas fusionadas, cabeceras verticales y estilos.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TablaExtendida {
    pub num_filas: usize,
    pub num_cols: usize,
    pub celdas: Vec<CeldaExtendida>,
    pub estilo_tabla: EstiloCelda,
}

/// Detecta si una tabla GFM estándar usa extensiones (`<`, `^`, cabecera vertical `-` o estilos
/// inline `~ { ... }`). Si es una tabla común, devuelve `None` para usar el render rápido de texto.
pub fn desde_tabla_md(
    align: &[Align],
    header: &[Vec<Inline>],
    rows: &[Vec<Vec<Inline>>],
) -> Option<TablaExtendida> {
    let mut matriz: Vec<Vec<String>> = Vec::with_capacity(rows.len() + 1);
    let head: Vec<String> = header.iter().map(|c| plain_text(c)).collect();
    let cols = head.len().max(rows.iter().map(Vec::len).max().unwrap_or(0));
    if cols == 0 {
        return None;
    }
    let normalizar = |mut v: Vec<String>| {
        v.resize(cols, String::new());
        v
    };
    matriz.push(normalizar(head));
    for r in rows {
        matriz.push(normalizar(r.iter().map(|c| plain_text(c)).collect()));
    }

    let tiene_ext = tiene_sintaxis_extendida(&matriz);
    if !tiene_ext {
        return None;
    }
    let alineaciones: Vec<Align> = (0..cols)
        .map(|i| align.get(i).copied().unwrap_or(Align::Left))
        .collect();
    construir_tabla_extendida(
        &matriz,
        &alineaciones,
        &vec![EstiloCelda::default(); cols],
        &HashMap::new(),
        EstiloCelda::default(),
    )
}

/// Parsea un bloque cercado ```` ```sheet ```` (clases CSS opcionales + `---` + tabla Markdown).
pub fn parsear_bloque_sheet(raw: &str) -> Option<TablaExtendida> {
    let mut clases: HashMap<String, EstiloCelda> = HashMap::new();
    let mut estilo_tabla = EstiloCelda::default();

    // Buscar separador `---` (opcionalmente seguido de `~ { ... }` o `~ .clase`).
    let lineas: Vec<&str> = raw.lines().collect();
    let sep_idx = lineas.iter().position(|l| {
        let t = l.trim();
        t == "---" || t.starts_with("--- ") || t.starts_with("---~")
    });

    let tabla_lineas = if let Some(idx) = sep_idx {
        let meta_txt = lineas[..idx].join("\n");
        clases = parsear_clases_sheet(&meta_txt);
        let sep_linea = lineas[idx].trim();
        if let Some((_, sufijo)) = sep_linea.split_once('~') {
            estilo_tabla = parsear_sufijo_estilo(sufijo, &clases);
        }
        &lineas[idx + 1..]
    } else {
        &lineas[..]
    };

    let filas_raw: Vec<&str> = tabla_lineas
        .iter()
        .copied()
        .map(str::trim)
        .filter(|l| l.starts_with('|') || l.contains('|'))
        .collect();
    if filas_raw.len() < 2 {
        return None;
    }

    let head_cells = dividir_celdas(filas_raw[0]);
    let sep_cells = dividir_celdas(filas_raw[1]);
    let cols = head_cells.len().max(sep_cells.len());
    if cols == 0 {
        return None;
    }

    let mut alineaciones = vec![Align::Left; cols];
    let mut estilos_col = vec![EstiloCelda::default(); cols];
    let mut es_separador_horiz = true;
    for (c, celda) in sep_cells.iter().enumerate() {
        let (base, sufijo) = dividir_celda_estilo(celda);
        let Some(al) = parsear_alineacion_sep(base) else {
            es_separador_horiz = false;
            break;
        };
        alineaciones[c] = al;
        if let Some(s) = sufijo {
            estilos_col[c] = parsear_sufijo_estilo(s, &clases);
        }
    }

    let mut matriz: Vec<Vec<String>> = Vec::new();
    let norm = |mut v: Vec<String>| {
        v.resize(cols, String::new());
        v
    };
    matriz.push(norm(head_cells));
    let inicio_cuerpo = if es_separador_horiz { 2 } else { 1 };
    for linea in &filas_raw[inicio_cuerpo..] {
        matriz.push(norm(dividir_celdas(linea)));
    }

    construir_tabla_extendida(&matriz, &alineaciones, &estilos_col, &clases, estilo_tabla)
}

/// Si el texto Markdown de una tabla GFM usa extensiones (`<`, `^`, cabeceras verticales o
/// estilos `~`), la exporta como `<table class="orbital-sheet">` con `colspan`/`rowspan`.
pub fn exportar_tabla_md_si_extendida(raw: &str) -> Option<String> {
    let filas_raw: Vec<&str> = raw
        .lines()
        .map(str::trim)
        .filter(|l| l.starts_with('|') || l.contains('|'))
        .collect();
    if filas_raw.len() < 2 {
        return None;
    }
    let mut matriz: Vec<Vec<String>> = Vec::new();
    for (idx, linea) in filas_raw.iter().enumerate() {
        if idx == 1 {
            continue;
        }
        matriz.push(dividir_celdas(linea));
    }
    if !tiene_sintaxis_extendida(&matriz) {
        return None;
    }
    parsear_bloque_sheet(raw).map(|t| tabla_extendida_a_html(&t))
}

/// Exporta una [`TablaExtendida`] a HTML autónomo con `colspan`, `rowspan`, `<th>` y estilos.
pub fn tabla_extendida_a_html(t: &TablaExtendida) -> String {
    let mut filas: Vec<Vec<&CeldaExtendida>> = vec![Vec::new(); t.num_filas];
    for c in &t.celdas {
        if c.fila < t.num_filas {
            filas[c.fila].push(c);
        }
    }
    for f in &mut filas {
        f.sort_by_key(|c| c.col);
    }
    let st_tabla = t.estilo_tabla.a_css_inline();
    let attr_tabla = if st_tabla.is_empty() {
        String::new()
    } else {
        format!(" style=\"{st_tabla}\"")
    };
    let mut out = format!("<table class=\"orbital-sheet\"{attr_tabla}><tbody>");
    for fila in filas {
        out.push_str("<tr>");
        for c in fila {
            let tag = if c.es_cabecera { "th" } else { "td" };
            let mut attrs = String::new();
            if c.colspan > 1 {
                attrs.push_str(&format!(" colspan=\"{}\"", c.colspan));
            }
            if c.rowspan > 1 {
                attrs.push_str(&format!(" rowspan=\"{}\"", c.rowspan));
            }
            let mut est = c.estilo.clone();
            if est.alineacion.is_none() && c.alineacion != Align::Left {
                est.alineacion = Some(c.alineacion);
            }
            let css = est.a_css_inline();
            if !css.is_empty() {
                attrs.push_str(&format!(" style=\"{css}\""));
            }
            out.push_str(&format!("<{tag}{attrs}>{}</{tag}>", esc_html(&c.texto)));
        }
        out.push_str("</tr>");
    }
    out.push_str("</tbody></table>");
    out
}

// ---------------------------------------------------------------------------
// Construcción de grilla, fusión de celdas y parser de estilos
// ---------------------------------------------------------------------------

fn tiene_sintaxis_extendida(matriz: &[Vec<String>]) -> bool {
    let num_cols = matriz.first().map_or(0, Vec::len);
    for c in 0..num_cols {
        if es_columna_separadora_vertical(matriz, c) {
            return true;
        }
    }
    for fila in matriz {
        for celda in fila {
            let t = celda.trim();
            if t == "<" || t == "^" {
                return true;
            }
            if dividir_celda_estilo(celda).1.is_some() {
                return true;
            }
        }
    }
    false
}

fn es_celda_guiones(s: &str) -> bool {
    let (base, _) = dividir_celda_estilo(s);
    let t = base.trim();
    !t.is_empty() && t.bytes().all(|b| b == b'-')
}

fn es_columna_separadora_vertical(matriz: &[Vec<String>], col: usize) -> bool {
    !matriz.is_empty()
        && col > 0
        && matriz
            .iter()
            .all(|fila| fila.get(col).is_some_and(|s| es_celda_guiones(s)))
}

fn construir_tabla_extendida(
    matriz: &[Vec<String>],
    alineaciones_raw: &[Align],
    estilos_col_raw: &[EstiloCelda],
    clases: &HashMap<String, EstiloCelda>,
    estilo_tabla: EstiloCelda,
) -> Option<TablaExtendida> {
    let num_filas = matriz.len();
    let num_cols_raw = matriz.first().map_or(0, Vec::len);
    if num_filas == 0 || num_cols_raw == 0 {
        return None;
    }

    // 1. Identificar columnas separadoras verticales (`| - |`) y estilos de fila declarados en ellas.
    let sep_vert: Vec<bool> = (0..num_cols_raw)
        .map(|c| es_columna_separadora_vertical(matriz, c))
        .collect();
    let ultima_sep_vert = sep_vert.iter().rposition(|&b| b);
    let mut estilos_fila = vec![EstiloCelda::default(); num_filas];
    for (r, fila) in matriz.iter().enumerate() {
        for (c, &es_sep) in sep_vert.iter().enumerate() {
            if es_sep && let Some(suf) = dividir_celda_estilo(&fila[c]).1 {
                estilos_fila[r].mezclar(&parsear_sufijo_estilo(suf, clases));
            }
        }
    }

    // Mapear columnas visibles (omitiendo las columnas separadoras verticales).
    let mut cols_visibles: Vec<(usize, bool)> = Vec::new(); // (col_raw, es_cabecera_vertical)
    for (c, &es_sep) in sep_vert.iter().enumerate() {
        if !es_sep {
            let es_cab_v = ultima_sep_vert.is_some_and(|u| c < u);
            cols_visibles.push((c, es_cab_v));
        }
    }
    let num_cols = cols_visibles.len();
    if num_cols == 0 {
        return None;
    }

    // 2. Construir grilla base de celdas crudas.
    #[derive(Clone)]
    struct CeldaBase {
        texto: String,
        es_cabecera: bool,
        alineacion: Align,
        estilo: EstiloCelda,
        colspan: usize,
        rowspan: usize,
        absorbida: bool,
        marcador: Option<char>, // '<' o '^'
    }

    let mut grilla: Vec<Vec<CeldaBase>> = Vec::with_capacity(num_filas);
    for (r, fila) in matriz.iter().enumerate() {
        let mut row_vec = Vec::with_capacity(num_cols);
        for &(c_raw, es_cab_v) in &cols_visibles {
            let cruda = &fila[c_raw];
            let (base, sufijo) = dividir_celda_estilo(cruda);
            let t = base.trim();
            let marcador = match t {
                "<" => Some('<'),
                "^" => Some('^'),
                _ => None,
            };
            let mut est = estilo_tabla.clone();
            if let Some(ec) = estilos_col_raw.get(c_raw) {
                est.mezclar(ec);
            }
            est.mezclar(&estilos_fila[r]);
            if let Some(s) = sufijo {
                est.mezclar(&parsear_sufijo_estilo(s, clases));
            }
            let al = est
                .alineacion
                .unwrap_or_else(|| alineaciones_raw.get(c_raw).copied().unwrap_or(Align::Left));
            row_vec.push(CeldaBase {
                texto: if marcador.is_some() {
                    String::new()
                } else {
                    t.to_owned()
                },
                es_cabecera: r == 0 || es_cab_v,
                alineacion: al,
                estilo: est,
                colspan: 1,
                rowspan: 1,
                absorbida: false,
                marcador,
            });
        }
        grilla.push(row_vec);
    }

    // 3. Resolver fusiones `<` (izquierda) y `^` (arriba) soportando bloques rectangulares.
    // Guardar qué celda dueña `(r_owner, c_owner)` posee cada posición `(r, c)`.
    let mut dueno: Vec<Vec<(usize, usize)>> = (0..num_filas)
        .map(|r| (0..num_cols).map(|c| (r, c)).collect())
        .collect();

    for r in 0..num_filas {
        for c in 0..num_cols {
            match grilla[r][c].marcador {
                Some('<') if c > 0 => {
                    let (or, oc) = dueno[r][c - 1];
                    dueno[r][c] = (or, oc);
                    grilla[r][c].absorbida = true;
                    let nuevo_colspan = (c - oc + 1).max(grilla[or][oc].colspan);
                    grilla[or][oc].colspan = nuevo_colspan;
                }
                Some('^') if r > 0 => {
                    let (or, oc) = dueno[r - 1][c];
                    dueno[r][c] = (or, oc);
                    grilla[r][c].absorbida = true;
                    let nuevo_rowspan = (r - or + 1).max(grilla[or][oc].rowspan);
                    grilla[or][oc].rowspan = nuevo_rowspan;
                }
                _ => {}
            }
        }
    }

    let mut celdas = Vec::new();
    for (r, fila) in grilla.into_iter().enumerate() {
        for (c, celda) in fila.into_iter().enumerate() {
            if celda.absorbida {
                continue;
            }
            celdas.push(CeldaExtendida {
                fila: r,
                col: c,
                colspan: celda.colspan,
                rowspan: celda.rowspan,
                texto: celda.texto,
                es_cabecera: celda.es_cabecera,
                alineacion: celda.alineacion,
                estilo: celda.estilo,
            });
        }
    }

    Some(TablaExtendida {
        num_filas,
        num_cols,
        celdas,
        estilo_tabla,
    })
}

/// Divide `contenido ~ sufijo` respetando `~~tachado~~` (solo reconoce `~` simple seguido de
/// `.clase` o `{ ... }`).
fn dividir_celda_estilo(celda: &str) -> (&str, Option<&str>) {
    let bytes = celda.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'~' {
            let doble_antes = i > 0 && bytes[i - 1] == b'~';
            let doble_despues = i + 1 < bytes.len() && bytes[i + 1] == b'~';
            if !doble_antes && !doble_despues {
                let suf = celda[i + 1..].trim();
                if suf.starts_with('.') || suf.starts_with('{') {
                    return (celda[..i].trim(), Some(suf));
                }
            }
        }
        i += 1;
    }
    (celda.trim(), None)
}

fn parsear_alineacion_sep(s: &str) -> Option<Align> {
    let t = s.trim();
    let izq = t.starts_with(':');
    let der = t.ends_with(':');
    let centro = t.trim_start_matches(':').trim_end_matches(':');
    if centro.is_empty() || !centro.bytes().all(|b| b == b'-') {
        return None;
    }
    Some(match (izq, der) {
        (true, true) => Align::Center,
        (false, true) => Align::Right,
        _ => Align::Left,
    })
}

/// Parsea `~ .c1 .c2` o `~ { color: 'cyan', "text-align": "right" }`.
fn parsear_sufijo_estilo(sufijo: &str, clases: &HashMap<String, EstiloCelda>) -> EstiloCelda {
    let mut est = EstiloCelda::default();
    let t = sufijo.trim();
    if let Some(brace_pos) = t.find('{') {
        let antes = t[..brace_pos].trim();
        for tok in antes.split_whitespace() {
            if let Some(nombre) = tok.strip_prefix('.')
                && let Some(c) = clases.get(nombre)
            {
                est.mezclar(c);
            }
        }
        let resto = &t[brace_pos + 1..];
        let interior = resto.rsplit_once('}').map_or(resto, |(a, _)| a);
        est.mezclar(&parsear_pares_css(interior));
    } else {
        for tok in t.split_whitespace() {
            if let Some(nombre) = tok.strip_prefix('.')
                && let Some(c) = clases.get(nombre)
            {
                est.mezclar(c);
            }
        }
    }
    est
}

/// Parsea el bloque `classes: { c1: { color: "cyan" }, c2: { backgroundColor: "#555" } }` de un
/// bloque ` ```sheet ` (acepta comillas simples, dobles o claves sin comillas, y comas finales).
fn parsear_clases_sheet(meta: &str) -> HashMap<String, EstiloCelda> {
    let mut mapa = HashMap::new();
    let Some(pos) = meta.find("classes") else {
        return mapa;
    };
    let despues = &meta[pos + "classes".len()..];
    let Some(open) = despues.find('{') else {
        return mapa;
    };
    let s = &despues[open + 1..];
    let mut i = 0usize;
    let bytes = s.as_bytes();
    let mut profundidad = 1usize;
    while i < bytes.len() && profundidad > 0 {
        // Saltar espacios y comas.
        while i < bytes.len()
            && matches!(bytes[i], b' ' | b'\t' | b'\r' | b'\n' | b',' | 0xc2 | 0xa0)
        {
            i += 1;
        }
        if i >= bytes.len() || bytes[i] == b'}' {
            break;
        }
        let k_ini = i;
        while i < bytes.len() && bytes[i] != b':' && bytes[i] != b'}' {
            i += 1;
        }
        let nombre = s[k_ini..i]
            .trim()
            .trim_matches(['"', '\'', '\u{00a0}'])
            .to_owned();
        if i >= bytes.len() || bytes[i] != b':' {
            break;
        }
        i += 1;
        while i < bytes.len() && bytes[i] != b'{' && bytes[i] != b'}' {
            i += 1;
        }
        if i >= bytes.len() || bytes[i] != b'{' {
            break;
        }
        i += 1;
        let body_ini = i;
        let mut inner_depth = 1usize;
        while i < bytes.len() && inner_depth > 0 {
            if bytes[i] == b'{' {
                inner_depth += 1;
            } else if bytes[i] == b'}' {
                inner_depth -= 1;
            }
            if inner_depth > 0 {
                i += 1;
            }
        }
        let body = &s[body_ini..i];
        if i < bytes.len() && bytes[i] == b'}' {
            i += 1;
        }
        if !nombre.is_empty() {
            mapa.insert(nombre, parsear_pares_css(body));
        }
        if i < bytes.len() && bytes[i] == b'}' {
            profundidad -= 1;
        }
    }
    mapa
}

fn parsear_pares_css(interior: &str) -> EstiloCelda {
    let mut est = EstiloCelda::default();
    for parte in interior.split([',', ';', '\n']) {
        let p = parte.trim().trim_matches('\u{00a0}');
        let Some((k_raw, v_raw)) = p.split_once(':') else {
            continue;
        };
        let k = k_raw
            .trim()
            .trim_matches(['"', '\'', '\u{00a0}'])
            .to_ascii_lowercase();
        let v = v_raw
            .trim()
            .trim_matches(['"', '\'', '\u{00a0}'])
            .to_owned();
        if k.is_empty() || v.is_empty() {
            continue;
        }
        match k.as_str() {
            "color" => est.color = Some(normalizar_color_css(&v)),
            "background" | "background-color" | "backgroundcolor" => {
                est.fondo = Some(normalizar_color_css(&v));
            }
            "text-align" | "textalign" => {
                est.alineacion = match v.to_ascii_lowercase().as_str() {
                    "center" => Some(Align::Center),
                    "right" | "end" => Some(Align::Right),
                    "left" | "start" => Some(Align::Left),
                    _ => None,
                };
            }
            "font-weight" | "fontweight" => {
                est.negrita = matches!(v.to_ascii_lowercase().as_str(), "bold" | "700" | "600");
            }
            "font-style" | "fontstyle" => {
                est.cursiva = v.eq_ignore_ascii_case("italic");
            }
            other => {
                est.extra.push((other.to_owned(), v));
            }
        }
    }
    est
}

fn normalizar_color_css(v: &str) -> String {
    let t = v.trim();
    // Expandir hex corto `#555` → `#555555` para Pango y GTK.
    if let Some(h) = t.strip_prefix('#')
        && h.len() == 3
        && h.chars().all(|c| c.is_ascii_hexdigit())
    {
        let c: Vec<char> = h.chars().collect();
        return format!("#{}{}{}{}{}{}", c[0], c[0], c[1], c[1], c[2], c[2]);
    }
    t.to_owned()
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
    fn fusiona_celdas_izquierda_arriba_y_cabeceras_verticales() {
        let md = "\
| I        | -   | have | horizontal | headers |
| -------- | --- | ---- | ---------- | ------- |
| also     | -   | foo  | bar        | <       |
| have     | -   | 1    | ^          | <       |
";
        let t = parsear_bloque_sheet(md).expect("tabla extendida");
        assert_eq!(t.num_filas, 3);
        assert_eq!(t.num_cols, 4); // la columna `-` desaparece
        // Columna 0 marcada como cabecera vertical
        let also = t.celdas.iter().find(|c| c.texto == "also").unwrap();
        assert!(also.es_cabecera);
        // `bar` fusiona `<` y `^` en un bloque 2×2
        let bar = t.celdas.iter().find(|c| c.texto == "bar").unwrap();
        assert_eq!((bar.colspan, bar.rowspan), (2, 2));
    }

    #[test]
    fn parsea_bloque_sheet_con_clases_y_exporta_html() {
        let raw = r##"
{
  classes: {
    c1: { "color": "cyan" },
    c2: { backgroundColor: "#555" }
  }
}
--- ~ { color: "#eee" }
| Grupo | - | Dato | Extra |
| ----- | - | ---: ~ .c2 | ----- |
| A | - ~ .c1 | 10 | ok ~ { "font-weight": "bold" } |
| B | - | ^ | < |
"##;
        let t = parsear_bloque_sheet(raw).expect("sheet válido");
        let dato = t.celdas.iter().find(|c| c.texto == "10").unwrap();
        assert_eq!(dato.rowspan, 2);
        assert_eq!(dato.estilo.color.as_deref(), Some("cyan"));
        assert_eq!(dato.estilo.fondo.as_deref(), Some("#555555"));
        assert_eq!(dato.alineacion, Align::Right);

        let html = tabla_extendida_a_html(&t);
        assert!(html.contains("rowspan=\"2\""));
        assert!(html.contains("background-color:#555555"));
    }
}
