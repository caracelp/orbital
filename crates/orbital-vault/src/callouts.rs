//! Callouts avanzados y tipos personalizados (078 — inspiración `obsidian-admonition`).
//!
//! - Soporta bloques de código ```` ```ad-<tipo> ```` con cabecera opcional (`title:`,
//!   `collapse:`, `icon:`, `color:`, `metadata:`, `copy:`) y cuerpo Markdown completo.
//! - Soporta metadatos en sintaxis callout (`> [!tipo|meta]`).
//! - Persiste tipos de callout propios en `.orbital/callouts.yaml` (sincronizado con Drive) y
//!   permite importar/exportar definiciones en JSON compatible con Obsidian Admonition.

use std::fs;
use std::path::Path;

use crate::entry::RelPath;
use crate::error::VaultError;
use crate::iconos_catalogo::normalizar_color;
use crate::render::{Block, CalloutKind, render_markdown};
use crate::write::{WriteCtx, atomic_write, backup, hash};

/// Archivo de tipos de callout personalizados dentro de `.orbital/`.
pub const ARCHIVO_CALLOUTS: &str = ".orbital/callouts.yaml";

/// Metadatos y sobrescrituras por instancia de un callout (`> [!tipo|meta]` o ```` ```ad-<tipo> ````).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CalloutExtra {
    /// Clave tal como se escribió en minúsculas (`note`, `tip`, `lore`, …).
    pub raw_kind: String,
    /// `true` si el autor escribió un título explícito (aunque sea vacío para modo sin título).
    pub titulo_explicito: bool,
    /// `true` si el bloque pidió ocultarse sin barra de título (`title:` vacío).
    pub sin_titulo: bool,
    /// Ícono sobrescrito en este bloque (`icon:`).
    pub icono: Option<String>,
    /// Color hex `#rrggbb` sobrescrito en este bloque (`color:`).
    pub color: Option<String>,
    /// Metadato opcional (`metadata:` o `> [!tipo|meta]`).
    pub metadata: Option<String>,
    /// Sobrescritura por bloque del botón copiar (`copy: true|false`).
    pub boton_copiar: Option<bool>,
    /// Cuerpo de texto crudo (sin cabecera de parámetros), usado al pulsar «Copiar».
    pub raw_body: String,
}

/// Definición de un tipo de callout personalizado en `.orbital/callouts.yaml`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CalloutPersonalizado {
    /// Identificador en minúsculas (usado en `> [!tipo]` y ```` ```ad-tipo ````).
    pub tipo: String,
    /// Alias opcionales en minúsculas que resuelven a este mismo tipo.
    pub alias: Vec<String>,
    /// Título por defecto si no se especifica uno en el bloque (vacío = capitaliza `tipo`).
    pub titulo: String,
    /// Oculta la barra de título por defecto (salvo que se indique `title:` en el bloque).
    pub sin_titulo: bool,
    /// Nombre de ícono (`callout-*`, catálogo de `062` o SVG local de `.orbital/iconos/`).
    pub icono: String,
    /// Color de acento en formato `#rrggbb`.
    pub color: String,
    /// Muestra una acción «Copiar» en Lectura para copiar el cuerpo del callout.
    pub boton_copiar: bool,
}

impl CalloutPersonalizado {
    /// Título efectivo por defecto del tipo.
    pub fn titulo_defecto(&self) -> String {
        if !self.titulo.trim().is_empty() {
            return self.titulo.trim().to_owned();
        }
        let mut c = self.tipo.chars();
        c.next()
            .map(|f| f.to_uppercase().collect::<String>() + c.as_str())
            .unwrap_or_default()
    }
}

/// Configuración de callouts personalizados de la bóveda (`.orbital/callouts.yaml`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ConfigCallouts {
    pub tipos: Vec<CalloutPersonalizado>,
}

impl ConfigCallouts {
    /// Busca una definición por clave o alias (sin distinguir mayúsculas).
    pub fn buscar(&self, clave: &str) -> Option<&CalloutPersonalizado> {
        let q = clave.trim().to_ascii_lowercase();
        if q.is_empty() {
            return None;
        }
        self.tipos.iter().find(|t| {
            t.tipo.eq_ignore_ascii_case(&q) || t.alias.iter().any(|a| a.eq_ignore_ascii_case(&q))
        })
    }

    /// Busca una definición para un [`CalloutKind`] y su clave original opcional (permite
    /// sobrescribir tipos integrados por cualquiera de sus alias, ej. `note` o `nota`).
    pub fn buscar_para(
        &self,
        kind: &CalloutKind,
        raw_kind: Option<&str>,
    ) -> Option<&CalloutPersonalizado> {
        if let Some(raw) = raw_kind
            && let Some(found) = self.buscar(raw)
        {
            return Some(found);
        }
        if let Some(found) = self.buscar(kind.clave()) {
            return Some(found);
        }
        let alias_integrados: &[&str] = match kind {
            CalloutKind::Nota => &["note", "nota", "info"],
            CalloutKind::Consejo => &["tip", "hint", "consejo"],
            CalloutKind::Importante => &["important", "importante"],
            CalloutKind::Advertencia => &["warning", "advertencia", "aviso"],
            CalloutKind::Peligro => &["danger", "caution", "error", "peligro"],
            CalloutKind::Otro(_) => &[],
        };
        for a in alias_integrados {
            if let Some(found) = self.buscar(a) {
                return Some(found);
            }
        }
        None
    }

    /// Agrega o reemplaza un tipo personalizado por su clave `tipo`.
    pub fn upsert(&mut self, mut def: CalloutPersonalizado) {
        def.tipo = sanitizar_tipo(&def.tipo);
        if def.tipo.is_empty() {
            return;
        }
        def.alias = def
            .alias
            .into_iter()
            .map(|a| sanitizar_tipo(&a))
            .filter(|a| !a.is_empty() && *a != def.tipo)
            .collect();
        def.color = parsear_color_callout(&def.color).unwrap_or_else(|| "#60a5fa".into());
        if let Some(slot) = self
            .tipos
            .iter_mut()
            .find(|t| t.tipo.eq_ignore_ascii_case(&def.tipo))
        {
            *slot = def;
        } else {
            self.tipos.push(def);
        }
    }

    pub fn a_yaml(&self) -> String {
        let mut out =
            String::from("# Orbital: callouts personalizados (078).\nformat_version: 1\n");
        if self.tipos.is_empty() {
            out.push_str("tipos: []\n");
            return out;
        }
        out.push_str("tipos:\n");
        for t in &self.tipos {
            out.push_str(&format!("  - tipo: \"{}\"\n", esc(&t.tipo)));
            if !t.alias.is_empty() {
                let lista = t
                    .alias
                    .iter()
                    .map(|a| format!("\"{}\"", esc(a)))
                    .collect::<Vec<_>>()
                    .join(", ");
                out.push_str(&format!("    alias: [{lista}]\n"));
            }
            if !t.titulo.is_empty() {
                out.push_str(&format!("    titulo: \"{}\"\n", esc(&t.titulo)));
            }
            if t.sin_titulo {
                out.push_str("    sin_titulo: true\n");
            }
            if !t.icono.is_empty() {
                out.push_str(&format!("    icono: \"{}\"\n", esc(&t.icono)));
            }
            out.push_str(&format!("    color: \"{}\"\n", esc(&t.color)));
            if t.boton_copiar {
                out.push_str("    boton_copiar: true\n");
            }
        }
        out
    }

    pub fn desde_yaml(texto: &str) -> Result<Self, String> {
        let mut cfg = Self::default();
        let mut cur: Option<CalloutPersonalizado> = None;

        let flush = |cfg: &mut Self, cur: &mut Option<CalloutPersonalizado>| {
            if let Some(item) = cur.take()
                && !item.tipo.is_empty()
            {
                cfg.upsert(item);
            }
        };

        for raw in texto.lines() {
            let trimmed = raw.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            let indent = raw.len() - raw.trim_start().len();
            if indent == 0 {
                flush(&mut cfg, &mut cur);
                if let Some((k, v)) = trimmed.split_once(':')
                    && k.trim() == "format_version"
                {
                    let ver: u32 = unesc(v)
                        .parse()
                        .map_err(|_| format!("format_version inválido: {v}"))?;
                    if ver > 1 {
                        return Err(format!("callouts.yaml versión futura ({ver})"));
                    }
                }
                continue;
            }
            if let Some(after) = trimmed.strip_prefix("- ") {
                flush(&mut cfg, &mut cur);
                let mut item = CalloutPersonalizado {
                    tipo: String::new(),
                    alias: Vec::new(),
                    titulo: String::new(),
                    sin_titulo: false,
                    icono: String::new(),
                    color: "#60a5fa".into(),
                    boton_copiar: false,
                };
                if let Some((k, v)) = after.split_once(':') {
                    aplicar_campo_yaml(&mut item, k.trim(), v.trim());
                }
                cur = Some(item);
            } else if let Some(item) = &mut cur
                && let Some((k, v)) = trimmed.split_once(':')
            {
                aplicar_campo_yaml(item, k.trim(), v.trim());
            }
        }
        flush(&mut cfg, &mut cur);
        Ok(cfg)
    }

    /// Exporta las definiciones al formato JSON compatible con Obsidian Admonition.
    pub fn exportar_json(&self) -> String {
        let mut out = String::from("{\n");
        for (idx, t) in self.tipos.iter().enumerate() {
            let (r, g, b) = hex_a_rgb(&t.color).unwrap_or((96, 165, 250));
            out.push_str(&format!("  \"{}\": {{\n", esc_json(&t.tipo)));
            out.push_str(&format!("    \"type\": \"{}\",\n", esc_json(&t.tipo)));
            if !t.titulo.is_empty() {
                out.push_str(&format!("    \"title\": \"{}\",\n", esc_json(&t.titulo)));
            }
            if !t.icono.is_empty() {
                out.push_str(&format!(
                    "    \"icon\": {{ \"name\": \"{}\", \"type\": \"orbital\" }},\n",
                    esc_json(&t.icono)
                ));
            }
            out.push_str(&format!("    \"color\": \"{r}, {g}, {b}\",\n"));
            out.push_str(&format!("    \"noTitle\": {},\n", t.sin_titulo));
            out.push_str(&format!("    \"copy\": {}\n", t.boton_copiar));
            out.push_str(if idx + 1 < self.tipos.len() {
                "  },\n"
            } else {
                "  }\n"
            });
        }
        out.push('}');
        out
    }

    /// Importa definiciones desde JSON compatible con Obsidian Admonition (objeto mapa o arreglo).
    pub fn importar_json(texto: &str) -> Result<Vec<CalloutPersonalizado>, String> {
        let val = parse_json(texto)?;
        let mut out = Vec::new();
        match val {
            JsonVal::Obj(entries) => {
                // Soporta tanto un único objeto `{ "type": "lore", ... }` como un mapa `{ "lore": { ... } }`.
                if entries.iter().any(|(k, _)| k == "type") {
                    if let Some(def) = json_obj_a_callout(None, &entries) {
                        out.push(def);
                    }
                } else {
                    for (k, v) in entries {
                        if let JsonVal::Obj(sub) = v
                            && let Some(def) = json_obj_a_callout(Some(&k), &sub)
                        {
                            out.push(def);
                        }
                    }
                }
            }
            JsonVal::Arr(items) => {
                for item in items {
                    if let JsonVal::Obj(sub) = item
                        && let Some(def) = json_obj_a_callout(None, &sub)
                    {
                        out.push(def);
                    }
                }
            }
            _ => return Err("Se esperaba un objeto o arreglo JSON".into()),
        }
        if out.is_empty() {
            return Err("No se encontraron definiciones de callouts válidas en el JSON".into());
        }
        Ok(out)
    }
}

fn aplicar_campo_yaml(item: &mut CalloutPersonalizado, k: &str, v_raw: &str) {
    let v = unesc(v_raw);
    match k {
        "tipo" | "type" => item.tipo = sanitizar_tipo(&v),
        "titulo" | "title" => item.titulo = v,
        "sin_titulo" | "no_title" | "noTitle" => {
            item.sin_titulo = matches!(v.to_ascii_lowercase().as_str(), "true" | "si" | "sí" | "1");
        }
        "icono" | "icon" => item.icono = v.trim().to_ascii_lowercase(),
        "color" => {
            if let Some(hex) = parsear_color_callout(&v) {
                item.color = hex;
            }
        }
        "boton_copiar" | "copy" => {
            item.boton_copiar =
                matches!(v.to_ascii_lowercase().as_str(), "true" | "si" | "sí" | "1");
        }
        "alias" | "aliases" => {
            let t = v_raw.trim();
            let inner = t
                .strip_prefix('[')
                .and_then(|s| s.strip_suffix(']'))
                .unwrap_or(t);
            item.alias = inner
                .split(',')
                .map(|s| sanitizar_tipo(&unesc(s)))
                .filter(|s| !s.is_empty())
                .collect();
        }
        _ => {}
    }
}

/// Normaliza un identificador de tipo de callout (`[a-z0-9_-]`).
pub fn sanitizar_tipo(s: &str) -> String {
    s.trim()
        .to_ascii_lowercase()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else if c.is_whitespace() {
                '-'
            } else {
                '\0'
            }
        })
        .filter(|&c| c != '\0')
        .collect()
}

/// Acepta `#rrggbb`, `#rgb` o una tríada RGB de Obsidian Admonition (`"255, 140, 198"`).
pub fn parsear_color_callout(raw: &str) -> Option<String> {
    let s = raw.trim();
    if let Some(hex) = normalizar_color(s) {
        return Some(hex);
    }
    let clean = s
        .strip_prefix("rgb(")
        .and_then(|x| x.strip_suffix(')'))
        .unwrap_or(s);
    let parts: Vec<&str> = clean.split(',').map(str::trim).collect();
    if parts.len() == 3 {
        let r: u8 = parts[0].parse().ok()?;
        let g: u8 = parts[1].parse().ok()?;
        let b: u8 = parts[2].parse().ok()?;
        return Some(format!("#{r:02x}{g:02x}{b:02x}"));
    }
    None
}

/// Convierte `#rrggbb` a `(r, g, b)`.
pub fn hex_a_rgb(hex: &str) -> Option<(u8, u8, u8)> {
    let s = hex.trim().strip_prefix('#')?;
    if s.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&s[0..2], 16).ok()?;
    let g = u8::from_str_radix(&s[2..4], 16).ok()?;
    let b = u8::from_str_radix(&s[4..6], 16).ok()?;
    Some((r, g, b))
}

/// Detecta si el lenguaje de un bloque cercado corresponde a `ad-<tipo>`.
pub fn tipo_admonition(lang: &str) -> Option<&str> {
    let l = lang.trim();
    if l.len() > 3 && l[..3].eq_ignore_ascii_case("ad-") {
        let tipo = l[3..].trim();
        if !tipo.is_empty() && !tipo.contains(char::is_whitespace) {
            return Some(tipo);
        }
    }
    None
}

/// Resultado de analizar un bloque ```` ```ad-<tipo> ````.
#[derive(Clone, Debug, PartialEq)]
pub struct AdmonitionParsed {
    pub kind: CalloutKind,
    pub title: String,
    pub folded: Option<bool>,
    pub body: Vec<Block>,
    pub extra: CalloutExtra,
}

/// Parsea un bloque de código ```` ```ad-<tipo> ```` en un callout estructurado.
pub fn parsear_admonition(tipo_raw: &str, text: &str) -> AdmonitionParsed {
    let raw_kind = tipo_raw.trim().to_ascii_lowercase();
    let kind = CalloutKind::parse(&raw_kind);

    let mut title_opt: Option<String> = None;
    let mut folded: Option<bool> = None;
    let mut icono: Option<String> = None;
    let mut color: Option<String> = None;
    let mut metadata: Option<String> = None;
    let mut boton_copiar: Option<bool> = None;

    let mut body_offset = 0usize;
    let mut vio_directiva = false;
    let mut cursor = 0usize;
    for linea in text.split_inclusive('\n') {
        let sin_nl = linea.trim_end_matches(['\r', '\n']);
        let trimmed = sin_nl.trim();
        if trimmed.is_empty() {
            if vio_directiva {
                body_offset = cursor + linea.len();
            }
            break;
        }
        if let Some((clave, valor)) = sin_nl.split_once(':') {
            let k = clave.trim().to_ascii_lowercase();
            let v = valor.trim();
            let reconocida = match k.as_str() {
                "title" | "titulo" | "título" => {
                    title_opt = Some(v.to_owned());
                    true
                }
                "collapse" | "plegado" => {
                    folded = match v.to_ascii_lowercase().as_str() {
                        "open" | "abierto" => Some(false),
                        "closed" | "close" | "cerrado" => Some(true),
                        "none" | "ninguno" => None,
                        _ => Some(true),
                    };
                    true
                }
                "icon" | "icono" | "ícono" => {
                    if !v.is_empty() {
                        icono = Some(v.to_ascii_lowercase());
                    }
                    true
                }
                "color" => {
                    if let Some(hex) = parsear_color_callout(v) {
                        color = Some(hex);
                    }
                    true
                }
                "metadata" | "metadatos" => {
                    if !v.is_empty() {
                        metadata = Some(v.to_owned());
                    }
                    true
                }
                "copy" | "copiar" => {
                    boton_copiar = Some(matches!(
                        v.to_ascii_lowercase().as_str(),
                        "true" | "si" | "sí" | "1" | ""
                    ));
                    true
                }
                _ => false,
            };
            if reconocida {
                vio_directiva = true;
                cursor += linea.len();
                body_offset = cursor;
                continue;
            }
        }
        break;
    }

    let raw_body = text[body_offset..].trim_end_matches('\n').to_owned();
    let body = if raw_body.trim().is_empty() {
        Vec::new()
    } else {
        render_markdown(&raw_body).blocks
    };

    let (titulo_explicito, sin_titulo, title) = match title_opt {
        Some(t) if t.is_empty() => (true, true, String::new()),
        Some(t) => (true, false, t),
        None => (false, false, kind.label()),
    };

    // Sin título no hay barra donde plegar.
    if sin_titulo {
        folded = None;
    }

    AdmonitionParsed {
        kind,
        title,
        folded,
        body,
        extra: CalloutExtra {
            raw_kind,
            titulo_explicito,
            sin_titulo,
            icono,
            color,
            metadata,
            boton_copiar,
            raw_body,
        },
    }
}

/// Opciones de plegado al insertar un callout desde la paleta de comandos.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlegadoInsertar {
    Fijo,
    Abierto,
    Cerrado,
}

/// Construye el bloque Markdown para insertar un callout (`> [!tipo]` o ```` ```ad-tipo ````).
pub fn construir_markdown_callout(
    tipo: &str,
    titulo: &str,
    plegado: PlegadoInsertar,
    formato_bloque: bool,
    cuerpo: &str,
) -> String {
    let t = sanitizar_tipo(tipo);
    let t = if t.is_empty() { "nota" } else { t.as_str() };
    let tit = titulo.trim();
    let cuerpo_limpio = cuerpo.trim_end_matches('\n');

    if formato_bloque {
        let mut out = format!("```ad-{t}\n");
        if !tit.is_empty() {
            out.push_str(&format!("title: {tit}\n"));
        }
        match plegado {
            PlegadoInsertar::Fijo => {}
            PlegadoInsertar::Abierto => out.push_str("collapse: open\n"),
            PlegadoInsertar::Cerrado => out.push_str("collapse: closed\n"),
        }
        if !tit.is_empty() || plegado != PlegadoInsertar::Fijo {
            out.push('\n');
        }
        if cuerpo_limpio.is_empty() {
            out.push_str("Contenido del callout\n");
        } else {
            out.push_str(cuerpo_limpio);
            out.push('\n');
        }
        out.push_str("```\n");
        return out;
    }

    let sufijo = match plegado {
        PlegadoInsertar::Fijo => "",
        PlegadoInsertar::Abierto => "+",
        PlegadoInsertar::Cerrado => "-",
    };
    let mut out = if tit.is_empty() {
        format!("> [!{t}]{sufijo}\n")
    } else {
        format!("> [!{t}]{sufijo} {tit}\n")
    };
    if cuerpo_limpio.is_empty() {
        out.push_str("> Contenido del callout\n");
    } else {
        for l in cuerpo_limpio.lines() {
            if l.is_empty() {
                out.push_str(">\n");
            } else {
                out.push_str("> ");
                out.push_str(l);
                out.push('\n');
            }
        }
    }
    out
}

/// Color por defecto para exportación HTML según el tipo de callout.
pub fn color_defecto_html(kind: &CalloutKind) -> &'static str {
    match kind {
        CalloutKind::Nota => "#60a5fa",
        CalloutKind::Consejo | CalloutKind::Importante => "#38bdf8",
        CalloutKind::Advertencia => "#fbbf24",
        CalloutKind::Peligro => "#f87171",
        CalloutKind::Otro(s) => match s.as_str() {
            "success" | "check" | "done" | "exito" | "éxito" | "hecho" => "#34d399",
            "question" | "help" | "faq" | "pregunta" | "ayuda" | "attention" | "atencion"
            | "atención" => "#fbbf24",
            "failure" | "fail" | "missing" | "fallo" | "error" | "bug" => "#f87171",
            "example" | "ejemplo" => "#a78bfa",
            "quote" | "cite" | "cita" => "#94a3b8",
            "abstract" | "summary" | "tldr" | "resumen" => "#38bdf8",
            _ => "#60a5fa",
        },
    }
}

/// Exporta un callout/admonition a HTML autónomo (con `<details>` si es plegable).
pub fn callout_a_html(
    tipo: &str,
    titulo: &str,
    sin_titulo: bool,
    folded: Option<bool>,
    color_hex: &str,
    metadata: Option<&str>,
    cuerpo_html: &str,
) -> String {
    let mut attrs = format!(
        "class=\"orbital-callout\" data-callout=\"{}\" style=\"--callout-color:{}\"",
        esc_html(tipo),
        esc_html(color_hex),
    );
    if let Some(meta) = metadata
        && !meta.is_empty()
    {
        attrs.push_str(&format!(" data-callout-metadata=\"{}\"", esc_html(meta)));
    }
    if let Some(cerrado) = folded
        && !sin_titulo
    {
        let open = if cerrado { "" } else { " open" };
        format!(
            "<details {attrs}{open}><summary class=\"orbital-callout-title\">{}</summary><div class=\"orbital-callout-body\">{cuerpo_html}</div></details>",
            esc_html(titulo),
        )
    } else if sin_titulo {
        format!("<div {attrs}><div class=\"orbital-callout-body\">{cuerpo_html}</div></div>")
    } else {
        format!(
            "<div {attrs}><div class=\"orbital-callout-title\">{}</div><div class=\"orbital-callout-body\">{cuerpo_html}</div></div>",
            esc_html(titulo),
        )
    }
}

/// Carga `.orbital/callouts.yaml` desde la raíz de la bóveda.
pub fn cargar_config_callouts(raiz: &Path) -> ConfigCallouts {
    let abs = raiz.join(ARCHIVO_CALLOUTS);
    let Ok(texto) = fs::read_to_string(&abs) else {
        return ConfigCallouts::default();
    };
    ConfigCallouts::desde_yaml(&texto).unwrap_or_default()
}

/// Guarda `.orbital/callouts.yaml` de forma atómica con respaldo previo.
pub fn guardar_config_callouts(
    raiz: &Path,
    cfg: &ConfigCallouts,
    ctx: &WriteCtx,
) -> Result<(), VaultError> {
    let abs = raiz.join(ARCHIVO_CALLOUTS);
    if let Some(parent) = abs.parent() {
        fs::create_dir_all(parent)?;
    }
    let body = cfg.a_yaml();
    let bytes = body.as_bytes();
    if let Ok(old) = fs::read(&abs) {
        let rel = RelPath::from_static(ARCHIVO_CALLOUTS);
        let _ = backup(raiz, &rel, &old, hash(bytes), ctx);
    }
    atomic_write(&abs, bytes)?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Helpers mínimos de escape y parser JSON liviano (sin crates extra)
// ---------------------------------------------------------------------------

fn esc(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

fn unesc(s: &str) -> String {
    let t = s.trim();
    if t.len() >= 2
        && ((t.starts_with('"') && t.ends_with('"')) || (t.starts_with('\'') && t.ends_with('\'')))
    {
        t[1..t.len() - 1]
            .replace("\\\"", "\"")
            .replace("\\\\", "\\")
    } else {
        t.to_owned()
    }
}

fn esc_json(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            other => out.push(other),
        }
    }
    out
}

fn esc_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

#[derive(Debug)]
enum JsonVal {
    Null,
    Bool(bool),
    Num,
    Str(String),
    Arr(Vec<JsonVal>),
    Obj(Vec<(String, JsonVal)>),
}

fn json_obj_a_callout(
    clave_externa: Option<&str>,
    entries: &[(String, JsonVal)],
) -> Option<CalloutPersonalizado> {
    let get = |k: &str| entries.iter().find(|(ek, _)| ek == k).map(|(_, v)| v);
    let tipo_raw = match get("type").or_else(|| get("tipo")) {
        Some(JsonVal::Str(s)) if !s.trim().is_empty() => s.as_str(),
        _ => clave_externa?,
    };
    let tipo = sanitizar_tipo(tipo_raw);
    if tipo.is_empty() {
        return None;
    }
    let titulo = match get("title").or_else(|| get("titulo")) {
        Some(JsonVal::Str(s)) => s.clone(),
        _ => String::new(),
    };
    let sin_titulo = matches!(
        get("noTitle").or_else(|| get("sin_titulo")),
        Some(JsonVal::Bool(true))
    );
    let boton_copiar = matches!(
        get("copy").or_else(|| get("boton_copiar")),
        Some(JsonVal::Bool(true))
    );
    let icono = match get("icon").or_else(|| get("icono")) {
        Some(JsonVal::Str(s)) => s.trim().to_ascii_lowercase(),
        Some(JsonVal::Obj(sub)) => sub
            .iter()
            .find(|(k, _)| k == "name")
            .and_then(|(_, v)| match v {
                JsonVal::Str(s) => Some(s.trim().to_ascii_lowercase()),
                _ => None,
            })
            .unwrap_or_default(),
        _ => String::new(),
    };
    let color = match get("color") {
        Some(JsonVal::Str(s)) => parsear_color_callout(s).unwrap_or_else(|| "#60a5fa".into()),
        _ => "#60a5fa".into(),
    };
    let alias = match get("alias").or_else(|| get("aliases")) {
        Some(JsonVal::Arr(arr)) => arr
            .iter()
            .filter_map(|v| match v {
                JsonVal::Str(s) => {
                    let a = sanitizar_tipo(s);
                    (!a.is_empty() && a != tipo).then_some(a)
                }
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    };
    Some(CalloutPersonalizado {
        tipo,
        alias,
        titulo,
        sin_titulo,
        icono,
        color,
        boton_copiar,
    })
}

struct JsonParser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> JsonParser<'a> {
    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_whitespace() {
            self.pos += 1;
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn parse_val(&mut self) -> Result<JsonVal, String> {
        self.skip_ws();
        match self.peek() {
            Some(b'{') => self.parse_obj(),
            Some(b'[') => self.parse_arr(),
            Some(b'"') => self.parse_str().map(JsonVal::Str),
            Some(b't') => self.expect_lit(b"true").map(|()| JsonVal::Bool(true)),
            Some(b'f') => self.expect_lit(b"false").map(|()| JsonVal::Bool(false)),
            Some(b'n') => self.expect_lit(b"null").map(|()| JsonVal::Null),
            Some(b'-' | b'0'..=b'9') => self.parse_num(),
            _ => Err(format!("JSON inesperado en posición {}", self.pos)),
        }
    }

    fn expect_lit(&mut self, lit: &[u8]) -> Result<(), String> {
        if self.bytes[self.pos..].starts_with(lit) {
            self.pos += lit.len();
            Ok(())
        } else {
            Err(format!("Literal JSON inválido en posición {}", self.pos))
        }
    }

    fn parse_str(&mut self) -> Result<String, String> {
        if self.peek() != Some(b'"') {
            return Err("Se esperaba '\"'".into());
        }
        self.pos += 1;
        let mut out = String::new();
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            self.pos += 1;
            match b {
                b'"' => return Ok(out),
                b'\\' => {
                    let Some(&esc) = self.bytes.get(self.pos) else {
                        return Err("Escape JSON incompleto".into());
                    };
                    self.pos += 1;
                    match esc {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'b' => out.push('\u{0008}'),
                        b'f' => out.push('\u{000C}'),
                        b'u' => {
                            let hex = self
                                .bytes
                                .get(self.pos..self.pos + 4)
                                .and_then(|s| std::str::from_utf8(s).ok())
                                .ok_or_else(|| "Escape \\u incompleto".to_owned())?;
                            let code = u32::from_str_radix(hex, 16)
                                .map_err(|_| "Escape \\u inválido".to_owned())?;
                            self.pos += 4;
                            if let Some(c) = char::from_u32(code) {
                                out.push(c);
                            }
                        }
                        other => out.push(other as char),
                    }
                }
                _ => {
                    // Copiar tramo UTF-8 válido.
                    let start = self.pos - 1;
                    while self.pos < self.bytes.len()
                        && self.bytes[self.pos] != b'"'
                        && self.bytes[self.pos] != b'\\'
                    {
                        self.pos += 1;
                    }
                    let chunk = std::str::from_utf8(&self.bytes[start..self.pos])
                        .map_err(|_| "UTF-8 inválido en JSON".to_owned())?;
                    out.push_str(chunk);
                }
            }
        }
        Err("Cadena JSON sin cerrar".into())
    }

    fn parse_num(&mut self) -> Result<JsonVal, String> {
        let start = self.pos;
        while self.pos < self.bytes.len()
            && matches!(
                self.bytes[self.pos],
                b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9'
            )
        {
            self.pos += 1;
        }
        let _ = std::str::from_utf8(&self.bytes[start..self.pos])
            .map_err(|_| "Número JSON inválido".to_owned())?;
        Ok(JsonVal::Num)
    }

    fn parse_arr(&mut self) -> Result<JsonVal, String> {
        self.pos += 1; // '['
        let mut items = Vec::new();
        self.skip_ws();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(JsonVal::Arr(items));
        }
        loop {
            items.push(self.parse_val()?);
            self.skip_ws();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b']') => {
                    self.pos += 1;
                    return Ok(JsonVal::Arr(items));
                }
                _ => return Err("Se esperaba ',' o ']' en arreglo JSON".into()),
            }
        }
    }

    fn parse_obj(&mut self) -> Result<JsonVal, String> {
        self.pos += 1; // '{'
        let mut entries = Vec::new();
        self.skip_ws();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(JsonVal::Obj(entries));
        }
        loop {
            self.skip_ws();
            let k = self.parse_str()?;
            self.skip_ws();
            if self.peek() != Some(b':') {
                return Err("Se esperaba ':' en objeto JSON".into());
            }
            self.pos += 1;
            let v = self.parse_val()?;
            entries.push((k, v));
            self.skip_ws();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b'}') => {
                    self.pos += 1;
                    return Ok(JsonVal::Obj(entries));
                }
                _ => return Err("Se esperaba ',' o '}' en objeto JSON".into()),
            }
        }
    }
}

fn parse_json(texto: &str) -> Result<JsonVal, String> {
    let mut p = JsonParser {
        bytes: texto.as_bytes(),
        pos: 0,
    };
    let v = p.parse_val()?;
    p.skip_ws();
    if p.pos != p.bytes.len() {
        return Err("Caracteres sobrantes al final del JSON".into());
    }
    Ok(v)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parsea_admonition_con_todas_las_opciones() {
        let src = "title: Magia antigua\ncollapse: closed\nicon: star\ncolor: 255, 140, 198\nmetadata: rpg\ncopy: true\n\nTexto **en negrita**.\n\n- Ítem 1\n";
        let ad = parsear_admonition("lore", src);
        assert_eq!(ad.kind, CalloutKind::Otro("lore".into()));
        assert_eq!(ad.title, "Magia antigua");
        assert_eq!(ad.folded, Some(true));
        assert!(!ad.extra.sin_titulo);
        assert_eq!(ad.extra.icono.as_deref(), Some("star"));
        assert_eq!(ad.extra.color.as_deref(), Some("#ff8cc6"));
        assert_eq!(ad.extra.metadata.as_deref(), Some("rpg"));
        assert_eq!(ad.extra.boton_copiar, Some(true));
        assert_eq!(ad.body.len(), 2);
        assert!(ad.extra.raw_body.contains("Texto **en negrita**."));
    }

    #[test]
    fn parsea_admonition_sin_titulo() {
        let ad = parsear_admonition("note", "title:\nSolo contenido\n");
        assert!(ad.extra.sin_titulo);
        assert_eq!(ad.title, "");
        assert_eq!(ad.folded, None);
        assert_eq!(ad.body.len(), 1);
    }

    #[test]
    fn roundtrip_yaml_y_json_obsidian() {
        let mut cfg = ConfigCallouts::default();
        cfg.upsert(CalloutPersonalizado {
            tipo: "lore".into(),
            alias: vec!["historia".into()],
            titulo: "Crónica".into(),
            sin_titulo: false,
            icono: "book".into(),
            color: "#c099ff".into(),
            boton_copiar: true,
        });
        let yaml = cfg.a_yaml();
        let parsed = ConfigCallouts::desde_yaml(&yaml).unwrap();
        assert_eq!(parsed, cfg);
        assert!(parsed.buscar("HISTORIA").is_some());

        let json = cfg.exportar_json();
        let imp = ConfigCallouts::importar_json(&json).unwrap();
        assert_eq!(imp.len(), 1);
        assert_eq!(imp[0].tipo, "lore");
        assert_eq!(imp[0].titulo, "Crónica");
        assert_eq!(imp[0].color, "#c099ff");
        assert!(imp[0].boton_copiar);
    }

    #[test]
    fn importa_json_nativo_de_obsidian_admonition() {
        let json = r#"{
            "dnd": {
                "type": "dnd",
                "title": "Regla D&D",
                "icon": { "name": "dragon", "type": "rpg" },
                "color": "220, 38, 38",
                "noTitle": false,
                "copy": true
            }
        }"#;
        let lista = ConfigCallouts::importar_json(json).unwrap();
        assert_eq!(lista.len(), 1);
        assert_eq!(lista[0].tipo, "dnd");
        assert_eq!(lista[0].icono, "dragon");
        assert_eq!(lista[0].color, "#dc2626");
        assert!(lista[0].boton_copiar);
    }

    #[test]
    fn construye_markdown_callout_y_admonition() {
        let md = construir_markdown_callout(
            "consejo",
            "Atajo",
            PlegadoInsertar::Cerrado,
            false,
            "Línea 1\nLínea 2",
        );
        assert_eq!(md, "> [!consejo]- Atajo\n> Línea 1\n> Línea 2\n");

        let blk =
            construir_markdown_callout("lore", "Origen", PlegadoInsertar::Abierto, true, "Texto");
        assert!(blk.starts_with("```ad-lore\ntitle: Origen\ncollapse: open\n\nTexto\n```"));
    }
}
