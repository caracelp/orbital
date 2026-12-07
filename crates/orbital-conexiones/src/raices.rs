//! Raíces del español sobre texto plegado (080, R3).
//!
//! Stemmer liviano propio al estilo del de Savoy, pensado para el texto **ya plegado** del índice
//! de la 004 (sin tildes ni mayúsculas): quita plurales, terminaciones verbales y de género y
//! algunos sufijos derivativos frecuentes. No busca raíces lingüísticamente exactas, sino que
//! las formas de una misma palabra caigan juntas («estudio», «estudios», «estudiar»,
//! «estudiando» → `estudi`).

/// Palabras vacías del español y el inglés, plegadas y ordenadas (búsqueda binaria).
const VACIAS: &[&str] = &[
    "a",
    "about",
    "aca",
    "ahi",
    "ahora",
    "al",
    "algo",
    "algun",
    "alguna",
    "algunas",
    "alguno",
    "algunos",
    "all",
    "alla",
    "also",
    "an",
    "and",
    "ante",
    "antes",
    "any",
    "aqui",
    "are",
    "as",
    "asi",
    "at",
    "aun",
    "aunque",
    "be",
    "been",
    "bien",
    "but",
    "by",
    "cada",
    "can",
    "casi",
    "como",
    "con",
    "contra",
    "cual",
    "cuales",
    "cualquier",
    "cuando",
    "cuanto",
    "de",
    "del",
    "desde",
    "despues",
    "did",
    "do",
    "does",
    "donde",
    "dos",
    "durante",
    "e",
    "el",
    "ella",
    "ellas",
    "ello",
    "ellos",
    "en",
    "entonces",
    "entre",
    "era",
    "eran",
    "es",
    "esa",
    "esas",
    "ese",
    "eso",
    "esos",
    "esta",
    "estaba",
    "estado",
    "estan",
    "estar",
    "estas",
    "este",
    "esto",
    "estos",
    "estoy",
    "etc",
    "for",
    "from",
    "fue",
    "fuera",
    "fueron",
    "ha",
    "habia",
    "had",
    "han",
    "has",
    "hasta",
    "have",
    "hay",
    "he",
    "her",
    "his",
    "how",
    "i",
    "if",
    "in",
    "into",
    "is",
    "it",
    "its",
    "la",
    "las",
    "le",
    "les",
    "lo",
    "los",
    "mas",
    "me",
    "mi",
    "mientras",
    "mis",
    "misma",
    "mismo",
    "more",
    "most",
    "mucho",
    "muchos",
    "muy",
    "my",
    "nada",
    "ni",
    "no",
    "nos",
    "nosotros",
    "not",
    "nuestra",
    "nuestro",
    "o",
    "of",
    "on",
    "or",
    "os",
    "otra",
    "otras",
    "otro",
    "otros",
    "our",
    "para",
    "pero",
    "poco",
    "por",
    "porque",
    "pues",
    "que",
    "quien",
    "quienes",
    "se",
    "sea",
    "segun",
    "ser",
    "si",
    "sido",
    "siempre",
    "sin",
    "sino",
    "so",
    "sobre",
    "solo",
    "son",
    "su",
    "sus",
    "tal",
    "tambien",
    "tan",
    "tanto",
    "te",
    "tener",
    "than",
    "that",
    "the",
    "their",
    "them",
    "then",
    "there",
    "these",
    "they",
    "this",
    "those",
    "tiene",
    "tienen",
    "to",
    "toda",
    "todas",
    "todo",
    "todos",
    "tu",
    "tus",
    "un",
    "una",
    "unas",
    "uno",
    "unos",
    "up",
    "us",
    "usted",
    "va",
    "vez",
    "was",
    "we",
    "were",
    "what",
    "when",
    "where",
    "which",
    "while",
    "who",
    "will",
    "with",
    "would",
    "y",
    "ya",
    "yo",
    "you",
    "your",
];

/// `true` si la palabra (plegada) es vacía.
pub fn es_vacia(palabra: &str) -> bool {
    VACIAS.binary_search(&palabra).is_ok()
}

/// Sufijos verbales y derivativos, del más largo al más corto entre los que comparten final.
const SUFIJOS: &[&str] = &[
    "amientos", "imientos", "amiento", "imiento", "aciones", "iciones", "uciones", "idades",
    "acion", "icion", "ucion", "mente", "iendo", "idad", "ando", "aban", "abas", "aron", "ados",
    "adas", "idos", "idas", "aba", "ado", "ada", "ido", "ida", "ara", "ar", "er", "ir",
];

const fn es_vocal(b: u8) -> bool {
    matches!(b, b'a' | b'e' | b'i' | b'o' | b'u')
}

/// Raíz de una palabra plegada (minúsculas, sin tildes). Las palabras de menos de 4 letras
/// quedan igual.
pub fn raiz(palabra: &str) -> String {
    let b = palabra.as_bytes();
    if b.len() < 4 || !palabra.is_ascii() {
        return palabra.to_owned();
    }
    let mut p = palabra;
    // 1. Plural: «luces» → «luz», «flores» → «flor», «gatos» → «gato».
    let mut raiz_z = false;
    if p.ends_with("ces") && p.len() > 4 {
        p = &p[..p.len() - 3];
        raiz_z = true;
    } else if p.ends_with("es") && p.len() > 4 && !es_vocal(p.as_bytes()[p.len() - 3]) {
        p = &p[..p.len() - 2];
    } else if p.ends_with('s') && p.len() > 3 {
        p = &p[..p.len() - 1];
    }
    if raiz_z {
        let mut s = p.to_owned();
        s.push('z');
        return s;
    }
    // 2. Sufijo verbal o derivativo, dejando al menos 3 letras.
    let mut quitado = false;
    if let Some(suf) = SUFIJOS
        .iter()
        .find(|s| p.len() >= s.len() + 3 && p.ends_with(*s))
    {
        quitado = *suf != "mente";
        p = &p[..p.len() - suf.len()];
    }
    // 3. Vocal final de género o número («gato», «gata» → «gat»).
    if !quitado && p.len() > 3 && matches!(p.as_bytes()[p.len() - 1], b'a' | b'e' | b'o' | b'i') {
        p = &p[..p.len() - 1];
    }
    p.to_owned()
}

/// Palabras de un texto plegado: tramos de letras y dígitos de 2 a 30 caracteres, sin los que
/// son solo dígitos.
pub fn palabras(texto: &str) -> impl Iterator<Item = &str> {
    texto
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| (2..=30).contains(&w.len()) && !w.bytes().all(|b| b.is_ascii_digit()))
}

/// Raíces útiles de un texto plegado (sin palabras vacías).
pub fn terminos(texto: &str) -> impl Iterator<Item = String> + '_ {
    palabras(texto).filter(|w| !es_vacia(w)).map(raiz)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vacias_ordenadas() {
        assert!(VACIAS.windows(2).all(|w| w[0] < w[1]), "VACIAS sin ordenar");
    }

    #[test]
    fn familias_comparten_raiz() {
        let estudi = ["estudio", "estudios", "estudiar", "estudiando", "estudiado"];
        for w in estudi {
            assert_eq!(raiz(w), "estudi", "{w}");
        }
        for w in ["gato", "gata", "gatos", "gatas"] {
            assert_eq!(raiz(w), "gat", "{w}");
        }
        assert_eq!(raiz("luces"), raiz("luz"));
        assert_eq!(raiz("flores"), raiz("flor"));
        assert_eq!(raiz("organizacion"), raiz("organizar"));
        assert_eq!(raiz("clases"), raiz("clase"));
    }

    #[test]
    fn cortas_y_no_ascii_quedan_igual() {
        assert_eq!(raiz("sol"), "sol");
        assert_eq!(raiz("日本語"), "日本語");
    }

    #[test]
    fn terminos_sin_vacias_ni_numeros() {
        let t: Vec<_> = terminos("el perro de la vecina ladra 2024 veces").collect();
        assert_eq!(t, ["perr", "vecin", "ladr", "vez"]);
    }
}
