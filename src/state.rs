//! Estado de la app entre sesiones: `$XDG_CONFIG_HOME/orbital/estado.yaml` (research R9).
//!
//! Se lee y se escribe siempre fuera del hilo principal (`gio::spawn_blocking`).

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use gtk::glib;
use orbital_vault::props::emit::{self, LineEnding};
use orbital_vault::props::yaml::parse_block;
use orbital_vault::props::{PropValue, find};
use orbital_vault::write::atomic_write;

const MAX_RECENT: usize = 10;
const MAX_RECENT_NOTES_PER_VAULT: usize = 20;
/// Tamaño de la ventana sin maximizar la primera vez, y el mínimo (056).
const DEFAULT_WIDTH: i32 = 1100;
const DEFAULT_HEIGHT: i32 = 720;
pub const MIN_WIDTH: i32 = 640;
pub const MIN_HEIGHT: i32 = 450;

/// Bóvedas recientes y la última abierta.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AppState {
    pub last_vault: Option<PathBuf>,
    pub recent: Vec<PathBuf>,
    /// Últimas notas abiertas por bóveda (hasta 20 por bóveda, T019 de la 004).
    pub recent_notes: HashMap<PathBuf, Vec<String>>,
    /// Última vista usada en notas `.md` (FR-013 de la 002).
    pub md_view: Option<String>,
    /// Última vista usada en notas `.html`.
    pub html_view: Option<String>,
    /// Si la búsqueda incluye archivos de `raw/` (T017 de la 004).
    pub search_raw: bool,
    /// Ancho de la ventana sin maximizar (al que vuelve si se desmaximiza; 056).
    pub window_width: Option<i32>,
    /// Alto de la ventana sin maximizar.
    pub window_height: Option<i32>,
    /// Números de línea apagados en la vista Código (054; por defecto se ven).
    pub hide_line_numbers: bool,
    /// Autocompletado inteligente de palabras/diccionarios/frontmatter apagado (069; por defecto activo).
    pub disable_smart_completion: bool,
    /// Pegado inteligente de URL en selección apagado (072; por defecto activo).
    pub disable_url_into_selection: bool,
    /// Comportamiento al pegar URL sin selección (072): `nada`, `auto`, `vacio`, `angulos`.
    pub url_paste_empty_mode: String,
    /// Visibilidad de la manija de arrastre de bloques (073): `hover`, `siempre`, `oculta`.
    pub block_handle_visibility: String,
    /// Estilo de ícono de la manija de bloques (073): `puntos`, `punto`, `lineas`, `cuadrado`.
    pub block_handle_style: String,
    /// Desactiva revelar texto ofuscado (`~{...}` / `~(...)`) al pasar el mouse (074).
    pub disable_blur_hover: bool,
    /// Desactiva viñetas jerárquicas (`⇒`/`→`/`•` y numeración bajo `:`) en Lectura (075).
    pub disable_better_bullets: bool,
    /// Desactiva formato contextual en listas (`Nota:`, `Término | Def`, `!`, años) (075).
    pub disable_bullet_formatting: bool,
    /// Desactiva la revisión ortográfica con Hunspell (018; por defecto activa en Código).
    pub disable_spellcheck: bool,
    /// Desactiva las heurísticas offline de sintaxis y gramática (018; por defecto activas).
    pub disable_syntax_check: bool,
    /// Activa subrayados de ortografía/sintaxis también en la vista Lectura (018; apagada por defecto).
    pub spellcheck_in_reader: bool,
    /// Idiomas activos para Hunspell (018; vacío = autodetección).
    pub spellcheck_languages: Vec<String>,
    /// Desactiva el resaltado de rimas en vivo dentro de ` ```poema ` / ` ```letra ` en Código (020a).
    pub disable_lyric_highlight: bool,
    /// Desactiva el seseo/yeísmo rioplatense en el análisis de rimas (020a; activo por defecto).
    pub disable_lyric_seseo: bool,
    /// Valores por defecto de la tabla de contenidos (035): los toma un ` ```toc ` que no
    /// escribe esa opción.
    pub toc: orbital_vault::toc::TocDefaults,
    /// Valores por defecto del índice por etiqueta (036).
    pub indice: orbital_vault::indice::IndiceDefaults,
    /// Colores propios para texto y resaltado `{nombre:texto}` (063): `(nombre, "#rrggbb")`.
    pub text_colors: Vec<(String, String)>,
    /// Notas parecidas (080).
    pub parecidas: Parecidas,
    /// Estilo de citas de las notas sin `csl:` (081): `citas_estilo`; por defecto APA 7.
    pub citas_estilo: orbital_citas::estilos::Estilo,
    /// Última carpeta de destino al importar fuentes (081): `citas_carpeta_importar`.
    pub citas_carpeta_importar: Option<String>,
    /// Ground o Garden y la vista de Medios (082): `garden`.
    pub garden: GardenState,
}

/// Lo que Garden recuerda entre sesiones (082, contrato de interfaz §5).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GardenState {
    pub modo: crate::garden::Modo,
    /// El módulo visible (`medios`); vacío = el primero.
    pub modulo: String,
    pub medios: MediosState,
}

/// La vista de Medios: vista, forma y la consulta (sin el texto de búsqueda).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MediosState {
    /// `coleccion`, `diario` o `listas`; vacío = `coleccion`.
    pub vista: String,
    /// La vista de lista compacta en lugar de la grilla.
    pub lista: bool,
    pub consulta: orbital_garden::Consulta,
}

/// Preferencias de Notas parecidas (080): `parecidas_modelo`, `parecidas_excluir` y
/// `parecidas_alcance`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Parecidas {
    /// Usar el modelo de significado (apagado por defecto).
    pub modelo: bool,
    /// Carpetas excluidas, como en ` ```indice ` (036).
    pub excluir: Vec<String>,
    /// Último alcance del panel: por sección (`true`) o nota entera.
    pub por_seccion: bool,
}

fn state_file() -> PathBuf {
    glib::user_config_dir().join("orbital").join("estado.yaml")
}

impl AppState {
    /// Lee el estado. Si falta o no se entiende, devuelve un estado vacío.
    pub fn load() -> Self {
        Self::load_from(&state_file())
    }

    fn load_from(path: &Path) -> Self {
        let Ok(text) = fs::read_to_string(path) else {
            return Self::default();
        };
        let Ok(entries) = parse_block(&text) else {
            return Self::default();
        };
        let last_vault = find(&entries, "last_vault")
            .and_then(|e| e.value.as_text())
            .map(PathBuf::from);
        let recent = match find(&entries, "recent").map(|e| &e.value) {
            Some(PropValue::List(items)) => items
                .iter()
                .filter_map(PropValue::as_text)
                .map(PathBuf::from)
                .collect(),
            _ => Vec::new(),
        };
        let recent_notes = match find(&entries, "recent_notes").map(|e| &e.value) {
            Some(PropValue::Map(pairs)) => {
                let mut map = HashMap::new();
                for (vault_str, val) in pairs {
                    if let PropValue::List(items) = val {
                        let notes: Vec<String> = items
                            .iter()
                            .filter_map(PropValue::as_text)
                            .map(str::to_owned)
                            .collect();
                        map.insert(PathBuf::from(vault_str), notes);
                    }
                }
                map
            }
            _ => HashMap::new(),
        };
        let md_view = find(&entries, "md_view")
            .and_then(|e| e.value.as_text())
            .map(str::to_owned);
        let html_view = find(&entries, "html_view")
            .and_then(|e| e.value.as_text())
            .map(str::to_owned);
        let search_raw = find(&entries, "search_raw")
            .and_then(|e| match &e.value {
                PropValue::Bool(b) => Some(*b),
                PropValue::Text(s) => Some(s == "true"),
                _ => None,
            })
            .unwrap_or(false);
        let window_width = find(&entries, "window_width").and_then(|e| match &e.value {
            PropValue::Number(s) | PropValue::Text(s) => s.parse().ok(),
            _ => None,
        });
        let window_height = find(&entries, "window_height").and_then(|e| match &e.value {
            PropValue::Number(s) | PropValue::Text(s) => s.parse().ok(),
            _ => None,
        });
        let hide_line_numbers = find(&entries, "line_numbers").is_some_and(|e| match &e.value {
            PropValue::Bool(b) => !*b,
            PropValue::Text(s) => s == "false",
            _ => false,
        });
        let disable_smart_completion =
            find(&entries, "smart_completion").is_some_and(|e| match &e.value {
                PropValue::Bool(b) => !*b,
                PropValue::Text(s) => s == "false",
                _ => false,
            });
        let disable_url_into_selection =
            find(&entries, "url_into_selection").is_some_and(|e| match &e.value {
                PropValue::Bool(b) => !*b,
                PropValue::Text(s) => s == "false",
                _ => false,
            });
        let url_paste_empty_mode = find(&entries, "url_paste_empty_mode")
            .and_then(|e| e.value.as_text())
            .map(str::to_owned)
            .unwrap_or_default();
        let block_handle_visibility = find(&entries, "block_handle_visibility")
            .and_then(|e| e.value.as_text())
            .map(str::to_owned)
            .unwrap_or_default();
        let block_handle_style = find(&entries, "block_handle_style")
            .and_then(|e| e.value.as_text())
            .map(str::to_owned)
            .unwrap_or_default();
        let disable_blur_hover = find(&entries, "blur_hover").is_some_and(|e| match &e.value {
            PropValue::Bool(b) => !*b,
            PropValue::Text(s) => s == "false",
            _ => false,
        });
        let disable_better_bullets =
            find(&entries, "better_bullets").is_some_and(|e| match &e.value {
                PropValue::Bool(b) => !*b,
                PropValue::Text(s) => s == "false",
                _ => false,
            });
        let disable_bullet_formatting =
            find(&entries, "bullet_formatting").is_some_and(|e| match &e.value {
                PropValue::Bool(b) => !*b,
                PropValue::Text(s) => s == "false",
                _ => false,
            });
        let disable_spellcheck = find(&entries, "spellcheck").is_some_and(|e| match &e.value {
            PropValue::Bool(b) => !*b,
            PropValue::Text(s) => s == "false",
            _ => false,
        });
        let disable_syntax_check = find(&entries, "syntax_check").is_some_and(|e| match &e.value {
            PropValue::Bool(b) => !*b,
            PropValue::Text(s) => s == "false",
            _ => false,
        });
        let spellcheck_in_reader =
            find(&entries, "spellcheck_reader").is_some_and(|e| match &e.value {
                PropValue::Bool(b) => *b,
                PropValue::Text(s) => s == "true",
                _ => false,
            });
        let spellcheck_languages = match find(&entries, "spellcheck_languages").map(|e| &e.value) {
            Some(PropValue::List(items)) => items
                .iter()
                .filter_map(PropValue::as_text)
                .map(str::to_owned)
                .collect(),
            _ => Vec::new(),
        };
        let disable_lyric_highlight =
            find(&entries, "lyric_highlight").is_some_and(|e| match &e.value {
                PropValue::Bool(b) => !*b,
                PropValue::Text(s) => s == "false",
                _ => false,
            });
        let disable_lyric_seseo = find(&entries, "lyric_seseo").is_some_and(|e| match &e.value {
            PropValue::Bool(b) => !*b,
            PropValue::Text(s) => s == "false",
            _ => false,
        });
        let toc = toc_from(&entries);
        let indice = indice_from(&entries);
        let parecidas = parecidas_from(&entries);
        let citas_estilo = find(&entries, "citas_estilo")
            .and_then(|e| e.value.as_text())
            .and_then(orbital_citas::estilos::Estilo::desde_nombre)
            .unwrap_or_default();
        let citas_carpeta_importar = find(&entries, "citas_carpeta_importar")
            .and_then(|e| e.value.as_text())
            .map(str::to_owned);
        let text_colors = match find(&entries, "text_colors").map(|e| &e.value) {
            Some(PropValue::Map(pairs)) => pairs
                .iter()
                .filter_map(|(k, v)| {
                    let hex = v
                        .as_text()
                        .and_then(orbital_vault::iconos_catalogo::normalizar_color)?;
                    orbital_vault::colores::nombre_color_valido(k)
                        .then(|| (k.to_ascii_lowercase(), hex))
                })
                .collect(),
            _ => Vec::new(),
        };
        Self {
            last_vault,
            recent,
            recent_notes,
            md_view,
            html_view,
            search_raw,
            window_width,
            window_height,
            hide_line_numbers,
            disable_smart_completion,
            disable_url_into_selection,
            url_paste_empty_mode,
            block_handle_visibility,
            block_handle_style,
            disable_blur_hover,
            disable_better_bullets,
            disable_bullet_formatting,
            disable_spellcheck,
            disable_syntax_check,
            spellcheck_in_reader,
            spellcheck_languages,
            disable_lyric_highlight,
            disable_lyric_seseo,
            toc,
            indice,
            text_colors,
            parecidas,
            citas_estilo,
            citas_carpeta_importar,
            garden: garden_from(&entries),
        }
    }

    /// Tamaño de la ventana sin maximizar (056): el guardado, o 1100×720 la primera vez, nunca
    /// menos que el mínimo de la ventana (640×450). La ventana abre siempre maximizada; este es
    /// el tamaño al que vuelve si se desmaximiza.
    pub fn restore_size(&self) -> (i32, i32) {
        (
            self.window_width.unwrap_or(DEFAULT_WIDTH).max(MIN_WIDTH),
            self.window_height.unwrap_or(DEFAULT_HEIGHT).max(MIN_HEIGHT),
        )
    }

    /// Registra que se abrió `vault`.
    pub fn opened(&mut self, vault: &Path) {
        self.last_vault = Some(vault.to_path_buf());
        self.recent.retain(|p| p != vault);
        self.recent.insert(0, vault.to_path_buf());
        self.recent.truncate(MAX_RECENT);
    }

    /// Registra que se abrió la nota `note` (ruta relativa) en `vault` (T019).
    pub fn note_opened(&mut self, vault: &Path, note: &str) {
        let list = self.recent_notes.entry(vault.to_path_buf()).or_default();
        list.retain(|p| p != note);
        list.insert(0, note.to_owned());
        list.truncate(MAX_RECENT_NOTES_PER_VAULT);
    }

    /// Retorna las notas recientes para `vault` (hasta 20).
    pub fn recent_notes_for(&self, vault: &Path) -> &[String] {
        self.recent_notes
            .get(vault)
            .map(|v| v.as_slice())
            .unwrap_or(&[])
    }

    /// Guarda el estado de forma atómica.
    pub fn save(&self) -> std::io::Result<()> {
        self.save_to(&state_file())
    }

    fn save_to(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let text = |p: &Path| PropValue::Text(p.to_string_lossy().into_owned());
        let mut entries = Vec::with_capacity(3);
        if let Some(v) = &self.last_vault {
            entries.push(("last_vault", text(v)));
        }
        entries.push((
            "recent",
            PropValue::List(self.recent.iter().map(|p| text(p)).collect()),
        ));
        if !self.recent_notes.is_empty() {
            let mut pairs = Vec::with_capacity(self.recent_notes.len());
            for (vault, notes) in &self.recent_notes {
                let note_values = notes.iter().map(|n| PropValue::Text(n.clone())).collect();
                pairs.push((
                    vault.to_string_lossy().into_owned(),
                    PropValue::List(note_values),
                ));
            }
            pairs.sort_by(|a, b| a.0.cmp(&b.0));
            entries.push(("recent_notes", PropValue::Map(pairs)));
        }
        if let Some(v) = &self.html_view {
            entries.push(("html_view", PropValue::Text(v.clone())));
        }
        if let Some(v) = &self.md_view {
            entries.push(("md_view", PropValue::Text(v.clone())));
        }
        if self.search_raw {
            entries.push(("search_raw", PropValue::Bool(true)));
        }
        if let Some(w) = self.window_width {
            entries.push(("window_width", PropValue::Number(w.to_string())));
        }
        if let Some(h) = self.window_height {
            entries.push(("window_height", PropValue::Number(h.to_string())));
        }
        if self.hide_line_numbers {
            entries.push(("line_numbers", PropValue::Bool(false)));
        }
        if self.disable_smart_completion {
            entries.push(("smart_completion", PropValue::Bool(false)));
        }
        if self.disable_url_into_selection {
            entries.push(("url_into_selection", PropValue::Bool(false)));
        }
        if !self.url_paste_empty_mode.is_empty() && self.url_paste_empty_mode != "nada" {
            entries.push((
                "url_paste_empty_mode",
                PropValue::Text(self.url_paste_empty_mode.clone()),
            ));
        }
        if !self.block_handle_visibility.is_empty() && self.block_handle_visibility != "hover" {
            entries.push((
                "block_handle_visibility",
                PropValue::Text(self.block_handle_visibility.clone()),
            ));
        }
        if !self.block_handle_style.is_empty() && self.block_handle_style != "puntos" {
            entries.push((
                "block_handle_style",
                PropValue::Text(self.block_handle_style.clone()),
            ));
        }
        if self.disable_blur_hover {
            entries.push(("blur_hover", PropValue::Bool(false)));
        }
        if self.disable_better_bullets {
            entries.push(("better_bullets", PropValue::Bool(false)));
        }
        if self.disable_bullet_formatting {
            entries.push(("bullet_formatting", PropValue::Bool(false)));
        }
        if self.disable_spellcheck {
            entries.push(("spellcheck", PropValue::Bool(false)));
        }
        if self.disable_syntax_check {
            entries.push(("syntax_check", PropValue::Bool(false)));
        }
        if self.spellcheck_in_reader {
            entries.push(("spellcheck_reader", PropValue::Bool(true)));
        }
        if !self.spellcheck_languages.is_empty() {
            entries.push((
                "spellcheck_languages",
                PropValue::List(
                    self.spellcheck_languages
                        .iter()
                        .cloned()
                        .map(PropValue::Text)
                        .collect(),
                ),
            ));
        }
        if self.disable_lyric_highlight {
            entries.push(("lyric_highlight", PropValue::Bool(false)));
        }
        if self.disable_lyric_seseo {
            entries.push(("lyric_seseo", PropValue::Bool(false)));
        }
        toc_entries(&self.toc, &mut entries);
        indice_entries(&self.indice, &mut entries);
        parecidas_entries(&self.parecidas, &mut entries);
        if self.citas_estilo != orbital_citas::estilos::Estilo::default() {
            entries.push((
                "citas_estilo",
                PropValue::Text(self.citas_estilo.nombre().to_owned()),
            ));
        }
        if let Some(c) = &self.citas_carpeta_importar {
            entries.push(("citas_carpeta_importar", PropValue::Text(c.clone())));
        }
        garden_entries(&self.garden, &mut entries);
        if !self.text_colors.is_empty() {
            let pairs = self
                .text_colors
                .iter()
                .map(|(k, v)| (k.clone(), PropValue::Text(v.clone())))
                .collect();
            entries.push(("text_colors", PropValue::Map(pairs)));
        }
        atomic_write(path, emit::document(&entries, LineEnding::Lf).as_bytes()).map(|_| ())
    }
}

/// Los valores por defecto de la tabla de contenidos guardados (035): `toc_title`, `toc_style`,
/// `toc_min_level`, `toc_max_level`, `toc_links` y `toc_hide_empty`. Lo que falta o no se
/// entiende queda con el valor de fábrica.
fn toc_from(entries: &[orbital_vault::props::PropEntry]) -> orbital_vault::toc::TocDefaults {
    use orbital_vault::toc::{TocDefaults, TocStyle};
    let mut d = TocDefaults::default();
    let texto = |k: &str| {
        find(entries, k).and_then(|e| match &e.value {
            PropValue::Text(s) | PropValue::Number(s) => Some(s.clone()),
            PropValue::Bool(b) => Some(b.to_string()),
            _ => None,
        })
    };
    if let Some(t) = texto("toc_title") {
        d.title = t;
    }
    if let Some(s) = texto("toc_style").and_then(|s| TocStyle::from_name(&s)) {
        d.style = s;
    }
    if let Some(n) = texto("toc_min_level").and_then(|s| s.parse::<u8>().ok()) {
        d.min_level = n.min(6);
    }
    if let Some(n) = texto("toc_max_level").and_then(|s| s.parse::<u8>().ok()) {
        d.max_level = n.min(6);
    }
    if let Some(b) = texto("toc_links").and_then(|s| s.parse::<bool>().ok()) {
        d.include_links = b;
    }
    if let Some(b) = texto("toc_hide_empty").and_then(|s| s.parse::<bool>().ok()) {
        d.hide_when_empty = b;
    }
    d
}

/// Los valores por defecto del índice por etiqueta (036): `indice_prioridad`, `indice_titulo`
/// e `indice_excluir`.
fn indice_from(
    entries: &[orbital_vault::props::PropEntry],
) -> orbital_vault::indice::IndiceDefaults {
    let mut d = orbital_vault::indice::IndiceDefaults::default();
    if let Some(e) = find(entries, "indice_prioridad") {
        match &e.value {
            PropValue::Text(s) => d.prioridad = s.clone(),
            PropValue::Null => d.prioridad = String::new(),
            _ => {}
        }
    }
    if let Some(e) = find(entries, "indice_titulo") {
        match &e.value {
            PropValue::Bool(b) => d.titulo = *b,
            PropValue::Text(s) if s == "false" => d.titulo = false,
            _ => {}
        }
    }
    if let Some(PropValue::List(items)) = find(entries, "indice_excluir").map(|e| &e.value) {
        d.excluir = items
            .iter()
            .filter_map(PropValue::as_text)
            .map(str::to_owned)
            .collect();
    }
    d
}

fn indice_entries(
    d: &orbital_vault::indice::IndiceDefaults,
    entries: &mut Vec<(&'static str, PropValue)>,
) {
    let fabrica = orbital_vault::indice::IndiceDefaults::default();
    if d.prioridad != fabrica.prioridad {
        entries.push(("indice_prioridad", PropValue::Text(d.prioridad.clone())));
    }
    if d.titulo != fabrica.titulo {
        entries.push(("indice_titulo", PropValue::Bool(d.titulo)));
    }
    if d.excluir != fabrica.excluir {
        entries.push((
            "indice_excluir",
            PropValue::List(d.excluir.iter().cloned().map(PropValue::Text).collect()),
        ));
    }
}

/// `garden:` (082). Lo que falta o no se entiende queda con el valor de fábrica.
fn garden_from(entries: &[orbital_vault::props::PropEntry]) -> GardenState {
    use orbital_garden::{Estado, Medio, Orden, Puntuacion};
    let Some(PropValue::Map(g)) = find(entries, "garden").map(|e| &e.value) else {
        return GardenState::default();
    };
    let get = |m: &[(String, PropValue)], k: &str| -> Option<PropValue> {
        m.iter().find(|(c, _)| c == k).map(|(_, v)| v.clone())
    };
    let texto = |v: Option<PropValue>| -> Option<String> {
        match v? {
            PropValue::Text(s) | PropValue::Number(s) => Some(s),
            PropValue::Bool(b) => Some(b.to_string()),
            _ => None,
        }
    };
    let lista = |v: Option<PropValue>| -> Vec<String> {
        match v {
            Some(PropValue::List(l)) => l
                .iter()
                .filter_map(|x| x.as_text().map(str::to_owned))
                .collect(),
            _ => Vec::new(),
        }
    };
    let mut st = GardenState {
        modo: crate::garden::Modo::leer(&texto(get(g, "modo")).unwrap_or_default()),
        modulo: texto(get(g, "modulo")).unwrap_or_default(),
        medios: MediosState::default(),
    };
    if let Some(PropValue::Map(m)) = get(g, "medios") {
        let c = &mut st.medios.consulta;
        st.medios.vista = texto(get(&m, "vista")).unwrap_or_default();
        st.medios.lista = texto(get(&m, "forma")).is_some_and(|f| f == "lista");
        c.medio = texto(get(&m, "tipo"))
            .filter(|t| t != "todo" && !t.is_empty())
            .map(|t| Medio::leer(&t));
        if let Some(o) = texto(get(&m, "orden")).and_then(|o| Orden::leer(&o)) {
            c.orden = o;
        }
        c.descendente = texto(get(&m, "descendente")).is_some_and(|d| d == "true");
        if let Some(PropValue::Map(f)) = get(&m, "filtros") {
            for e in lista(get(&f, "estado")) {
                if let Some(e) = Estado::leer(&e) {
                    c.estados |= e.bit();
                }
            }
            c.puntuacion_min = texto(get(&f, "puntuacion-min")).and_then(|p| Puntuacion::leer(&p));
            c.solo_me_gusta = texto(get(&f, "me-gusta")).is_some_and(|d| d == "true");
            c.generos = lista(get(&f, "generos"))
                .into_iter()
                .map(|g| g.to_lowercase().into())
                .collect();
            c.decada = texto(get(&f, "decada")).and_then(|d| d.parse().ok());
        }
    }
    st
}

fn garden_entries(g: &GardenState, entries: &mut Vec<(&'static str, PropValue)>) {
    if *g == GardenState::default() {
        return;
    }
    let t = |s: &str| PropValue::Text(s.to_owned());
    let c = &g.medios.consulta;
    let estados: Vec<PropValue> = orbital_garden::Estado::TODOS
        .iter()
        .filter(|e| c.estados & e.bit() != 0)
        .map(|e| t(e.clave()))
        .collect();
    let filtros = vec![
        ("estado".to_owned(), PropValue::List(estados)),
        (
            "puntuacion-min".to_owned(),
            PropValue::Number(
                c.puntuacion_min
                    .map_or_else(|| "0".to_owned(), |p| p.texto()),
            ),
        ),
        ("me-gusta".to_owned(), PropValue::Bool(c.solo_me_gusta)),
        (
            "generos".to_owned(),
            PropValue::List(c.generos.iter().map(|g| t(g)).collect()),
        ),
        (
            "decada".to_owned(),
            c.decada
                .map_or(PropValue::Null, |d| PropValue::Number(d.to_string())),
        ),
    ];
    let medios = vec![
        (
            "vista".to_owned(),
            t(if g.medios.vista.is_empty() {
                "coleccion"
            } else {
                &g.medios.vista
            }),
        ),
        (
            "forma".to_owned(),
            t(if g.medios.lista { "lista" } else { "grilla" }),
        ),
        (
            "tipo".to_owned(),
            t(c.medio.as_ref().map_or("todo", |m| m.clave())),
        ),
        ("orden".to_owned(), t(c.orden.clave())),
        ("descendente".to_owned(), PropValue::Bool(c.descendente)),
        ("filtros".to_owned(), PropValue::Map(filtros)),
    ];
    entries.push((
        "garden",
        PropValue::Map(vec![
            ("modo".to_owned(), t(g.modo.clave())),
            (
                "modulo".to_owned(),
                t(if g.modulo.is_empty() {
                    "medios"
                } else {
                    &g.modulo
                }),
            ),
            ("medios".to_owned(), PropValue::Map(medios)),
        ]),
    ));
}

fn parecidas_from(entries: &[orbital_vault::props::PropEntry]) -> Parecidas {
    let si = |k: &str| {
        find(entries, k).is_some_and(|e| match &e.value {
            PropValue::Bool(b) => *b,
            PropValue::Text(s) => s == "true",
            _ => false,
        })
    };
    let excluir = match find(entries, "parecidas_excluir").map(|e| &e.value) {
        Some(PropValue::List(items)) => items
            .iter()
            .filter_map(PropValue::as_text)
            .map(str::to_owned)
            .collect(),
        _ => Vec::new(),
    };
    Parecidas {
        modelo: si("parecidas_modelo"),
        excluir,
        por_seccion: find(entries, "parecidas_alcance")
            .and_then(|e| e.value.as_text())
            .is_some_and(|s| s == "seccion"),
    }
}

fn parecidas_entries(p: &Parecidas, entries: &mut Vec<(&'static str, PropValue)>) {
    if p.modelo {
        entries.push(("parecidas_modelo", PropValue::Bool(true)));
    }
    if !p.excluir.is_empty() {
        entries.push((
            "parecidas_excluir",
            PropValue::List(p.excluir.iter().cloned().map(PropValue::Text).collect()),
        ));
    }
    if p.por_seccion {
        entries.push(("parecidas_alcance", PropValue::Text("seccion".into())));
    }
}

/// Escribe solo lo que difiere del valor de fábrica.
fn toc_entries(
    toc: &orbital_vault::toc::TocDefaults,
    entries: &mut Vec<(&'static str, PropValue)>,
) {
    let fabrica = orbital_vault::toc::TocDefaults::default();
    if toc.title != fabrica.title {
        entries.push(("toc_title", PropValue::Text(toc.title.clone())));
    }
    if toc.style != fabrica.style {
        entries.push(("toc_style", PropValue::Text(toc.style.alias().to_owned())));
    }
    if toc.min_level != fabrica.min_level {
        entries.push((
            "toc_min_level",
            PropValue::Number(toc.min_level.to_string()),
        ));
    }
    if toc.max_level != fabrica.max_level {
        entries.push((
            "toc_max_level",
            PropValue::Number(toc.max_level.to_string()),
        ));
    }
    if toc.include_links != fabrica.include_links {
        entries.push(("toc_links", PropValue::Bool(toc.include_links)));
    }
    if toc.hide_when_empty != fabrica.hide_when_empty {
        entries.push(("toc_hide_empty", PropValue::Bool(toc.hide_when_empty)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_and_recent_order() {
        let dir = std::env::temp_dir().join(format!("orbital-state-{}", std::process::id()));
        let file = dir.join("estado.yaml");
        let mut s = AppState::default();
        s.opened(Path::new("/tmp/a"));
        s.opened(Path::new("/home/ejemplo/Documentos/Bóveda"));
        s.opened(Path::new("/tmp/a"));
        s.window_width = Some(1200);
        s.window_height = Some(800);
        s.hide_line_numbers = true;
        assert_eq!(
            s.recent,
            vec![
                PathBuf::from("/tmp/a"),
                PathBuf::from("/home/ejemplo/Documentos/Bóveda")
            ]
        );
        s.save_to(&file).unwrap();
        assert_eq!(AppState::load_from(&file), s);
        assert!(
            fs::read_to_string(&file)
                .unwrap()
                .contains("line_numbers: false")
        );
        let _ = fs::remove_dir_all(dir);
    }

    /// Garden (082): el modo, el módulo y la vista de Medios van y vuelven; un estado viejo, sin
    /// la clave, abre en Ground.
    #[test]
    fn garden_ida_y_vuelta() {
        use orbital_garden::{Estado, Medio, Orden, Puntuacion};
        let dir = std::env::temp_dir().join(format!("orbital-state-garden-{}", std::process::id()));
        let file = dir.join("estado.yaml");
        let viejo = AppState::default();
        viejo.save_to(&file).unwrap();
        assert!(!fs::read_to_string(&file).unwrap().contains("garden"));
        assert_eq!(
            AppState::load_from(&file).garden.modo,
            crate::garden::Modo::Ground
        );
        let mut s = AppState::default();
        s.garden.modo = crate::garden::Modo::Garden;
        s.garden.modulo = "medios".into();
        s.garden.medios.vista = "diario".into();
        s.garden.medios.lista = true;
        let c = &mut s.garden.medios.consulta;
        c.medio = Some(Medio::Libro);
        c.orden = Orden::Puntuacion;
        c.descendente = true;
        c.estados = Estado::Terminada.bit() | Estado::EnPausa.bit();
        c.puntuacion_min = Puntuacion::leer("3.5");
        c.solo_me_gusta = true;
        c.generos = vec!["terror".into()];
        c.decada = Some(1920);
        s.save_to(&file).unwrap();
        assert_eq!(AppState::load_from(&file), s);
        let _ = fs::remove_dir_all(dir);
    }

    /// Las preferencias de Notas parecidas (080) van y vuelven; las de fábrica no se escriben.
    #[test]
    fn parecidas_roundtrip() {
        let dir =
            std::env::temp_dir().join(format!("orbital-state-parecidas-{}", std::process::id()));
        let file = dir.join("estado.yaml");
        AppState::default().save_to(&file).unwrap();
        assert!(!fs::read_to_string(&file).unwrap().contains("parecidas_"));
        let s = AppState {
            parecidas: Parecidas {
                modelo: true,
                excluir: vec!["plantillas".into(), "Diario/viejo".into()],
                por_seccion: true,
            },
            ..AppState::default()
        };
        s.save_to(&file).unwrap();
        assert_eq!(AppState::load_from(&file).parecidas, s.parecidas);
        let _ = fs::remove_dir_all(&dir);
    }

    /// Los valores por defecto de la tabla de contenidos (035) van y vuelven; los de fábrica no
    /// se escriben.
    #[test]
    fn toc_defaults_roundtrip() {
        use orbital_vault::toc::{TocDefaults, TocStyle};
        let dir = std::env::temp_dir().join(format!("orbital-state-toc-{}", std::process::id()));
        let file = dir.join("estado.yaml");
        AppState::default().save_to(&file).unwrap();
        assert!(!fs::read_to_string(&file).unwrap().contains("toc_"));
        let s = AppState {
            toc: TocDefaults {
                title: "En esta nota: índice".into(),
                style: TocStyle::NestedOrderedList,
                min_level: 2,
                max_level: 3,
                include_links: false,
                hide_when_empty: true,
            },
            ..AppState::default()
        };
        s.save_to(&file).unwrap();
        assert_eq!(AppState::load_from(&file).toc, s.toc);
        // Un valor que no se entiende queda con el de fábrica.
        fs::write(&file, "toc_style: arbol\ntoc_max_level: x\n").unwrap();
        assert_eq!(AppState::load_from(&file).toc, TocDefaults::default());
        let _ = fs::remove_dir_all(&dir);
    }

    /// Los valores por defecto del índice por etiqueta (036) van y vuelven, también la
    /// prioridad vacía.
    #[test]
    fn indice_defaults_roundtrip() {
        use orbital_vault::indice::IndiceDefaults;
        let dir = std::env::temp_dir().join(format!("orbital-state-indice-{}", std::process::id()));
        let file = dir.join("estado.yaml");
        AppState::default().save_to(&file).unwrap();
        assert!(!fs::read_to_string(&file).unwrap().contains("indice_"));
        let s = AppState {
            indice: IndiceDefaults {
                prioridad: String::new(),
                titulo: false,
                excluir: vec!["plantillas".into(), "archivo ñ".into()],
            },
            ..AppState::default()
        };
        s.save_to(&file).unwrap();
        assert_eq!(AppState::load_from(&file).indice, s.indice);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn line_numbers_default_on() {
        let dir = std::env::temp_dir().join(format!("orbital-lineas-{}", std::process::id()));
        let file = dir.join("estado.yaml");
        AppState::default().save_to(&file).unwrap();
        assert!(!fs::read_to_string(&file).unwrap().contains("line_numbers"));
        assert!(!AppState::load_from(&file).hide_line_numbers);
        fs::write(&file, "line_numbers: false\n").unwrap();
        assert!(AppState::load_from(&file).hide_line_numbers);
        fs::write(&file, "line_numbers: true\n").unwrap();
        assert!(!AppState::load_from(&file).hide_line_numbers);
        let _ = fs::remove_dir_all(dir);
    }

    /// 056: un `estado.yaml` de antes (con `window_maximized`) sigue cargando; la clave ya no se
    /// lee ni se escribe, y el tamaño guardado queda como tamaño sin maximizar.
    #[test]
    fn old_state_loads_and_restore_size() {
        let dir = std::env::temp_dir().join(format!("orbital-ventana-{}", std::process::id()));
        let file = dir.join("estado.yaml");
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            &file,
            "last_vault: /tmp/a\nrecent:\n  - /tmp/a\nwindow_width: 1200\nwindow_height: 800\n\
             window_maximized: true\nline_numbers: false\n",
        )
        .unwrap();
        let s = AppState::load_from(&file);
        assert_eq!(s.last_vault.as_deref(), Some(Path::new("/tmp/a")));
        assert!(s.hide_line_numbers);
        assert_eq!(s.restore_size(), (1200, 800));
        s.save_to(&file).unwrap();
        let text = fs::read_to_string(&file).unwrap();
        assert!(!text.contains("window_maximized"), "{text}");
        assert_eq!(AppState::load_from(&file), s);

        // Sin estado: 1100×720; un tamaño menor que el mínimo sube al mínimo.
        assert_eq!(AppState::default().restore_size(), (1100, 720));
        let chico = AppState {
            window_width: Some(100),
            window_height: Some(-1),
            ..AppState::default()
        };
        assert_eq!(chico.restore_size(), (MIN_WIDTH, MIN_HEIGHT));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn recent_notes_per_vault_and_limit() {
        let dir = std::env::temp_dir().join(format!("orbital-recent-notes-{}", std::process::id()));
        let file = dir.join("estado.yaml");
        let mut s = AppState::default();
        let v1 = Path::new("/tmp/vault1");
        let v2 = Path::new("/tmp/vault2");

        // Insertar más de 20 notas en v1
        for i in 0..25 {
            s.note_opened(v1, &format!("wiki/nota-{i:02}.md"));
        }
        s.note_opened(v2, "wiki/otra.md");

        // Verificar límite de 20 y orden más reciente primero
        let rec1 = s.recent_notes_for(v1);
        assert_eq!(rec1.len(), 20);
        assert_eq!(rec1[0], "wiki/nota-24.md");
        assert_eq!(rec1[19], "wiki/nota-05.md");

        // Reabrir nota 10: pasa al principio sin duplicar
        s.note_opened(v1, "wiki/nota-10.md");
        let rec1 = s.recent_notes_for(v1);
        assert_eq!(rec1.len(), 20);
        assert_eq!(rec1[0], "wiki/nota-10.md");

        // v2 es independiente
        let rec2 = s.recent_notes_for(v2);
        assert_eq!(rec2, &["wiki/otra.md"]);

        // Guardar y recuperar
        s.save_to(&file).unwrap();
        let loaded = AppState::load_from(&file);
        assert_eq!(loaded.recent_notes_for(v1), s.recent_notes_for(v1));
        assert_eq!(loaded.recent_notes_for(v2), s.recent_notes_for(v2));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn ortografia_state_roundtrip() {
        let dir = std::env::temp_dir().join(format!("orbital-orto-state-{}", std::process::id()));
        let file = dir.join("estado.yaml");
        let defecto = AppState::default();
        defecto.save_to(&file).unwrap();
        let raw = fs::read_to_string(&file).unwrap();
        assert!(!raw.contains("spellcheck"));
        assert!(!raw.contains("syntax_check"));
        let cargado = AppState::load_from(&file);
        assert!(!cargado.disable_spellcheck);
        assert!(!cargado.disable_syntax_check);
        assert!(!cargado.spellcheck_in_reader);
        assert!(cargado.spellcheck_languages.is_empty());

        let custom = AppState {
            disable_spellcheck: true,
            disable_syntax_check: true,
            spellcheck_in_reader: true,
            spellcheck_languages: vec!["es_AR".into(), "en_US".into()],
            ..AppState::default()
        };
        custom.save_to(&file).unwrap();
        assert_eq!(AppState::load_from(&file), custom);
        let _ = fs::remove_dir_all(dir);
    }
}
