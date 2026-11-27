//! Motor declarativo de plantillas parametrizables en Rust puro (066) y configuración
//! `.orbital/plantillas.yaml`.
//!
//! Retrocompatible con las plantillas básicas (`{{fecha}}`, `{{hora}}`, `{{titulo}}`,
//! `{{carpeta}}`) y extendido sin JavaScript ni shell:
//! - Carpeta de plantillas configurable + `type: plantilla` + reglas automáticas por carpeta.
//! - Parámetros definibles en frontmatter (`parametros:`) o inline (`{{preguntar:...}}`,
//!   `{{elegir:...}}`, `{{si_no:...}}`, `{{multi:...}}`).
//! - Secciones condicionales (`{{#si ...}}` / `{{#sino si ...}}` / `{{#sino}}` / `{{/si}}`),
//!   bucles (`{{#para x en lista}}...{{/para}}`) y composición (`{{incluir:OtraPlantilla}}`).
//! - Variables declarativas multi-fuente: fechas con offset y formato, contexto, `{{prop:clave}}`,
//!   `{{nota:Nota.clave}}`, `{{nota:Nota#Sección}}` y `{{dv:expresión}}`.
//! - Marcadores de cursor (`{{cursor}}`, `{{cursor:1}}`, `{{cursor:2}}`…).

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::io;
use std::path::Path;

use crate::dataview::{self, Fecha, dias_del_mes};
use crate::entry::RelPath;
use crate::error::VaultError;
use crate::fold::fold;
use crate::props::{PropEntry, PropValue, markdown, yaml};
use crate::search::SearchIndex;
use crate::vault::Vault;
use crate::write::{WriteCtx, atomic_write, backup, hash};

/// Ruta relativa a la raíz de la bóveda para la configuración de plantillas.
pub const ARCHIVO_PLANTILLAS: &str = ".orbital/plantillas.yaml";

/// Profundidad máxima de `{{incluir:...}}` para evitar recursión infinita.
const MAX_INCLUSION_DEPTH: usize = 8;

/// Valores de las variables básicas (API retrocompatible).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Vars {
    /// `{{fecha}}`: `AAAA-MM-DD`.
    pub fecha: String,
    /// `{{hora}}`: `HH:MM`.
    pub hora: String,
    /// `{{titulo}}`: nombre de la nota nueva.
    pub titulo: String,
    /// `{{carpeta}}`: carpeta de destino, relativa a la bóveda.
    pub carpeta: String,
}

impl Vars {
    fn get(&self, name: &str) -> Option<&str> {
        match name {
            "fecha" | "date" => Some(&self.fecha),
            "hora" | "time" => Some(&self.hora),
            "titulo" | "título" | "title" => Some(&self.titulo),
            "carpeta" | "folder" => Some(&self.carpeta),
            _ => None,
        }
    }
}

/// Reemplaza `{{variable}}` básico (retrocompatible). Para el motor completo con parámetros,
/// condicionales, `nota:`, `dv:` y cursores usar [`render_avanzado`].
pub fn render(text: &str, vars: &Vars) -> (String, Vec<String>) {
    let ctx = ContextoPlantilla::desde_vars(vars);
    let r = render_avanzado(text, &ctx, None, None);
    (r.texto, r.desconocidas)
}

// ---------------------------------------------------------------------------
// Configuración `.orbital/plantillas.yaml`
// ---------------------------------------------------------------------------

/// Regla automática: al crear una nota dentro de `carpeta`, aplicar `plantilla`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReglaCarpeta {
    pub carpeta: RelPath,
    pub plantilla: RelPath,
    pub heredar: bool,
}

/// Configuración de plantillas de la bóveda (`.orbital/plantillas.yaml`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PlantillasConfig {
    /// Carpeta donde toda nota `.md`/`.html` cuenta como plantilla (p. ej. `plantillas`).
    pub carpeta: Option<RelPath>,
    /// Plantillas automáticas por carpeta.
    pub reglas_carpeta: Vec<ReglaCarpeta>,
}

/// Resultado al cargar `.orbital/plantillas.yaml`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PlantillasSnapshot {
    pub config: PlantillasConfig,
    pub warning: Option<String>,
}

impl PlantillasConfig {
    /// Carpeta de plantillas efectiva: la configurada explícitamente, o `plantillas` /
    /// `wiki/plantillas` si existe en la bóveda.
    pub fn carpeta_efectiva(&self, root: &Path) -> Option<RelPath> {
        if let Some(c) = &self.carpeta {
            return Some(c.clone());
        }
        for candidata in ["plantillas", "wiki/plantillas"] {
            if root.join(candidata).is_dir()
                && let Ok(rel) = RelPath::new(candidata)
            {
                return Some(rel);
            }
        }
        None
    }

    /// Devuelve la plantilla automática configurada para `dir` (gana coincidencia exacta, luego
    /// ancestro más cercano con `heredar: true`).
    pub fn plantilla_para_carpeta(&self, dir: Option<&RelPath>) -> Option<&RelPath> {
        let dir_str = dir.map(RelPath::as_str).unwrap_or("");
        if dir_str.is_empty() {
            return None;
        }
        if let Some(r) = self
            .reglas_carpeta
            .iter()
            .find(|r| r.carpeta.as_str() == dir_str)
        {
            return Some(&r.plantilla);
        }
        let mut mejor: Option<(usize, &RelPath)> = None;
        for r in &self.reglas_carpeta {
            if !r.heredar {
                continue;
            }
            let pref = format!("{}/", r.carpeta.as_str());
            if dir_str.starts_with(&pref) {
                let len = r.carpeta.as_str().len();
                if mejor.is_none_or(|(m, _)| len > m) {
                    mejor = Some((len, &r.plantilla));
                }
            }
        }
        mejor.map(|(_, p)| p)
    }

    /// Asigna o actualiza la plantilla automática de `carpeta`.
    pub fn asignar_regla(&mut self, carpeta: RelPath, plantilla: RelPath, heredar: bool) {
        self.reglas_carpeta.retain(|r| r.carpeta != carpeta);
        self.reglas_carpeta.push(ReglaCarpeta {
            carpeta,
            plantilla,
            heredar,
        });
        self.reglas_carpeta
            .sort_by(|a, b| a.carpeta.as_str().cmp(b.carpeta.as_str()));
    }

    /// Quita la regla automática de `carpeta`.
    pub fn quitar_regla(&mut self, carpeta: &str) -> bool {
        let antes = self.reglas_carpeta.len();
        self.reglas_carpeta
            .retain(|r| r.carpeta.as_str() != carpeta);
        self.reglas_carpeta.len() != antes
    }

    /// Serializa a YAML estable y legible.
    pub fn a_yaml(&self) -> String {
        let mut out =
            String::from("# Orbital: configuración de plantillas (066).\nformat_version: 1\n");
        if let Some(c) = &self.carpeta {
            out.push_str(&format!("carpeta: {}\n", yaml_str(c.as_str())));
        }
        if !self.reglas_carpeta.is_empty() {
            out.push_str("reglas_carpeta:\n");
            for r in &self.reglas_carpeta {
                out.push_str(&format!("  - carpeta: {}\n", yaml_str(r.carpeta.as_str())));
                out.push_str(&format!(
                    "    plantilla: {}\n",
                    yaml_str(r.plantilla.as_str())
                ));
                if r.heredar {
                    out.push_str("    heredar: true\n");
                }
            }
        }
        out
    }

    /// Parsea `.orbital/plantillas.yaml`.
    pub fn desde_yaml(text: &str) -> Result<Self, String> {
        let mut cfg = Self::default();
        let mut en_reglas = false;
        let mut cur_carpeta: Option<String> = None;
        let mut cur_plantilla: Option<String> = None;
        let mut cur_heredar = false;

        let flush =
            |cfg: &mut Self, c: &mut Option<String>, p: &mut Option<String>, h: &mut bool| {
                if let (Some(cs), Some(ps)) = (c.take(), p.take())
                    && let (Ok(cr), Ok(pr)) = (RelPath::new(&cs), RelPath::new(&ps))
                {
                    cfg.reglas_carpeta.push(ReglaCarpeta {
                        carpeta: cr,
                        plantilla: pr,
                        heredar: *h,
                    });
                }
                *h = false;
            };

        for raw in text.lines() {
            let trimmed = raw.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            if !raw.starts_with(' ') && !raw.starts_with('\t') {
                flush(
                    &mut cfg,
                    &mut cur_carpeta,
                    &mut cur_plantilla,
                    &mut cur_heredar,
                );
                en_reglas = false;
                if let Some((k, v)) = trimmed.split_once(':') {
                    let k = k.trim();
                    let v = unquote(v.trim());
                    match k {
                        "format_version" => {
                            let ver: u32 = v
                                .parse()
                                .map_err(|_| format!("format_version inválido: {v}"))?;
                            if ver > 1 {
                                return Err(format!(
                                    "plantillas.yaml usa una versión futura ({ver})"
                                ));
                            }
                        }
                        "carpeta" => {
                            if !v.is_empty() {
                                cfg.carpeta = Some(
                                    RelPath::new(&v)
                                        .map_err(|_| format!("carpeta inválida: {v}"))?,
                                );
                            }
                        }
                        "reglas_carpeta" => en_reglas = true,
                        _ => {}
                    }
                }
                continue;
            }
            if en_reglas {
                if let Some(rest) = trimmed.strip_prefix("- ") {
                    flush(
                        &mut cfg,
                        &mut cur_carpeta,
                        &mut cur_plantilla,
                        &mut cur_heredar,
                    );
                    if let Some((k, v)) = rest.split_once(':') {
                        aplicar_campo_regla(
                            k.trim(),
                            &unquote(v.trim()),
                            &mut cur_carpeta,
                            &mut cur_plantilla,
                            &mut cur_heredar,
                        );
                    }
                } else if let Some((k, v)) = trimmed.split_once(':') {
                    aplicar_campo_regla(
                        k.trim(),
                        &unquote(v.trim()),
                        &mut cur_carpeta,
                        &mut cur_plantilla,
                        &mut cur_heredar,
                    );
                }
            }
        }
        flush(
            &mut cfg,
            &mut cur_carpeta,
            &mut cur_plantilla,
            &mut cur_heredar,
        );
        Ok(cfg)
    }
}

fn aplicar_campo_regla(
    k: &str,
    v: &str,
    carpeta: &mut Option<String>,
    plantilla: &mut Option<String>,
    heredar: &mut bool,
) {
    match k {
        "carpeta" => *carpeta = Some(v.to_owned()),
        "plantilla" => *plantilla = Some(v.to_owned()),
        "heredar" => *heredar = matches!(v.to_ascii_lowercase().as_str(), "true" | "si" | "sí"),
        _ => {}
    }
}

fn yaml_str(s: &str) -> String {
    if s.is_empty()
        || s.contains([':', '#', '"', '\'', '\n', '[', ']', '{', '}'])
        || s.starts_with(' ')
        || s.ends_with(' ')
    {
        format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
    } else {
        s.to_owned()
    }
}

fn unquote(s: &str) -> String {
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

impl Vault {
    /// Carga `.orbital/plantillas.yaml`. Si no existe devuelve configuración vacía.
    pub fn load_plantillas_config(&self) -> PlantillasSnapshot {
        let abs = self.root().join(ARCHIVO_PLANTILLAS);
        let text = match fs::read_to_string(&abs) {
            Ok(t) => t,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return PlantillasSnapshot::default(),
            Err(e) => {
                return PlantillasSnapshot {
                    config: PlantillasConfig::default(),
                    warning: Some(format!("No se pudo leer plantillas.yaml: {e}")),
                };
            }
        };
        match PlantillasConfig::desde_yaml(&text) {
            Ok(config) => PlantillasSnapshot {
                config,
                warning: None,
            },
            Err(e) => PlantillasSnapshot {
                config: PlantillasConfig::default(),
                warning: Some(format!("plantillas.yaml inválido: {e}")),
            },
        }
    }

    /// Guarda `.orbital/plantillas.yaml` de forma atómica con respaldo previo.
    pub fn save_plantillas_config(
        &self,
        config: &PlantillasConfig,
        ctx: &WriteCtx,
    ) -> Result<(), VaultError> {
        let abs = self.root().join(ARCHIVO_PLANTILLAS);
        if let Some(parent) = abs.parent() {
            fs::create_dir_all(parent)?;
        }
        let body = config.a_yaml();
        let bytes = body.as_bytes();
        if let Ok(old) = fs::read(&abs) {
            let rel = RelPath::from_static(ARCHIVO_PLANTILLAS);
            let _ = backup(self.root(), &rel, &old, hash(bytes), ctx);
        }
        atomic_write(&abs, bytes)?;
        Ok(())
    }

    /// Lista todas las plantillas de la bóveda: tanto las notas dentro de la carpeta de plantillas
    /// configurada (sin necesidad de `type: plantilla`) como cualquier nota con `type: plantilla`.
    pub fn templates_con_config(&self, config: &PlantillasConfig) -> Vec<RelPath> {
        let mut out = self.note_meta().templates;
        if let Some(dir) = config.carpeta_efectiva(self.root()) {
            let pref = format!("{}/", dir.as_str());
            for e in self.entries() {
                if !matches!(
                    e.kind,
                    crate::EntryKind::AtomNote | crate::EntryKind::SynthesisNote
                ) {
                    continue;
                }
                if e.path.as_str().starts_with(&pref) && !out.contains(&e.path) {
                    out.push(e.path.clone());
                }
            }
        }
        out.sort_by(|a, b| a.as_str().cmp(b.as_str()));
        out
    }
}

// ---------------------------------------------------------------------------
// Definición y valores de parámetros
// ---------------------------------------------------------------------------

/// Tipo de control de un parámetro definible de plantilla.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TipoParametro {
    Texto,
    Elegir(Vec<String>),
    SiNo,
    Multi(Vec<String>),
}

/// Definición de un parámetro a pedir al usuario en el diálogo único.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParametroDef {
    pub nombre: String,
    pub etiqueta: String,
    pub tipo: TipoParametro,
    pub defecto: ValorParam,
}

/// Valor provisto por el usuario (o por defecto) para un parámetro.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ValorParam {
    Texto(String),
    Bool(bool),
    Lista(Vec<String>),
}

impl ValorParam {
    pub fn a_texto(&self) -> String {
        match self {
            Self::Texto(s) => s.clone(),
            Self::Bool(b) => if *b { "sí" } else { "no" }.to_owned(),
            Self::Lista(l) => l.join(", "),
        }
    }

    pub fn es_verdadero(&self) -> bool {
        match self {
            Self::Texto(s) => {
                let t = s.trim();
                !t.is_empty() && !matches!(fold(t).as_str(), "false" | "no" | "0")
            }
            Self::Bool(b) => *b,
            Self::Lista(l) => !l.is_empty(),
        }
    }

    pub fn contiene(&self, aguja: &str) -> bool {
        let a = fold(aguja.trim());
        if a.is_empty() {
            return false;
        }
        match self {
            Self::Lista(l) => l
                .iter()
                .any(|x| fold(x.trim()) == a || fold(x).contains(&a)),
            Self::Texto(s) => fold(s).contains(&a),
            Self::Bool(b) => fold(if *b { "si" } else { "no" }) == a,
        }
    }
}

/// Extrae todos los parámetros definibles de una plantilla: primero los declarados en frontmatter
/// bajo `parametros:` / `params:`, y luego los encontrados en el cuerpo (`{{preguntar:...}}`,
/// `{{elegir:...}}`, `{{si_no:...}}`, `{{multi:...}}`), sin duplicar nombres.
pub fn extraer_parametros(source: &str) -> Vec<ParametroDef> {
    let mut out: Vec<ParametroDef> = Vec::new();
    let mut vistos: HashMap<String, usize> = HashMap::new();

    // 1. Parámetros declarados en frontmatter `parametros:` o `params:`.
    if let Some(region) = markdown::locate(source)
        && let Ok(entries) = yaml::parse_block(&source[region])
    {
        for entry in entries {
            let k = fold(&entry.key);
            if k == "parametros" || k == "params" {
                extraer_parametros_yaml(&entry.value, &mut out, &mut vistos);
            }
        }
    }

    // 2. Parámetros inline en el texto de la plantilla.
    let mut rest = source;
    while let Some(open) = rest.find("{{") {
        let Some(close) = rest[open + 2..].find("}}").map(|c| open + 2 + c) else {
            break;
        };
        let token = rest[open + 2..close].trim();
        if let Some(def) = parsear_param_inline(token) {
            let clave = fold(&def.nombre);
            if let std::collections::hash_map::Entry::Vacant(e) = vistos.entry(clave) {
                e.insert(out.len());
                out.push(def);
            }
        }
        rest = &rest[close + 2..];
    }

    out
}

fn extraer_parametros_yaml(
    val: &PropValue,
    out: &mut Vec<ParametroDef>,
    vistos: &mut HashMap<String, usize>,
) {
    let PropValue::Map(mapa) = val else {
        return;
    };
    for (nombre, spec) in mapa {
        let clave = fold(nombre);
        if clave.is_empty() || vistos.contains_key(&clave) {
            continue;
        }
        let def = match spec {
            PropValue::Map(campos) => {
                let mut etiqueta = nombre.clone();
                let mut tipo_str = String::new();
                let mut opciones: Vec<String> = Vec::new();
                let mut defecto_raw: Option<&PropValue> = None;
                for (ck, cv) in campos {
                    match fold(ck).as_str() {
                        "etiqueta" | "label" => {
                            if let Some(t) = cv.as_text() {
                                etiqueta = t.to_owned();
                            }
                        }
                        "tipo" | "type" => {
                            if let Some(t) = cv.as_text() {
                                tipo_str = fold(t);
                            }
                        }
                        "opciones" | "options" => {
                            if let PropValue::List(ls) = cv {
                                for item in ls {
                                    if let Some(t) = prop_a_texto_plano(item) {
                                        opciones.push(t);
                                    }
                                }
                            }
                        }
                        "defecto" | "default" => defecto_raw = Some(cv),
                        _ => {}
                    }
                }
                let tipo = match tipo_str.as_str() {
                    "elegir" | "choose" | "select" => TipoParametro::Elegir(opciones),
                    "multi" | "multiple" | "secciones" => TipoParametro::Multi(opciones),
                    "si_no" | "bool" | "booleano" | "checkbox" => TipoParametro::SiNo,
                    "" if !opciones.is_empty() => TipoParametro::Elegir(opciones),
                    _ => TipoParametro::Texto,
                };
                let defecto = match (&tipo, defecto_raw) {
                    (TipoParametro::SiNo, Some(PropValue::Bool(b))) => ValorParam::Bool(*b),
                    (TipoParametro::SiNo, Some(v)) => ValorParam::Bool(
                        prop_a_texto_plano(v)
                            .is_some_and(|s| matches!(fold(&s).as_str(), "true" | "si" | "1")),
                    ),
                    (TipoParametro::SiNo, None) => ValorParam::Bool(false),
                    (TipoParametro::Multi(_), Some(PropValue::List(ls))) => {
                        ValorParam::Lista(ls.iter().filter_map(prop_a_texto_plano).collect())
                    }
                    (TipoParametro::Multi(_), Some(v)) => {
                        ValorParam::Lista(prop_a_texto_plano(v).into_iter().collect())
                    }
                    (TipoParametro::Multi(_), None) => ValorParam::Lista(Vec::new()),
                    (TipoParametro::Elegir(ops), Some(v)) => ValorParam::Texto(
                        prop_a_texto_plano(v)
                            .unwrap_or_else(|| ops.first().cloned().unwrap_or_default()),
                    ),
                    (TipoParametro::Elegir(ops), None) => {
                        ValorParam::Texto(ops.first().cloned().unwrap_or_default())
                    }
                    (TipoParametro::Texto, Some(v)) => {
                        ValorParam::Texto(prop_a_texto_plano(v).unwrap_or_default())
                    }
                    (TipoParametro::Texto, None) => ValorParam::Texto(String::new()),
                };
                ParametroDef {
                    nombre: nombre.clone(),
                    etiqueta,
                    tipo,
                    defecto,
                }
            }
            PropValue::Bool(b) => ParametroDef {
                nombre: nombre.clone(),
                etiqueta: nombre.clone(),
                tipo: TipoParametro::SiNo,
                defecto: ValorParam::Bool(*b),
            },
            PropValue::List(ls) => {
                let ops: Vec<String> = ls.iter().filter_map(prop_a_texto_plano).collect();
                let primero = ops.first().cloned().unwrap_or_default();
                ParametroDef {
                    nombre: nombre.clone(),
                    etiqueta: nombre.clone(),
                    tipo: TipoParametro::Elegir(ops),
                    defecto: ValorParam::Texto(primero),
                }
            }
            other => ParametroDef {
                nombre: nombre.clone(),
                etiqueta: nombre.clone(),
                tipo: TipoParametro::Texto,
                defecto: ValorParam::Texto(prop_a_texto_plano(other).unwrap_or_default()),
            },
        };
        vistos.insert(clave, out.len());
        out.push(def);
    }
}

fn parsear_param_inline(token: &str) -> Option<ParametroDef> {
    let (pref, resto) = token.split_once(':')?;
    let tipo_k = fold(pref.trim());
    let resto = resto.trim();
    if resto.is_empty() {
        return None;
    }
    match tipo_k.as_str() {
        "preguntar" | "prompt" | "pedir" => {
            let (nombre, defecto) = resto
                .split_once('|')
                .map_or((resto, ""), |(n, d)| (n.trim(), d.trim()));
            if nombre.is_empty() {
                return None;
            }
            Some(ParametroDef {
                nombre: nombre.to_owned(),
                etiqueta: nombre.to_owned(),
                tipo: TipoParametro::Texto,
                defecto: ValorParam::Texto(defecto.to_owned()),
            })
        }
        "elegir" | "choose" | "select" => {
            let (nombre, ops_raw) = resto.split_once('|')?;
            let nombre = nombre.trim();
            let ops: Vec<String> = ops_raw
                .split(',')
                .map(|s| s.trim().to_owned())
                .filter(|s| !s.is_empty())
                .collect();
            if nombre.is_empty() || ops.is_empty() {
                return None;
            }
            let defecto = ops[0].clone();
            Some(ParametroDef {
                nombre: nombre.to_owned(),
                etiqueta: nombre.to_owned(),
                tipo: TipoParametro::Elegir(ops),
                defecto: ValorParam::Texto(defecto),
            })
        }
        "si_no" | "bool" | "booleano" => {
            let (nombre, def_raw) = resto
                .split_once('|')
                .map_or((resto, ""), |(n, d)| (n.trim(), d.trim()));
            if nombre.is_empty() {
                return None;
            }
            let defecto = matches!(fold(def_raw).as_str(), "si" | "true" | "1" | "yes");
            Some(ParametroDef {
                nombre: nombre.to_owned(),
                etiqueta: nombre.to_owned(),
                tipo: TipoParametro::SiNo,
                defecto: ValorParam::Bool(defecto),
            })
        }
        "multi" | "multiple" | "secciones" => {
            let (nombre, ops_raw) = resto.split_once('|')?;
            let nombre = nombre.trim();
            let ops: Vec<String> = ops_raw
                .split(',')
                .map(|s| s.trim().to_owned())
                .filter(|s| !s.is_empty())
                .collect();
            if nombre.is_empty() || ops.is_empty() {
                return None;
            }
            Some(ParametroDef {
                nombre: nombre.to_owned(),
                etiqueta: nombre.to_owned(),
                tipo: TipoParametro::Multi(ops),
                defecto: ValorParam::Lista(Vec::new()),
            })
        }
        _ => None,
    }
}

fn prop_a_texto_plano(v: &PropValue) -> Option<String> {
    match v {
        PropValue::Text(s)
        | PropValue::Number(s)
        | PropValue::Date(s)
        | PropValue::DateTime(s)
        | PropValue::Link(s) => Some(s.clone()),
        PropValue::Bool(b) => Some(if *b { "true" } else { "false" }.into()),
        PropValue::Null => None,
        PropValue::List(l) => Some(
            l.iter()
                .filter_map(prop_a_texto_plano)
                .collect::<Vec<_>>()
                .join(", "),
        ),
        PropValue::Map(_) => None,
    }
}

// ---------------------------------------------------------------------------
// Contexto y resultado del renderizado avanzado
// ---------------------------------------------------------------------------

/// Contexto completo disponible al evaluar una plantilla.
#[derive(Clone, Debug, Default)]
pub struct ContextoPlantilla {
    pub vars: Vars,
    /// Hora con segundos opcional (`HH:MM:SS`).
    pub hora_completa: String,
    /// Ruta completa relativa de la nota destino (si se conoce).
    pub ruta: Option<RelPath>,
    /// Texto del portapapeles (leído antes de renderizar).
    pub portapapeles: String,
    /// Texto seleccionado en el editor al insertar la plantilla.
    pub seleccion: String,
    /// Parámetros completados por el usuario (clave normalizada o original → valor).
    pub parametros: BTreeMap<String, ValorParam>,
    /// Propiedades de la nota actual (al insertar en nota abierta).
    pub props_actuales: Vec<PropEntry>,
    /// Plantillas disponibles por nombre/ruta para `{{incluir:...}}` (cuando no se pasa `Vault`).
    pub plantillas_memoria: HashMap<String, String>,
}

impl ContextoPlantilla {
    pub fn desde_vars(vars: &Vars) -> Self {
        Self {
            vars: vars.clone(),
            hora_completa: if vars.hora.len() == 5 {
                format!("{}:00", vars.hora)
            } else {
                vars.hora.clone()
            },
            ..Self::default()
        }
    }

    pub fn buscar_param(&self, nombre: &str) -> Option<&ValorParam> {
        let k = fold(nombre);
        self.parametros
            .iter()
            .find(|(pk, _)| fold(pk) == k)
            .map(|(_, v)| v)
    }

    pub fn buscar_prop_actual(&self, clave: &str) -> Option<ValorParam> {
        let k = fold(clave);
        for e in &self.props_actuales {
            if fold(&e.key) == k {
                return Some(prop_a_valor_param(&e.value));
            }
        }
        None
    }
}

fn prop_a_valor_param(v: &PropValue) -> ValorParam {
    match v {
        PropValue::Bool(b) => ValorParam::Bool(*b),
        PropValue::List(l) => ValorParam::Lista(l.iter().filter_map(prop_a_texto_plano).collect()),
        other => ValorParam::Texto(prop_a_texto_plano(other).unwrap_or_default()),
    }
}

/// Resultado de renderizar una plantilla con [`render_avanzado`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ResultadoPlantilla {
    /// Texto final listo para escribir o insertar.
    pub texto: String,
    /// Posiciones en bytes (ordenadas por prioridad de `{{cursor}}`, `{{cursor:1}}`, `{{cursor:2}}`…)
    /// para ubicar el cursor y saltar entre huecos.
    pub cursores: Vec<usize>,
    /// Variables que no se pudieron resolver (quedan literales en el texto).
    pub desconocidas: Vec<String>,
}

// ---------------------------------------------------------------------------
// Evaluador recursivo: bloques condicionales, bucles, variables y cursores
// ---------------------------------------------------------------------------

struct EstadoEval<'a> {
    ctx: &'a ContextoPlantilla,
    vault: Option<&'a Vault>,
    index: Option<&'a SearchIndex>,
    locales: HashMap<String, ValorParam>,
    desconocidas: Vec<String>,
    cursores_raw: Vec<(u32, usize)>,
    profundidad_inclusion: usize,
}

/// Evalúa una plantilla completa: quita el bloque `parametros:` del frontmatter, procesa
/// `{{#si}}`/`{{#para}}`, `{{incluir:...}}`, variables de fecha/contexto/`prop:`/`nota:`/`dv:`,
/// y extrae los offsets de `{{cursor}}` / `{{cursor:N}}`.
pub fn render_avanzado(
    source: &str,
    ctx: &ContextoPlantilla,
    vault: Option<&Vault>,
    index: Option<&SearchIndex>,
) -> ResultadoPlantilla {
    // Completar con valores por defecto cualquier parámetro definido que no vino en `ctx`.
    let mut ctx_eff = ctx.clone();
    for def in extraer_parametros(source) {
        if ctx_eff.buscar_param(&def.nombre).is_none() {
            ctx_eff.parametros.insert(def.nombre, def.defecto);
        }
    }
    let limpia = quitar_bloque_parametros_frontmatter(source);
    let mut estado = EstadoEval {
        ctx: &ctx_eff,
        vault,
        index,
        locales: HashMap::new(),
        desconocidas: Vec::new(),
        cursores_raw: Vec::new(),
        profundidad_inclusion: 0,
    };
    let mut out = String::with_capacity(limpia.len());
    eval_fragmento(&limpia, &mut estado, &mut out);
    // Ordenar marcadores de cursor por orden (0 para {{cursor}}, luego 1, 2, ...).
    estado.cursores_raw.sort_by_key(|(ord, pos)| (*ord, *pos));
    let cursores = estado
        .cursores_raw
        .into_iter()
        .map(|(_, pos)| pos)
        .collect();
    ResultadoPlantilla {
        texto: out,
        cursores,
        desconocidas: estado.desconocidas,
    }
}

/// Quita la clave `parametros:` / `params:` del frontmatter de la plantilla antes de generar la
/// nota final (así la nota generada queda limpia).
fn quitar_bloque_parametros_frontmatter(source: &str) -> String {
    let Some(region) = markdown::locate(source) else {
        return source.to_owned();
    };
    let fm = &source[region.clone()];
    let mut nuevas_lineas = Vec::new();
    let mut saltando = false;
    for linea in fm.split_inclusive('\n') {
        let sin_nl = linea.trim_end_matches(['\r', '\n']);
        let es_raiz =
            !sin_nl.starts_with(' ') && !sin_nl.starts_with('\t') && !sin_nl.trim().is_empty();
        if es_raiz {
            let clave = sin_nl
                .split_once(':')
                .map(|(k, _)| fold(k.trim()))
                .unwrap_or_default();
            if clave == "parametros" || clave == "params" {
                saltando = true;
                continue;
            }
            saltando = false;
        }
        if !saltando {
            nuevas_lineas.push(linea);
        }
    }
    let mut res = String::with_capacity(source.len());
    res.push_str(&source[..region.start]);
    for l in nuevas_lineas {
        res.push_str(l);
    }
    res.push_str(&source[region.end..]);
    res
}

#[derive(Debug)]
enum Directiva<'a> {
    Si(&'a str),
    SinoSi(&'a str),
    Sino,
    FinSi,
    Para { var: &'a str, fuente: &'a str },
    FinPara,
}

fn parsear_directiva(token: &str) -> Option<Directiva<'_>> {
    let t = token.trim();
    if let Some(rest) = t.strip_prefix('#') {
        let r = rest.trim();
        let (kw, arg) = r
            .split_once(char::is_whitespace)
            .map_or((r, ""), |(k, a)| (k, a.trim()));
        match fold(kw).as_str() {
            "si" | "if" => return Some(Directiva::Si(arg)),
            "sino" | "else" => {
                let arg_l = fold(arg);
                if let Some(cond) = arg
                    .strip_prefix("si ")
                    .or_else(|| arg.strip_prefix("SI "))
                    .or_else(|| arg.strip_prefix("if "))
                    .or_else(|| arg.strip_prefix("IF "))
                {
                    return Some(Directiva::SinoSi(cond.trim()));
                }
                if arg_l.is_empty() {
                    return Some(Directiva::Sino);
                }
            }
            "elif" | "elseif" => return Some(Directiva::SinoSi(arg)),
            "para" | "for" => {
                // `item en lista` o `item in lista`
                if let Some((v, f)) = arg
                    .split_once(" en ")
                    .or_else(|| arg.split_once(" in "))
                    .or_else(|| arg.split_once(" EN "))
                    .or_else(|| arg.split_once(" IN "))
                {
                    let var = v.trim();
                    let fuente = f.trim();
                    if !var.is_empty() && !fuente.is_empty() {
                        return Some(Directiva::Para { var, fuente });
                    }
                }
            }
            _ => {}
        }
    } else if let Some(rest) = t.strip_prefix('/') {
        match fold(rest.trim()).as_str() {
            "si" | "if" => return Some(Directiva::FinSi),
            "para" | "for" => return Some(Directiva::FinPara),
            _ => {}
        }
    }
    None
}

/// Si una etiqueta directiva ocupa toda la línea sola (solo espacios antes y `\n` después),
/// ajusta el tramo para no dejar renglones vacíos extra.
fn consume_salto_linea(text: &str, mut pos: usize) -> usize {
    let bytes = text.as_bytes();
    let start = pos;
    while pos < bytes.len() && matches!(bytes[pos], b' ' | b'\t') {
        pos += 1;
    }
    if pos < bytes.len() && bytes[pos] == b'\r' {
        pos += 1;
    }
    if pos < bytes.len() && bytes[pos] == b'\n' {
        pos + 1
    } else {
        start
    }
}

fn linea_solo_espacios_antes(text: &str, open: usize) -> usize {
    let before = &text[..open];
    let line_start = before.rfind('\n').map_or(0, |p| p + 1);
    if before[line_start..]
        .bytes()
        .all(|b| matches!(b, b' ' | b'\t'))
    {
        line_start
    } else {
        open
    }
}

fn eval_fragmento(src: &str, estado: &mut EstadoEval<'_>, out: &mut String) {
    let mut i = 0;
    while i < src.len() {
        let Some(rel_open) = src[i..].find("{{") else {
            out.push_str(&src[i..]);
            return;
        };
        let open = i + rel_open;
        let Some(rel_close) = src[open + 2..].find("}}") else {
            out.push_str(&src[i..]);
            return;
        };
        let close = open + 2 + rel_close;
        let token = src[open + 2..close].trim();

        if let Some(dir) = parsear_directiva(token) {
            match dir {
                Directiva::Si(cond) => {
                    let cut = linea_solo_espacios_antes(src, open).max(i);
                    out.push_str(&src[i..cut]);
                    let body_start = consume_salto_linea(src, close + 2);
                    if let Some((ramas, fin_after)) = parsear_bloque_si(src, cond, body_start) {
                        for (c_opt, cuerpo) in ramas {
                            let cumple = match c_opt {
                                Some(c) => evaluar_condicion(c, estado),
                                None => true,
                            };
                            if cumple {
                                eval_fragmento(cuerpo, estado, out);
                                break;
                            }
                        }
                        i = fin_after;
                        continue;
                    }
                    // Si no hay {{/si}}, dejar literal.
                    out.push_str(&src[cut..close + 2]);
                    i = close + 2;
                    continue;
                }
                Directiva::Para { var, fuente } => {
                    let cut = linea_solo_espacios_antes(src, open).max(i);
                    out.push_str(&src[i..cut]);
                    let body_start = consume_salto_linea(src, close + 2);
                    if let Some((cuerpo, fin_after)) = parsear_bloque_para(src, body_start) {
                        let items = resolver_lista(fuente, estado);
                        let clave = fold(var);
                        let previo = estado.locales.get(&clave).cloned();
                        for it in items {
                            estado.locales.insert(clave.clone(), ValorParam::Texto(it));
                            eval_fragmento(cuerpo, estado, out);
                        }
                        match previo {
                            Some(p) => {
                                estado.locales.insert(clave, p);
                            }
                            None => {
                                estado.locales.remove(&clave);
                            }
                        }
                        i = fin_after;
                        continue;
                    }
                    out.push_str(&src[cut..close + 2]);
                    i = close + 2;
                    continue;
                }
                _ => {
                    out.push_str(&src[i..close + 2]);
                    i = close + 2;
                    continue;
                }
            }
        }

        // Variable / cursor / inclusión normal.
        out.push_str(&src[i..open]);
        resolver_token(token, &src[open..close + 2], estado, out);
        i = close + 2;
    }
}

type RamaSi<'a> = (Option<&'a str>, &'a str);

/// Recolecta las ramas `(Option<cond>, cuerpo)` de un bloque `{{#si ...}} ... {{/si}}`.
fn parsear_bloque_si<'a>(
    src: &'a str,
    cond_inicial: &'a str,
    body_start: usize,
) -> Option<(Vec<RamaSi<'a>>, usize)> {
    let mut ramas: Vec<(Option<&'a str>, &'a str)> = Vec::new();
    let mut cur_cond: Option<&'a str> = Some(cond_inicial);
    let mut cur_start = body_start;
    let mut depth = 0usize;
    let mut pos = body_start;

    while pos < src.len() {
        let rel_open = src[pos..].find("{{")?;
        let open = pos + rel_open;
        let rel_close = src[open + 2..].find("}}")?;
        let close = open + 2 + rel_close;
        let token = src[open + 2..close].trim();
        if let Some(dir) = parsear_directiva(token) {
            match dir {
                Directiva::Si(_) => depth += 1,
                Directiva::FinSi => {
                    if depth == 0 {
                        let body_end = linea_solo_espacios_antes(src, open).max(cur_start);
                        ramas.push((cur_cond, &src[cur_start..body_end]));
                        return Some((ramas, consume_salto_linea(src, close + 2)));
                    }
                    depth -= 1;
                }
                Directiva::SinoSi(c) if depth == 0 => {
                    let body_end = linea_solo_espacios_antes(src, open).max(cur_start);
                    ramas.push((cur_cond, &src[cur_start..body_end]));
                    cur_cond = Some(c);
                    cur_start = consume_salto_linea(src, close + 2);
                }
                Directiva::Sino if depth == 0 => {
                    let body_end = linea_solo_espacios_antes(src, open).max(cur_start);
                    ramas.push((cur_cond, &src[cur_start..body_end]));
                    cur_cond = None;
                    cur_start = consume_salto_linea(src, close + 2);
                }
                _ => {}
            }
        }
        pos = close + 2;
    }
    None
}

fn parsear_bloque_para(src: &str, body_start: usize) -> Option<(&str, usize)> {
    let mut depth = 0usize;
    let mut pos = body_start;
    while pos < src.len() {
        let rel_open = src[pos..].find("{{")?;
        let open = pos + rel_open;
        let rel_close = src[open + 2..].find("}}")?;
        let close = open + 2 + rel_close;
        let token = src[open + 2..close].trim();
        if let Some(dir) = parsear_directiva(token) {
            match dir {
                Directiva::Para { .. } => depth += 1,
                Directiva::FinPara => {
                    if depth == 0 {
                        let body_end = linea_solo_espacios_antes(src, open).max(body_start);
                        return Some((
                            &src[body_start..body_end],
                            consume_salto_linea(src, close + 2),
                        ));
                    }
                    depth -= 1;
                }
                _ => {}
            }
        }
        pos = close + 2;
    }
    None
}

// ---------------------------------------------------------------------------
// Condiciones declarativas (`{{#si ...}}`)
// ---------------------------------------------------------------------------

fn evaluar_condicion(cond: &str, estado: &EstadoEval<'_>) -> bool {
    let c = strip_outer_parens(cond.trim());
    if c.is_empty() {
        return false;
    }
    // OR de menor precedencia: ` o `, ` or `, ` || `
    if let Some((a, b)) = split_logico(c, &[" || ", " or ", " o "]) {
        return evaluar_condicion(a, estado) || evaluar_condicion(b, estado);
    }
    // AND: ` y `, ` and `, ` && `
    if let Some((a, b)) = split_logico(c, &[" && ", " and ", " y "]) {
        return evaluar_condicion(a, estado) && evaluar_condicion(b, estado);
    }
    // NOT
    if let Some(rest) = c
        .strip_prefix('!')
        .or_else(|| c.strip_prefix("no "))
        .or_else(|| c.strip_prefix("NO "))
        .or_else(|| c.strip_prefix("not "))
        .or_else(|| c.strip_prefix("NOT "))
    {
        return !evaluar_condicion(rest, estado);
    }
    // Comparaciones binarias
    if let Some((izq, der)) = split_top_op(c, "!=") {
        return !comparar_igual(izq, der, estado);
    }
    if let Some((izq, der)) = split_top_op(c, "==") {
        return comparar_igual(izq, der, estado);
    }
    if let Some((izq, der)) = split_logico(c, &[" no contiene ", " !contiene "]) {
        return !evaluar_contiene(izq, der, estado);
    }
    if let Some((izq, der)) = split_logico(c, &[" contiene ", " contains "]) {
        return evaluar_contiene(izq, der, estado);
    }
    if let Some((izq, der)) = split_logico(c, &[" empieza ", " startswith "]) {
        let v = resolver_valor_expr(izq, estado).a_texto();
        let pref = unquote(der);
        return fold(&v).starts_with(&fold(&pref));
    }
    // Truthiness de variable / propiedad / parámetro
    resolver_valor_expr(c, estado).es_verdadero()
}

fn comparar_igual(izq: &str, der: &str, estado: &EstadoEval<'_>) -> bool {
    let v_izq = resolver_valor_expr(izq, estado);
    let der_trim = der.trim();
    let v_der = if (der_trim.starts_with('"') && der_trim.ends_with('"'))
        || (der_trim.starts_with('\'') && der_trim.ends_with('\''))
    {
        unquote(der_trim)
    } else {
        der_trim.to_owned()
    };
    match v_izq {
        ValorParam::Bool(b) => match fold(&v_der).as_str() {
            "true" | "si" | "1" => b,
            "false" | "no" | "0" => !b,
            _ => false,
        },
        other => fold(other.a_texto().trim()) == fold(v_der.trim()),
    }
}

fn evaluar_contiene(izq: &str, der: &str, estado: &EstadoEval<'_>) -> bool {
    let v = resolver_valor_expr(izq, estado);
    let aguja = unquote(der.trim());
    v.contiene(&aguja)
}

fn strip_outer_parens(mut s: &str) -> &str {
    loop {
        if !(s.starts_with('(') && s.ends_with(')')) {
            return s;
        }
        let mut depth = 0usize;
        let mut covers_all = true;
        for (idx, b) in s.bytes().enumerate() {
            if b == b'(' {
                depth += 1;
            } else if b == b')' {
                depth -= 1;
                if depth == 0 && idx + 1 < s.len() {
                    covers_all = false;
                    break;
                }
            }
        }
        if covers_all && depth == 0 {
            s = s[1..s.len() - 1].trim();
        } else {
            return s;
        }
    }
}

fn split_logico<'a>(s: &'a str, ops: &[&str]) -> Option<(&'a str, &'a str)> {
    let mut par = 0usize;
    let mut quote: Option<char> = None;
    let low = s.to_ascii_lowercase();
    for (i, ch) in s.char_indices() {
        if let Some(q) = quote {
            if ch == q {
                quote = None;
            }
            continue;
        }
        if ch == '"' || ch == '\'' {
            quote = Some(ch);
            continue;
        }
        if ch == '(' {
            par += 1;
        } else if ch == ')' {
            par = par.saturating_sub(1);
        } else if par == 0 {
            for op in ops {
                if low[i..].starts_with(op) {
                    return Some((s[..i].trim(), s[i + op.len()..].trim()));
                }
            }
        }
    }
    None
}

fn split_top_op<'a>(s: &'a str, op: &str) -> Option<(&'a str, &'a str)> {
    let mut par = 0usize;
    let mut quote: Option<char> = None;
    for (i, ch) in s.char_indices() {
        if let Some(q) = quote {
            if ch == q {
                quote = None;
            }
            continue;
        }
        if ch == '"' || ch == '\'' {
            quote = Some(ch);
            continue;
        }
        if ch == '(' {
            par += 1;
        } else if ch == ')' {
            par = par.saturating_sub(1);
        } else if par == 0 && s[i..].starts_with(op) {
            return Some((s[..i].trim(), s[i + op.len()..].trim()));
        }
    }
    None
}

fn resolver_valor_expr(expr: &str, estado: &EstadoEval<'_>) -> ValorParam {
    let t = expr.trim();
    if let Some(rest) = t.strip_prefix("prop:").or_else(|| t.strip_prefix("var:")) {
        return buscar_variable(rest.trim(), estado)
            .unwrap_or_else(|| ValorParam::Texto(String::new()));
    }
    if let Some(rest) = t.strip_prefix("nota:").or_else(|| t.strip_prefix("note:")) {
        return resolver_nota_expr(rest.trim(), estado)
            .unwrap_or_else(|| ValorParam::Texto(String::new()));
    }
    if let Some(rest) = t.strip_prefix("dv:").or_else(|| t.strip_prefix("eval:")) {
        if let Some(idx) = estado.index
            && let Ok(v) = dataview::evaluar_inline(idx, estado.ctx.ruta.as_ref(), rest.trim())
        {
            return match v {
                dataview::Valor::Bool(b) => ValorParam::Bool(b),
                dataview::Valor::Lista(l) => {
                    ValorParam::Lista(l.into_iter().map(|x| x.a_texto()).collect())
                }
                other => ValorParam::Texto(other.a_texto()),
            };
        }
        return ValorParam::Texto(String::new());
    }
    buscar_variable(t, estado).unwrap_or_else(|| ValorParam::Texto(String::new()))
}

fn resolver_lista(fuente: &str, estado: &EstadoEval<'_>) -> Vec<String> {
    match resolver_valor_expr(fuente, estado) {
        ValorParam::Lista(l) => l,
        ValorParam::Texto(s) if !s.trim().is_empty() => s
            .split(',')
            .map(|x| x.trim().to_owned())
            .filter(|x| !x.is_empty())
            .collect(),
        _ => Vec::new(),
    }
}

fn buscar_variable(nombre: &str, estado: &EstadoEval<'_>) -> Option<ValorParam> {
    let k = fold(nombre);
    if let Some(v) = estado.locales.get(&k) {
        return Some(v.clone());
    }
    if let Some(v) = estado.ctx.buscar_param(nombre) {
        return Some(v.clone());
    }
    if let Some(v) = estado.ctx.buscar_prop_actual(nombre) {
        return Some(v);
    }
    match k.as_str() {
        "seleccion" | "selection" => Some(ValorParam::Texto(estado.ctx.seleccion.clone())),
        "portapapeles" | "clipboard" => Some(ValorParam::Texto(estado.ctx.portapapeles.clone())),
        "titulo" | "title" => Some(ValorParam::Texto(estado.ctx.vars.titulo.clone())),
        "carpeta" | "folder" => Some(ValorParam::Texto(estado.ctx.vars.carpeta.clone())),
        "carpeta_nombre" => {
            let ultimo = estado
                .ctx
                .vars
                .carpeta
                .rsplit('/')
                .next()
                .unwrap_or("")
                .to_owned();
            Some(ValorParam::Texto(ultimo))
        }
        "ruta" | "path" => Some(ValorParam::Texto(
            estado
                .ctx
                .ruta
                .as_ref()
                .map_or_else(String::new, ToString::to_string),
        )),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// Resolución de tokens `{{...}}`
// ---------------------------------------------------------------------------

fn resolver_token(token: &str, raw: &str, estado: &mut EstadoEval<'_>, out: &mut String) {
    if token.is_empty() {
        out.push_str(raw);
        return;
    }

    // 1. Marcadores de cursor `{{cursor}}` / `{{cursor:N}}`
    let low = fold(token);
    if low == "cursor" {
        estado.cursores_raw.push((0, out.len()));
        return;
    }
    if let Some(rest) = low.strip_prefix("cursor:")
        && let Ok(n) = rest.trim().parse::<u32>()
    {
        estado.cursores_raw.push((n, out.len()));
        return;
    }

    // 2. Parámetros inline (`{{preguntar:Nombre|defecto}}`, `{{elegir:...}}`, `{{si_no:...}}`, `{{multi:...}}`)
    if let Some(def) = parsear_param_inline(token) {
        let val = estado
            .ctx
            .buscar_param(&def.nombre)
            .cloned()
            .unwrap_or(def.defecto);
        out.push_str(&val.a_texto());
        return;
    }

    // 3. Inclusión de sub-plantillas `{{incluir:Nombre}}` / `{{include:Nombre}}`
    if let Some(rest) = strip_prefijo_ci(token, &["incluir:", "include:"]) {
        if estado.profundidad_inclusion < MAX_INCLUSION_DEPTH
            && let Some(sub) = resolver_texto_plantilla(rest.trim(), estado)
        {
            let sin_fm = quitar_frontmatter_completo(&sub);
            estado.profundidad_inclusion += 1;
            eval_fragmento(sin_fm, estado, out);
            estado.profundidad_inclusion -= 1;
            return;
        }
        registrar_desconocida(token, raw, estado, out);
        return;
    }

    // 4. Variables de fecha y hora dinámicas
    if let Some(res) = resolver_fecha_hora(token, estado.ctx) {
        out.push_str(&res);
        return;
    }

    // 5. Extracción de otra nota: `{{nota:Nombre.clave}}` o `{{nota:Nombre#Sección}}`
    if let Some(rest) = strip_prefijo_ci(token, &["nota:", "note:"]) {
        if let Some(val) = resolver_nota_expr(rest.trim(), estado) {
            out.push_str(&val.a_texto());
            return;
        }
        registrar_desconocida(token, raw, estado, out);
        return;
    }

    // 6. Evaluación declarativa vía motor Dataview (065): `{{dv:...}}` / `{{eval:...}}`
    if let Some(rest) = strip_prefijo_ci(token, &["dv:", "eval:"]) {
        if let Some(idx) = estado.index
            && let Ok(val) = dataview::evaluar_inline(idx, estado.ctx.ruta.as_ref(), rest.trim())
        {
            out.push_str(&val.a_texto());
            return;
        }
        registrar_desconocida(token, raw, estado, out);
        return;
    }

    // 7. `{{prop:clave}}` / `{{var:clave}}`
    if let Some(rest) = strip_prefijo_ci(token, &["prop:", "var:"]) {
        if let Some(val) = buscar_variable(rest.trim(), estado) {
            out.push_str(&val.a_texto());
            return;
        }
        registrar_desconocida(token, raw, estado, out);
        return;
    }

    // 8. Variables simples (locales de `#para`, parámetros, propiedades actuales, contexto, `Vars`)
    if let Some(val) = buscar_variable(token, estado) {
        out.push_str(&val.a_texto());
        return;
    }
    if let Some(v) = estado.ctx.vars.get(token) {
        out.push_str(v);
        return;
    }

    registrar_desconocida(token, raw, estado, out);
}

fn registrar_desconocida(token: &str, raw: &str, estado: &mut EstadoEval<'_>, out: &mut String) {
    out.push_str(raw);
    if !estado.desconocidas.iter().any(|u| u == token) {
        estado.desconocidas.push(token.to_owned());
    }
}

fn strip_prefijo_ci<'a>(s: &'a str, prefijos: &[&str]) -> Option<&'a str> {
    let low = s.to_ascii_lowercase();
    for p in prefijos {
        if low.starts_with(p) {
            return Some(&s[p.len()..]);
        }
    }
    None
}

fn quitar_frontmatter_completo(src: &str) -> &str {
    let Some(region) = markdown::locate(src) else {
        return src;
    };
    let after = &src[region.end..];
    // Saltar línea de cierre `---`
    if let Some(pos) = after.find('\n') {
        &after[pos + 1..]
    } else {
        ""
    }
}

fn resolver_texto_plantilla(nombre: &str, estado: &EstadoEval<'_>) -> Option<String> {
    let k = fold(nombre);
    if let Some(s) = estado
        .ctx
        .plantillas_memoria
        .iter()
        .find(|(pk, _)| {
            let pf = fold(pk);
            pf == k || pf.strip_suffix(".md") == Some(k.as_str())
        })
        .map(|(_, v)| v.clone())
    {
        return Some(s);
    }
    let vault = estado.vault?;
    if let crate::links::Resolution::Found(path) = vault.resolve_wikilink(nombre)
        && let Ok(note) = vault.read_note(&path)
    {
        return Some(note.source);
    }
    // Buscar dentro de la carpeta de plantillas configurada.
    let cfg = vault.load_plantillas_config().config;
    for t in vault.templates_con_config(&cfg) {
        let fname = t.file_name();
        let stem = fname.rsplit_once('.').map_or(fname, |(s, _)| s);
        if (fold(stem) == k || fold(fname) == k || fold(t.as_str()) == k)
            && let Ok(note) = vault.read_note(&t)
        {
            return Some(note.source);
        }
    }
    None
}

fn resolver_nota_expr(expr: &str, estado: &EstadoEval<'_>) -> Option<ValorParam> {
    // 1. Sección: `Nota#Encabezado`
    if let Some((destino, ancla)) = expr.split_once('#') {
        let vault = estado.vault?;
        let crate::links::Resolution::Found(path) = vault.resolve_wikilink(destino.trim()) else {
            return None;
        };
        let note = vault.read_note(&path).ok()?;
        let texto_sec = extraer_seccion_markdown(&note.source, ancla.trim())?;
        return Some(ValorParam::Texto(texto_sec));
    }
    // 2. Propiedad de otra nota: `Nota.clave`
    let (destino, clave) = expr.rsplit_once('.')?;
    let destino = destino.trim();
    let clave = clave.trim();
    if destino.is_empty() || clave.is_empty() {
        return None;
    }
    // Primero intentar vía SearchIndex en memoria (cero E/S).
    if let Some(idx) = estado.index {
        let d_fold = fold(destino);
        if let Some((_, doc)) = idx.docs.iter().find(|(p, d)| {
            d.name == d_fold || fold(p.as_str()) == d_fold || fold(p.file_name()) == d_fold
        }) {
            let k_fold = fold(clave);
            if let Some((_, pv)) = doc.values.iter().find(|(vk, _)| fold(vk) == k_fold) {
                return Some(prop_a_valor_param(pv));
            }
            if (k_fold == "titulo" || k_fold == "title")
                && let Some(t) = &doc.title
            {
                return Some(ValorParam::Texto(t.clone()));
            }
        }
    }
    // Respaldo vía Vault directo.
    let vault = estado.vault?;
    let crate::links::Resolution::Found(path) = vault.resolve_wikilink(destino) else {
        return None;
    };
    let note = vault.read_note(&path).ok()?;
    let k_fold = fold(clave);
    if let Some(pb) = &note.props
        && let Some(entry) = pb.entries.iter().find(|e| fold(&e.key) == k_fold)
    {
        return Some(prop_a_valor_param(&entry.value));
    }
    for (ik, iv) in crate::tags::inline_fields(note.body()) {
        if fold(&ik) == k_fold {
            return Some(ValorParam::Texto(iv));
        }
    }
    None
}

fn extraer_seccion_markdown(source: &str, encabezado: &str) -> Option<String> {
    let objetivo = fold(encabezado.trim_start_matches('#').trim());
    let mut en_seccion = false;
    let mut nivel_obj = 0usize;
    let mut lineas = Vec::new();
    for line in source.lines() {
        let t = line.trim_start();
        if t.starts_with('#') {
            let nivel = t.bytes().take_while(|&b| b == b'#').count();
            let rest = &t[nivel..];
            if nivel <= 6 && rest.starts_with(' ') {
                let titulo = rest.trim();
                if en_seccion {
                    if nivel <= nivel_obj {
                        break;
                    }
                } else if fold(titulo) == objetivo {
                    en_seccion = true;
                    nivel_obj = nivel;
                    continue;
                }
            }
        }
        if en_seccion {
            lineas.push(line);
        }
    }
    if en_seccion {
        Some(lineas.join("\n").trim().to_owned())
    } else {
        None
    }
}

// ---------------------------------------------------------------------------
// Fechas y horas dinámicas
// ---------------------------------------------------------------------------

fn resolver_fecha_hora(token: &str, ctx: &ContextoPlantilla) -> Option<String> {
    let base = Fecha::parse(&ctx.vars.fecha).unwrap_or_else(Fecha::hoy);
    let low = fold(token);
    match low.as_str() {
        "fecha" | "date" => return Some(ctx.vars.fecha.clone()),
        "ayer" | "yesterday" => return Some(base.sumar_dias(-1).to_string()),
        "manana" | "tomorrow" => return Some(base.sumar_dias(1).to_string()),
        "hora" | "time" => return Some(ctx.vars.hora.clone()),
        "dia_semana" | "weekday" => return Some(nombre_dia_semana(base.dia_semana_lunes()).into()),
        "mes" | "month" => return Some(nombre_mes(base.mes).into()),
        "anio" | "ano" | "year" => return Some(format!("{:04}", base.anio)),
        "semana" | "week" => return Some(format!("{:02}", semana_iso(base))),
        _ => {}
    }

    if let Some(rest) = strip_prefijo_ci(token, &["hora:", "time:"]) {
        let fmt = rest.trim();
        let hh = ctx.hora_completa.get(0..2).unwrap_or("00");
        let mm = ctx.hora_completa.get(3..5).unwrap_or("00");
        let ss = ctx.hora_completa.get(6..8).unwrap_or("00");
        return Some(
            fmt.replace("HH", hh)
                .replace("mm", mm)
                .replace("MM", mm)
                .replace("ss", ss)
                .replace("SS", ss),
        );
    }

    if let Some(rest) = strip_prefijo_ci(token, &["fecha:", "date:"]) {
        let spec = rest.trim();
        let (offset_part, fmt_part) = match spec.split_once(':') {
            Some((a, b)) if es_offset_fecha(a.trim()) => (Some(a.trim()), Some(b.trim())),
            _ if es_offset_fecha(spec) => (Some(spec), None),
            _ => (None, Some(spec)),
        };
        let fecha = match offset_part {
            Some(off) => aplicar_offset_fecha(base, off)?,
            None => base,
        };
        let s = match fmt_part {
            Some(fmt) => formatear_fecha(fecha, fmt),
            None => fecha.to_string(),
        };
        return Some(s);
    }

    None
}

fn es_offset_fecha(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() >= 3 && matches!(b[0], b'+' | b'-') && b[1..b.len() - 1].iter().all(u8::is_ascii_digit)
}

fn aplicar_offset_fecha(base: Fecha, off: &str) -> Option<Fecha> {
    let signo: i64 = if off.starts_with('-') { -1 } else { 1 };
    let unit = off.chars().last()?.to_ascii_lowercase();
    let n: i64 = off[1..off.len() - 1].parse().ok()?;
    let delta = signo * n;
    match unit {
        'd' => Some(base.sumar_dias(delta)),
        'w' | 's' => Some(base.sumar_dias(delta * 7)),
        'm' => {
            let total_meses = i64::from(base.anio) * 12 + i64::from(base.mes - 1) + delta;
            let anio = total_meses.div_euclid(12) as i32;
            let mes = (total_meses.rem_euclid(12) + 1) as u8;
            let dia = base.dia.min(dias_del_mes(anio, mes));
            Some(Fecha { anio, mes, dia })
        }
        'y' | 'a' => {
            let anio = base.anio + delta as i32;
            let dia = base.dia.min(dias_del_mes(anio, base.mes));
            Some(Fecha {
                anio,
                mes: base.mes,
                dia,
            })
        }
        _ => None,
    }
}

fn formatear_fecha(f: Fecha, fmt: &str) -> String {
    fmt.replace("YYYY", &format!("{:04}", f.anio))
        .replace("AAAA", &format!("{:04}", f.anio))
        .replace("yyyy", &format!("{:04}", f.anio))
        .replace("MMMM", nombre_mes(f.mes))
        .replace("MM", &format!("{:02}", f.mes))
        .replace("dddd", nombre_dia_semana(f.dia_semana_lunes()))
        .replace("DD", &format!("{:02}", f.dia))
        .replace("dd", &format!("{:02}", f.dia))
}

fn nombre_mes(m: u8) -> &'static str {
    match m {
        1 => "enero",
        2 => "febrero",
        3 => "marzo",
        4 => "abril",
        5 => "mayo",
        6 => "junio",
        7 => "julio",
        8 => "agosto",
        9 => "septiembre",
        10 => "octubre",
        11 => "noviembre",
        12 => "diciembre",
        _ => "",
    }
}

fn nombre_dia_semana(d: u8) -> &'static str {
    match d {
        0 => "lunes",
        1 => "martes",
        2 => "miércoles",
        3 => "jueves",
        4 => "viernes",
        5 => "sábado",
        6 => "domingo",
        _ => "",
    }
}

fn semana_iso(f: Fecha) -> u32 {
    let ene1 = Fecha {
        anio: f.anio,
        mes: 1,
        dia: 1,
    };
    let doy = (f.a_dias_epoch() - ene1.a_dias_epoch()) as u32 + 1;
    let dow = u32::from(f.dia_semana_lunes()) + 1;
    ((doy + 10).saturating_sub(dow) / 7).clamp(1, 53)
}

/// Sugerencias de variables/directivas para autocompletado `{{...` en vista Código.
pub const SUGERENCIAS_PLANTILLA: &[(&str, &str)] = &[
    ("{{fecha}}", "Fecha de hoy (AAAA-MM-DD)"),
    ("{{fecha:+1d}}", "Fecha desplazada (+1d, -7d, +1m, +1y)"),
    ("{{fecha:DD/MM/YYYY}}", "Fecha con formato personalizado"),
    ("{{ayer}}", "Fecha de ayer"),
    ("{{manana}}", "Fecha de mañana"),
    ("{{hora}}", "Hora actual (HH:MM)"),
    ("{{dia_semana}}", "Día de la semana"),
    ("{{mes}}", "Nombre del mes"),
    ("{{anio}}", "Año actual"),
    ("{{semana}}", "Número de semana ISO"),
    ("{{titulo}}", "Nombre de la nota"),
    ("{{carpeta}}", "Carpeta de destino"),
    ("{{ruta}}", "Ruta relativa de la nota"),
    ("{{portapapeles}}", "Contenido del portapapeles"),
    ("{{seleccion}}", "Texto seleccionado en el editor"),
    ("{{cursor}}", "Posición inicial del cursor"),
    ("{{cursor:1}}", "Primer hueco de salto (Alt+J)"),
    ("{{preguntar:Nombre|defecto}}", "Pedir texto al aplicar"),
    ("{{elegir:Nombre|Op1,Op2}}", "Elegir opción al aplicar"),
    ("{{si_no:Nombre|sí}}", "Casilla sí/no al aplicar"),
    ("{{multi:secciones|A,B,C}}", "Elegir varias secciones"),
    ("{{prop:clave}}", "Propiedad de la nota actual"),
    ("{{nota:Nota.clave}}", "Propiedad de otra nota"),
    ("{{nota:Nota#Sección}}", "Sección de otra nota"),
    ("{{dv:expresión}}", "Expresión Dataview (sin JS)"),
    ("{{incluir:Plantilla}}", "Incluir otra plantilla"),
    ("{{#si condicion}}\n\n{{/si}}", "Sección condicional"),
    (
        "{{#para item en lista}}\n- {{item}}\n{{/para}}",
        "Repetir por lista",
    ),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dos_notas_misma_plantilla_secciones_distintas() {
        let plantilla = "\
---
type: plantilla
parametros:
  tipo:
    etiqueta: Tipo de clase
    tipo: elegir
    opciones: [Teórica, Práctica, Laboratorio]
    defecto: Teórica
  secciones:
    etiqueta: Secciones
    tipo: multi
    opciones: [Resumen, Ejercicios, Bibliografía]
  con_demo:
    etiqueta: Demostración
    tipo: si_no
    defecto: false
---
# {{titulo}} ({{fecha:DD/MM/YYYY}})

{{#si tipo == Práctica}}
## Guía de práctica
Resolver problemas asignados.
{{#sino si tipo == Laboratorio}}
## Protocolo de laboratorio
Registrar mediciones.
{{#sino}}
## Desarrollo teórico
{{/si}}
{{#si con_demo}}
### Demostración
{{cursor:1}}
{{/si}}
{{#si secciones contiene Ejercicios}}
## Ejercicios
{{#para sec en secciones}}
- Sección activa: {{sec}}
{{/para}}
{{/si}}
{{#si secciones contiene Bibliografía}}
## Bibliografía
- {{cursor:2}}
{{/si}}
";
        let defs = extraer_parametros(plantilla);
        assert_eq!(defs.len(), 3);
        assert_eq!(defs[0].nombre, "tipo");
        assert!(matches!(defs[1].tipo, TipoParametro::Multi(_)));
        assert_eq!(defs[2].tipo, TipoParametro::SiNo);

        // Nota 1: Teórica + demostración + Bibliografía
        let mut ctx1 = ContextoPlantilla::desde_vars(&Vars {
            fecha: "2026-11-27".into(),
            hora: "16:00".into(),
            titulo: "Teorema espectral".into(),
            carpeta: "wiki/algebra".into(),
        });
        ctx1.parametros
            .insert("tipo".into(), ValorParam::Texto("Teórica".into()));
        ctx1.parametros
            .insert("con_demo".into(), ValorParam::Bool(true));
        ctx1.parametros.insert(
            "secciones".into(),
            ValorParam::Lista(vec!["Bibliografía".into()]),
        );
        let r1 = render_avanzado(plantilla, &ctx1, None, None);
        assert!(!r1.texto.contains("parametros:"));
        assert!(r1.texto.contains("# Teorema espectral (27/11/2026)"));
        assert!(r1.texto.contains("## Desarrollo teórico"));
        assert!(r1.texto.contains("### Demostración"));
        assert!(r1.texto.contains("## Bibliografía"));
        assert!(!r1.texto.contains("## Ejercicios"));
        assert!(!r1.texto.contains("## Guía de práctica"));
        assert_eq!(r1.cursores.len(), 2);

        // Nota 2: Práctica + Ejercicios (sin demostración ni bibliografía)
        let mut ctx2 = ContextoPlantilla::desde_vars(&Vars {
            fecha: "2026-11-27".into(),
            hora: "16:00".into(),
            titulo: "TP 4".into(),
            carpeta: "wiki/algebra".into(),
        });
        ctx2.parametros
            .insert("tipo".into(), ValorParam::Texto("Práctica".into()));
        ctx2.parametros
            .insert("con_demo".into(), ValorParam::Bool(false));
        ctx2.parametros.insert(
            "secciones".into(),
            ValorParam::Lista(vec!["Resumen".into(), "Ejercicios".into()]),
        );
        let r2 = render_avanzado(plantilla, &ctx2, None, None);
        assert!(r2.texto.contains("## Guía de práctica"));
        assert!(r2.texto.contains("## Ejercicios"));
        assert!(r2.texto.contains("- Sección activa: Resumen"));
        assert!(r2.texto.contains("- Sección activa: Ejercicios"));
        assert!(!r2.texto.contains("### Demostración"));
        assert!(!r2.texto.contains("## Bibliografía"));
    }

    #[test]
    fn fechas_inclusion_seleccion_y_config_yaml() {
        let mut ctx = ContextoPlantilla::desde_vars(&Vars {
            fecha: "2026-11-27".into(),
            hora: "09:30".into(),
            titulo: "Resumen".into(),
            carpeta: "proyectos/fisica".into(),
        });
        ctx.seleccion = "Texto destacado".into();
        ctx.plantillas_memoria.insert(
            "Encabezado".into(),
            "---\ntype: plantilla\n---\n> Carpeta: {{carpeta_nombre}} ({{manana}})\n".into(),
        );
        let src = "{{incluir:Encabezado}}\nAyer: {{ayer}} | +1m: {{fecha:+1m}} | Envoltura: {{seleccion}}{{cursor}}";
        let r = render_avanzado(src, &ctx, None, None);
        assert!(r.texto.contains("> Carpeta: fisica (2026-11-28)"));
        assert!(r.texto.contains("Ayer: 2026-11-26"));
        assert!(r.texto.contains("+1m: 2026-12-27"));
        assert!(r.texto.contains("Envoltura: Texto destacado"));
        assert_eq!(r.cursores, vec![r.texto.len()]);

        // Round-trip `.orbital/plantillas.yaml`
        let mut cfg = PlantillasConfig {
            carpeta: Some(RelPath::new("plantillas").unwrap()),
            reglas_carpeta: Vec::new(),
        };
        cfg.asignar_regla(
            RelPath::new("proyectos").unwrap(),
            RelPath::new("plantillas/proyecto.md").unwrap(),
            true,
        );
        let txt = cfg.a_yaml();
        let parsed = PlantillasConfig::desde_yaml(&txt).unwrap();
        assert_eq!(parsed, cfg);
        assert_eq!(
            parsed
                .plantilla_para_carpeta(Some(&RelPath::new("proyectos/sub").unwrap()))
                .map(RelPath::as_str),
            Some("plantillas/proyecto.md")
        );
    }
}
