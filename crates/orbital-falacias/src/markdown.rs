//! Extracción de oraciones desde Markdown/Orbital (preservando offsets exactos en bytes,
//! números de línea y contexto de citas `> ...`), normalización y extracción de bloques
//! dedicados ```` ```argumento ```` / ```` ```logica ```` / ```` ```debate ````.

use std::ops::Range;

/// Oración lista para análisis argumentativo y detección de falacias.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Oracion {
    pub texto: String,
    pub normalizado: String,
    pub inicio_byte: usize,
    pub fin_byte: usize,
    /// Línea 1-based dentro del texto de entrada.
    pub linea: usize,
    /// `true` si la oración proviene de una cita Markdown (`> ...`).
    pub en_cita: bool,
    /// Etiqueta explícita al inicio del renglón (p. ej. `"tesis"`, `"premisa"`, `"objecion"`).
    pub etiqueta_explicita: Option<String>,
}

/// Bloque cercado ```` ```argumento ```` / ```` ```logica ```` / ```` ```debate ```` en una nota.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BloqueArgumento {
    pub lenguaje: String,
    pub texto: String,
    pub rango_cuerpo: Range<usize>,
    /// Línea 1-based de apertura del cuerpo del bloque.
    pub linea_inicio: usize,
}

/// Indica si el lenguaje de un bloque cercado corresponde a análisis argumentativo.
pub fn es_lenguaje_argumento(lang: &str) -> bool {
    let l = lang.trim().to_ascii_lowercase();
    matches!(l.as_str(), "argumento" | "logica" | "lógica" | "debate")
}

/// Normaliza a minúsculas sin tildes españolas (conservando espacios y puntuación ASCII básica).
pub fn normalizar_texto(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        let mapped = match ch {
            'á' | 'Á' | 'à' | 'À' | 'ä' | 'Ä' | 'â' | 'Â' => 'a',
            'é' | 'É' | 'è' | 'È' | 'ë' | 'Ë' | 'ê' | 'Ê' => 'e',
            'í' | 'Í' | 'ì' | 'Ì' | 'ï' | 'Ï' | 'î' | 'Î' => 'i',
            'ó' | 'Ó' | 'ò' | 'Ò' | 'ö' | 'Ö' | 'ô' | 'Ô' => 'o',
            'ú' | 'Ú' | 'ù' | 'Ù' | 'ü' | 'Ü' | 'û' | 'Û' => 'u',
            'ñ' | 'Ñ' => 'n',
            '«' | '»' | '“' | '”' => '"',
            '‘' | '’' => '\'',
            '—' | '–' => '-',
            c => c.to_ascii_lowercase(),
        };
        out.push(mapped);
    }
    out
}

/// Palabras vacías frecuentes en español e inglés (para lematización de circularidad y lógica).
const STOPWORDS: &[&str] = &[
    "a", "al", "algo", "algun", "alguna", "algunas", "alguno", "algunos", "ante", "asi", "aun",
    "aunque", "como", "con", "contra", "cual", "cuando", "de", "del", "desde", "donde", "dos", "e",
    "el", "ella", "ellas", "ello", "ellos", "en", "entonces", "entre", "era", "eran", "es", "esa",
    "esas", "ese", "eso", "esos", "esta", "estaba", "estan", "estas", "este", "esto", "estos",
    "fue", "fueron", "ha", "habia", "hace", "hacen", "hacer", "hacia", "han", "hasta", "hay", "la",
    "las", "le", "les", "lo", "los", "mas", "me", "mi", "mis", "mucho", "muchos", "muy", "ni",
    "no", "nos", "o", "otra", "otras", "otro", "otros", "para", "pero", "poco", "por", "porque",
    "pues", "que", "quien", "se", "sea", "ser", "si", "sido", "sin", "sino", "sobre", "solo",
    "son", "su", "sus", "tal", "tambien", "tan", "tanto", "te", "tiene", "tienen", "toda", "todas",
    "todo", "todos", "tu", "un", "una", "unas", "uno", "unos", "va", "van", "y", "ya",
    // Inglés mínimo
    "the", "and", "for", "that", "this", "with", "are", "was", "were", "not", "from", "they",
    "have", "has", "but", "you", "your",
];

/// Lematizador determinista muy liviano para español: reduce plurales y sufijos verbales/nominales
/// frecuentes para poder emparejar proposiciones equivalentes sin diccionarios pesados.
pub fn raiz_simple(token: &str) -> String {
    let mut s = token.to_owned();
    if s.len() <= 4 {
        return s;
    }
    const SUFIJOS: &[&str] = &[
        "aciones", "iciones", "amiento", "imiento", "mente", "idades", "ciones", "siones", "ando",
        "iendo", "aron", "ieron", "emos", "amos", "imos", "aban", "ian", "idad", "cion", "sion",
        "able", "ible", "ista", "ismo", "osas", "osos", "ados", "adas", "idos", "idas", "ando",
        "ado", "ada", "ido", "ida", "ces", "es", "s",
    ];
    for suf in SUFIJOS {
        if let Some(base) = s.strip_suffix(suf)
            && base.len() >= 3
        {
            s = base.to_owned();
            break;
        }
    }
    if s.len() >= 4 && matches!(s.as_bytes().last(), Some(b'a' | b'e' | b'o')) {
        s.pop();
    }
    s
}

/// Extrae raíces de palabras de contenido (sin stopwords) para comparar similitud léxica.
pub fn extraer_lemas_contenido(normalizado: &str) -> Vec<String> {
    let mut out = Vec::new();
    for raw in normalizado.split(|c: char| !c.is_ascii_alphanumeric()) {
        if raw.len() < 3 || raw.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        if STOPWORDS.binary_search(&raw).is_ok() {
            continue;
        }
        let raiz = raiz_simple(raw);
        if !out.contains(&raiz) {
            out.push(raiz);
        }
    }
    out
}

/// Índice de Jaccard entre dos listas de lemas (`0.0..=1.0`).
pub fn similitud_jaccard(a: &[String], b: &[String]) -> f32 {
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    let inter = a.iter().filter(|x| b.contains(x)).count();
    let union = a.len() + b.len() - inter;
    if union == 0 {
        0.0
    } else {
        inter as f32 / union as f32
    }
}

/// Detecta etiqueta explícita al comienzo de una oración (`Tesis:`, `Premisa:`, `Evidencia:`, etc.).
fn extraer_etiqueta_explicita(linea_limpia: &str) -> (Option<String>, usize) {
    let Some(pos) = linea_limpia.find(':') else {
        return (None, 0);
    };
    if pos == 0 || pos > 26 {
        return (None, 0);
    }
    let clave = normalizar_texto(linea_limpia[..pos].trim());
    let conocida = matches!(
        clave.as_str(),
        "tesis"
            | "afirmacion"
            | "postura"
            | "premisa"
            | "premisa 1"
            | "premisa 2"
            | "premisa 3"
            | "p1"
            | "p2"
            | "p3"
            | "razon"
            | "evidencia"
            | "dato"
            | "datos"
            | "fuente"
            | "respaldo"
            | "garantia"
            | "regla"
            | "objecion"
            | "contraargumento"
            | "refutacion"
            | "matiz"
            | "reserva"
            | "limite"
            | "conclusion"
            | "cierre"
            | "claim"
            | "premise"
            | "evidence"
            | "warrant"
            | "rebuttal"
    );
    if conocida {
        let resto_ini = pos + 1;
        let espacios = linea_limpia[resto_ini..]
            .chars()
            .take_while(|c| c.is_whitespace())
            .map(char::len_utf8)
            .sum::<usize>();
        (Some(clave), resto_ini + espacios)
    } else {
        (None, 0)
    }
}

/// Limpia marcas inline simples de Markdown (negrita, cursiva, enlaces) sin cambiar la longitud
/// necesaria para buscar patrones; la posición en bytes sigue apuntando al texto original.
fn limpiar_inline_markdown(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let chars: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        // Ignorar código inline `...`
        if chars[i] == '`' {
            i += 1;
            while i < chars.len() && chars[i] != '`' {
                i += 1;
            }
            if i < chars.len() {
                i += 1;
            }
            out.push(' ');
            continue;
        }
        // Enlaces Markdown [texto](url) -> conservar texto visible.
        if chars[i] == '['
            && let Some(cierre) = (i + 1..chars.len()).find(|&j| chars[j] == ']')
            && cierre + 1 < chars.len()
            && chars[cierre + 1] == '('
            && let Some(fin_url) = (cierre + 2..chars.len()).find(|&j| chars[j] == ')')
        {
            for &ch in &chars[i + 1..cierre] {
                out.push(ch);
            }
            i = fin_url + 1;
            continue;
        }
        if matches!(chars[i], '*' | '_' | '~') {
            i += 1;
            continue;
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

/// Abreviaturas comunes cuyo punto final no corta oración.
fn termina_en_abreviatura(fragmento: &str) -> bool {
    let limpio = fragmento.trim_end();
    let lower = normalizar_texto(limpio);
    const ABREVS: &[&str] = &[
        "ej.", "p.ej.", "etc.", "dr.", "dra.", "sr.", "sra.", "srta.", "vs.", "aprox.", "art.",
        "cap.", "fig.", "vol.", "num.", "pag.", "pags.", "prof.", "ing.", "lic.", "u.s.", "e.g.",
        "i.e.",
    ];
    ABREVS.iter().any(|a| lower.ends_with(a))
}

/// Divide un renglón lógico en una o más oraciones respetando abreviaturas y offsets en bytes.
fn dividir_linea_en_oraciones(
    linea_raw: &str,
    base_byte: usize,
    num_linea: usize,
    en_cita: bool,
    out: &mut Vec<Oracion>,
) {
    // Quitar prefijo de cita / viñeta / lista numerada manteniendo el offset real en bytes.
    let mut offset = 0usize;
    let bytes = linea_raw.as_bytes();
    while offset < bytes.len() && bytes[offset].is_ascii_whitespace() {
        offset += 1;
    }
    if en_cita {
        while offset < bytes.len() && (bytes[offset] == b'>' || bytes[offset] == b' ') {
            offset += 1;
        }
    }
    // Quitar viñetas `- `, `* `, `+ ` o `1. ` / `1) `.
    let resto = &linea_raw[offset..];
    if let Some(r) = resto
        .strip_prefix("- ")
        .or_else(|| resto.strip_prefix("* "))
        .or_else(|| resto.strip_prefix("+ "))
    {
        offset = linea_raw.len() - r.len();
    } else {
        let digitos = resto.bytes().take_while(|b| b.is_ascii_digit()).count();
        if digitos > 0
            && digitos <= 3
            && resto.len() > digitos + 1
            && matches!(resto.as_bytes()[digitos], b'.' | b')')
            && resto.as_bytes()[digitos + 1] == b' '
        {
            offset += digitos + 2;
        }
    }
    // Ignorar encabezados Markdown (`# ...`) y separadores (`---`).
    let contenido = &linea_raw[offset..];
    let trimmed = contenido.trim();
    if trimmed.is_empty()
        || trimmed.starts_with('#')
        || trimmed.starts_with("![")
        || trimmed.starts_with("http://")
        || trimmed.starts_with("https://")
        || trimmed.chars().all(|c| matches!(c, '-' | '*' | '_' | '='))
    {
        return;
    }

    let (etiqueta_linea, salto_etq) = extraer_etiqueta_explicita(contenido);
    let cuerpo_ini = offset + salto_etq;
    let cuerpo = &linea_raw[cuerpo_ini..];
    if cuerpo.trim().is_empty() {
        return;
    }

    // Recorrer caracteres para partir en `.`, `?`, `!` seguidos de espacio o fin de línea.
    let mut seg_ini = 0usize;
    let mut primera = true;
    let indices: Vec<(usize, char)> = cuerpo.char_indices().collect();
    for pos_idx in 0..indices.len() {
        let (byte_i, ch) = indices[pos_idx];
        let fin_char = byte_i + ch.len_utf8();
        let es_puntuacion = matches!(ch, '.' | '?' | '!');
        let es_ultimo = pos_idx + 1 == indices.len();
        let seguido_espacio = indices
            .get(pos_idx + 1)
            .is_some_and(|(_, next)| next.is_whitespace() || matches!(next, '"' | '»' | ')'));
        let cortar = (es_puntuacion && (es_ultimo || seguido_espacio)) || es_ultimo;
        if !cortar {
            continue;
        }
        if ch == '.' && !es_ultimo {
            let candidato = &cuerpo[seg_ini..fin_char];
            if termina_en_abreviatura(candidato) {
                continue;
            }
            // No cortar números decimales (`3.14`).
            let prev_dig = pos_idx > 0 && indices[pos_idx - 1].1.is_ascii_digit();
            let next_dig = indices
                .get(pos_idx + 1)
                .is_some_and(|(_, next)| next.is_ascii_digit());
            if prev_dig && next_dig {
                continue;
            }
        }
        let trozo = &cuerpo[seg_ini..fin_char];
        let lead = trozo
            .chars()
            .take_while(|c| c.is_whitespace())
            .map(char::len_utf8)
            .sum::<usize>();
        let trimmed_trozo = trozo[lead..].trim_end();
        if trimmed_trozo.len() >= 4 {
            let limpio = limpiar_inline_markdown(trimmed_trozo);
            let norm = normalizar_texto(&limpio);
            if norm.chars().any(|c| c.is_ascii_alphabetic()) {
                let ini_b = base_byte + cuerpo_ini + seg_ini + lead;
                let fin_b = ini_b + trimmed_trozo.len();
                out.push(Oracion {
                    texto: trimmed_trozo.to_owned(),
                    normalizado: norm,
                    inicio_byte: ini_b,
                    fin_byte: fin_b,
                    linea: num_linea,
                    en_cita,
                    etiqueta_explicita: if primera {
                        etiqueta_linea.clone()
                    } else {
                        None
                    },
                });
                primera = false;
            }
        }
        seg_ini = fin_char;
    }
}

/// Extrae todas las oraciones analizables de un documento Markdown (o de un bloque dedicado si
/// `solo_bloque == true`). Omite frontmatter YAML, bloques de código, fórmulas `$$...$$`, etc.
pub fn extraer_oraciones(texto: &str, solo_bloque: bool) -> Vec<Oracion> {
    let mut out = Vec::new();
    let mut en_frontmatter = !solo_bloque && texto.starts_with("---\n");
    let mut en_cerca: Option<char> = None;
    let mut en_latex = false;
    let mut offset = 0usize;

    for (idx, linea_con_nl) in texto.split_inclusive('\n').enumerate() {
        let num_linea = idx + 1;
        let linea = linea_con_nl.strip_suffix('\n').unwrap_or(linea_con_nl);
        let linea = linea.strip_suffix('\r').unwrap_or(linea);
        let trim = linea.trim_start();

        if en_frontmatter {
            if num_linea > 1 && (trim == "---" || trim == "...") {
                en_frontmatter = false;
            }
            offset += linea_con_nl.len();
            continue;
        }

        if !solo_bloque {
            if let Some(marca) = en_cerca {
                if trim.starts_with(marca)
                    && trim.chars().take_while(|&c| c == marca).count() >= 3
                    && trim.trim_matches(marca).trim().is_empty()
                {
                    en_cerca = None;
                }
                offset += linea_con_nl.len();
                continue;
            }
            if trim.starts_with("```") || trim.starts_with("~~~") {
                let marca = trim.chars().next().unwrap_or('`');
                let resto_apertura = trim.trim_start_matches(marca).trim();
                // Si el bloque cercado es de tipo argumento/logica/debate, analizamos su contenido
                // directamente en la pasada del documento también.
                if !es_lenguaje_argumento(resto_apertura) {
                    en_cerca = Some(marca);
                }
                offset += linea_con_nl.len();
                continue;
            }
            if let Some(resto_tex) = trim.strip_prefix("$$") {
                if resto_tex.is_empty() || !resto_tex.contains("$$") {
                    en_latex = !en_latex;
                }
                offset += linea_con_nl.len();
                continue;
            }
            if en_latex {
                offset += linea_con_nl.len();
                continue;
            }
        }

        let en_cita = trim.starts_with('>');
        // Omitir cabeceras de callout (`> [!note] ...`).
        if en_cita && trim.trim_start_matches('>').trim_start().starts_with("[!") {
            offset += linea_con_nl.len();
            continue;
        }
        // Omitir cierres de bloque argumento cuando analizamos el documento completo.
        if !solo_bloque && (trim == "```" || trim == "~~~") {
            offset += linea_con_nl.len();
            continue;
        }

        dividir_linea_en_oraciones(linea, offset, num_linea, en_cita, &mut out);
        offset += linea_con_nl.len();
    }

    out
}

/// Extrae todos los bloques cercados ```` ```argumento ```` / ```` ```logica ```` / ```` ```debate ````.
pub fn extraer_bloques_argumento(texto: &str) -> Vec<BloqueArgumento> {
    let mut bloques = Vec::new();
    let mut abierto: Option<(char, usize, String, usize, usize)> = None;
    let mut offset = 0usize;

    for (idx, linea_con_nl) in texto.split_inclusive('\n').enumerate() {
        let num_linea = idx + 1;
        let linea = linea_con_nl
            .strip_suffix('\n')
            .unwrap_or(linea_con_nl)
            .strip_suffix('\r')
            .unwrap_or(linea_con_nl.strip_suffix('\n').unwrap_or(linea_con_nl));
        let trim = linea.trim_start();

        if let Some((marca, n_marca, lang, inicio_cuerpo, linea_ini)) = abierto.clone() {
            let cierre = trim.starts_with(marca)
                && trim.chars().take_while(|&c| c == marca).count() >= n_marca
                && trim.trim_matches(marca).trim().is_empty();
            if cierre {
                let fin_cuerpo = offset;
                if inicio_cuerpo <= fin_cuerpo && fin_cuerpo <= texto.len() {
                    bloques.push(BloqueArgumento {
                        lenguaje: lang,
                        texto: texto[inicio_cuerpo..fin_cuerpo].to_owned(),
                        rango_cuerpo: inicio_cuerpo..fin_cuerpo,
                        linea_inicio: linea_ini,
                    });
                }
                abierto = None;
            }
        } else if trim.starts_with("```") || trim.starts_with("~~~") {
            let marca = trim.chars().next().unwrap_or('`');
            let n_marca = trim.chars().take_while(|&c| c == marca).count();
            let lang = trim[n_marca..].trim().to_owned();
            if es_lenguaje_argumento(&lang) {
                abierto = Some((
                    marca,
                    n_marca,
                    lang,
                    offset + linea_con_nl.len(),
                    num_linea + 1,
                ));
            }
        }
        offset += linea_con_nl.len();
    }

    if let Some((_, _, lang, inicio_cuerpo, linea_ini)) = abierto
        && inicio_cuerpo <= texto.len()
    {
        bloques.push(BloqueArgumento {
            lenguaje: lang,
            texto: texto[inicio_cuerpo..].to_owned(),
            rango_cuerpo: inicio_cuerpo..texto.len(),
            linea_inicio: linea_ini,
        });
    }

    bloques
}
