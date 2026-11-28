//! Analizador offline de sintaxis, gramática y ortotipografía en Rust puro (018).
//!
//! Diseñado para máxima precisión y mínimos falsos positivos sobre notas técnicas y de estudio en
//! español (con soporte adicional de reglas de inglés cuando el inglés está activo).

use std::ops::Range;

use crate::markdown::{MARCADOR_ATOMO, ParrafoProsa};
use crate::{Diagnostico, Severidad, TipoDiagnostico};

/// Opciones de idiomas activos para las reglas de sintaxis.
#[derive(Clone, Copy, Debug)]
pub struct IdiomasSintaxis {
    pub espanol: bool,
    pub ingles: bool,
}

impl Default for IdiomasSintaxis {
    fn default() -> Self {
        Self {
            espanol: true,
            ingles: false,
        }
    }
}

/// Token de palabra dentro de un `ParrafoProsa`.
#[derive(Clone, Debug)]
struct Palabra<'a> {
    texto: &'a str,
    rango: Range<usize>,
    minuscula: String,
}

/// Analiza un párrafo de prosa y agrega los diagnósticos de sintaxis y estilo encontrados.
pub fn analizar_parrafo(
    fuente: &str,
    parrafo: &ParrafoProsa,
    idiomas: IdiomasSintaxis,
    out: &mut Vec<Diagnostico>,
) {
    let texto = &parrafo.texto;
    if texto.trim().is_empty() {
        return;
    }

    let palabras = tokenizar_palabras(texto);
    let parrafo_es_espanol = idiomas.espanol && (!idiomas.ingles || parece_espanol(&palabras));
    let parrafo_es_ingles = idiomas.ingles && (!idiomas.espanol || parece_ingles(&palabras));

    if !parrafo.es_tabla {
        regla_espacios(fuente, parrafo, out);
    }
    regla_puntuacion_duplicada(fuente, parrafo, out);
    regla_mayuscula_inicio_oracion(fuente, parrafo, out);
    regla_doble_mayuscula(fuente, parrafo, &palabras, out);
    regla_palabras_repetidas(fuente, parrafo, &palabras, out);
    regla_signos_emparejados(fuente, parrafo, parrafo_es_espanol, idiomas.espanol, out);

    if idiomas.espanol {
        reglas_gramatica_espanol(fuente, parrafo, &palabras, out);
    }
    if idiomas.ingles {
        reglas_gramatica_ingles(fuente, parrafo, &palabras, parrafo_es_ingles, out);
    }
}

#[allow(clippy::too_many_arguments)]
fn emitir(
    fuente: &str,
    parrafo: &ParrafoProsa,
    rango_par: Range<usize>,
    tipo: TipoDiagnostico,
    severidad: Severidad,
    regla: &'static str,
    mensaje: String,
    sugerencias: Vec<String>,
    out: &mut Vec<Diagnostico>,
) {
    let Some(rango_src) = parrafo.rango_fuente(rango_par.clone()) else {
        return;
    };
    if !fuente.is_char_boundary(rango_src.start) || !fuente.is_char_boundary(rango_src.end) {
        return;
    }
    // Solo ofrecer reemplazos automáticos si el rango en el fuente es contiguo (sin marcas
    // Markdown incrustadas en el medio).
    let sugerencias = if parrafo.es_contiguo(rango_par, fuente) {
        sugerencias
    } else {
        Vec::new()
    };
    out.push(Diagnostico {
        rango: rango_src,
        tipo,
        severidad,
        regla: regla.to_owned(),
        mensaje,
        sugerencias,
    });
}

fn tokenizar_palabras(texto: &str) -> Vec<Palabra<'_>> {
    let mut out = Vec::new();
    let mut inicio: Option<usize> = None;
    for (idx, ch) in texto.char_indices() {
        let es_letra_interna = ch.is_alphabetic()
            || (inicio.is_some()
                && matches!(ch, '\'' | '\u{2019}' | '-')
                && texto[idx + ch.len_utf8()..]
                    .chars()
                    .next()
                    .is_some_and(char::is_alphabetic));
        if es_letra_interna {
            if inicio.is_none() {
                inicio = Some(idx);
            }
        } else if let Some(ini) = inicio.take() {
            let t = &texto[ini..idx];
            out.push(Palabra {
                texto: t,
                rango: ini..idx,
                minuscula: t.to_lowercase(),
            });
        }
    }
    if let Some(ini) = inicio {
        let t = &texto[ini..];
        out.push(Palabra {
            texto: t,
            rango: ini..texto.len(),
            minuscula: t.to_lowercase(),
        });
    }
    out
}

/// Heurística liviana para detectar si un párrafo parece español en documentos bilingües.
fn parece_espanol(palabras: &[Palabra<'_>]) -> bool {
    let mut puntos_es = 0usize;
    let mut puntos_en = 0usize;
    for p in palabras {
        if p.texto.chars().any(|c| {
            matches!(
                c,
                'á' | 'é' | 'í' | 'ó' | 'ú' | 'ü' | 'ñ' | 'Á' | 'É' | 'Í' | 'Ó' | 'Ú' | 'Ñ'
            )
        }) {
            puntos_es += 2;
        }
        match p.minuscula.as_str() {
            "el" | "la" | "los" | "las" | "de" | "del" | "que" | "en" | "por" | "para" | "con"
            | "una" | "uno" | "unos" | "unas" | "es" | "son" | "como" | "pero" | "sus" | "muy"
            | "sin" | "sobre" | "entre" | "cuando" | "donde" | "esto" | "esta" | "ese" | "esa"
            | "puede" | "tiene" | "hace" | "porque" | "desde" | "hasta" | "todo" | "toda" => {
                puntos_es += 1;
            }
            "the" | "and" | "that" | "this" | "with" | "from" | "have" | "has" | "are" | "was"
            | "were" | "will" | "would" | "should" | "could" | "which" | "their" | "there"
            | "about" | "into" | "your" | "what" | "when" | "where" | "how" | "why" | "does"
            | "didn't" | "don't" | "can't" | "won't" | "is" | "of" => {
                puntos_en += 1;
            }
            _ => {}
        }
    }
    puntos_es >= puntos_en
}

fn parece_ingles(palabras: &[Palabra<'_>]) -> bool {
    !parece_espanol(palabras)
}

/// 1. Palabras duplicadas consecutivas (`el el problema`).
fn regla_palabras_repetidas(
    fuente: &str,
    parrafo: &ParrafoProsa,
    palabras: &[Palabra<'_>],
    out: &mut Vec<Diagnostico>,
) {
    const EXCEPCIONES: &[&str] = &[
        "ja", "je", "ji", "jo", "ju", "ha", "he", "bla", "toc", "chao", "chau", "muy", "poco",
    ];
    for par in palabras.windows(2) {
        let a = &par[0];
        let b = &par[1];
        if a.minuscula != b.minuscula || EXCEPCIONES.contains(&a.minuscula.as_str()) {
            continue;
        }
        // Solo si entre ambas palabras hay únicamente espacios (sin puntuación ni átomos).
        let entre = &parrafo.texto[a.rango.end..b.rango.start];
        if entre.is_empty() || !entre.chars().all(|c| c == ' ' || c == '\t') {
            continue;
        }
        // Excluir casos donde la segunda empieza en mayúscula y la primera no (título/propio).
        if b.texto.chars().next().is_some_and(char::is_uppercase)
            && a.texto.chars().next().is_some_and(char::is_lowercase)
        {
            continue;
        }
        emitir(
            fuente,
            parrafo,
            a.rango.start..b.rango.end,
            TipoDiagnostico::Sintaxis,
            Severidad::Aviso,
            "palabra-repetida",
            format!("Palabra repetida: «{} {}».", a.texto, b.texto),
            vec![a.texto.to_owned()],
            out,
        );
    }
}

/// 2. Espacios múltiples, espacio antes de puntuación, espacio tras apertura y falta de espacio.
fn regla_espacios(fuente: &str, parrafo: &ParrafoProsa, out: &mut Vec<Diagnostico>) {
    let texto = &parrafo.texto;
    let chars: Vec<(usize, char)> = texto.char_indices().collect();
    let n = chars.len();
    let mut i = 0usize;

    while i < n {
        let (idx, ch) = chars[i];

        // Espacios múltiples consecutivos en medio del texto.
        if ch == ' ' {
            let mut j = i + 1;
            while j < n && chars[j].1 == ' ' {
                j += 1;
            }
            if j - i >= 2 && i > 0 && j < n {
                let fin = chars[j].0;
                emitir(
                    fuente,
                    parrafo,
                    idx..fin,
                    TipoDiagnostico::Estilo,
                    Severidad::Sugerencia,
                    "espacio-multiple",
                    "Hay varios espacios seguidos.".into(),
                    vec![" ".into()],
                    out,
                );
                i = j;
                continue;
            }
        }

        // Espacio indebido antes de signo de puntuación o cierre.
        if ch == ' ' && i > 0 && i + 1 < n {
            let sig = chars[i + 1].1;
            let ant = chars[i - 1].1;
            if matches!(sig, ',' | '.' | ';' | ':' | '?' | '!' | ')' | ']' | '»')
                && ant != ' '
                && ant != MARCADOR_ATOMO
            {
                // No marcar puntos suspensivos aislados ni `...` tras espacio.
                let es_suspensivos =
                    sig == '.' && i + 3 < n && chars[i + 2].1 == '.' && chars[i + 3].1 == '.';
                // No marcar `::` (campos inline que quedaron en prosa).
                let es_doble_dos_puntos = sig == ':' && i + 2 < n && chars[i + 2].1 == ':';
                if !es_suspensivos && !es_doble_dos_puntos {
                    let sig_fin = chars[i + 1].0 + sig.len_utf8();
                    emitir(
                        fuente,
                        parrafo,
                        idx..sig_fin,
                        TipoDiagnostico::Estilo,
                        Severidad::Sugerencia,
                        "espacio-antes-puntuacion",
                        format!("Sobra el espacio antes de «{sig}»."),
                        vec![sig.to_string()],
                        out,
                    );
                }
            }
        }

        // Espacio indebido inmediatamente después de signo de apertura.
        if matches!(ch, '(' | '¿' | '¡' | '«') && i + 1 < n && chars[i + 1].1 == ' ' {
            let mut j = i + 1;
            while j < n && chars[j].1 == ' ' {
                j += 1;
            }
            if j < n {
                let fin = chars[j].0;
                emitir(
                    fuente,
                    parrafo,
                    idx..fin,
                    TipoDiagnostico::Estilo,
                    Severidad::Sugerencia,
                    "espacio-tras-apertura",
                    format!("Sobra el espacio después de «{ch}»."),
                    vec![ch.to_string()],
                    out,
                );
            }
        }

        // Falta de espacio después de `,` `;` `:` cuando sigue una letra.
        if matches!(ch, ',' | ';' | ':') && i + 1 < n {
            let sig = chars[i + 1].1;
            let ant = (i > 0).then(|| chars[i - 1].1);
            if sig.is_alphabetic() && ant.is_some_and(char::is_alphabetic) {
                // Evitar falsos positivos con identificadores tipo `human:nombre` o `std::vec`.
                let es_prefijo_tecnico = ch == ':'
                    && (i + 2 < n && chars[i + 2].1 == ':'
                        || ant.is_some_and(|a| a.is_ascii_lowercase())
                            && (i >= 4 && texto[..idx].ends_with("http")
                                || texto[..idx].ends_with("https")
                                || texto[..idx].ends_with("mailto")
                                || texto[..idx].ends_with("human")
                                || texto[..idx].ends_with("tag")
                                || texto[..idx].ends_with("path")
                                || texto[..idx].ends_with("file")
                                || texto[..idx].ends_with("rel")));
                if !es_prefijo_tecnico {
                    let sig_fin = chars[i + 1].0 + sig.len_utf8();
                    emitir(
                        fuente,
                        parrafo,
                        idx..sig_fin,
                        TipoDiagnostico::Estilo,
                        Severidad::Sugerencia,
                        "falta-espacio-puntuacion",
                        format!("Falta un espacio después de «{ch}»."),
                        vec![format!("{ch} {sig}")],
                        out,
                    );
                }
            }
        }

        i += 1;
    }
}

/// 3. Puntuación duplicada (`..`, `,,`, `;;`), respetando puntos suspensivos `...`.
fn regla_puntuacion_duplicada(fuente: &str, parrafo: &ParrafoProsa, out: &mut Vec<Diagnostico>) {
    let chars: Vec<(usize, char)> = parrafo.texto.char_indices().collect();
    let n = chars.len();
    let mut i = 0usize;
    while i + 1 < n {
        let (idx, ch) = chars[i];
        if matches!(ch, ',' | ';') && chars[i + 1].1 == ch {
            let mut j = i + 2;
            while j < n && chars[j].1 == ch {
                j += 1;
            }
            let fin = if j < n {
                chars[j].0
            } else {
                parrafo.texto.len()
            };
            emitir(
                fuente,
                parrafo,
                idx..fin,
                TipoDiagnostico::Estilo,
                Severidad::Sugerencia,
                "puntuacion-duplicada",
                format!("Signo «{ch}» duplicado."),
                vec![ch.to_string()],
                out,
            );
            i = j;
            continue;
        }
        if ch == '.' && chars[i + 1].1 == '.' {
            let mut j = i + 2;
            while j < n && chars[j].1 == '.' {
                j += 1;
            }
            // Exactamente 2 puntos (no `...`, que son puntos suspensivos).
            if j - i == 2 {
                let fin = if j < n {
                    chars[j].0
                } else {
                    parrafo.texto.len()
                };
                emitir(
                    fuente,
                    parrafo,
                    idx..fin,
                    TipoDiagnostico::Estilo,
                    Severidad::Sugerencia,
                    "puntuacion-duplicada",
                    "Dos puntos seguidos («..»): ¿un punto o puntos suspensivos («...»)?".into(),
                    vec![".".into(), "...".into()],
                    out,
                );
            }
            i = j;
            continue;
        }
        i += 1;
    }
}

/// 4. Inicio de oración en minúscula tras `.`, `?`, `!` (saltando abreviaturas e iniciales).
fn regla_mayuscula_inicio_oracion(
    fuente: &str,
    parrafo: &ParrafoProsa,
    out: &mut Vec<Diagnostico>,
) {
    const ABREVIATURAS: &[&str] = &[
        "ej", "etc", "sr", "sra", "srta", "dr", "dra", "prof", "lic", "ing", "arq", "cap", "art",
        "fig", "núm", "num", "vol", "pág", "pag", "págs", "pags", "tel", "av", "vs", "cf", "cfr",
        "op", "cit", "vid", "aprox", "máx", "mín", "max", "min", "p", "pp", "ed", "trad", "mr",
        "mrs", "ms", "st", "no", "i", "e", "g", "al", "uds", "ud", "vd", "vds", "atte", "n", "s",
    ];
    let texto = &parrafo.texto;
    let chars: Vec<(usize, char)> = texto.char_indices().collect();
    let n = chars.len();
    let mut i = 0usize;

    while i < n {
        let (idx, ch) = chars[i];
        if !matches!(ch, '.' | '?' | '!') {
            i += 1;
            continue;
        }
        // Saltar puntos suspensivos `...` o signos seguidos `?!`.
        let mut j = i + 1;
        let mut cant_puntos = usize::from(ch == '.');
        while j < n && matches!(chars[j].1, '.' | '?' | '!') {
            if chars[j].1 == '.' {
                cant_puntos += 1;
            }
            j += 1;
        }
        if cant_puntos >= 3 {
            i = j;
            continue;
        }
        // Si fue `.`, comprobar abreviatura o inicial antes del punto.
        if ch == '.' && cant_puntos == 1 {
            let antes = &texto[..idx];
            let palabra_previa = antes
                .rsplit(|c: char| !c.is_alphabetic())
                .next()
                .unwrap_or("");
            let previa_min = palabra_previa.to_lowercase();
            if palabra_previa.is_empty()
                || palabra_previa.chars().count() == 1
                || ABREVIATURAS.contains(&previa_min.as_str())
            {
                i = j;
                continue;
            }
            // No marcar tras número (`1. texto` o `3.14`).
            if antes
                .chars()
                .next_back()
                .is_some_and(|c| c.is_ascii_digit())
            {
                i = j;
                continue;
            }
        }
        // Requiere al menos un espacio después del cierre de oración.
        if j >= n || chars[j].1 != ' ' {
            i = j;
            continue;
        }
        while j < n && chars[j].1 == ' ' {
            j += 1;
        }
        // Permitir signo de apertura `¿`, `¡`, `«`, `"`, `(` antes de la palabra.
        while j < n && matches!(chars[j].1, '¿' | '¡' | '«' | '"' | '“' | '(') {
            j += 1;
        }
        if j < n && chars[j].1.is_lowercase() {
            let w_ini = chars[j].0;
            let mut k = j;
            while k < n && chars[k].1.is_alphabetic() {
                k += 1;
            }
            let w_fin = if k < n { chars[k].0 } else { texto.len() };
            let palabra = &texto[w_ini..w_fin];
            // Ignorar si es camelCase técnico como `iOS` o `ePub`.
            if palabra.chars().skip(1).any(char::is_uppercase) {
                i = k;
                continue;
            }
            let mut cap = String::with_capacity(palabra.len());
            let mut it = palabra.chars();
            if let Some(primera) = it.next() {
                for up in primera.to_uppercase() {
                    cap.push(up);
                }
                cap.push_str(it.as_str());
            }
            emitir(
                fuente,
                parrafo,
                w_ini..w_fin,
                TipoDiagnostico::Sintaxis,
                Severidad::Aviso,
                "mayuscula-inicio-oracion",
                format!("La oración empieza en minúscula («{palabra}»)."),
                vec![cap],
                out,
            );
            i = k;
            continue;
        }
        i = j;
    }
}

/// 5. Doble mayúscula inicial accidental (`HOla`, `EStado`).
fn regla_doble_mayuscula(
    fuente: &str,
    parrafo: &ParrafoProsa,
    palabras: &[Palabra<'_>],
    out: &mut Vec<Diagnostico>,
) {
    for p in palabras {
        let mut chars = p.texto.chars();
        let (Some(c0), Some(c1), Some(c2)) = (chars.next(), chars.next(), chars.next()) else {
            continue;
        };
        if c0.is_uppercase()
            && c1.is_uppercase()
            && c2.is_lowercase()
            && chars.all(char::is_lowercase)
        {
            // Excluir plurales de siglas en inglés/español (`IDs`, `URLs`, `PDFs`, `PCs`).
            if p.texto.chars().count() == 3 && (c2 == 's' || c2 == 'a') {
                continue;
            }
            let mut corr = String::with_capacity(p.texto.len());
            corr.push(c0);
            for lo in c1.to_lowercase() {
                corr.push(lo);
            }
            corr.push_str(&p.texto[c0.len_utf8() + c1.len_utf8()..]);
            emitir(
                fuente,
                parrafo,
                p.rango.clone(),
                TipoDiagnostico::Sintaxis,
                Severidad::Aviso,
                "doble-mayuscula",
                format!("Dos mayúsculas iniciales seguidas en «{}».", p.texto),
                vec![corr],
                out,
            );
        }
    }
}

/// 6. Signos emparejados sin cerrar o sin abrir dentro del párrafo (`()`, `«»`, `“”`, `¿?`, `¡!`).
fn regla_signos_emparejados(
    fuente: &str,
    parrafo: &ParrafoProsa,
    revisar_apertura_es: bool,
    hay_espanol: bool,
    out: &mut Vec<Diagnostico>,
) {
    let texto = &parrafo.texto;
    let mut pila_par: Vec<usize> = Vec::new();
    let mut pila_ang: Vec<usize> = Vec::new();
    let mut pila_com_tip: Vec<usize> = Vec::new();
    let mut pila_preg: Vec<usize> = Vec::new();
    let mut pila_excl: Vec<usize> = Vec::new();
    let mut comillas_rectas: Vec<usize> = Vec::new();

    let chars: Vec<(usize, char)> = texto.char_indices().collect();
    for (pos_c, &(idx, ch)) in chars.iter().enumerate() {
        let fin = idx + ch.len_utf8();
        match ch {
            '(' => pila_par.push(idx),
            ')' => {
                if pila_par.pop().is_none() {
                    emitir(
                        fuente,
                        parrafo,
                        idx..fin,
                        TipoDiagnostico::Sintaxis,
                        Severidad::Aviso,
                        "signo-sin-abrir",
                        "Paréntesis de cierre «)» sin apertura.".into(),
                        Vec::new(),
                        out,
                    );
                }
            }
            '«' => pila_ang.push(idx),
            '»' => {
                if pila_ang.pop().is_none() {
                    emitir(
                        fuente,
                        parrafo,
                        idx..fin,
                        TipoDiagnostico::Sintaxis,
                        Severidad::Aviso,
                        "signo-sin-abrir",
                        "Comilla de cierre «» sin apertura.".into(),
                        Vec::new(),
                        out,
                    );
                }
            }
            '“' => pila_com_tip.push(idx),
            '”' => {
                if pila_com_tip.pop().is_none() {
                    emitir(
                        fuente,
                        parrafo,
                        idx..fin,
                        TipoDiagnostico::Sintaxis,
                        Severidad::Aviso,
                        "signo-sin-abrir",
                        "Comilla de cierre «”» sin apertura.".into(),
                        Vec::new(),
                        out,
                    );
                }
            }
            '"' => {
                // No contar comilla tras dígito (pulgadas: 15").
                let es_pulgadas = pos_c > 0 && chars[pos_c - 1].1.is_ascii_digit();
                if !es_pulgadas {
                    comillas_rectas.push(idx);
                }
            }
            '¿' if hay_espanol => pila_preg.push(idx),
            '?' if hay_espanol => {
                // Permitir signos repetidos (`???`, `?!`).
                let repetido = pos_c > 0 && chars[pos_c - 1].1 == '?';
                if !repetido && pila_preg.pop().is_none() && revisar_apertura_es {
                    emitir(
                        fuente,
                        parrafo,
                        idx..fin,
                        TipoDiagnostico::Sintaxis,
                        Severidad::Sugerencia,
                        "signo-sin-abrir",
                        "Falta el signo de apertura «¿» en español.".into(),
                        Vec::new(),
                        out,
                    );
                }
            }
            '¡' if hay_espanol => pila_excl.push(idx),
            '!' if hay_espanol => {
                let repetido = pos_c > 0 && chars[pos_c - 1].1 == '!';
                if !repetido && pila_excl.pop().is_none() && revisar_apertura_es {
                    emitir(
                        fuente,
                        parrafo,
                        idx..fin,
                        TipoDiagnostico::Sintaxis,
                        Severidad::Sugerencia,
                        "signo-sin-abrir",
                        "Falta el signo de apertura «¡» en español.".into(),
                        Vec::new(),
                        out,
                    );
                }
            }
            _ => {}
        }
    }

    for idx in pila_par {
        emitir(
            fuente,
            parrafo,
            idx..idx + 1,
            TipoDiagnostico::Sintaxis,
            Severidad::Aviso,
            "signo-sin-cerrar",
            "Paréntesis «(» sin cerrar en este párrafo.".into(),
            Vec::new(),
            out,
        );
    }
    for idx in pila_ang {
        emitir(
            fuente,
            parrafo,
            idx..idx + '«'.len_utf8(),
            TipoDiagnostico::Sintaxis,
            Severidad::Aviso,
            "signo-sin-cerrar",
            "Comilla « sin cerrar en este párrafo.".into(),
            Vec::new(),
            out,
        );
    }
    for idx in pila_com_tip {
        emitir(
            fuente,
            parrafo,
            idx..idx + '“'.len_utf8(),
            TipoDiagnostico::Sintaxis,
            Severidad::Aviso,
            "signo-sin-cerrar",
            "Comilla «“» sin cerrar en este párrafo.".into(),
            Vec::new(),
            out,
        );
    }
    if comillas_rectas.len() % 2 == 1
        && let Some(&ultimo) = comillas_rectas.last()
    {
        emitir(
            fuente,
            parrafo,
            ultimo..ultimo + 1,
            TipoDiagnostico::Sintaxis,
            Severidad::Aviso,
            "signo-sin-cerrar",
            "Comilla doble «\"» sin pareja en este párrafo.".into(),
            Vec::new(),
            out,
        );
    }
    for idx in pila_preg {
        emitir(
            fuente,
            parrafo,
            idx..idx + '¿'.len_utf8(),
            TipoDiagnostico::Sintaxis,
            Severidad::Aviso,
            "signo-sin-cerrar",
            "Signo de interrogación «¿» sin cerrar.".into(),
            Vec::new(),
            out,
        );
    }
    for idx in pila_excl {
        emitir(
            fuente,
            parrafo,
            idx..idx + '¡'.len_utf8(),
            TipoDiagnostico::Sintaxis,
            Severidad::Aviso,
            "signo-sin-cerrar",
            "Signo de exclamación «¡» sin cerrar.".into(),
            Vec::new(),
            out,
        );
    }
}

/// 7. Reglas gramaticales y ortotipográficas de alta precisión para español.
fn reglas_gramatica_espanol(
    fuente: &str,
    parrafo: &ParrafoProsa,
    palabras: &[Palabra<'_>],
    out: &mut Vec<Diagnostico>,
) {
    let texto = &parrafo.texto;

    // 7a. Palabras sueltas mal unidas o vulgarismos inequívocos.
    const PALABRAS_ES: &[(&str, &str, &str)] = &[
        (
            "atraves",
            "a través",
            "Se escribe separado y con tilde: «a través».",
        ),
        (
            "através",
            "a través",
            "Se escribe en dos palabras: «a través».",
        ),
        (
            "osea",
            "o sea",
            "La locución explicativa se escribe en dos palabras: «o sea».",
        ),
        (
            "derrepente",
            "de repente",
            "Se escribe en dos palabras: «de repente».",
        ),
        (
            "sinembargo",
            "sin embargo",
            "Se escribe en dos palabras: «sin embargo».",
        ),
        (
            "amenudo",
            "a menudo",
            "Se escribe en dos palabras: «a menudo».",
        ),
        (
            "aveces",
            "a veces",
            "Se escribe en dos palabras: «a veces».",
        ),
        (
            "porsupuesto",
            "por supuesto",
            "Se escribe en dos palabras: «por supuesto».",
        ),
        (
            "deacuerdo",
            "de acuerdo",
            "Se escribe en dos palabras: «de acuerdo».",
        ),
        (
            "talvez",
            "tal vez",
            "Se recomienda escribirlo en dos palabras: «tal vez».",
        ),
        (
            "enserio",
            "en serio",
            "Se escribe en dos palabras: «en serio».",
        ),
        (
            "porfavor",
            "por favor",
            "Se escribe en dos palabras: «por favor».",
        ),
        (
            "asique",
            "así que",
            "Se escribe separado y con tilde: «así que».",
        ),
        (
            "noobstante",
            "no obstante",
            "Se escribe en dos palabras: «no obstante».",
        ),
        ("enfin", "en fin", "Se escribe en dos palabras: «en fin»."),
        (
            "apesar",
            "a pesar",
            "Se escribe en dos palabras: «a pesar».",
        ),
        (
            "sinduda",
            "sin duda",
            "Se escribe en dos palabras: «sin duda».",
        ),
        (
            "encambio",
            "en cambio",
            "Se escribe en dos palabras: «en cambio».",
        ),
        (
            "dehecho",
            "de hecho",
            "Se escribe en dos palabras: «de hecho».",
        ),
        (
            "porlotanto",
            "por lo tanto",
            "Se escribe separado: «por lo tanto».",
        ),
        ("envez", "en vez", "Se escribe en dos palabras: «en vez»."),
        (
            "apartir",
            "a partir",
            "Se escribe en dos palabras: «a partir».",
        ),
        (
            "haiga",
            "haya",
            "La forma correcta del verbo haber es «haya».",
        ),
        (
            "preveer",
            "prever",
            "El verbo correcto es «prever» (sin doble «e»).",
        ),
        ("preveo", "preveo", ""), // no tocar (válido)
    ];

    for p in palabras {
        for &(err, corr, msg) in PALABRAS_ES {
            if !msg.is_empty() && p.minuscula == err {
                emitir(
                    fuente,
                    parrafo,
                    p.rango.clone(),
                    TipoDiagnostico::Sintaxis,
                    Severidad::Aviso,
                    "locucion-espanol",
                    msg.into(),
                    vec![ajustar_mayuscula(p.texto, corr)],
                    out,
                );
                break;
            }
        }

        // 7b. Tilde en interrogativos/exclamativos justo después de `¿` o `¡`.
        let antes = &texto[..p.rango.start];
        if antes.ends_with('¿') || antes.ends_with('¡') {
            let sug_tilde = match p.minuscula.as_str() {
                "donde" => Some("dónde"),
                "cuando" => Some("cuándo"),
                "cual" => Some("cuál"),
                "cuales" => Some("cuáles"),
                "quien" => Some("quién"),
                "quienes" => Some("quiénes"),
                "cuanto" => Some("cuánto"),
                "cuanta" => Some("cuánta"),
                "cuantos" => Some("cuántos"),
                "cuantas" => Some("cuántas"),
                "como" => Some("cómo"),
                _ => None,
            };
            if let Some(corr) = sug_tilde {
                emitir(
                    fuente,
                    parrafo,
                    p.rango.clone(),
                    TipoDiagnostico::Sintaxis,
                    Severidad::Aviso,
                    "tilde-interrogativo",
                    format!(
                        "En preguntas o exclamaciones directas lleva tilde: «{}».",
                        ajustar_mayuscula(p.texto, corr)
                    ),
                    vec![ajustar_mayuscula(p.texto, corr)],
                    out,
                );
            }
        }
    }

    // 7c. Pares de palabras consecutivas.
    const SUSTANTIVOS_A_TONICA: &[&str] = &[
        "agua", "águila", "alma", "arma", "área", "aula", "hacha", "hada", "hambre", "arte",
        "asma", "alba", "ancla", "haba", "habla", "arpa", "aspa", "asta", "ala", "alga", "ánima",
        "arca", "ave",
    ];

    for par in palabras.windows(2) {
        let a = &par[0];
        let b = &par[1];
        let entre = &texto[a.rango.end..b.rango.start];
        if entre != " " {
            continue;
        }
        let rango_par = a.rango.start..b.rango.end;

        // Contracciones obligatorias `a el` → `al`, `de el` → `del` (salvo `El` con mayúscula).
        if b.texto == "el" {
            if a.minuscula == "a" {
                let corr = ajustar_mayuscula(a.texto, "al");
                emitir(
                    fuente,
                    parrafo,
                    rango_par.clone(),
                    TipoDiagnostico::Sintaxis,
                    Severidad::Aviso,
                    "contraccion-obligatoria",
                    format!("Contracción obligatoria en español: «{corr}»."),
                    vec![corr],
                    out,
                );
                continue;
            }
            if a.minuscula == "de" {
                let corr = ajustar_mayuscula(a.texto, "del");
                emitir(
                    fuente,
                    parrafo,
                    rango_par.clone(),
                    TipoDiagnostico::Sintaxis,
                    Severidad::Aviso,
                    "contraccion-obligatoria",
                    format!("Contracción obligatoria en español: «{corr}»."),
                    vec![corr],
                    out,
                );
                continue;
            }
        }

        // Eufonía: `y` → `e` ante sonido /i/ (excluyendo diptongos `hia-`/`hie-`/`hio-`/`hiu-`).
        if a.minuscula == "y" && necesita_e_eufonica(&b.minuscula) {
            let corr = ajustar_mayuscula(a.texto, "e");
            emitir(
                fuente,
                parrafo,
                a.rango.clone(),
                TipoDiagnostico::Sintaxis,
                Severidad::Aviso,
                "eufonia-conjuncion",
                format!("Ante «{}», la conjunción «y» cambia a «{corr}».", b.texto),
                vec![corr],
                out,
            );
        }

        // Eufonía: `o` → `u` ante `o-` / `ho-`.
        if a.minuscula == "o"
            && (b.minuscula.starts_with('o')
                || b.minuscula.starts_with('ó')
                || b.minuscula.starts_with("ho")
                || b.minuscula.starts_with("hó"))
        {
            let corr = ajustar_mayuscula(a.texto, "u");
            emitir(
                fuente,
                parrafo,
                a.rango.clone(),
                TipoDiagnostico::Sintaxis,
                Severidad::Aviso,
                "eufonia-conjuncion",
                format!("Ante «{}», la conjunción «o» cambia a «{corr}».", b.texto),
                vec![corr],
                out,
            );
        }

        // Artículo `la`/`una` ante sustantivo femenino con `a-`/`ha-` tónica.
        if (a.minuscula == "la" || a.minuscula == "una")
            && SUSTANTIVOS_A_TONICA.contains(&b.minuscula.as_str())
        {
            let art = if a.minuscula == "la" { "el" } else { "un" };
            let corr = format!("{} {}", ajustar_mayuscula(a.texto, art), b.texto);
            emitir(
                fuente,
                parrafo,
                rango_par.clone(),
                TipoDiagnostico::Sintaxis,
                Severidad::Aviso,
                "articulo-a-tonica",
                format!(
                    "Ante «{}» en singular se usa «{}» para evitar la cacofonía.",
                    b.texto, art
                ),
                vec![corr],
                out,
            );
        }

        // `¿Por que` → `¿Por qué`.
        if a.minuscula == "por" && b.minuscula == "que" && texto[..a.rango.start].ends_with('¿') {
            let corr = format!("{} qué", a.texto);
            emitir(
                fuente,
                parrafo,
                rango_par.clone(),
                TipoDiagnostico::Sintaxis,
                Severidad::Aviso,
                "tilde-interrogativo",
                "En pregunta directa se escribe «por qué» con tilde.".into(),
                vec![corr],
                out,
            );
        }

        // Pares fijos erróneos.
        let par_err = match (a.minuscula.as_str(), b.minuscula.as_str()) {
            ("haber", "si") => Some(("a ver si", "Se escribe «a ver si» (del verbo ver).")),
            ("más", "mejor") | ("mas", "mejor") => {
                Some(("mejor", "«Mejor» ya es comparativo: no lleva «más»."))
            }
            ("más", "peor") | ("mas", "peor") => {
                Some(("peor", "«Peor» ya es comparativo: no lleva «más»."))
            }
            ("contra", "más") | ("contra", "mas") => {
                Some(("cuanto más", "La expresión correcta es «cuanto más»."))
            }
            _ => None,
        };
        if let Some((corr, msg)) = par_err {
            emitir(
                fuente,
                parrafo,
                rango_par,
                TipoDiagnostico::Sintaxis,
                Severidad::Aviso,
                "locucion-espanol",
                msg.into(),
                vec![ajustar_mayuscula(a.texto, corr)],
                out,
            );
        }
    }

    // 7d. Tríos de palabras consecutivas.
    for trio in palabras.windows(3) {
        let (a, b, c) = (&trio[0], &trio[1], &trio[2]);
        if &texto[a.rango.end..b.rango.start] != " " || &texto[b.rango.end..c.rango.start] != " " {
            continue;
        }
        let rango = a.rango.start..c.rango.end;
        let err = match (
            a.minuscula.as_str(),
            b.minuscula.as_str(),
            c.minuscula.as_str(),
        ) {
            ("a", "cerca", "de") => Some(("acerca de", "«Acerca de» se escribe junto.")),
            ("debe", "a", "ver") => Some(("debe haber", "Aquí corresponde el verbo «haber».")),
            ("puede", "a", "ver") => Some(("puede haber", "Aquí corresponde el verbo «haber».")),
            ("sin", "a", "ver") => Some(("sin haber", "Aquí corresponde el verbo «haber».")),
            ("a", "grosso", "modo") => Some((
                "grosso modo",
                "La locución latina no lleva «a» delante: «grosso modo».",
            )),
            ("de", "motu", "proprio") => Some((
                "motu proprio",
                "La locución latina no lleva «de» delante: «motu proprio».",
            )),
            ("en", "relación", "a") => Some((
                "en relación con",
                "Se recomienda «en relación con» o «con relación a».",
            )),
            ("en", "base", "a") => Some((
                "con base en",
                "Se recomienda «con base en» o «basándose en».",
            )),
            _ => None,
        };
        if let Some((corr, msg)) = err {
            emitir(
                fuente,
                parrafo,
                rango,
                TipoDiagnostico::Sintaxis,
                Severidad::Aviso,
                "locucion-espanol",
                msg.into(),
                vec![ajustar_mayuscula(a.texto, corr)],
                out,
            );
        }
    }
}

fn necesita_e_eufonica(sig: &str) -> bool {
    if sig.starts_with('i') || sig.starts_with('í') {
        // Excluir diptongos iniciales poco frecuentes como `ion` / `iato`.
        return !sig.starts_with("ia") && !sig.starts_with("ie") && !sig.starts_with("io");
    }
    if sig.starts_with("hi") || sig.starts_with("hí") {
        return !sig.starts_with("hia")
            && !sig.starts_with("hie")
            && !sig.starts_with("hio")
            && !sig.starts_with("hiu");
    }
    false
}

/// 8. Reglas gramaticales de alta precisión para inglés.
fn reglas_gramatica_ingles(
    fuente: &str,
    parrafo: &ParrafoProsa,
    palabras: &[Palabra<'_>],
    parrafo_es_ingles: bool,
    out: &mut Vec<Diagnostico>,
) {
    let texto = &parrafo.texto;

    for p in palabras {
        let corr = match p.minuscula.as_str() {
            "alot" => Some(("a lot", "In English, «a lot» is written as two words.")),
            "atleast" => Some(("at least", "En inglés se escribe separado: «at least».")),
            "infact" => Some(("in fact", "En inglés se escribe separado: «in fact».")),
            _ => None,
        };
        if let Some((c, msg)) = corr {
            emitir(
                fuente,
                parrafo,
                p.rango.clone(),
                TipoDiagnostico::Sintaxis,
                Severidad::Aviso,
                "ingles-fusion",
                msg.into(),
                vec![ajustar_mayuscula(p.texto, c)],
                out,
            );
        }
    }

    for par in palabras.windows(2) {
        let (a, b) = (&par[0], &par[1]);
        if &texto[a.rango.end..b.rango.start] != " " {
            continue;
        }
        let rango = a.rango.start..b.rango.end;

        // `should of` / `could of` / `would of` / `must of` → `… have`.
        if b.minuscula == "of"
            && matches!(
                a.minuscula.as_str(),
                "should" | "could" | "would" | "must" | "might"
            )
        {
            let corr = format!("{} have", a.texto);
            emitir(
                fuente,
                parrafo,
                rango,
                TipoDiagnostico::Sintaxis,
                Severidad::Aviso,
                "ingles-modal-of",
                format!("En inglés se usa «{} have», no «of».", a.texto),
                vec![corr],
                out,
            );
            continue;
        }

        // `a` / `an` solo en párrafos que realmente parecen inglés (evita chocar con la
        // preposición española `a`).
        if parrafo_es_ingles && b.texto.chars().count() >= 2 && b.texto.is_ascii() {
            if a.minuscula == "a" && empieza_sonido_vocal_en(&b.minuscula) {
                let corr = ajustar_mayuscula(a.texto, "an");
                emitir(
                    fuente,
                    parrafo,
                    a.rango.clone(),
                    TipoDiagnostico::Sintaxis,
                    Severidad::Sugerencia,
                    "ingles-a-an",
                    format!("Ante «{}» en inglés suele usarse «{corr}».", b.texto),
                    vec![corr],
                    out,
                );
            } else if a.minuscula == "an"
                && !empieza_sonido_vocal_en(&b.minuscula)
                && !b.texto.chars().all(char::is_uppercase)
            {
                let corr = ajustar_mayuscula(a.texto, "a");
                emitir(
                    fuente,
                    parrafo,
                    a.rango.clone(),
                    TipoDiagnostico::Sintaxis,
                    Severidad::Sugerencia,
                    "ingles-a-an",
                    format!("Ante «{}» en inglés suele usarse «{corr}».", b.texto),
                    vec![corr],
                    out,
                );
            }
        }
    }
}

fn empieza_sonido_vocal_en(w: &str) -> bool {
    const H_MUDA: &[&str] = &[
        "hour",
        "hours",
        "hourly",
        "honest",
        "honestly",
        "honesty",
        "honor",
        "honour",
        "honorable",
        "honourable",
        "heir",
        "heirs",
        "heiress",
        "herb",
        "herbal",
    ];
    if H_MUDA.contains(&w) {
        return true;
    }
    const U_CONSONANTE: &[&str] = &[
        "uni", "use", "user", "users", "usual", "useful", "useless", "util", "utop", "uran",
        "euro", "euph", "eug", "one", "once",
    ];
    if U_CONSONANTE.iter().any(|p| w.starts_with(p)) {
        return false;
    }
    matches!(w.as_bytes().first(), Some(b'a' | b'e' | b'i' | b'o' | b'u'))
}

fn ajustar_mayuscula(original: &str, reemplazo: &str) -> String {
    if original.chars().next().is_some_and(char::is_uppercase) {
        let mut out = String::with_capacity(reemplazo.len());
        let mut chars = reemplazo.chars();
        if let Some(c) = chars.next() {
            for up in c.to_uppercase() {
                out.push(up);
            }
            out.push_str(chars.as_str());
        }
        out
    } else {
        reemplazo.to_owned()
    }
}
