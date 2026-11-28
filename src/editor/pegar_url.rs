//! Pegado inteligente de enlaces estilo Notion (072).
//!
//! - Texto seleccionado + URL en portapapeles → `[texto](url)` (o `![texto](url)` si es imagen,
//!   o `[[nota|texto]]` si se pegó un wikilink).
//! - URL seleccionada + texto en portapapeles → `[texto](url)` (inverso).
//! - Sin selección: configurable (`Nada`, `AutoSeleccionar`, `EnlaceVacio`, `Angulos`).

use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

use gtk::prelude::*;

static ACTIVO: AtomicBool = AtomicBool::new(true);
static MODO_SIN_SELECCION: AtomicU8 = AtomicU8::new(0);

/// Qué hacer al pegar una URL cuando no hay texto seleccionado.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ModoSinSeleccion {
    /// Pegado normal de texto plano (por defecto).
    #[default]
    Nada = 0,
    /// Selecciona automáticamente la palabra (o URL) bajo el cursor y la envuelve.
    AutoSeleccionar = 1,
    /// Inserta `[](url)` y coloca el cursor dentro de `[]`.
    EnlaceVacio = 2,
    /// Inserta `<url>`.
    Angulos = 3,
}

impl ModoSinSeleccion {
    pub fn desde_clave(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "auto" | "autoseleccionar" => Self::AutoSeleccionar,
            "vacio" | "enlace_vacio" | "inline" => Self::EnlaceVacio,
            "angulos" | "bare" => Self::Angulos,
            _ => Self::Nada,
        }
    }

    pub fn clave(self) -> &'static str {
        match self {
            Self::Nada => "nada",
            Self::AutoSeleccionar => "auto",
            Self::EnlaceVacio => "vacio",
            Self::Angulos => "angulos",
        }
    }

    pub fn desde_indice(i: u32) -> Self {
        match i {
            1 => Self::AutoSeleccionar,
            2 => Self::EnlaceVacio,
            3 => Self::Angulos,
            _ => Self::Nada,
        }
    }

    pub fn indice(self) -> u32 {
        self as u32
    }
}

pub fn activo() -> bool {
    ACTIVO.load(Ordering::Relaxed)
}

pub fn set_activo(on: bool) {
    ACTIVO.store(on, Ordering::Relaxed);
}

pub fn modo_sin_seleccion() -> ModoSinSeleccion {
    ModoSinSeleccion::desde_indice(u32::from(MODO_SIN_SELECCION.load(Ordering::Relaxed)))
}

pub fn set_modo_sin_seleccion(m: ModoSinSeleccion) {
    MODO_SIN_SELECCION.store(m as u8, Ordering::Relaxed);
}

/// Resultado de calcular un pegado inteligente.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResultadoPegado {
    /// Texto de reemplazo listo para insertar.
    pub texto: String,
    /// Desplazamiento del cursor en caracteres desde el inicio del reemplazo (si es `None`, queda
    /// al final del texto insertado).
    pub cursor_offset: Option<usize>,
}

/// Limpia comillas envolventes (`"..."` o `'...'`) si el portapapeles trae una URL citada.
fn limpiar_comillas(s: &str) -> &str {
    let t = s.trim();
    if t.len() >= 2
        && ((t.starts_with('"') && t.ends_with('"')) || (t.starts_with('\'') && t.ends_with('\'')))
    {
        &t[1..t.len() - 1]
    } else {
        t
    }
}

/// Reconoce un wikilink simple `[[destino]]` sin saltos de línea ni pipes previos.
pub fn es_wikilink(s: &str) -> bool {
    let t = s.trim();
    t.starts_with("[[")
        && t.ends_with("]]")
        && t.len() > 4
        && !t.contains('\n')
        && !t[2..t.len() - 2].contains("]]")
}

/// Reconoce URLs comunes (http, https, ftp, mailto, file, obsidian, orbital) o wikilinks.
pub fn es_url_o_enlace(s: &str) -> bool {
    let t = s.trim();
    if t.is_empty() || t.contains('\n') || t.contains('\r') {
        return false;
    }
    if es_wikilink(t) {
        return true;
    }
    let lower = t.to_ascii_lowercase();
    for prefijo in [
        "https://",
        "http://",
        "ftp://",
        "mailto:",
        "file://",
        "obsidian://",
        "orbital://",
    ] {
        if lower.starts_with(prefijo) && t.len() > prefijo.len() {
            return true;
        }
    }
    false
}

/// Si la URL apunta a una imagen conocida.
pub fn es_url_imagen(url: &str) -> bool {
    let sin_frag = url.split(['?', '#']).next().unwrap_or(url);
    let Some((_, ext)) = sin_frag.rsplit_once('.') else {
        return false;
    };
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" | "avif" | "bmp"
    )
}

/// Escapa espacios y paréntesis desbalanceados en una URL para que no rompan `[texto](url)`.
pub fn procesar_url(url: &str) -> String {
    let mut out = String::with_capacity(url.len());
    let mut balance = 0i32;
    for c in url.chars() {
        match c {
            ' ' => out.push_str("%20"),
            '(' => {
                balance += 1;
                out.push('(');
            }
            ')' => {
                if balance > 0 {
                    balance -= 1;
                    out.push(')');
                } else {
                    out.push_str("%29");
                }
            }
            _ => out.push(c),
        }
    }
    if balance != 0 {
        out = out.replace('(', "%28").replace(')', "%29");
    }
    out
}

/// Detecta si el rango `[inicio_char..fin_char]` dentro de una línea ya está dentro del `(...)` de
/// un enlace Markdown `[...](...)`.
pub fn dentro_de_enlace_md(linea: &str, inicio_char: usize, fin_char: usize) -> bool {
    let chars: Vec<char> = linea.chars().collect();
    let antes: String = chars[..inicio_char.min(chars.len())].iter().collect();
    let despues: String = chars[fin_char.min(chars.len())..].iter().collect();
    let Some(open) = antes.rfind("](") else {
        return false;
    };
    !antes[open + 2..].contains(')') && despues.contains(')')
}

/// Calcula el reemplazo inteligente entre `portapapeles` y `seleccion`. Devuelve `None` si ninguno
/// es URL/wikilink (o si ambos son URLs y no hay nada especial que envolver) para dejar el pegado
/// normal intacto.
pub fn calcular_reemplazo(
    portapapeles: &str,
    seleccion: &str,
    modo: ModoSinSeleccion,
    en_enlace_md: bool,
) -> Option<ResultadoPegado> {
    let cb = limpiar_comillas(portapapeles);
    let sel = seleccion;
    let cb_es_url = es_url_o_enlace(cb);
    let sel_es_url = !sel.is_empty() && es_url_o_enlace(sel.trim());

    let (texto_enlace, url, imagen) = if cb_es_url && !sel_es_url {
        (sel, cb, es_url_imagen(cb))
    } else if sel_es_url && !cb_es_url && !cb.is_empty() && !cb.contains('\n') {
        (cb, sel.trim(), es_url_imagen(sel.trim()))
    } else {
        return None;
    };

    if en_enlace_md {
        return Some(ResultadoPegado {
            texto: url.to_owned(),
            cursor_offset: None,
        });
    }

    if es_wikilink(url) {
        if texto_enlace.is_empty() {
            return match modo {
                ModoSinSeleccion::Nada => None,
                _ => Some(ResultadoPegado {
                    texto: url.to_owned(),
                    cursor_offset: None,
                }),
            };
        }
        let interior = &url[2..url.len() - 2];
        let base = interior.split('|').next().unwrap_or(interior);
        return Some(ResultadoPegado {
            texto: format!("[[{base}|{texto_enlace}]]"),
            cursor_offset: None,
        });
    }

    let url_proc = procesar_url(url);
    let pref = if imagen { "!" } else { "" };

    if texto_enlace.is_empty() {
        return match modo {
            ModoSinSeleccion::Nada => None,
            ModoSinSeleccion::Angulos => Some(ResultadoPegado {
                texto: format!("<{url_proc}>"),
                cursor_offset: None,
            }),
            ModoSinSeleccion::EnlaceVacio | ModoSinSeleccion::AutoSeleccionar => {
                Some(ResultadoPegado {
                    texto: format!("{pref}[]({url_proc})"),
                    cursor_offset: Some(pref.len() + 1),
                })
            }
        };
    }

    Some(ResultadoPegado {
        texto: format!("{pref}[{texto_enlace}]({url_proc})"),
        cursor_offset: None,
    })
}

/// Busca los límites en caracteres `(inicio, fin)` de la palabra o URL bajo `col` en `linea`.
pub fn limites_palabra_o_url(linea: &str, col: usize) -> Option<(usize, usize)> {
    let chars: Vec<char> = linea.chars().collect();
    if chars.is_empty() {
        return None;
    }
    let pos = col.min(chars.len().saturating_sub(1));
    // Primero probar token sin espacios para capturar URLs completas.
    if !chars[pos].is_whitespace() {
        let mut a = pos;
        let mut z = pos + 1;
        while a > 0 && !chars[a - 1].is_whitespace() {
            a -= 1;
        }
        while z < chars.len() && !chars[z].is_whitespace() {
            z += 1;
        }
        let token: String = chars[a..z].iter().collect();
        // No auto-seleccionar un enlace Markdown ya existente.
        if token.starts_with('[') && token.ends_with(')') && token.contains("](") {
            return None;
        }
        if es_url_o_enlace(&token) {
            return Some((a, z));
        }
    }
    let es_palabra = |c: char| c.is_alphanumeric() || c == '_' || c == '-';
    let mut p = col.min(chars.len());
    if p == chars.len() || !es_palabra(chars[p]) {
        if p > 0 && es_palabra(chars[p - 1]) {
            p -= 1;
        } else {
            return None;
        }
    }
    let mut a = p;
    let mut z = p + 1;
    while a > 0 && es_palabra(chars[a - 1]) {
        a -= 1;
    }
    while z < chars.len() && es_palabra(chars[z]) {
        z += 1;
    }
    (z > a).then_some((a, z))
}

/// Aplica pegado inteligente sobre `buffer` usando `portapapeles`. Devuelve `true` si realizó una
/// transformación inteligente; si devuelve `false`, el llamador puede hacer un pegado normal.
pub fn aplicar_en_buffer(
    buffer: &sourceview5::Buffer,
    portapapeles: &str,
    modo: ModoSinSeleccion,
    forzar: bool,
) -> bool {
    let (mut start, mut end, seleccion) = if let Some((a, z)) = buffer.selection_bounds() {
        let txt = buffer.text(&a, &z, true).to_string();
        (a, z, txt)
    } else {
        let cursor = buffer.iter_at_mark(&buffer.get_insert());
        let modo_ef = if forzar && modo == ModoSinSeleccion::Nada {
            ModoSinSeleccion::AutoSeleccionar
        } else {
            modo
        };
        if modo_ef == ModoSinSeleccion::Nada {
            return false;
        }
        if modo_ef == ModoSinSeleccion::AutoSeleccionar {
            let mut l_ini = cursor;
            l_ini.set_line_offset(0);
            let mut l_fin = cursor;
            if !l_fin.ends_line() {
                l_fin.forward_to_line_end();
            }
            let linea = buffer.text(&l_ini, &l_fin, true).to_string();
            let col = cursor.line_offset() as usize;
            if let Some((a, z)) = limites_palabra_o_url(&linea, col) {
                let mut ia = l_ini;
                ia.set_line_offset(a as i32);
                let mut iz = l_ini;
                iz.set_line_offset(z as i32);
                let txt = buffer.text(&ia, &iz, true).to_string();
                (ia, iz, txt)
            } else {
                (cursor, cursor, String::new())
            }
        } else {
            (cursor, cursor, String::new())
        }
    };

    let mut l_ini = start;
    l_ini.set_line_offset(0);
    let mut l_fin = end;
    if !l_fin.ends_line() {
        l_fin.forward_to_line_end();
    }
    let linea = buffer.text(&l_ini, &l_fin, true).to_string();
    let en_md = start.line() == end.line()
        && dentro_de_enlace_md(
            &linea,
            start.line_offset() as usize,
            end.line_offset() as usize,
        );

    let modo_calc = if forzar && modo == ModoSinSeleccion::Nada {
        ModoSinSeleccion::EnlaceVacio
    } else {
        modo
    };
    let Some(res) = calcular_reemplazo(portapapeles, &seleccion, modo_calc, en_md) else {
        return false;
    };

    let offset_inicio = start.offset();
    buffer.begin_user_action();
    buffer.delete(&mut start, &mut end);
    buffer.insert(&mut start, &res.texto);
    if let Some(rel) = res.cursor_offset {
        let it = buffer.iter_at_offset(offset_inicio + rel as i32);
        buffer.place_cursor(&it);
    }
    buffer.end_user_action();
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn envuelve_seleccion_con_url_imagen_wikilink_e_inverso() {
        // Texto seleccionado + URL
        let r = calcular_reemplazo(
            "https://orbital.app/docs",
            "documentación",
            ModoSinSeleccion::Nada,
            false,
        )
        .unwrap();
        assert_eq!(r.texto, "[documentación](https://orbital.app/docs)");

        // URL con espacios y paréntesis
        let r_url = calcular_reemplazo(
            "https://es.wikipedia.org/wiki/Rust (lenguaje)",
            "Rust",
            ModoSinSeleccion::Nada,
            false,
        )
        .unwrap();
        assert_eq!(
            r_url.texto,
            "[Rust](https://es.wikipedia.org/wiki/Rust%20(lenguaje))"
        );

        // URL de imagen
        let r_img = calcular_reemplazo(
            "https://example.com/foto.png?w=800",
            "Mi foto",
            ModoSinSeleccion::Nada,
            false,
        )
        .unwrap();
        assert_eq!(
            r_img.texto,
            "![Mi foto](https://example.com/foto.png?w=800)"
        );

        // Wikilink
        let r_wiki = calcular_reemplazo(
            "[[Arquitectura]]",
            "ver diseño",
            ModoSinSeleccion::Nada,
            false,
        )
        .unwrap();
        assert_eq!(r_wiki.texto, "[[Arquitectura|ver diseño]]");

        // Inverso: URL seleccionada + texto en portapapeles
        let r_inv = calcular_reemplazo(
            "Guía oficial",
            "https://orbital.app",
            ModoSinSeleccion::Nada,
            false,
        )
        .unwrap();
        assert_eq!(r_inv.texto, "[Guía oficial](https://orbital.app)");

        // Ya dentro de ](...) no envuelve doble
        let r_in = calcular_reemplazo(
            "https://orbital.app",
            "",
            ModoSinSeleccion::EnlaceVacio,
            true,
        )
        .unwrap();
        assert_eq!(r_in.texto, "https://orbital.app");

        // Sin selección con EnlaceVacio pone cursor entre []
        let r_vacio = calcular_reemplazo(
            "https://orbital.app",
            "",
            ModoSinSeleccion::EnlaceVacio,
            false,
        )
        .unwrap();
        assert_eq!(r_vacio.texto, "[](https://orbital.app)");
        assert_eq!(r_vacio.cursor_offset, Some(1));
    }

    #[test]
    fn limites_palabra_y_no_rompe_enlace_existente() {
        assert_eq!(limites_palabra_o_url("hola mundo", 6), Some((5, 10)));
        assert_eq!(
            limites_palabra_o_url("ver https://a.com/x aqui", 10),
            Some((4, 19))
        );
        assert_eq!(limites_palabra_o_url("ver [a](https://a.com) fin", 8), None);
    }
}
