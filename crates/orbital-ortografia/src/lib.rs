//! Núcleo de corrección ortográfica multilingüe (Hunspell) y análisis offline de sintaxis (018).
//!
//! Sin dependencias de GTK ni de red: puede ejecutarse desde cualquier hilo o tarea en segundo
//! plano. `libhunspell` se carga de forma perezosa recién al abrir el primer diccionario.

pub mod diccionarios;
pub mod hunspell;
pub mod markdown;
pub mod sintaxis;

use std::collections::{HashMap, HashSet};
use std::ops::Range;

pub use diccionarios::{
    DiccionarioPersonal, IdiomaDisponible, descubrir_diccionarios, descubrir_en_rutas, es_espanol,
    es_ingles, idiomas_por_defecto, nombre_legible, normalizar_codigo, ruta_diccionario_personal,
    rutas_diccionarios,
};
use hunspell::DiccionarioHunspell;
use markdown::{ParrafoProsa, extraer_parrafos, idiomas_frontmatter};
use sintaxis::IdiomasSintaxis;

/// Categoría del aviso detectado.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TipoDiagnostico {
    Ortografia,
    Sintaxis,
    Estilo,
}

/// Severidad visual del aviso.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Severidad {
    Error,
    Aviso,
    Sugerencia,
}

/// Un hallazgo de ortografía, sintaxis o estilo con su ubicación exacta en bytes en el fuente.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostico {
    pub rango: Range<usize>,
    pub tipo: TipoDiagnostico,
    pub severidad: Severidad,
    pub regla: String,
    pub mensaje: String,
    pub sugerencias: Vec<String>,
}

/// Configuración de una pasada de análisis.
#[derive(Clone, Debug)]
pub struct ConfigAnalisis {
    /// Activa la revisión ortográfica con Hunspell.
    pub ortografia: bool,
    /// Activa las heurísticas de sintaxis, gramática y ortotipografía.
    pub sintaxis: bool,
    /// Idiomas elegidos por el usuario (vacío = autodetección razonable).
    pub idiomas: Vec<String>,
    /// Términos adicionales válidos (p. ej. glosarios de `.orbital/diccionarios/` de la 069).
    pub terminos_boveda: HashSet<String>,
    /// Palabras ignoradas solo en esta nota durante la sesión actual.
    pub ignoradas_nota: HashSet<String>,
}

impl Default for ConfigAnalisis {
    fn default() -> Self {
        Self {
            ortografia: true,
            sintaxis: true,
            idiomas: Vec::new(),
            terminos_boveda: HashSet::new(),
            ignoradas_nota: HashSet::new(),
        }
    }
}

/// Resultado completo del análisis de una nota.
#[derive(Clone, Debug, Default)]
pub struct ResultadoAnalisis {
    pub diagnosticos: Vec<Diagnostico>,
    /// Idiomas efectivos usados para Hunspell (vacío si no había diccionarios disponibles).
    pub idiomas_activos: Vec<String>,
    /// `true` si se pidió ortografía pero faltan `libhunspell` o diccionarios.
    pub sin_diccionarios: bool,
}

/// Motor con caché de diccionarios Hunspell cargados y el diccionario personal del usuario.
pub struct MotorOrtografia {
    disponibles: Vec<IdiomaDisponible>,
    cargados: Vec<DiccionarioHunspell>,
    personal: DiccionarioPersonal,
}

impl MotorOrtografia {
    /// Crea el motor descubriendo los diccionarios instalados y cargando el diccionario personal
    /// del usuario. Todavía no abre ningún `.dic` de Hunspell (carga perezosa).
    pub fn nuevo() -> Self {
        Self::con_rutas(&rutas_diccionarios(), DiccionarioPersonal::cargar_usuario())
    }

    /// Crea el motor con rutas y diccionario personal explícitos (útil para pruebas deterministas).
    pub fn con_rutas(rutas: &[std::path::PathBuf], personal: DiccionarioPersonal) -> Self {
        Self {
            disponibles: descubrir_en_rutas(rutas),
            cargados: Vec::new(),
            personal,
        }
    }

    /// Diccionarios Hunspell descubiertos.
    pub fn disponibles(&self) -> &[IdiomaDisponible] {
        &self.disponibles
    }

    /// Reescanea los diccionarios disponibles en las rutas estándar.
    pub fn redescubrir(&mut self) {
        self.disponibles = descubrir_diccionarios();
    }

    /// Acceso al diccionario personal del usuario.
    pub fn personal(&self) -> &DiccionarioPersonal {
        &self.personal
    }

    /// Recarga el diccionario personal desde disco.
    pub fn recargar_personal(&mut self) {
        self.personal = DiccionarioPersonal::cargar_usuario();
    }

    /// Agrega una palabra al diccionario personal del usuario (y a los Hunspell ya abiertos).
    pub fn agregar_al_personal(&mut self, palabra: &str) -> std::io::Result<bool> {
        let agregado = self.personal.agregar(palabra)?;
        for dic in &mut self.cargados {
            dic.agregar_palabra(palabra);
        }
        Ok(agregado)
    }

    /// Quita una palabra del diccionario personal (limpia instancias cargadas para que surta
    /// efecto de inmediato).
    pub fn quitar_del_personal(&mut self, palabra: &str) -> std::io::Result<bool> {
        let quitado = self.personal.quitar(palabra)?;
        if quitado {
            // Hunspell conserva palabras agregadas en memoria: descartar para recargar limpio.
            self.cargados.clear();
        }
        Ok(quitado)
    }

    /// Asegura que los diccionarios solicitados estén cargados y devuelve los códigos efectivos.
    fn asegurar_idiomas(&mut self, pedidos: &[String]) -> Vec<String> {
        if !hunspell::disponible() || self.disponibles.is_empty() {
            return Vec::new();
        }
        let objetivos: Vec<String> = if pedidos.is_empty() {
            idiomas_por_defecto(&self.disponibles)
        } else {
            pedidos
                .iter()
                .filter_map(|p| self.resolver_idioma(p))
                .collect()
        };
        let mut efectivos = Vec::new();
        for codigo in objetivos {
            let norm = normalizar_codigo(&codigo);
            if efectivos
                .iter()
                .any(|c: &String| normalizar_codigo(c) == norm)
            {
                continue;
            }
            if !self
                .cargados
                .iter()
                .any(|d| normalizar_codigo(d.codigo()) == norm)
                && let Some(info) = self
                    .disponibles
                    .iter()
                    .find(|d| normalizar_codigo(&d.codigo) == norm)
                && let Some(mut dic) =
                    DiccionarioHunspell::abrir(&info.codigo, &info.aff, &info.dic)
            {
                for p in self.personal.palabras() {
                    dic.agregar_palabra(p);
                }
                self.cargados.push(dic);
            }
            if self
                .cargados
                .iter()
                .any(|d| normalizar_codigo(d.codigo()) == norm)
            {
                efectivos.push(codigo);
            }
        }
        efectivos
    }

    /// Resuelve un código flexible (`es` → `es_AR` / `es_ANY` / `es_ES`, o coincidencia exacta).
    fn resolver_idioma(&self, pedido: &str) -> Option<String> {
        let norm = normalizar_codigo(pedido);
        if let Some(d) = self
            .disponibles
            .iter()
            .find(|d| normalizar_codigo(&d.codigo) == norm)
        {
            return Some(d.codigo.clone());
        }
        // Coincidencia por prefijo de idioma (p. ej. `lang: en` → `en_US`).
        let pref = format!("{norm}_");
        self.disponibles
            .iter()
            .find(|d| normalizar_codigo(&d.codigo).starts_with(&pref))
            .map(|d| d.codigo.clone())
    }

    /// Analiza un documento Markdown completo devolviendo diagnósticos ordenados por offset.
    pub fn analizar(&mut self, texto: &str, cfg: &ConfigAnalisis) -> ResultadoAnalisis {
        if !cfg.ortografia && !cfg.sintaxis {
            return ResultadoAnalisis::default();
        }

        // Idiomas pedidos: el frontmatter (`lang:` / `idioma:`) tiene prioridad sobre la config
        // global para esa nota.
        let fm_langs = idiomas_frontmatter(texto);
        let idiomas_objetivo: Vec<String> = if !fm_langs.is_empty() {
            fm_langs
        } else {
            cfg.idiomas.clone()
        };

        let idiomas_activos = if cfg.ortografia {
            self.asegurar_idiomas(&idiomas_objetivo)
        } else {
            Vec::new()
        };
        let sin_diccionarios = cfg.ortografia && idiomas_activos.is_empty();

        // Idiomas para las reglas de sintaxis: se guían por los activos o los pedidos (con español
        // por defecto si no hay nada configurado).
        let fuente_idiomas: &[String] = if !idiomas_activos.is_empty() {
            &idiomas_activos
        } else {
            &idiomas_objetivo
        };
        let idiomas_sintaxis = if fuente_idiomas.is_empty() {
            IdiomasSintaxis::default()
        } else {
            let es = fuente_idiomas.iter().any(|c| es_espanol(c));
            let en = fuente_idiomas.iter().any(|c| es_ingles(c));
            IdiomasSintaxis {
                espanol: es || !en,
                ingles: en,
            }
        };

        let parrafos = extraer_parrafos(texto);
        let mut diagnosticos = Vec::new();

        if cfg.sintaxis {
            for p in &parrafos {
                sintaxis::analizar_parrafo(texto, p, idiomas_sintaxis, &mut diagnosticos);
            }
        }

        if cfg.ortografia && !idiomas_activos.is_empty() {
            let indices: Vec<usize> = idiomas_activos
                .iter()
                .filter_map(|cod| {
                    let norm = normalizar_codigo(cod);
                    self.cargados
                        .iter()
                        .position(|d| normalizar_codigo(d.codigo()) == norm)
                })
                .collect();
            // Caché por pasada: cada palabra única de la nota se consulta a Hunspell una sola vez.
            let mut cache_validas: HashMap<String, bool> = HashMap::new();
            for p in &parrafos {
                self.revisar_ortografia_parrafo(
                    texto,
                    p,
                    &indices,
                    &cfg.terminos_boveda,
                    &cfg.ignoradas_nota,
                    &mut cache_validas,
                    &mut diagnosticos,
                );
            }
        }

        // Ordenar por posición y evitar duplicar diagnósticos de ortografía exactamente encima de
        // una locución ya detectada por sintaxis (p. ej. `sinembargo` ya tiene sugerencia exacta).
        diagnosticos.sort_by(|a, b| {
            a.rango
                .start
                .cmp(&b.rango.start)
                .then_with(|| a.rango.end.cmp(&b.rango.end))
                .then_with(|| prioridad_tipo(a.tipo).cmp(&prioridad_tipo(b.tipo)))
        });
        let mut filtrados: Vec<Diagnostico> = Vec::with_capacity(diagnosticos.len());
        for d in diagnosticos {
            if d.tipo == TipoDiagnostico::Ortografia
                && filtrados
                    .iter()
                    .any(|prev| prev.tipo != TipoDiagnostico::Ortografia && prev.rango == d.rango)
            {
                continue;
            }
            if filtrados
                .last()
                .is_some_and(|prev| prev.rango == d.rango && prev.regla == d.regla)
            {
                continue;
            }
            filtrados.push(d);
        }

        ResultadoAnalisis {
            diagnosticos: filtrados,
            idiomas_activos,
            sin_diccionarios,
        }
    }

    /// Calcula bajo demanda hasta `max` sugerencias multilingües para una palabra desconocida,
    /// ordenadas por proximidad acentual y distancia de Damerau-Levenshtein.
    pub fn sugerir(&mut self, palabra: &str, idiomas: &[String], max: usize) -> Vec<String> {
        let efectivos = self.asegurar_idiomas(idiomas);
        if efectivos.is_empty() {
            return Vec::new();
        }
        let indices: Vec<usize> = efectivos
            .iter()
            .filter_map(|cod| {
                let norm = normalizar_codigo(cod);
                self.cargados
                    .iter()
                    .position(|d| normalizar_codigo(d.codigo()) == norm)
            })
            .collect();
        let normalizada = palabra.replace('\u{2019}', "'");
        self.sugerir_multilingue(&normalizada, &indices, max)
    }

    #[allow(clippy::too_many_arguments)]
    fn revisar_ortografia_parrafo(
        &self,
        fuente: &str,
        parrafo: &ParrafoProsa,
        dics: &[usize],
        terminos_boveda: &HashSet<String>,
        ignoradas_nota: &HashSet<String>,
        cache_validas: &mut HashMap<String, bool>,
        out: &mut Vec<Diagnostico>,
    ) {
        let texto = &parrafo.texto;
        let mut inicio: Option<usize> = None;

        let mut procesar = |rango_par: Range<usize>| {
            let raw = &texto[rango_par.clone()];
            if debe_ignorar_token(raw) {
                return;
            }
            let normalizada = raw.replace('\u{2019}', "'");
            let valida = if let Some(&v) = cache_validas.get(&normalizada) {
                v
            } else {
                let mut ok =
                    self.es_palabra_conocida(&normalizada, dics, terminos_boveda, ignoradas_nota);
                // Palabras con guion (`teórico-práctico`, `well-known`): válidas si todas las partes
                // son válidas.
                if !ok && normalizada.contains('-') {
                    let partes: Vec<&str> =
                        normalizada.split('-').filter(|s| !s.is_empty()).collect();
                    if partes.len() >= 2
                        && partes.iter().all(|p| {
                            debe_ignorar_token(p)
                                || self.es_palabra_conocida(
                                    p,
                                    dics,
                                    terminos_boveda,
                                    ignoradas_nota,
                                )
                        })
                    {
                        ok = true;
                    }
                }
                cache_validas.insert(normalizada, ok);
                ok
            };
            if valida {
                return;
            }
            let Some(rango_src) = parrafo.rango_fuente(rango_par) else {
                return;
            };
            if !fuente.is_char_boundary(rango_src.start) || !fuente.is_char_boundary(rango_src.end)
            {
                return;
            }
            // Las sugerencias de Hunspell se calculan bajo demanda al abrir el menú de corrección
            // (`MotorOrtografia::sugerir`): evita pagar cientos de búsquedas morfológicas durante
            // el escaneo de fondo en notas grandes.
            out.push(Diagnostico {
                rango: rango_src,
                tipo: TipoDiagnostico::Ortografia,
                severidad: Severidad::Error,
                regla: "ortografia".into(),
                mensaje: format!("Ortografía: «{raw}» no está en el diccionario."),
                sugerencias: Vec::new(),
            });
        };

        for (idx, ch) in texto.char_indices() {
            let es_parte = ch.is_alphabetic()
                || (inicio.is_some()
                    && matches!(ch, '\'' | '\u{2019}' | '-')
                    && texto[idx + ch.len_utf8()..]
                        .chars()
                        .next()
                        .is_some_and(char::is_alphabetic));
            if es_parte {
                if inicio.is_none() {
                    inicio = Some(idx);
                }
            } else if let Some(ini) = inicio.take() {
                procesar(ini..idx);
            }
        }
        if let Some(ini) = inicio {
            procesar(ini..texto.len());
        }
    }

    fn es_palabra_conocida(
        &self,
        palabra: &str,
        dics: &[usize],
        terminos_boveda: &HashSet<String>,
        ignoradas_nota: &HashSet<String>,
    ) -> bool {
        let min = palabra.to_lowercase();
        if self.personal.contiene(palabra)
            || ignoradas_nota.contains(palabra)
            || ignoradas_nota.contains(&min)
            || terminos_boveda.contains(palabra)
            || terminos_boveda.contains(&min)
        {
            return true;
        }
        for &idx in dics {
            let dic = &self.cargados[idx];
            if dic.es_valida(palabra) {
                return true;
            }
            // Si empieza con mayúscula (inicio de oración), probar también en minúscula.
            if palabra != min && dic.es_valida(&min) {
                return true;
            }
        }
        false
    }

    /// Recoge sugerencias de todos los diccionarios activos y las ordena por proximidad real
    /// (premiando correcciones solo de tilde o diéresis como `cancion` → `canción`).
    fn sugerir_multilingue(&self, palabra: &str, dics: &[usize], max: usize) -> Vec<String> {
        let mut candidatas: Vec<(String, usize)> = Vec::new();
        for &idx in dics {
            for (pos, sug) in self.cargados[idx]
                .sugerir(palabra, 8)
                .into_iter()
                .enumerate()
            {
                if !candidatas.iter().any(|(c, _)| c == &sug) {
                    candidatas.push((sug, pos));
                }
            }
        }
        let orig_fold = plegar_tildes(palabra);
        let orig_lower = palabra.to_lowercase();
        candidatas.sort_by_key(|(sug, pos)| {
            let sug_fold = plegar_tildes(sug);
            let solo_tilde = usize::from(sug_fold != orig_fold);
            let dist_fold = damerau_levenshtein(&orig_fold, &sug_fold);
            let dist_exacta = damerau_levenshtein(&orig_lower, &sug.to_lowercase());
            (solo_tilde, dist_fold, dist_exacta, *pos)
        });
        candidatas.truncate(max);
        candidatas.into_iter().map(|(s, _)| s).collect()
    }
}

impl Default for MotorOrtografia {
    fn default() -> Self {
        Self::nuevo()
    }
}

fn prioridad_tipo(t: TipoDiagnostico) -> u8 {
    match t {
        TipoDiagnostico::Sintaxis => 0,
        TipoDiagnostico::Estilo => 1,
        TipoDiagnostico::Ortografia => 2,
    }
}

/// Filtra tokens técnicos que no deben pasar por Hunspell (1 letra, siglas TODO MAYÚSCULAS,
/// números romanos, camelCase/PascalCase, palabras con dígitos).
fn debe_ignorar_token(w: &str) -> bool {
    let chars: Vec<char> = w.chars().collect();
    if chars.len() <= 1 {
        return true;
    }
    if chars.iter().any(|c| c.is_ascii_digit() || *c == '_') {
        return true;
    }
    // Siglas cortas o medianas en mayúsculas (`GTK`, `HTML`, `PDF`, `API`, `URL`, `WCAG`).
    if chars.len() <= 8 && chars.iter().all(|c| !c.is_alphabetic() || c.is_uppercase()) {
        return true;
    }
    // camelCase / PascalCase técnico (`GtkTextView`, `iOS`, `LaTeX`, `JavaScript`).
    let tiene_mayus_interna = chars.iter().skip(1).any(|c| c.is_uppercase());
    let tiene_minus = chars.iter().any(|c| c.is_lowercase());
    if tiene_mayus_interna && tiene_minus {
        // Excluir el caso de doble mayúscula accidental (`HOla`), que ya marca sintaxis.
        let es_doble_mayus = chars.len() >= 3
            && chars[0].is_uppercase()
            && chars[1].is_uppercase()
            && chars[2..].iter().all(|c| c.is_lowercase());
        if !es_doble_mayus {
            return true;
        }
    }
    false
}

fn plegar_tildes(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'ä' | 'â' => 'a',
            'é' | 'è' | 'ë' | 'ê' => 'e',
            'í' | 'ì' | 'ï' | 'î' => 'i',
            'ó' | 'ò' | 'ö' | 'ô' => 'o',
            'ú' | 'ù' | 'ü' | 'û' => 'u',
            other => other,
        })
        .collect()
}

/// Distancia de edición de Damerau-Levenshtein (transposiciones adyacentes cuentan como 1).
fn damerau_levenshtein(a: &str, b: &str) -> usize {
    let sa: Vec<char> = a.chars().collect();
    let sb: Vec<char> = b.chars().collect();
    let (m, n) = (sa.len(), sb.len());
    if m == 0 {
        return n;
    }
    if n == 0 {
        return m;
    }
    let mut dp = vec![vec![0usize; n + 1]; m + 1];
    for (i, fila) in dp.iter_mut().enumerate() {
        fila[0] = i;
    }
    for (j, celda) in dp[0].iter_mut().enumerate().take(n + 1) {
        *celda = j;
    }
    for i in 1..=m {
        for j in 1..=n {
            let costo = usize::from(sa[i - 1] != sb[j - 1]);
            let mut v = (dp[i - 1][j] + 1)
                .min(dp[i][j - 1] + 1)
                .min(dp[i - 1][j - 1] + costo);
            if i > 1 && j > 1 && sa[i - 1] == sb[j - 2] && sa[i - 2] == sb[j - 1] {
                v = v.min(dp[i - 2][j - 2] + 1);
            }
            dp[i][j] = v;
        }
    }
    dp[m][n]
}

#[cfg(test)]
mod tests;
