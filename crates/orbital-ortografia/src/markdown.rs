//! Escáner consciente de Markdown y de las extensiones de Orbital.
//!
//! Extrae párrafos de prosa visible con un mapeo exacto de cada byte al texto fuente original,
//! omitiendo frontmatter YAML, bloques cercados, código en línea, LaTeX, URLs, correos, etiquetas
//! `#tag`, IDs de bloque `^id`, comentarios HTML, íconos `:nombre:`, plantillas `{{...}}`,
//! marcadores `[%clave]`, destinos de wikilinks/enlaces y claves de campos en línea `clave::`.

use std::ops::Range;

/// Carácter marcador que sustituye un átomo no textual (código en línea, fórmula, wikilink sin
/// alias, URL, etiqueta…) dentro del párrafo lógico para evitar falsos positivos de espaciado o
/// puntuación.
pub const MARCADOR_ATOMO: char = '\u{FFFC}';

/// Un párrafo lógico de prosa con mapeo byte-a-byte hacia el Markdown fuente.
#[derive(Clone, Debug)]
pub struct ParrafoProsa {
    /// Texto visible del párrafo (con `MARCADOR_ATOMO` en lugar de átomos técnicos omitidos).
    pub texto: String,
    /// Para cada byte `i` de `texto`, el rango exacto en bytes dentro del documento fuente
    /// correspondiente al carácter que empieza en `i` (solo válido en fronteras de carácter).
    pub mapa_inicio: Vec<usize>,
    pub mapa_fin: Vec<usize>,
    /// `true` si el párrafo pertenece a una fila de tabla Markdown (no revisar espaciado de
    /// alineación).
    pub es_tabla: bool,
}

impl ParrafoProsa {
    fn new(es_tabla: bool) -> Self {
        Self {
            texto: String::new(),
            mapa_inicio: Vec::new(),
            mapa_fin: Vec::new(),
            es_tabla,
        }
    }

    fn empujar_char(&mut self, ch: char, src_start: usize, src_end: usize) {
        let len = ch.len_utf8();
        self.texto.push(ch);
        for _ in 0..len {
            self.mapa_inicio.push(src_start);
            self.mapa_fin.push(src_end);
        }
    }

    fn empujar_tramo(&mut self, fuente: &str, rango: Range<usize>) {
        let mut cursor = rango.start;
        for ch in fuente[rango].chars() {
            let sig = cursor + ch.len_utf8();
            self.empujar_char(ch, cursor, sig);
            cursor = sig;
        }
    }

    fn empujar_atomo(&mut self, src_start: usize, src_end: usize) {
        // Evitar dos átomos pegados sin espacio si el texto real los tenía juntos.
        self.empujar_char(MARCADOR_ATOMO, src_start, src_end);
    }

    /// Convierte un rango de bytes dentro de `self.texto` al rango exacto en el documento fuente.
    pub fn rango_fuente(&self, rango: Range<usize>) -> Option<Range<usize>> {
        if rango.start >= rango.end || rango.end > self.texto.len() {
            return None;
        }
        let ini = *self.mapa_inicio.get(rango.start)?;
        // El último carácter del rango empieza en el límite anterior a `rango.end`.
        let ultimo_char = self.texto[..rango.end].char_indices().next_back()?.0;
        let fin = *self.mapa_fin.get(ultimo_char)?;
        (ini < fin).then_some(ini..fin)
    }

    /// Devuelve `true` si el tramo en `self.texto` corresponde a un tramo contiguo sin marcas
    /// intermedias en el fuente (seguro para ofrecer reemplazo directo).
    pub fn es_contiguo(&self, rango: Range<usize>, fuente: &str) -> bool {
        let Some(src) = self.rango_fuente(rango.clone()) else {
            return false;
        };
        fuente.get(src) == self.texto.get(rango)
    }
}

/// Extrae idiomas declarados en el frontmatter YAML (`lang:`, `idioma:`, `idiomas:`, `languages:`).
pub fn idiomas_frontmatter(texto: &str) -> Vec<String> {
    let Some(fm) = rango_frontmatter(texto) else {
        return Vec::new();
    };
    let bloque = &texto[fm];
    let mut out = Vec::new();
    let mut leyendo_lista = false;
    for linea in bloque.lines() {
        let trimmed = linea.trim();
        if leyendo_lista {
            if let Some(item) = trimmed.strip_prefix("- ") {
                agregar_codigos(item, &mut out);
                continue;
            }
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            leyendo_lista = false;
        }
        let Some((clave, valor)) = trimmed.split_once(':') else {
            continue;
        };
        let clave = clave.trim().to_ascii_lowercase();
        if matches!(
            clave.as_str(),
            "lang" | "language" | "languages" | "idioma" | "idiomas"
        ) {
            let v = valor.trim();
            if v.is_empty() {
                leyendo_lista = true;
            } else {
                agregar_codigos(v, &mut out);
            }
        }
    }
    out
}

fn agregar_codigos(raw: &str, out: &mut Vec<String>) {
    let limpio = raw.trim().trim_start_matches('[').trim_end_matches(']');
    for parte in limpio.split(',') {
        let c = parte.trim().trim_matches('"').trim_matches('\'').trim();
        if !c.is_empty() && !out.iter().any(|x| x.eq_ignore_ascii_case(c)) {
            out.push(c.to_owned());
        }
    }
}

/// Devuelve el rango de bytes del bloque frontmatter YAML inicial (excluyendo las líneas `---`),
/// si existe.
pub fn rango_frontmatter(texto: &str) -> Option<Range<usize>> {
    let bytes = texto.as_bytes();
    let inicio_cuerpo = if bytes.starts_with(b"---\n") {
        4
    } else if bytes.starts_with(b"---\r\n") {
        5
    } else {
        return None;
    };
    let mut pos = inicio_cuerpo;
    while pos < texto.len() {
        let fin_linea = texto[pos..].find('\n').map_or(texto.len(), |n| pos + n);
        let linea = texto[pos..fin_linea].trim_end_matches('\r');
        if linea == "---" || linea == "..." {
            return Some(inicio_cuerpo..pos);
        }
        pos = if fin_linea < texto.len() {
            fin_linea + 1
        } else {
            texto.len()
        };
    }
    None
}

/// Extrae todos los párrafos de prosa revisable de un documento Markdown de Orbital.
pub fn extraer_parrafos(texto: &str) -> Vec<ParrafoProsa> {
    let mut out = Vec::new();
    let mut pos = 0usize;

    // 1. Saltar frontmatter YAML inicial.
    if let Some(fm) = rango_frontmatter(texto) {
        let tras = fm.end;
        pos = texto[tras..]
            .find('\n')
            .map_or(texto.len(), |n| tras + n + 1);
    }

    let mut actual: Option<ParrafoProsa> = None;
    let mut en_cerca: Option<(u8, usize)> = None; // (carácter ` o ~, cantidad)
    let mut en_bloque_math = false;
    let mut en_comentario_html = false;

    let cerrar_actual = |actual: &mut Option<ParrafoProsa>, out: &mut Vec<ParrafoProsa>| {
        if let Some(p) = actual.take()
            && !p.texto.trim().is_empty()
        {
            out.push(p);
        }
    };

    while pos < texto.len() {
        let linea_ini = pos;
        let nl = texto[pos..].find('\n');
        let linea_fin = nl.map_or(texto.len(), |n| pos + n);
        let sig_pos = nl.map_or(texto.len(), |n| pos + n + 1);
        let linea_raw = &texto[linea_ini..linea_fin];
        let linea = linea_raw.strip_suffix('\r').unwrap_or(linea_raw);
        let linea_len = linea.len();

        // Comentario HTML multilínea.
        if en_comentario_html {
            if let Some(cierre) = linea.find("-->") {
                en_comentario_html = false;
                let resto_ini = linea_ini + cierre + 3;
                if resto_ini < linea_ini + linea_len {
                    let p = actual.get_or_insert_with(|| ParrafoProsa::new(false));
                    escanear_linea(texto, resto_ini..linea_ini + linea_len, p);
                }
            }
            pos = sig_pos;
            continue;
        }

        // Quitar prefijo de cita `> ` repetido para detectar cercas dentro de callouts.
        let (sin_citas_off, sin_citas) = quitar_prefijo_citas(linea);
        let trimmed = sin_citas.trim_start();
        let lead_ws = sin_citas.len() - trimmed.len();

        // Dentro de un bloque cercado ``` o ~~~.
        if let Some((ch, cant)) = en_cerca {
            if es_cerca_cierre(trimmed, ch, cant) {
                en_cerca = None;
            }
            pos = sig_pos;
            continue;
        }

        // Dentro de un bloque matemático `$$ ... $$`.
        if en_bloque_math {
            if trimmed.starts_with("$$") {
                en_bloque_math = false;
            }
            pos = sig_pos;
            continue;
        }

        // Apertura de bloque cercado.
        if let Some((ch, cant)) = detectar_cerca_apertura(trimmed) {
            cerrar_actual(&mut actual, &mut out);
            en_cerca = Some((ch, cant));
            pos = sig_pos;
            continue;
        }

        // Apertura de bloque matemático `$$` en línea propia.
        if trimmed == "$$" || (trimmed.starts_with("$$") && !trimmed[2..].contains("$$")) {
            cerrar_actual(&mut actual, &mut out);
            en_bloque_math = true;
            pos = sig_pos;
            continue;
        }

        // Línea vacía: cierra párrafo.
        if trimmed.is_empty() {
            cerrar_actual(&mut actual, &mut out);
            pos = sig_pos;
            continue;
        }

        // Reglas horizontales (`---`, `***`, `___`) o divisores de columnas/tarjetas (`:::`).
        if es_regla_horizontal(trimmed) || trimmed.starts_with(":::") {
            cerrar_actual(&mut actual, &mut out);
            pos = sig_pos;
            continue;
        }

        // Comentario HTML que empieza al principio de la línea (`<!-- ...`).
        if trimmed.starts_with("<!--") {
            cerrar_actual(&mut actual, &mut out);
            if !trimmed.contains("-->") {
                en_comentario_html = true;
            }
            pos = sig_pos;
            continue;
        }

        // Definición de enlace de referencia (`[id]: https://...`) o TBLFM (`<!-- TBLFM: ...`).
        if es_definicion_referencia(trimmed) {
            cerrar_actual(&mut actual, &mut out);
            pos = sig_pos;
            continue;
        }

        // Filas separadoras de tablas (`| --- | :---: |`).
        if es_separador_tabla(trimmed) {
            cerrar_actual(&mut actual, &mut out);
            pos = sig_pos;
            continue;
        }

        // Fila de tabla Markdown: cada celda se analiza por separado en modo tabla.
        if trimmed.starts_with('|') && trimmed.matches('|').count() >= 2 {
            cerrar_actual(&mut actual, &mut out);
            let base = linea_ini + sin_citas_off + lead_ws;
            let mut inicio_celda = 0usize;
            for (idx, ch) in trimmed.char_indices() {
                if ch == '|' {
                    if idx > inicio_celda {
                        let celda = &trimmed[inicio_celda..idx];
                        let c_trim = celda.trim();
                        if !c_trim.is_empty() {
                            let sub_off = celda.find(c_trim).unwrap_or(0);
                            let r = (base + inicio_celda + sub_off)
                                ..(base + inicio_celda + sub_off + c_trim.len());
                            let mut p = ParrafoProsa::new(true);
                            escanear_linea(texto, r, &mut p);
                            if !p.texto.trim().is_empty() {
                                out.push(p);
                            }
                        }
                    }
                    inicio_celda = idx + 1;
                }
            }
            pos = sig_pos;
            continue;
        }

        let mut contenido_rel = sin_citas_off + lead_ws;
        let mut inicia_nuevo_bloque = false;

        // Cabecera de callout `[!tipo]+ Título opcional`.
        if sin_citas_off > 0 && trimmed.starts_with("[!") {
            cerrar_actual(&mut actual, &mut out);
            if let Some(cierre) = trimmed.find(']') {
                let mut tras = cierre + 1;
                if trimmed
                    .as_bytes()
                    .get(tras)
                    .is_some_and(|&b| b == b'+' || b == b'-')
                {
                    tras += 1;
                }
                while trimmed.as_bytes().get(tras) == Some(&b' ') {
                    tras += 1;
                }
                if tras < trimmed.len() {
                    let mut p = ParrafoProsa::new(false);
                    let ini = linea_ini + contenido_rel + tras;
                    let fin = linea_ini + linea_len;
                    escanear_linea(texto, ini..fin, &mut p);
                    if !p.texto.trim().is_empty() {
                        out.push(p);
                    }
                }
            }
            pos = sig_pos;
            continue;
        }

        // Encabezado ATX `# ...`: bloque propio.
        if let Some(tras_hash) = detectar_encabezado(trimmed) {
            cerrar_actual(&mut actual, &mut out);
            let mut p = ParrafoProsa::new(false);
            let ini = linea_ini + contenido_rel + tras_hash;
            let fin = linea_ini + linea_len;
            escanear_linea(texto, ini..fin, &mut p);
            if !p.texto.trim().is_empty() {
                out.push(p);
            }
            pos = sig_pos;
            continue;
        }

        // Definición de nota al pie `[^id]: texto`.
        if let Some(tras_fn) = detectar_def_nota_pie(trimmed) {
            inicia_nuevo_bloque = true;
            contenido_rel += tras_fn;
        } else if let Some(tras_item) = detectar_marcador_lista(trimmed) {
            inicia_nuevo_bloque = true;
            contenido_rel += tras_item;
        }

        // Clave de campo en línea al inicio (`clave:: valor`): saltar `clave:: `.
        let resto_linea = &linea[contenido_rel..];
        if let Some(tras_campo) = detectar_campo_inline(resto_linea) {
            contenido_rel += tras_campo;
        }

        if inicia_nuevo_bloque {
            cerrar_actual(&mut actual, &mut out);
        }

        // Quitar dos o más espacios finales en Markdown (salto de línea duro `<br>`).
        let mut fin_contenido = linea_ini + linea_len;
        if fin_contenido > linea_ini + contenido_rel {
            let tramo = &texto[linea_ini + contenido_rel..fin_contenido];
            if tramo.ends_with("  ") {
                fin_contenido = linea_ini + contenido_rel + tramo.trim_end_matches(' ').len();
            }
        }

        let ini_contenido = linea_ini + contenido_rel;
        if ini_contenido < fin_contenido {
            if let Some(p) = actual.as_mut() {
                if !p.texto.is_empty() && !p.texto.ends_with(' ') {
                    // Unir líneas envueltas de un mismo párrafo con un espacio sintético.
                    let salto = linea_ini.saturating_sub(1);
                    p.empujar_char(' ', salto, linea_ini);
                }
                escanear_linea(texto, ini_contenido..fin_contenido, p);
            } else {
                let mut p = ParrafoProsa::new(false);
                escanear_linea(texto, ini_contenido..fin_contenido, &mut p);
                actual = Some(p);
            }
        }

        pos = sig_pos;
    }

    cerrar_actual(&mut actual, &mut out);
    out
}

fn quitar_prefijo_citas(linea: &str) -> (usize, &str) {
    let mut off = 0usize;
    let bytes = linea.as_bytes();
    loop {
        let mut i = off;
        while i < bytes.len() && (bytes[i] == b' ' || bytes[i] == b'\t') {
            i += 1;
        }
        if i < bytes.len() && bytes[i] == b'>' {
            i += 1;
            if i < bytes.len() && bytes[i] == b' ' {
                i += 1;
            }
            off = i;
        } else {
            break;
        }
    }
    (off, &linea[off..])
}

fn detectar_cerca_apertura(trimmed: &str) -> Option<(u8, usize)> {
    let first = *trimmed.as_bytes().first()?;
    if first != b'`' && first != b'~' {
        return None;
    }
    let cant = trimmed.bytes().take_while(|&b| b == first).count();
    if cant >= 3 {
        // Las cercas con `` ` `` no pueden contener `` ` `` en la info string.
        if first == b'`' && trimmed[cant..].contains('`') {
            return None;
        }
        Some((first, cant))
    } else {
        None
    }
}

fn es_cerca_cierre(trimmed: &str, ch: u8, cant: usize) -> bool {
    let n = trimmed.bytes().take_while(|&b| b == ch).count();
    n >= cant && trimmed[n..].trim().is_empty()
}

fn es_regla_horizontal(trimmed: &str) -> bool {
    let first = match trimmed.bytes().next() {
        Some(b @ (b'-' | b'*' | b'_')) => b,
        _ => return false,
    };
    let mut count = 0usize;
    for b in trimmed.bytes() {
        if b == first {
            count += 1;
        } else if b != b' ' && b != b'\t' {
            return false;
        }
    }
    count >= 3
}

fn es_definicion_referencia(trimmed: &str) -> bool {
    if !trimmed.starts_with('[') || trimmed.starts_with("[^") || trimmed.starts_with("[[") {
        return false;
    }
    if let Some(idx) = trimmed.find("]:") {
        let rest = trimmed[idx + 2..].trim_start();
        return rest.starts_with("http://")
            || rest.starts_with("https://")
            || rest.starts_with('<')
            || rest.starts_with('/');
    }
    false
}

fn es_separador_tabla(trimmed: &str) -> bool {
    if !trimmed.contains('-') || !trimmed.contains('|') {
        return false;
    }
    trimmed
        .bytes()
        .all(|b| matches!(b, b'|' | b'-' | b':' | b' ' | b'\t'))
}

fn detectar_encabezado(trimmed: &str) -> Option<usize> {
    let hashes = trimmed.bytes().take_while(|&b| b == b'#').count();
    if (1..=6).contains(&hashes) && trimmed.as_bytes().get(hashes) == Some(&b' ') {
        let mut i = hashes + 1;
        while trimmed.as_bytes().get(i) == Some(&b' ') {
            i += 1;
        }
        Some(i)
    } else {
        None
    }
}

fn detectar_def_nota_pie(trimmed: &str) -> Option<usize> {
    if !trimmed.starts_with("[^") {
        return None;
    }
    let cierre = trimmed.find("]:")?;
    let mut i = cierre + 2;
    while trimmed.as_bytes().get(i) == Some(&b' ') {
        i += 1;
    }
    Some(i)
}

fn detectar_marcador_lista(trimmed: &str) -> Option<usize> {
    let b = trimmed.as_bytes();
    let tras = if b.len() >= 2 && matches!(b[0], b'-' | b'*' | b'+') && b[1] == b' ' {
        2
    } else {
        let digitos = b.iter().take_while(|c| c.is_ascii_digit()).count();
        if digitos > 0
            && b.get(digitos).is_some_and(|&c| c == b'.' || c == b')')
            && b.get(digitos + 1) == Some(&b' ')
        {
            digitos + 2
        } else {
            return None;
        }
    };
    let mut i = tras;
    // Casilla de tarea `- [ ] `, `- [x] `, `- [/] ` (079).
    let resto = &trimmed[i..];
    if let Some(tras_corchete) = resto.strip_prefix('[') {
        let mut chars = tras_corchete.chars();
        if let Some(estado) = chars.next()
            && estado != '['
            && estado != ']'
        {
            let tras_c = estado.len_utf8();
            if tras_corchete[tras_c..].starts_with("] ") {
                i += 1 + tras_c + 2;
            }
        }
    }
    Some(i)
}

fn detectar_campo_inline(s: &str) -> Option<usize> {
    let idx = s.find("::")?;
    let clave = &s[..idx];
    if clave.is_empty()
        || clave.len() > 40
        || !clave
            .chars()
            .all(|c| c.is_alphanumeric() || c == '_' || c == '-' || c == ' ')
    {
        return None;
    }
    // Si tiene demasiados espacios no es una clave simple.
    if clave.split_whitespace().count() > 3 {
        return None;
    }
    let mut i = idx + 2;
    while s.as_bytes().get(i) == Some(&b' ') {
        i += 1;
    }
    Some(i)
}

/// Escanea una porción de línea Markdown y vuelca solo su prosa visible en `out`.
fn escanear_linea(fuente: &str, rango: Range<usize>, out: &mut ParrafoProsa) {
    let mut i = rango.start;
    let end = rango.end;
    let bytes = fuente.as_bytes();

    while i < end {
        let rest = &fuente[i..end];
        let b = bytes[i];

        // 1. Escape con barra invertida (`\*`, `\[`, …).
        if b == b'\\' && i + 1 < end {
            let next_ch = fuente[i + 1..end].chars().next().unwrap();
            let fin = i + 1 + next_ch.len_utf8();
            if next_ch.is_ascii_punctuation() {
                out.empujar_char(next_ch, i + 1, fin);
                i = fin;
                continue;
            }
        }

        // 2. Código en línea `` `...` `` (soporta múltiples backticks).
        if b == b'`' {
            let ticks = rest.bytes().take_while(|&c| c == b'`').count();
            let delim = &rest[..ticks];
            if let Some(cierre) = rest[ticks..].find(delim) {
                let fin = i + ticks + cierre + ticks;
                out.empujar_atomo(i, fin);
                i = fin;
                continue;
            }
        }

        // 3. Fórmulas LaTeX `$$...$$` o `$...$`.
        if b == b'$' {
            if let Some(tras_doble) = rest.strip_prefix("$$") {
                if let Some(cierre) = tras_doble.find("$$") {
                    let fin = i + 2 + cierre + 2;
                    out.empujar_atomo(i, fin);
                    i = fin;
                    continue;
                }
            } else if rest.len() > 1
                && !rest.as_bytes()[1].is_ascii_whitespace()
                && !rest.as_bytes()[1].is_ascii_digit()
                && let Some(cierre) = encontrar_dolar_cierre(&rest[1..])
            {
                let fin = i + 1 + cierre + 1;
                out.empujar_atomo(i, fin);
                i = fin;
                continue;
            }
        }

        // 4. Comentarios HTML en línea `<!-- ... -->` y etiquetas `<...>`.
        if b == b'<' {
            if rest.starts_with("<!--")
                && let Some(cierre) = rest.find("-->")
            {
                let fin = i + cierre + 3;
                out.empujar_atomo(i, fin);
                i = fin;
                continue;
            }
            if let Some(cierre) = detectar_etiqueta_o_autolink(rest) {
                let fin = i + cierre;
                out.empujar_atomo(i, fin);
                i = fin;
                continue;
            }
        }

        // 5. Embeds `![[...]]` e imágenes `![alt](url)`.
        if b == b'!' {
            if rest.starts_with("![[")
                && let Some(cierre) = rest.find("]]")
            {
                let fin = i + cierre + 2;
                out.empujar_atomo(i, fin);
                i = fin;
                continue;
            }
            if rest.starts_with("![")
                && let Some((_, fin_rel)) = detectar_enlace_md(&rest[1..])
            {
                let fin = i + 1 + fin_rel;
                out.empujar_atomo(i, fin);
                i = fin;
                continue;
            }
        }

        // 6. Wikilinks `[[destino]]` o `[[destino|alias]]`.
        if rest.starts_with("[[")
            && let Some(cierre) = rest.find("]]")
        {
            let interior = &rest[2..cierre];
            let fin = i + cierre + 2;
            if let Some(pipe) = interior.find('|') {
                let alias_ini = i + 2 + pipe + 1;
                let alias_fin = i + cierre;
                if alias_ini < alias_fin {
                    escanear_linea(fuente, alias_ini..alias_fin, out);
                } else {
                    out.empujar_atomo(i, fin);
                }
            } else {
                out.empujar_atomo(i, fin);
            }
            i = fin;
            continue;
        }

        // 7. Plantillas `{{...}}` y marcadores `[%...]`.
        if rest.starts_with("{{")
            && let Some(cierre) = rest.find("}}")
        {
            let fin = i + cierre + 2;
            out.empujar_atomo(i, fin);
            i = fin;
            continue;
        }
        if rest.starts_with("[%")
            && let Some(cierre) = rest.find(']')
        {
            let fin = i + cierre + 1;
            out.empujar_atomo(i, fin);
            i = fin;
            continue;
        }

        // 8. Referencias de nota al pie `[^id]`.
        if rest.starts_with("[^")
            && let Some(cierre) = rest.find(']')
            && !rest[2..cierre].contains(char::is_whitespace)
        {
            let fin = i + cierre + 1;
            out.empujar_atomo(i, fin);
            i = fin;
            continue;
        }

        // 9. Enlaces Markdown `[texto](url)`.
        if b == b'['
            && let Some((texto_rango_rel, fin_rel)) = detectar_enlace_md(rest)
        {
            let t_ini = i + texto_rango_rel.start;
            let t_fin = i + texto_rango_rel.end;
            if t_ini < t_fin {
                escanear_linea(fuente, t_ini..t_fin, out);
            } else {
                out.empujar_atomo(i, i + fin_rel);
            }
            i += fin_rel;
            continue;
        }

        // 10. Texto ofuscado `~{texto}` / `~(texto)` (074) o spoilers `||texto||` (067).
        if (rest.starts_with("~{") || rest.starts_with("~("))
            && let Some(cierre_ch) = rest
                .as_bytes()
                .get(1)
                .map(|&c| if c == b'{' { '}' } else { ')' })
            && let Some(cierre) = rest[2..].find(cierre_ch)
        {
            escanear_linea(fuente, (i + 2)..(i + 2 + cierre), out);
            i = i + 2 + cierre + 1;
            continue;
        }
        if rest.starts_with("||") {
            i += 2;
            continue;
        }

        // 11. Color rápido `{nombre:texto}` (063): revisar `texto`.
        if b == b'{'
            && let Some((texto_rel, fin_rel)) = detectar_color_orbital(rest)
        {
            escanear_linea(fuente, (i + texto_rel.start)..(i + texto_rel.end), out);
            i += fin_rel;
            continue;
        }

        // 12. Íconos en línea `:nombre:` (062).
        if b == b':'
            && let Some(fin_rel) = detectar_icono_inline(rest)
        {
            out.empujar_atomo(i, i + fin_rel);
            i += fin_rel;
            continue;
        }

        // 13. Etiquetas `#etiqueta/anidada` (solo al inicio o tras espacio/apertura).
        if b == b'#'
            && (i == rango.start
                || matches!(bytes[i - 1], b' ' | b'\t' | b'(' | b'[' | b',' | b';'))
            && let Some(fin_rel) = detectar_etiqueta(rest)
        {
            out.empujar_atomo(i, i + fin_rel);
            i += fin_rel;
            continue;
        }

        // 14. ID de bloque al final de la línea `^bloque-1`.
        if b == b'^'
            && i > rango.start
            && bytes[i - 1] == b' '
            && let Some(fin_rel) = detectar_id_bloque(rest)
            && i + fin_rel == end
        {
            // Quitar también el espacio previo si ya lo empujamos, para no dejar espacio final.
            if out.texto.ends_with(' ') {
                out.texto.pop();
                out.mapa_inicio.pop();
                out.mapa_fin.pop();
            }
            i = end;
            continue;
        }

        // 15. URLs y correos electrónicos.
        if (rest.starts_with("http://")
            || rest.starts_with("https://")
            || rest.starts_with("mailto:")
            || rest.starts_with("orbital://")
            || rest.starts_with("www."))
            && let Some(fin_rel) = longitud_url(rest)
        {
            out.empujar_atomo(i, i + fin_rel);
            i += fin_rel;
            continue;
        }
        if b.is_ascii_alphanumeric()
            && let Some(fin_rel) = detectar_correo_o_ruta(rest)
        {
            out.empujar_atomo(i, i + fin_rel);
            i += fin_rel;
            continue;
        }

        // 16. Delimitadores de énfasis Markdown (`**`, `__`, `~~`, `==`, `*`, `_`): transparentes.
        if rest.starts_with("**")
            || rest.starts_with("__")
            || rest.starts_with("~~")
            || rest.starts_with("==")
        {
            i += 2;
            continue;
        }
        if b == b'*'
            && (i == rango.start
                || !bytes[i - 1].is_ascii_alphanumeric()
                || i + 1 == end
                || !bytes[i + 1].is_ascii_alphanumeric())
        {
            i += 1;
            continue;
        }
        if b == b'_'
            && (i == rango.start || !bytes[i - 1].is_ascii_alphanumeric())
            && (i + 1 < end && bytes[i + 1].is_ascii_alphanumeric())
        {
            i += 1;
            continue;
        }
        if b == b'_'
            && i > rango.start
            && bytes[i - 1].is_ascii_alphanumeric()
            && (i + 1 == end || !bytes[i + 1].is_ascii_alphanumeric())
        {
            i += 1;
            continue;
        }

        // 17. Carácter normal de prosa.
        let ch = rest.chars().next().unwrap();
        let fin = i + ch.len_utf8();
        out.empujar_tramo(fuente, i..fin);
        i = fin;
    }
}

fn encontrar_dolar_cierre(s: &str) -> Option<usize> {
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\\' {
            i += 2;
            continue;
        }
        if bytes[i] == b'$' {
            if i > 0 && !bytes[i - 1].is_ascii_whitespace() {
                return Some(i);
            }
            return None;
        }
        i += 1;
    }
    None
}

fn detectar_etiqueta_o_autolink(rest: &str) -> Option<usize> {
    let cierre = rest.find('>')?;
    let interior = &rest[1..cierre];
    if interior.is_empty() {
        return None;
    }
    let primera = interior.as_bytes()[0];
    let parece_tag = primera == b'/'
        || primera == b'!'
        || (primera.is_ascii_alphabetic()
            && interior.split_whitespace().next().is_some_and(|n| {
                n.bytes()
                    .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b':')
            }));
    let parece_link = interior.contains("://") || interior.contains('@');
    (parece_tag || parece_link).then_some(cierre + 1)
}

fn detectar_enlace_md(rest: &str) -> Option<(Range<usize>, usize)> {
    // `[texto](url)` sin saltos.
    let mut profundidad = 0usize;
    let mut cierre_corchete = None;
    for (idx, ch) in rest.char_indices() {
        match ch {
            '[' => profundidad += 1,
            ']' => {
                profundidad = profundidad.saturating_sub(1);
                if profundidad == 0 {
                    cierre_corchete = Some(idx);
                    break;
                }
            }
            _ => {}
        }
    }
    let cierre = cierre_corchete?;
    let tras = rest.get(cierre + 1..)?;
    if !tras.starts_with('(') {
        return None;
    }
    let mut par_prof = 0usize;
    for (idx, ch) in tras.char_indices() {
        match ch {
            '(' => par_prof += 1,
            ')' => {
                par_prof = par_prof.saturating_sub(1);
                if par_prof == 0 {
                    return Some((1..cierre, cierre + 1 + idx + 1));
                }
            }
            _ => {}
        }
    }
    None
}

fn detectar_color_orbital(rest: &str) -> Option<(Range<usize>, usize)> {
    let cierre = rest.find('}')?;
    let interior = &rest[1..cierre];
    let (spec, _) = interior.split_once(':')?;
    if spec.is_empty()
        || spec.len() > 32
        || !spec
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'#' | b'-' | b'_' | b'/'))
    {
        return None;
    }
    let texto_ini = 1 + spec.len() + 1;
    Some((texto_ini..cierre, cierre + 1))
}

fn detectar_icono_inline(rest: &str) -> Option<usize> {
    let mut i = 1usize;
    let b = rest.as_bytes();
    while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'-' || b[i] == b'_') {
        i += 1;
    }
    if i >= 3 && b.get(i) == Some(&b':') {
        Some(i + 1)
    } else {
        None
    }
}

fn detectar_etiqueta(rest: &str) -> Option<usize> {
    let mut len = 1usize;
    let mut letras = 0usize;
    for ch in rest[1..].chars() {
        if ch.is_alphanumeric() || matches!(ch, '-' | '_' | '/') {
            if ch.is_alphabetic() {
                letras += 1;
            }
            len += ch.len_utf8();
        } else {
            break;
        }
    }
    (letras > 0).then_some(len)
}

fn detectar_id_bloque(rest: &str) -> Option<usize> {
    let mut len = 1usize;
    for ch in rest[1..].chars() {
        if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
            len += 1;
        } else {
            break;
        }
    }
    (len >= 2).then_some(len)
}

fn longitud_url(rest: &str) -> Option<usize> {
    let mut len = 0usize;
    for ch in rest.chars() {
        if ch.is_whitespace() || matches!(ch, ')' | ']' | '>' | '"' | '\'') {
            break;
        }
        len += ch.len_utf8();
    }
    // Quitar puntuación final pegada a la URL (p. ej. `https://ejemplo.com.`).
    while len > 0
        && matches!(
            rest.as_bytes()[len - 1],
            b'.' | b',' | b';' | b':' | b'!' | b'?'
        )
    {
        len -= 1;
    }
    (len > 4).then_some(len)
}

fn detectar_correo_o_ruta(rest: &str) -> Option<usize> {
    let mut len = 0usize;
    let mut tiene_arroba = false;
    let mut tiene_punto_tras_arroba = false;
    let mut tiene_barra = false;
    for ch in rest.chars() {
        if ch.is_whitespace() || matches!(ch, ',' | ';' | ')' | ']' | '>' | '"' | '\'') {
            break;
        }
        if ch == '@' {
            tiene_arroba = true;
        } else if ch == '.' && tiene_arroba {
            tiene_punto_tras_arroba = true;
        } else if ch == '/' {
            tiene_barra = true;
        }
        len += ch.len_utf8();
    }
    while len > 0 && matches!(rest.as_bytes()[len - 1], b'.' | b':' | b'!' | b'?') {
        len -= 1;
    }
    if (tiene_arroba && tiene_punto_tras_arroba && len >= 5)
        || (tiene_barra
            && len >= 4
            && rest[..len]
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'/' | b'.' | b'-' | b'_')))
    {
        Some(len)
    } else {
        None
    }
}
