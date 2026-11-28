//! Casillas de tarea personalizadas y carpetas coloreadas (079 — inspiración `obsidian-snippetor`).
//!
//! Persiste la configuración visual de estados de tareas (`- [/]`, `- [-]`, `- [!]`, …) y colores
//! de carpetas en el explorador en `.orbital/casillas-carpetas.yaml` (sincronizado con Drive).

use std::fs;
use std::path::Path;

use crate::entry::RelPath;
use crate::error::VaultError;
use crate::iconos_catalogo::normalizar_color;
use crate::write::{WriteCtx, atomic_write, backup, hash};

/// Archivo de configuración dentro de `.orbital/`.
pub const ARCHIVO_CASILLAS_CARPETAS: &str = ".orbital/casillas-carpetas.yaml";

/// Estilo visual de un estado de casilla de tarea (`- [<marca>] texto`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EstiloCasilla {
    /// Carácter único dentro de `[…]` (ej. `'/'`, `'-'`, `'>'`, `'!'`, `'?'`, `'*'`, `'i'`).
    pub marca: char,
    /// Nombre descriptivo para el menú y accesibilidad.
    pub nombre: String,
    /// Símbolo o glifo visible en la insignia de Lectura.
    pub glifo: String,
    /// Color principal de la insignia en hex `#rrggbb`.
    pub color: String,
    /// Color de fondo opcional de la insignia en hex `#rrggbb`.
    pub fondo: Option<String>,
    /// Tacha el texto de la tarea.
    pub tachado: bool,
    /// Muestra el texto de la tarea en negrita.
    pub negrita: bool,
    /// Muestra el texto de la tarea en cursiva.
    pub cursiva: bool,
    /// Atenúa el texto de la tarea.
    pub atenuar: bool,
    /// Evita alternar el estado por clic izquierdo accidental (sigue editable por menú o Código).
    pub bloquear_clic: bool,
}

/// Estilo visual de una carpeta en el explorador lateral.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EstiloCarpeta {
    /// Ruta relativa dentro de la bóveda (ej. `"wiki/proyectos"`), sin `/` al inicio ni al final.
    pub ruta: String,
    /// Color de texto en hex `#rrggbb`.
    pub color_texto: Option<String>,
    /// Color de fondo de la fila en hex `#rrggbb`.
    pub color_fondo: Option<String>,
    /// Si se aplica también a subcarpetas y notas descendientes sin regla más específica.
    pub heredar: bool,
}

/// Configuración de casillas personalizadas y carpetas coloreadas (`.orbital/casillas-carpetas.yaml`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfigCasillasCarpetas {
    /// Estados de tarea personalizados.
    pub casillas: Vec<EstiloCasilla>,
    /// Carpetas con color propio en el explorador.
    pub carpetas: Vec<EstiloCarpeta>,
    /// Radio de borde en píxeles de las filas de carpetas coloreadas (`0..=14`).
    pub radio_borde_carpetas: u8,
    /// Oculta el ícono de las carpetas en el explorador cuando está activo.
    pub ocultar_icono_carpeta: bool,
}

impl Default for ConfigCasillasCarpetas {
    fn default() -> Self {
        Self {
            casillas: presets_casillas(),
            carpetas: Vec::new(),
            radio_borde_carpetas: 6,
            ocultar_icono_carpeta: false,
        }
    }
}

/// Presets de fábrica inspirados en los estados más usados en Obsidian / Snippetor.
pub fn presets_casillas() -> Vec<EstiloCasilla> {
    vec![
        EstiloCasilla {
            marca: '/',
            nombre: "En progreso".into(),
            glifo: "◐".into(),
            color: "#38bdf8".into(),
            fondo: Some("#112c3e".into()),
            tachado: false,
            negrita: false,
            cursiva: false,
            atenuar: false,
            bloquear_clic: false,
        },
        EstiloCasilla {
            marca: '-',
            nombre: "Cancelada".into(),
            glifo: "✕".into(),
            color: "#94a3b8".into(),
            fondo: Some("#25272e".into()),
            tachado: true,
            negrita: false,
            cursiva: false,
            atenuar: true,
            bloquear_clic: false,
        },
        EstiloCasilla {
            marca: '>',
            nombre: "Reprogramada".into(),
            glifo: "➜".into(),
            color: "#c099ff".into(),
            fondo: Some("#291e3e".into()),
            tachado: false,
            negrita: false,
            cursiva: false,
            atenuar: false,
            bloquear_clic: false,
        },
        EstiloCasilla {
            marca: '!',
            nombre: "Importante".into(),
            glifo: "!".into(),
            color: "#fb7185".into(),
            fondo: Some("#3d1824".into()),
            tachado: false,
            negrita: true,
            cursiva: false,
            atenuar: false,
            bloquear_clic: false,
        },
        EstiloCasilla {
            marca: '?',
            nombre: "Pregunta".into(),
            glifo: "?".into(),
            color: "#fbbf24".into(),
            fondo: Some("#382910".into()),
            tachado: false,
            negrita: false,
            cursiva: false,
            atenuar: false,
            bloquear_clic: false,
        },
        EstiloCasilla {
            marca: '*',
            nombre: "Destacada".into(),
            glifo: "★".into(),
            color: "#facc15".into(),
            fondo: Some("#362c0e".into()),
            tachado: false,
            negrita: true,
            cursiva: false,
            atenuar: false,
            bloquear_clic: false,
        },
        EstiloCasilla {
            marca: 'i',
            nombre: "Información".into(),
            glifo: "i".into(),
            color: "#60a5fa".into(),
            fondo: Some("#142642".into()),
            tachado: false,
            negrita: false,
            cursiva: true,
            atenuar: false,
            bloquear_clic: false,
        },
    ]
}

impl ConfigCasillasCarpetas {
    /// Busca la definición de estilo de una casilla por su marca de 1 carácter.
    pub fn buscar_casilla(&self, marca: char) -> Option<&EstiloCasilla> {
        self.casillas.iter().find(|c| c.marca == marca)
    }

    /// Agrega o reemplaza un estilo de casilla por su carácter `marca`.
    pub fn upsert_casilla(&mut self, mut estilo: EstiloCasilla) {
        if estilo.marca.is_control() || matches!(estilo.marca, '[' | ']') {
            return;
        }
        estilo.color = normalizar_color(&estilo.color).unwrap_or_else(|| "#ff8cc6".into());
        estilo.fondo = estilo.fondo.as_deref().and_then(normalizar_color);
        if estilo.glifo.trim().is_empty() {
            estilo.glifo = estilo.marca.to_string();
        }
        if estilo.nombre.trim().is_empty() {
            estilo.nombre = format!("Estado [{}]", estilo.marca);
        }
        if let Some(slot) = self.casillas.iter_mut().find(|c| c.marca == estilo.marca) {
            *slot = estilo;
        } else {
            self.casillas.push(estilo);
        }
    }

    /// Agrega o reemplaza el estilo de una carpeta por su ruta normalizada.
    pub fn upsert_carpeta(&mut self, mut estilo: EstiloCarpeta) {
        estilo.ruta = normalizar_ruta_carpeta(&estilo.ruta);
        if estilo.ruta.is_empty() {
            return;
        }
        estilo.color_texto = estilo.color_texto.as_deref().and_then(normalizar_color);
        estilo.color_fondo = estilo.color_fondo.as_deref().and_then(normalizar_color);
        if estilo.color_texto.is_none() && estilo.color_fondo.is_none() {
            return;
        }
        if let Some(slot) = self.carpetas.iter_mut().find(|c| c.ruta == estilo.ruta) {
            *slot = estilo;
        } else {
            self.carpetas.push(estilo);
        }
    }

    /// Devuelve el índice de la regla de carpeta aplicable a `ruta` (coincidencia exacta primero;
    /// si no, el ancestro más largo con `heredar == true`).
    pub fn resolver_carpeta_idx(&self, ruta: &str, es_carpeta: bool) -> Option<usize> {
        let norm = normalizar_ruta_carpeta(ruta);
        if norm.is_empty() {
            return None;
        }
        if es_carpeta && let Some(idx) = self.carpetas.iter().position(|c| c.ruta == norm) {
            return Some(idx);
        }
        let mut mejor: Option<(usize, usize)> = None;
        for (idx, c) in self.carpetas.iter().enumerate() {
            if !c.heredar {
                continue;
            }
            let pref = format!("{}/", c.ruta);
            if norm.starts_with(&pref) && mejor.is_none_or(|(_, len)| c.ruta.len() > len) {
                mejor = Some((idx, c.ruta.len()));
            }
        }
        mejor.map(|(idx, _)| idx)
    }

    /// CSS GTK dinámico que define las clases `.orbital-carpeta-color-<idx>` para el explorador.
    pub fn generar_css_carpetas(&self) -> String {
        let mut out = String::new();
        let radio = self.radio_borde_carpetas.min(14);
        for (idx, c) in self.carpetas.iter().enumerate() {
            out.push_str(&format!(
                ".orbital-carpeta-color-{idx} {{ border-radius: {radio}px; padding: 2px 6px;"
            ));
            if let Some(bg) = &c.color_fondo {
                out.push_str(&format!(" background-color: {bg};"));
            }
            if let Some(fg) = &c.color_texto {
                out.push_str(&format!(" color: {fg};"));
            }
            out.push_str(" }\n");
            if let Some(fg) = &c.color_texto {
                out.push_str(&format!(
                    ".orbital-carpeta-color-{idx} label {{ color: {fg}; }}\n"
                ));
            }
        }
        out
    }

    /// Genera un snippet CSS reutilizable (guardable en `.orbital/estilos/`) con el estilo actual
    /// de carpetas coloreadas y casillas.
    pub fn generar_css_snippet(&self) -> String {
        let mut out = String::from(
            "/* @settings\nname: Casillas y carpetas (Snippetor)\nsettings:\n  - id: carpeta-radio\n    title: Radio de carpetas\n    type: variable-number-slider\n    min: 0\n    max: 14\n    unit: px\n    default: ",
        );
        out.push_str(&format!("{}\n*/\n\n", self.radio_borde_carpetas.min(14)));
        out.push_str("/* Carpetas coloreadas en el explorador */\n");
        out.push_str(&self.generar_css_carpetas());
        out.push_str("\n/* Insignias de casillas personalizadas */\n");
        for c in &self.casillas {
            let id = format!("{:x}", c.marca as u32);
            out.push_str(&format!(".orbital-task-custom-{id} {{ color: {};", c.color));
            if let Some(bg) = &c.fondo {
                out.push_str(&format!(" background-color: {bg};"));
            }
            out.push_str(" border-radius: 5px; }\n");
        }
        out
    }

    pub fn a_yaml(&self) -> String {
        let mut out = String::from(
            "# Orbital: casillas de tarea y carpetas coloreadas (079).\nformat_version: 1\n",
        );
        out.push_str(&format!(
            "radio_borde_carpetas: {}\n",
            self.radio_borde_carpetas.min(14)
        ));
        if self.ocultar_icono_carpeta {
            out.push_str("ocultar_icono_carpeta: true\n");
        }
        if self.casillas.is_empty() {
            out.push_str("casillas: []\n");
        } else {
            out.push_str("casillas:\n");
            for c in &self.casillas {
                out.push_str(&format!("  - marca: \"{}\"\n", esc(&c.marca.to_string())));
                out.push_str(&format!("    nombre: \"{}\"\n", esc(&c.nombre)));
                out.push_str(&format!("    glifo: \"{}\"\n", esc(&c.glifo)));
                out.push_str(&format!("    color: \"{}\"\n", esc(&c.color)));
                if let Some(bg) = &c.fondo {
                    out.push_str(&format!("    fondo: \"{}\"\n", esc(bg)));
                }
                if c.tachado {
                    out.push_str("    tachado: true\n");
                }
                if c.negrita {
                    out.push_str("    negrita: true\n");
                }
                if c.cursiva {
                    out.push_str("    cursiva: true\n");
                }
                if c.atenuar {
                    out.push_str("    atenuar: true\n");
                }
                if c.bloquear_clic {
                    out.push_str("    bloquear_clic: true\n");
                }
            }
        }
        if !self.carpetas.is_empty() {
            out.push_str("carpetas:\n");
            for f in &self.carpetas {
                out.push_str(&format!("  - ruta: \"{}\"\n", esc(&f.ruta)));
                if let Some(fg) = &f.color_texto {
                    out.push_str(&format!("    color_texto: \"{}\"\n", esc(fg)));
                }
                if let Some(bg) = &f.color_fondo {
                    out.push_str(&format!("    color_fondo: \"{}\"\n", esc(bg)));
                }
                if f.heredar {
                    out.push_str("    heredar: true\n");
                }
            }
        }
        out
    }

    pub fn desde_yaml(texto: &str) -> Result<Self, String> {
        let mut cfg = Self {
            casillas: Vec::new(),
            carpetas: Vec::new(),
            radio_borde_carpetas: 6,
            ocultar_icono_carpeta: false,
        };
        let mut vio_casillas = false;
        let mut seccion = "";
        let mut cur_casilla: Option<EstiloCasilla> = None;
        let mut cur_carpeta: Option<EstiloCarpeta> = None;

        let flush =
            |cfg: &mut Self, c: &mut Option<EstiloCasilla>, f: &mut Option<EstiloCarpeta>| {
                if let Some(item) = c.take()
                    && item.marca != '\0'
                {
                    cfg.upsert_casilla(item);
                }
                if let Some(item) = f.take()
                    && !item.ruta.is_empty()
                {
                    cfg.upsert_carpeta(item);
                }
            };

        for raw in texto.lines() {
            let trimmed = raw.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            let indent = raw.len() - raw.trim_start().len();
            if indent == 0 {
                flush(&mut cfg, &mut cur_casilla, &mut cur_carpeta);
                seccion = "";
                if let Some((k, v)) = trimmed.split_once(':') {
                    let k = k.trim();
                    let v = unesc(v);
                    match k {
                        "format_version" => {
                            let ver: u32 = v
                                .parse()
                                .map_err(|_| format!("format_version inválido: {v}"))?;
                            if ver > 1 {
                                return Err(format!(
                                    "casillas-carpetas.yaml versión futura ({ver})"
                                ));
                            }
                        }
                        "radio_borde_carpetas" => {
                            if let Ok(n) = v.parse::<u8>() {
                                cfg.radio_borde_carpetas = n.min(14);
                            }
                        }
                        "ocultar_icono_carpeta" => {
                            cfg.ocultar_icono_carpeta = parse_bool(&v);
                        }
                        "casillas" => {
                            vio_casillas = true;
                            if v != "[]" {
                                seccion = "casillas";
                            }
                        }
                        "carpetas" if v != "[]" => {
                            seccion = "carpetas";
                        }
                        _ => {}
                    }
                }
                continue;
            }
            match seccion {
                "casillas" => {
                    if let Some(after) = trimmed.strip_prefix("- ") {
                        flush(&mut cfg, &mut cur_casilla, &mut cur_carpeta);
                        let mut item = EstiloCasilla {
                            marca: '\0',
                            nombre: String::new(),
                            glifo: String::new(),
                            color: "#ff8cc6".into(),
                            fondo: None,
                            tachado: false,
                            negrita: false,
                            cursiva: false,
                            atenuar: false,
                            bloquear_clic: false,
                        };
                        if let Some((k, v)) = after.split_once(':') {
                            aplicar_campo_casilla(&mut item, k.trim(), v.trim());
                        }
                        cur_casilla = Some(item);
                    } else if let Some(item) = &mut cur_casilla
                        && let Some((k, v)) = trimmed.split_once(':')
                    {
                        aplicar_campo_casilla(item, k.trim(), v.trim());
                    }
                }
                "carpetas" => {
                    if let Some(after) = trimmed.strip_prefix("- ") {
                        flush(&mut cfg, &mut cur_casilla, &mut cur_carpeta);
                        let mut item = EstiloCarpeta {
                            ruta: String::new(),
                            color_texto: None,
                            color_fondo: None,
                            heredar: false,
                        };
                        if let Some((k, v)) = after.split_once(':') {
                            aplicar_campo_carpeta(&mut item, k.trim(), v.trim());
                        }
                        cur_carpeta = Some(item);
                    } else if let Some(item) = &mut cur_carpeta
                        && let Some((k, v)) = trimmed.split_once(':')
                    {
                        aplicar_campo_carpeta(item, k.trim(), v.trim());
                    }
                }
                _ => {}
            }
        }
        flush(&mut cfg, &mut cur_casilla, &mut cur_carpeta);
        if !vio_casillas {
            cfg.casillas = presets_casillas();
        }
        Ok(cfg)
    }
}

fn aplicar_campo_casilla(item: &mut EstiloCasilla, k: &str, v_raw: &str) {
    let v = unesc(v_raw);
    match k {
        "marca" => {
            if let Some(ch) = v.chars().next() {
                item.marca = ch;
            }
        }
        "nombre" => item.nombre = v,
        "glifo" => item.glifo = v,
        "color" => {
            if let Some(hex) = normalizar_color(&v) {
                item.color = hex;
            }
        }
        "fondo" => item.fondo = normalizar_color(&v),
        "tachado" => item.tachado = parse_bool(&v),
        "negrita" => item.negrita = parse_bool(&v),
        "cursiva" => item.cursiva = parse_bool(&v),
        "atenuar" => item.atenuar = parse_bool(&v),
        "bloquear_clic" => item.bloquear_clic = parse_bool(&v),
        _ => {}
    }
}

fn aplicar_campo_carpeta(item: &mut EstiloCarpeta, k: &str, v_raw: &str) {
    let v = unesc(v_raw);
    match k {
        "ruta" => item.ruta = normalizar_ruta_carpeta(&v),
        "color_texto" => item.color_texto = normalizar_color(&v),
        "color_fondo" => item.color_fondo = normalizar_color(&v),
        "heredar" => item.heredar = parse_bool(&v),
        _ => {}
    }
}

pub fn normalizar_ruta_carpeta(s: &str) -> String {
    s.trim().replace('\\', "/").trim_matches('/').to_owned()
}

fn parse_bool(s: &str) -> bool {
    matches!(
        s.trim().to_ascii_lowercase().as_str(),
        "true" | "si" | "sí" | "1"
    )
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

/// Carga `.orbital/casillas-carpetas.yaml` desde la raíz de la bóveda (o devuelve los presets).
pub fn cargar_casillas_carpetas(raiz: &Path) -> ConfigCasillasCarpetas {
    let abs = raiz.join(ARCHIVO_CASILLAS_CARPETAS);
    let Ok(texto) = fs::read_to_string(&abs) else {
        return ConfigCasillasCarpetas::default();
    };
    ConfigCasillasCarpetas::desde_yaml(&texto).unwrap_or_default()
}

/// Guarda `.orbital/casillas-carpetas.yaml` de forma atómica con respaldo previo.
pub fn guardar_casillas_carpetas(
    raiz: &Path,
    cfg: &ConfigCasillasCarpetas,
    ctx: &WriteCtx,
) -> Result<(), VaultError> {
    let abs = raiz.join(ARCHIVO_CASILLAS_CARPETAS);
    if let Some(parent) = abs.parent() {
        fs::create_dir_all(parent)?;
    }
    let body = cfg.a_yaml();
    let bytes = body.as_bytes();
    if let Ok(old) = fs::read(&abs) {
        let rel = RelPath::from_static(ARCHIVO_CASILLAS_CARPETAS);
        let _ = backup(raiz, &rel, &old, hash(bytes), ctx);
    }
    atomic_write(&abs, bytes)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_yaml_y_resolucion_carpetas() {
        let mut cfg = ConfigCasillasCarpetas::default();
        cfg.upsert_carpeta(EstiloCarpeta {
            ruta: "wiki".into(),
            color_texto: Some("#ff8cc6".into()),
            color_fondo: Some("#2c1b26".into()),
            heredar: true,
        });
        cfg.upsert_carpeta(EstiloCarpeta {
            ruta: "wiki/proyectos".into(),
            color_texto: Some("#7dcfff".into()),
            color_fondo: Some("#142638".into()),
            heredar: false,
        });
        cfg.radio_borde_carpetas = 10;

        let yaml = cfg.a_yaml();
        let parsed = ConfigCasillasCarpetas::desde_yaml(&yaml).unwrap();
        assert_eq!(parsed, cfg);

        assert_eq!(parsed.resolver_carpeta_idx("wiki", true), Some(0));
        assert_eq!(parsed.resolver_carpeta_idx("wiki/proyectos", true), Some(1));
        assert_eq!(
            parsed.resolver_carpeta_idx("wiki/archivo.md", false),
            Some(0)
        );
        assert_eq!(
            parsed.resolver_carpeta_idx("wiki/proyectos/sub/a.md", false),
            Some(0)
        );
        assert_eq!(parsed.resolver_carpeta_idx("raw/doc.pdf", false), None);

        let css = parsed.generar_css_carpetas();
        assert!(css.contains(".orbital-carpeta-color-0"));
        assert!(css.contains("border-radius: 10px"));
        assert!(css.contains("#2c1b26"));
    }

    #[test]
    fn snippet_css_generado_incluye_settings() {
        let cfg = ConfigCasillasCarpetas::default();
        let css = cfg.generar_css_snippet();
        assert!(css.contains("/* @settings"));
        assert!(css.contains(".orbital-task-custom-"));
    }
}
