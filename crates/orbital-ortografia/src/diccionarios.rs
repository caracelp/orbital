//! Descubrimiento de diccionarios Hunspell (sistema y usuario) y diccionario personal por usuario
//! en `$XDG_CONFIG_HOME/orbital/diccionario.txt`.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::PathBuf;

/// Diccionario Hunspell encontrado en el disco.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IdiomaDisponible {
    /// Código de locale / archivo sin extensión (p. ej. `es_AR`, `es_ES`, `en_US`).
    pub codigo: String,
    /// Nombre legible en español (p. ej. `Español (Argentina)`).
    pub nombre: String,
    pub aff: PathBuf,
    pub dic: PathBuf,
}

/// Rutas donde Orbital busca diccionarios Hunspell (`.aff` + `.dic`).
/// Las carpetas del usuario van primero para poder instalar diccionarios sin `sudo` o dentro de
/// Flatpak.
pub fn rutas_diccionarios() -> Vec<PathBuf> {
    let mut rutas = Vec::new();
    if let Some(cfg) = dir_config_orbital() {
        rutas.push(cfg.join("diccionarios"));
    }
    if let Some(data) = dir_data_usuario() {
        rutas.push(data.join("hunspell"));
        rutas.push(data.join("myspell"));
    }
    for dir in [
        "/usr/share/hunspell",
        "/usr/share/myspell/dicts",
        "/usr/share/myspell",
        "/usr/local/share/hunspell",
        "/app/share/hunspell",
    ] {
        rutas.push(PathBuf::from(dir));
    }
    rutas
}

/// Descubre todos los diccionarios Hunspell válidos disponibles en el sistema y el usuario.
pub fn descubrir_diccionarios() -> Vec<IdiomaDisponible> {
    descubrir_en_rutas(&rutas_diccionarios())
}

/// Descubre diccionarios Hunspell en una lista concreta de directorios (útil para pruebas).
pub fn descubrir_en_rutas(rutas: &[PathBuf]) -> Vec<IdiomaDisponible> {
    let mut encontrados: HashMap<String, IdiomaDisponible> = HashMap::new();
    for dir in rutas {
        let Ok(entries) = fs::read_dir(dir) else {
            continue;
        };
        let mut archivos: Vec<PathBuf> = entries
            .filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("dic")))
            .collect();
        archivos.sort();
        for dic in archivos {
            let Some(stem) = dic.file_stem().and_then(|s| s.to_str()).map(str::to_owned) else {
                continue;
            };
            // Ignorar archivos de separación silábica (`hyph_*`) o tesauros (`th_*`).
            if stem.starts_with("hyph_") || stem.starts_with("th_") {
                continue;
            }
            let aff = dic.with_extension("aff");
            if !aff.is_file() || !dic.is_file() {
                continue;
            }
            let clave = normalizar_codigo(&stem);
            encontrados
                .entry(clave)
                .or_insert_with(|| IdiomaDisponible {
                    nombre: nombre_legible(&stem),
                    codigo: stem,
                    aff,
                    dic,
                });
        }
    }
    let mut lista: Vec<IdiomaDisponible> = encontrados.into_values().collect();
    lista.sort_by(|a, b| {
        prioridad_idioma(&a.codigo)
            .cmp(&prioridad_idioma(&b.codigo))
            .then_with(|| a.nombre.cmp(&b.nombre))
            .then_with(|| a.codigo.cmp(&b.codigo))
    });
    lista
}

fn prioridad_idioma(codigo: &str) -> u8 {
    let norm = normalizar_codigo(codigo);
    if norm == "es_ar" || norm == "es_uy" {
        0
    } else if es_espanol(codigo) {
        1
    } else if es_ingles(codigo) {
        2
    } else {
        3
    }
}

/// Normaliza un código de idioma (`es-AR` → `es_ar`).
pub fn normalizar_codigo(codigo: &str) -> String {
    codigo.trim().replace('-', "_").to_ascii_lowercase()
}

/// Indica si un código corresponde a español (`es`, `es_AR`, `es-ES`, `es_ANY`…).
pub fn es_espanol(codigo: &str) -> bool {
    let c = normalizar_codigo(codigo);
    c == "es" || c.starts_with("es_")
}

/// Indica si un código corresponde a inglés (`en`, `en_US`, `en_GB`…).
pub fn es_ingles(codigo: &str) -> bool {
    let c = normalizar_codigo(codigo);
    c == "en" || c.starts_with("en_")
}

/// Nombre legible en español para un código de diccionario Hunspell.
pub fn nombre_legible(codigo: &str) -> String {
    let norm = normalizar_codigo(codigo);
    match norm.as_str() {
        "es" | "es_any" => "Español".into(),
        "es_ar" => "Español (Argentina)".into(),
        "es_uy" => "Español (Uruguay)".into(),
        "es_es" => "Español (España)".into(),
        "es_mx" => "Español (México)".into(),
        "es_cl" => "Español (Chile)".into(),
        "es_co" => "Español (Colombia)".into(),
        "es_pe" => "Español (Perú)".into(),
        "es_bo" => "Español (Bolivia)".into(),
        "es_py" => "Español (Paraguay)".into(),
        "es_ve" => "Español (Venezuela)".into(),
        "es_ec" => "Español (Ecuador)".into(),
        "en" => "Inglés".into(),
        "en_us" | "en_us_large" => "Inglés (EE. UU.)".into(),
        "en_gb" | "en_gb_large" => "Inglés (Reino Unido)".into(),
        "en_au" => "Inglés (Australia)".into(),
        "en_ca" => "Inglés (Canadá)".into(),
        "pt" => "Portugués".into(),
        "pt_br" => "Portugués (Brasil)".into(),
        "pt_pt" => "Portugués (Portugal)".into(),
        "fr" | "fr_fr" => "Francés".into(),
        "de" | "de_de" => "Alemán".into(),
        "it" | "it_it" => "Italiano".into(),
        "ca" | "ca_es" => "Catalán".into(),
        "gl" | "gl_es" => "Gallego".into(),
        "eu" | "eu_es" => "Euskera".into(),
        "la" => "Latín".into(),
        _ => {
            if let Some((lang, region)) = norm.split_once('_') {
                let base = match lang {
                    "es" => "Español",
                    "en" => "Inglés",
                    "pt" => "Portugués",
                    "fr" => "Francés",
                    "de" => "Alemán",
                    "it" => "Italiano",
                    "ca" => "Catalán",
                    "gl" => "Gallego",
                    "nl" => "Neerlandés",
                    "pl" => "Polaco",
                    "ru" => "Ruso",
                    "uk" => "Ucraniano",
                    "sv" => "Sueco",
                    _ => return codigo.to_owned(),
                };
                format!("{base} ({})", region.to_ascii_uppercase())
            } else {
                codigo.to_owned()
            }
        }
    }
}

/// Elige idiomas por defecto razonables entre los disponibles cuando el usuario todavía no eligió
/// ninguno explícitamente: prioriza el locale del sistema (si existe), un español (`es_AR` /
/// `es_ANY` / `es_ES` / cualquier `es_*`) y un inglés (`en_US` / `en_GB`) si están instalados.
pub fn idiomas_por_defecto(disponibles: &[IdiomaDisponible]) -> Vec<String> {
    let mut elegidos: Vec<String> = Vec::new();
    let sumar = |elegidos: &mut Vec<String>, codigo: &str| {
        let norm = normalizar_codigo(codigo);
        if !elegidos.iter().any(|e| normalizar_codigo(e) == norm) {
            elegidos.push(codigo.to_owned());
        }
    };

    // 1. Locale del entorno (`LANG`, `LC_ALL`, `LC_MESSAGES`), si coincide con un diccionario.
    for var in ["LC_ALL", "LC_MESSAGES", "LANG"] {
        if let Ok(val) = std::env::var(var) {
            let base = val.split('.').next().unwrap_or("").trim();
            if !base.is_empty() && !base.eq_ignore_ascii_case("C") && base != "POSIX" {
                let norm = normalizar_codigo(base);
                if let Some(d) = disponibles
                    .iter()
                    .find(|d| normalizar_codigo(&d.codigo) == norm)
                {
                    sumar(&mut elegidos, &d.codigo);
                    break;
                }
            }
        }
    }

    // 2. Mejor diccionario de español disponible.
    for pref in ["es_ar", "es_uy", "es_any", "es_es", "es"] {
        if let Some(d) = disponibles
            .iter()
            .find(|d| normalizar_codigo(&d.codigo) == pref)
        {
            sumar(&mut elegidos, &d.codigo);
            break;
        }
    }
    if !elegidos.iter().any(|c| es_espanol(c))
        && let Some(d) = disponibles.iter().find(|d| es_espanol(&d.codigo))
    {
        sumar(&mut elegidos, &d.codigo);
    }

    // 3. También un diccionario de inglés si está instalado (soporte bilingüe inmediato).
    for pref in ["en_us", "en_gb", "en"] {
        if let Some(d) = disponibles
            .iter()
            .find(|d| normalizar_codigo(&d.codigo) == pref)
        {
            sumar(&mut elegidos, &d.codigo);
            break;
        }
    }

    if elegidos.is_empty()
        && let Some(primero) = disponibles.first()
    {
        sumar(&mut elegidos, &primero.codigo);
    }
    elegidos
}

/// Carpeta de configuración de Orbital respetando `XDG_CONFIG_HOME`.
pub fn dir_config_orbital() -> Option<PathBuf> {
    if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME")
        && !xdg.is_empty()
    {
        return Some(PathBuf::from(xdg).join("orbital"));
    }
    std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config").join("orbital"))
}

fn dir_data_usuario() -> Option<PathBuf> {
    if let Ok(xdg) = std::env::var("XDG_DATA_HOME")
        && !xdg.is_empty()
    {
        return Some(PathBuf::from(xdg));
    }
    std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local").join("share"))
}

/// Ruta del diccionario personal por usuario: `$XDG_CONFIG_HOME/orbital/diccionario.txt`.
pub fn ruta_diccionario_personal() -> Option<PathBuf> {
    dir_config_orbital().map(|d| d.join("diccionario.txt"))
}

/// Diccionario personal guardado por usuario (compartido entre todas las bóvedas).
#[derive(Clone, Debug, Default)]
pub struct DiccionarioPersonal {
    ruta: Option<PathBuf>,
    palabras: Vec<String>,
    exactas: HashSet<String>,
    minusculas: HashSet<String>,
}

impl DiccionarioPersonal {
    /// Carga el diccionario personal desde `$XDG_CONFIG_HOME/orbital/diccionario.txt`.
    pub fn cargar_usuario() -> Self {
        match ruta_diccionario_personal() {
            Some(ruta) => Self::cargar_desde(ruta),
            None => Self::default(),
        }
    }

    /// Carga un diccionario personal desde una ruta específica.
    pub fn cargar_desde(ruta: PathBuf) -> Self {
        let mut dic = Self {
            ruta: Some(ruta.clone()),
            ..Self::default()
        };
        if let Ok(texto) = fs::read_to_string(&ruta) {
            for linea in texto.lines() {
                let p = linea.trim();
                if p.is_empty() || p.starts_with('#') {
                    continue;
                }
                dic.insertar_en_memoria(p);
            }
            dic.palabras.sort();
            dic.palabras.dedup();
        }
        dic
    }

    fn insertar_en_memoria(&mut self, palabra: &str) -> bool {
        let p = palabra.trim();
        if p.is_empty() {
            return false;
        }
        if self.exactas.insert(p.to_owned()) {
            self.minusculas.insert(p.to_lowercase());
            self.palabras.push(p.to_owned());
            true
        } else {
            false
        }
    }

    /// Devuelve `true` si la palabra está en el diccionario personal (exacta o en minúsculas).
    pub fn contiene(&self, palabra: &str) -> bool {
        self.exactas.contains(palabra) || self.minusculas.contains(&palabra.to_lowercase())
    }

    /// Lista ordenada de palabras guardadas.
    pub fn palabras(&self) -> &[String] {
        &self.palabras
    }

    /// Agrega una palabra y la persiste atómicamente en disco.
    pub fn agregar(&mut self, palabra: &str) -> std::io::Result<bool> {
        if !self.insertar_en_memoria(palabra) {
            return Ok(false);
        }
        self.palabras.sort();
        self.guardar()?;
        Ok(true)
    }

    /// Quita una palabra del diccionario personal y persiste el cambio atómicamente.
    pub fn quitar(&mut self, palabra: &str) -> std::io::Result<bool> {
        let antes = self.palabras.len();
        self.palabras.retain(|p| p != palabra);
        if self.palabras.len() == antes {
            return Ok(false);
        }
        self.exactas.clear();
        self.minusculas.clear();
        for p in &self.palabras {
            self.exactas.insert(p.clone());
            self.minusculas.insert(p.to_lowercase());
        }
        self.guardar()?;
        Ok(true)
    }

    /// Escribe el archivo de forma atómica (temporal + rename).
    pub fn guardar(&self) -> std::io::Result<()> {
        let Some(ruta) = &self.ruta else {
            return Ok(());
        };
        if let Some(dir) = ruta.parent() {
            fs::create_dir_all(dir)?;
        }
        let mut contenido = String::from("# Diccionario personal de Orbital\n");
        for p in &self.palabras {
            contenido.push_str(p);
            contenido.push('\n');
        }
        let tmp = ruta.with_extension(format!("txt.tmp.{}", std::process::id()));
        fs::write(&tmp, contenido.as_bytes())?;
        fs::rename(&tmp, ruta)?;
        Ok(())
    }
}
