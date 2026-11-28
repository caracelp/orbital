//! Ajustes de estilo y snippets CSS GTK con bloques `/* @settings ... */` (070).
//!
//! Guarda las preferencias visuales de la bóveda en `.orbital/estilos.yaml` (sincronizado con
//! Google Drive) y permite extenderlas con snippets en `.orbital/estilos/*.css` cuyas directivas
//! `/* @settings ... */` generan controles dinámicos en Preferencias.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use crate::entry::RelPath;
use crate::error::VaultError;
use crate::write::{WriteCtx, atomic_write, backup, hash};

/// Archivo de ajustes visuales dentro de `.orbital/`.
pub const ARCHIVO_ESTILOS: &str = ".orbital/estilos.yaml";
/// Carpeta de snippets CSS GTK propios dentro de `.orbital/`.
pub const CARPETA_ESTILOS: &str = ".orbital/estilos";

/// Presets de color de acento (todos con contraste WCAG AA ≥ 4,5:1 sobre fondo oscuro).
pub const PRESETS_ACENTO: &[(&str, &str)] = &[
    ("Rosa Orbital", "#ff8cc6"),
    ("Lavanda", "#c099ff"),
    ("Celeste", "#7dcfff"),
    ("Menta", "#6ee7b7"),
    ("Ámbar", "#fbbf24"),
    ("Coral", "#fb7185"),
];

/// Presets de fondo oscuro.
pub const PRESETS_FONDO: &[(&str, &str)] = &[
    ("Oscuro Orbital", "#161618"),
    ("Grafito", "#1c1d24"),
    ("Medianoche", "#12151f"),
    ("Pizarra cálida", "#1a1716"),
];

/// Configuración de apariencia de la bóveda (`.orbital/estilos.yaml`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EstilosConfig {
    /// Color de acento en hex `#rrggbb` (`None` = Rosa Orbital `#ff8cc6`).
    pub acento: Option<String>,
    /// Color de fondo principal `#rrggbb` (`None` = `#161618`).
    pub fondo: Option<String>,
    /// Familia tipográfica de Lectura (vacío = fuente del sistema).
    pub fuente_lectura: String,
    /// Tamaño de letra de Lectura en px (`None` = predeterminado; rango `12..=26`).
    pub tamano_lectura: Option<u8>,
    /// Familia tipográfica de Código (vacío = monospace del sistema).
    pub fuente_codigo: String,
    /// Tamaño de letra de Código en px (`None` = predeterminado; rango `11..=24`).
    pub tamano_codigo: Option<u8>,
    /// Radio de bordes de botones/tarjetas en px (`None` = predeterminado; rango `0..=18`).
    pub radio_bordes: Option<u8>,
    /// Nombres de archivos `.css` activos dentro de `.orbital/estilos/`.
    pub snippets_activos: Vec<String>,
    /// Valores elegidos para controles `/* @settings */` (`id_control -> valor`).
    pub valores_snippets: BTreeMap<String, String>,
}

/// Tipo de control declarado en un bloque `/* @settings ... */`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TipoControlEstilo {
    Encabezado,
    Color,
    Texto,
    Numero { min: i32, max: i32, unidad: String },
    Elegir(Vec<String>),
    Interruptor,
}

/// Un control generado dinámicamente desde un snippet `.css`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ControlEstilo {
    pub id: String,
    pub titulo: String,
    pub descripcion: String,
    pub tipo: TipoControlEstilo,
    pub defecto: String,
}

/// Un snippet CSS encontrado en `.orbital/estilos/*.css`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SnippetEstilo {
    pub archivo: String,
    pub nombre: String,
    pub css: String,
    pub controles: Vec<ControlEstilo>,
}

impl EstilosConfig {
    pub fn es_predeterminado(&self) -> bool {
        *self == Self::default()
    }

    pub fn a_yaml(&self) -> String {
        let mut out = String::from("# Orbital: ajustes de estilo (070).\nformat_version: 1\n");
        if let Some(a) = &self.acento {
            out.push_str(&format!("acento: \"{}\"\n", esc(a)));
        }
        if let Some(f) = &self.fondo {
            out.push_str(&format!("fondo: \"{}\"\n", esc(f)));
        }
        if !self.fuente_lectura.trim().is_empty() {
            out.push_str(&format!(
                "fuente_lectura: \"{}\"\n",
                esc(self.fuente_lectura.trim())
            ));
        }
        if let Some(t) = self.tamano_lectura {
            out.push_str(&format!("tamano_lectura: {t}\n"));
        }
        if !self.fuente_codigo.trim().is_empty() {
            out.push_str(&format!(
                "fuente_codigo: \"{}\"\n",
                esc(self.fuente_codigo.trim())
            ));
        }
        if let Some(t) = self.tamano_codigo {
            out.push_str(&format!("tamano_codigo: {t}\n"));
        }
        if let Some(r) = self.radio_bordes {
            out.push_str(&format!("radio_bordes: {r}\n"));
        }
        if !self.snippets_activos.is_empty() {
            out.push_str("snippets_activos:\n");
            for s in &self.snippets_activos {
                out.push_str(&format!("  - \"{}\"\n", esc(s)));
            }
        }
        if !self.valores_snippets.is_empty() {
            out.push_str("valores_snippets:\n");
            for (k, v) in &self.valores_snippets {
                out.push_str(&format!("  {}: \"{}\"\n", k, esc(v)));
            }
        }
        out
    }

    pub fn desde_yaml(texto: &str) -> Result<Self, String> {
        let mut cfg = Self::default();
        let mut seccion = "";
        for raw in texto.lines() {
            let trimmed = raw.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            if !raw.starts_with(' ') && !raw.starts_with('\t') {
                seccion = "";
                if let Some((k, v)) = trimmed.split_once(':') {
                    let k = k.trim();
                    let v = unesc(v.trim());
                    match k {
                        "format_version" => {
                            let ver: u32 = v
                                .parse()
                                .map_err(|_| format!("format_version inválido: {v}"))?;
                            if ver > 1 {
                                return Err(format!("estilos.yaml versión futura ({ver})"));
                            }
                        }
                        "acento" => {
                            cfg.acento = crate::iconos_catalogo::normalizar_color(&v);
                        }
                        "fondo" => {
                            cfg.fondo = crate::iconos_catalogo::normalizar_color(&v);
                        }
                        "fuente_lectura" => cfg.fuente_lectura = v,
                        "tamano_lectura" => {
                            if let Ok(n) = v.parse::<u8>() {
                                cfg.tamano_lectura = Some(n.clamp(12, 26));
                            }
                        }
                        "fuente_codigo" => cfg.fuente_codigo = v,
                        "tamano_codigo" => {
                            if let Ok(n) = v.parse::<u8>() {
                                cfg.tamano_codigo = Some(n.clamp(11, 24));
                            }
                        }
                        "radio_bordes" => {
                            if let Ok(n) = v.parse::<u8>() {
                                cfg.radio_bordes = Some(n.clamp(0, 18));
                            }
                        }
                        "snippets_activos" => seccion = "snippets_activos",
                        "valores_snippets" => seccion = "valores_snippets",
                        _ => {}
                    }
                }
                continue;
            }
            match seccion {
                "snippets_activos" => {
                    if let Some(rest) = trimmed.strip_prefix("- ") {
                        let s = unesc(rest.trim());
                        if !s.is_empty() && !cfg.snippets_activos.contains(&s) {
                            cfg.snippets_activos.push(s);
                        }
                    }
                }
                "valores_snippets" => {
                    if let Some((k, v)) = trimmed.split_once(':') {
                        let k = k.trim();
                        if !k.is_empty() {
                            cfg.valores_snippets.insert(k.to_owned(), unesc(v.trim()));
                        }
                    }
                }
                _ => {}
            }
        }
        Ok(cfg)
    }
}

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

/// Parsea bloques `/* @settings ... */` dentro de un archivo CSS GTK (inspirado en
/// `obsidian-style-settings`).
pub fn parse_settings_css(archivo: &str, css: &str) -> SnippetEstilo {
    let mut nombre = archivo.strip_suffix(".css").unwrap_or(archivo).to_owned();
    let mut controles = Vec::new();

    let mut rest = css;
    while let Some(a) = rest.find("/*") {
        let after = &rest[a + 2..];
        let Some(z) = after.find("*/") else { break };
        let bloque = after[..z].trim();
        rest = &after[z + 2..];
        let Some(yaml_body) = bloque.strip_prefix("@settings") else {
            continue;
        };
        parsear_bloque_settings(yaml_body, &mut nombre, &mut controles);
    }

    SnippetEstilo {
        archivo: archivo.to_owned(),
        nombre,
        css: css.to_owned(),
        controles,
    }
}

fn parsear_bloque_settings(
    yaml_body: &str,
    nombre: &mut String,
    controles: &mut Vec<ControlEstilo>,
) {
    let mut en_settings = false;
    let mut cur_id = String::new();
    let mut cur_title = String::new();
    let mut cur_desc = String::new();
    let mut cur_type = String::new();
    let mut cur_default = String::new();
    let mut cur_min: i32 = 0;
    let mut cur_max: i32 = 100;
    let mut cur_unit = String::new();
    let mut cur_options: Vec<String> = Vec::new();
    let mut en_options = false;

    let flush = |controles: &mut Vec<ControlEstilo>,
                 id: &mut String,
                 title: &mut String,
                 desc: &mut String,
                 typ: &mut String,
                 def: &mut String,
                 min: &mut i32,
                 max: &mut i32,
                 unit: &mut String,
                 opts: &mut Vec<String>| {
        if id.is_empty() && title.is_empty() {
            return;
        }
        let tipo = match typ.to_ascii_lowercase().as_str() {
            "heading" => TipoControlEstilo::Encabezado,
            "variable-color" | "color" => TipoControlEstilo::Color,
            "variable-number" | "variable-number-slider" | "number" => TipoControlEstilo::Numero {
                min: *min,
                max: *max,
                unidad: std::mem::take(unit),
            },
            "variable-select" | "class-select" | "select" => {
                TipoControlEstilo::Elegir(std::mem::take(opts))
            }
            "class-toggle" | "toggle" => TipoControlEstilo::Interruptor,
            _ => TipoControlEstilo::Texto,
        };
        controles.push(ControlEstilo {
            id: std::mem::take(id),
            titulo: if title.is_empty() {
                String::new()
            } else {
                std::mem::take(title)
            },
            descripcion: std::mem::take(desc),
            tipo,
            defecto: std::mem::take(def),
        });
        typ.clear();
        *min = 0;
        *max = 100;
        unit.clear();
        opts.clear();
    };

    for raw in yaml_body.lines() {
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let indent = raw.len() - raw.trim_start().len();
        if indent == 0 {
            en_options = false;
            if let Some((k, v)) = trimmed.split_once(':') {
                match k.trim() {
                    "name" => {
                        let n = unesc(v.trim());
                        if !n.is_empty() {
                            *nombre = n;
                        }
                    }
                    "settings" => en_settings = true,
                    _ => {}
                }
            }
            continue;
        }
        if !en_settings {
            continue;
        }
        if let Some(after_dash) = trimmed.strip_prefix("- ") {
            if en_options && indent >= 6 && !after_dash.contains(':') {
                cur_options.push(unesc(after_dash.trim()));
                continue;
            }
            en_options = false;
            flush(
                controles,
                &mut cur_id,
                &mut cur_title,
                &mut cur_desc,
                &mut cur_type,
                &mut cur_default,
                &mut cur_min,
                &mut cur_max,
                &mut cur_unit,
                &mut cur_options,
            );
            if let Some((k, v)) = after_dash.split_once(':') {
                aplicar_prop_control(
                    k.trim(),
                    v.trim(),
                    &mut cur_id,
                    &mut cur_title,
                    &mut cur_desc,
                    &mut cur_type,
                    &mut cur_default,
                    &mut cur_min,
                    &mut cur_max,
                    &mut cur_unit,
                    &mut cur_options,
                    &mut en_options,
                );
            }
        } else if let Some((k, v)) = trimmed.split_once(':') {
            en_options = false;
            aplicar_prop_control(
                k.trim(),
                v.trim(),
                &mut cur_id,
                &mut cur_title,
                &mut cur_desc,
                &mut cur_type,
                &mut cur_default,
                &mut cur_min,
                &mut cur_max,
                &mut cur_unit,
                &mut cur_options,
                &mut en_options,
            );
        }
    }
    flush(
        controles,
        &mut cur_id,
        &mut cur_title,
        &mut cur_desc,
        &mut cur_type,
        &mut cur_default,
        &mut cur_min,
        &mut cur_max,
        &mut cur_unit,
        &mut cur_options,
    );
}

#[allow(clippy::too_many_arguments)]
fn aplicar_prop_control(
    k: &str,
    v_raw: &str,
    id: &mut String,
    title: &mut String,
    desc: &mut String,
    typ: &mut String,
    def: &mut String,
    min: &mut i32,
    max: &mut i32,
    unit: &mut String,
    opts: &mut Vec<String>,
    en_options: &mut bool,
) {
    let v = unesc(v_raw);
    match k {
        "id" => *id = v,
        "title" => *title = v,
        "description" => *desc = v,
        "type" => *typ = v,
        "default" => *def = v,
        "min" => {
            if let Ok(n) = v.parse::<i32>() {
                *min = n;
            }
        }
        "max" => {
            if let Ok(n) = v.parse::<i32>() {
                *max = n;
            }
        }
        "format" | "unit" => *unit = v,
        "options" => {
            let t = v_raw.trim();
            if t.starts_with('[') && t.ends_with(']') {
                for item in t[1..t.len() - 1].split(',') {
                    let s = unesc(item.trim());
                    if !s.is_empty() {
                        opts.push(s);
                    }
                }
            } else {
                *en_options = true;
            }
        }
        _ => {}
    }
}

/// Genera el CSS GTK efectivo para aplicar con prioridad `USER` sobre el tema base de Orbital.
pub fn generar_css(cfg: &EstilosConfig, snippets: &[SnippetEstilo]) -> String {
    let mut out = String::new();
    let mut root_vars = Vec::new();
    let mut define_colors = Vec::new();

    if let Some(acento) = &cfg.acento {
        root_vars.push(format!("  --accent-color: {acento};"));
        root_vars.push(format!("  --link-fg: {acento};"));
        define_colors.push(format!("@define-color accent_color {acento};"));
        define_colors.push(format!("@define-color link_fg {acento};"));
        out.push_str(&format!(
            "*:focus-visible {{ outline-color: {acento}; }}\n\
             .orbital-planet, .orbital-pink {{ color: {acento}; }}\n\
             button.orbital-iconbtn:hover, button.orbital-iconbtn:checked {{ color: {acento}; }}\n"
        ));
    }
    if let Some(fondo) = &cfg.fondo {
        root_vars.push(format!("  --view-bg-color: {fondo};"));
        root_vars.push(format!("  --window-bg-color: {fondo};"));
        define_colors.push(format!("@define-color view_bg_color {fondo};"));
        define_colors.push(format!("@define-color window_bg_color {fondo};"));
    }

    // Variables de controles `@settings` de snippets activos.
    for sn in snippets {
        if !cfg.snippets_activos.iter().any(|a| a == &sn.archivo) {
            continue;
        }
        for c in &sn.controles {
            if c.id.is_empty() || matches!(c.tipo, TipoControlEstilo::Encabezado) {
                continue;
            }
            let val = cfg
                .valores_snippets
                .get(&c.id)
                .map(String::as_str)
                .unwrap_or(c.defecto.as_str())
                .trim();
            if val.is_empty() {
                continue;
            }
            match &c.tipo {
                TipoControlEstilo::Color => {
                    if let Some(hex) = crate::iconos_catalogo::normalizar_color(val) {
                        root_vars.push(format!("  --{}: {hex};", c.id));
                        define_colors
                            .push(format!("@define-color {} {hex};", c.id.replace('-', "_")));
                    }
                }
                TipoControlEstilo::Numero { unidad, .. } => {
                    let s = if unidad.is_empty() || val.ends_with(unidad.as_str()) {
                        val.to_owned()
                    } else {
                        format!("{val}{unidad}")
                    };
                    root_vars.push(format!("  --{}: {s};", c.id));
                }
                TipoControlEstilo::Texto | TipoControlEstilo::Elegir(_) => {
                    root_vars.push(format!("  --{}: {val};", c.id));
                }
                TipoControlEstilo::Interruptor | TipoControlEstilo::Encabezado => {}
            }
        }
    }

    if !root_vars.is_empty() {
        out.push_str(":root {\n");
        for v in &root_vars {
            out.push_str(v);
            out.push('\n');
        }
        out.push_str("}\n");
    }
    for d in &define_colors {
        out.push_str(d);
        out.push('\n');
    }

    // Tipografía de Lectura
    if !cfg.fuente_lectura.trim().is_empty() || cfg.tamano_lectura.is_some() {
        out.push_str(".orbital-reader {");
        if !cfg.fuente_lectura.trim().is_empty() {
            out.push_str(&format!(
                " font-family: \"{}\", sans-serif;",
                esc(cfg.fuente_lectura.trim())
            ));
        }
        if let Some(px) = cfg.tamano_lectura {
            out.push_str(&format!(" font-size: {px}px;"));
        }
        out.push_str(" }\n");
    }

    // Tipografía de Código
    if !cfg.fuente_codigo.trim().is_empty() || cfg.tamano_codigo.is_some() {
        out.push_str("textview.sourceview, textview.view {");
        if !cfg.fuente_codigo.trim().is_empty() {
            out.push_str(&format!(
                " font-family: \"{}\", monospace;",
                esc(cfg.fuente_codigo.trim())
            ));
        }
        if let Some(px) = cfg.tamano_codigo {
            out.push_str(&format!(" font-size: {px}px;"));
        }
        out.push_str(" }\n");
    }

    if let Some(r) = cfg.radio_bordes {
        out.push_str(&format!(
            "button.orbital-iconbtn, .orbital-carrusel, .orbital-medio {{ border-radius: {r}px; }}\n"
        ));
    }

    // CSS completo de cada snippet activo.
    for sn in snippets {
        if cfg.snippets_activos.iter().any(|a| a == &sn.archivo) {
            out.push('\n');
            out.push_str(&sn.css);
            out.push('\n');
        }
    }

    out
}

/// Carga `.orbital/estilos.yaml` desde la raíz de la bóveda.
pub fn cargar_estilos(raiz: &Path) -> EstilosConfig {
    let abs = raiz.join(ARCHIVO_ESTILOS);
    let Ok(texto) = fs::read_to_string(&abs) else {
        return EstilosConfig::default();
    };
    EstilosConfig::desde_yaml(&texto).unwrap_or_default()
}

/// Escanea y analiza todos los snippets `.css` en `.orbital/estilos/`.
pub fn cargar_snippets(raiz: &Path) -> Vec<SnippetEstilo> {
    let dir = raiz.join(CARPETA_ESTILOS);
    let Ok(rd) = fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut archivos: Vec<_> = rd
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| {
            p.is_file()
                && p.extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| e.eq_ignore_ascii_case("css"))
        })
        .collect();
    archivos.sort();
    archivos
        .into_iter()
        .filter_map(|p| {
            let nombre = p.file_name()?.to_str()?.to_owned();
            let css = fs::read_to_string(&p).ok()?;
            Some(parse_settings_css(&nombre, &css))
        })
        .collect()
}

/// Guarda `.orbital/estilos.yaml` de forma atómica con respaldo previo.
pub fn guardar_estilos(raiz: &Path, cfg: &EstilosConfig, ctx: &WriteCtx) -> Result<(), VaultError> {
    let abs = raiz.join(ARCHIVO_ESTILOS);
    if let Some(parent) = abs.parent() {
        fs::create_dir_all(parent)?;
    }
    let body = cfg.a_yaml();
    let bytes = body.as_bytes();
    if let Ok(old) = fs::read(&abs) {
        let rel = RelPath::from_static(ARCHIVO_ESTILOS);
        let _ = backup(raiz, &rel, &old, hash(bytes), ctx);
    }
    atomic_write(&abs, bytes)?;
    Ok(())
}

/// Normaliza un nombre de archivo de snippet CSS (`kebab-case.css`, sin rutas).
pub fn sanitizar_nombre_snippet(nombre: &str) -> String {
    let base = nombre
        .trim()
        .strip_suffix(".css")
        .or_else(|| nombre.trim().strip_suffix(".CSS"))
        .unwrap_or(nombre.trim());
    let limpio: String = base
        .to_ascii_lowercase()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else if c.is_whitespace() || c == '.' {
                '-'
            } else {
                '\0'
            }
        })
        .filter(|&c| c != '\0')
        .collect();
    let limpio = limpio.trim_matches('-').to_owned();
    if limpio.is_empty() {
        String::new()
    } else {
        format!("{limpio}.css")
    }
}

/// Crea o actualiza un snippet CSS dentro de `.orbital/estilos/` de forma atómica (079).
pub fn guardar_snippet(raiz: &Path, nombre: &str, css: &str) -> Result<String, VaultError> {
    let archivo = sanitizar_nombre_snippet(nombre);
    if archivo.is_empty() {
        return Err(VaultError::Io(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "Nombre de snippet vacío o inválido",
        )));
    }
    let dir = raiz.join(CARPETA_ESTILOS);
    fs::create_dir_all(&dir)?;
    let abs = dir.join(&archivo);
    atomic_write(&abs, css.as_bytes())?;
    Ok(archivo)
}

/// Elimina un snippet CSS dentro de `.orbital/estilos/` (079).
pub fn eliminar_snippet(raiz: &Path, archivo: &str) -> Result<(), VaultError> {
    let limpio = sanitizar_nombre_snippet(archivo);
    if limpio.is_empty() || limpio != archivo {
        return Err(VaultError::Io(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "Nombre de snippet inválido",
        )));
    }
    let abs = raiz.join(CARPETA_ESTILOS).join(&limpio);
    if abs.is_file() {
        fs::remove_file(abs)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_estilos_yaml_y_css_generado() {
        let mut cfg = EstilosConfig {
            acento: Some("#7dcfff".into()),
            fondo: Some("#12151f".into()),
            fuente_lectura: "Inter".into(),
            tamano_lectura: Some(18),
            fuente_codigo: "JetBrains Mono".into(),
            tamano_codigo: Some(15),
            radio_bordes: Some(12),
            snippets_activos: vec!["personal.css".into()],
            valores_snippets: BTreeMap::new(),
        };
        cfg.valores_snippets
            .insert("mi-acento".into(), "#6ee7b7".into());

        let yaml = cfg.a_yaml();
        let parsed = EstilosConfig::desde_yaml(&yaml).unwrap();
        assert_eq!(parsed, cfg);

        let sn = parse_settings_css(
            "personal.css",
            "/* @settings\nname: Mi tema\nsettings:\n  - id: mi-acento\n    title: Acento propio\n    type: variable-color\n    default: '#ff8cc6'\n  - id: tam-titulo\n    title: Tamaño título\n    type: variable-number-slider\n    min: 14\n    max: 32\n    unit: px\n    default: 22\n*/\n.orbital-brand { color: var(--mi-acento); }\n",
        );
        assert_eq!(sn.nombre, "Mi tema");
        assert_eq!(sn.controles.len(), 2);
        assert_eq!(sn.controles[0].tipo, TipoControlEstilo::Color);

        let css = generar_css(&cfg, &[sn]);
        assert!(css.contains("--accent-color: #7dcfff;"));
        assert!(css.contains("--mi-acento: #6ee7b7;"));
        assert!(css.contains("--tam-titulo: 22px;"));
        assert!(css.contains("font-size: 18px;"));
        assert!(css.contains("JetBrains Mono"));
        assert!(css.contains(".orbital-brand"));
    }
}
