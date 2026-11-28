//! Silabeo fonológico español, acento tónico, sinalefas y cómputo métrico de versos (020a).
//!
//! Sigue las reglas fonológicas del español (inspirado en los criterios de `silabeador` y
//! `rantanplan`), con cero dependencias externas y mapeo exacto de cada sílaba a su rango de bytes
//! en el verso original.

use std::ops::Range;

/// Clasificación acentual de una palabra.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Acento {
    Aguda,
    Grave,
    Esdrujula,
    Sobresdrujula,
}

impl Acento {
    /// Ajuste métrico por ley del acento final de verso (+1 aguda, 0 grave, -1 esdrújula).
    pub fn ajuste_final(self) -> i8 {
        match self {
            Self::Aguda => 1,
            Self::Grave => 0,
            Self::Esdrujula | Self::Sobresdrujula => -1,
        }
    }

    pub fn etiqueta(self) -> &'static str {
        match self {
            Self::Aguda => "aguda (+1)",
            Self::Grave => "grave",
            Self::Esdrujula => "esdrújula (−1)",
            Self::Sobresdrujula => "sobresdrújula (−1)",
        }
    }
}

/// Una sílaba dentro de una palabra con su núcleo vocálico y posición en el texto.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Silaba {
    /// Texto original de la sílaba (conserva mayúsculas y tildes).
    pub texto: String,
    /// Rango en bytes relativo al verso completo.
    pub rango: Range<usize>,
    /// Vocal nuclear dominante para rima asonante y cadenas multisilábicas (`'a'`, `'e'`, `'i'`, `'o'`, `'u'`).
    pub nucleo: char,
    /// Si esta sílaba lleva el acento tónico de su palabra.
    pub tonica: bool,
    /// Índice de la palabra dentro del verso (para detectar sinalefas entre palabras).
    pub palabra_idx: usize,
}

/// Una palabra silabeada dentro de un verso.
#[derive(Clone, Debug)]
pub struct PalabraSilabeada {
    pub texto: String,
    pub rango: Range<usize>,
    pub silabas: Vec<Silaba>,
    pub acento: Acento,
    /// Índice de la sílaba tónica dentro de `silabas`.
    pub tonica_idx: usize,
    /// `true` si es una palabra átona proclítica (`el`, `la`, `de`, `y`, `en`, `que`…).
    pub atona: bool,
}

/// Resultado métrico completo de un verso.
#[derive(Clone, Debug)]
pub struct MetricaVerso {
    pub palabras: Vec<PalabraSilabeada>,
    /// Todas las sílabas del verso en orden.
    pub silabas: Vec<Silaba>,
    /// Sílabas gramaticales (sin sinalefas ni ley del acento final).
    pub silabas_gramaticales: usize,
    /// Cantidad de sinalefas detectadas entre palabras.
    pub sinalefas: usize,
    /// Índices de las palabras tras las cuales ocurre una sinalefa (`palabra_idx` + `palabra_idx + 1`).
    pub posiciones_sinalefa: Vec<usize>,
    /// Ajuste por ley del acento final (+1, 0 o -1).
    pub ajuste_final: i8,
    /// Cómputo métrico final del verso.
    pub silabas_metricas: usize,
    /// Posiciones métricas (1-based) de los acentos rítmicos del verso.
    pub acentos_ritmicos: Vec<usize>,
    /// Acento de la última palabra del verso.
    pub acento_final: Option<Acento>,
    /// Representación legible con sinalefas marcadas (`‿`).
    pub texto_escandido: String,
}

/// Devuelve `true` si el carácter es vocal española (incluye tildes y diéresis).
pub fn es_vocal(c: char) -> bool {
    matches!(
        c.to_lowercase().next().unwrap_or(c),
        'a' | 'e' | 'i' | 'o' | 'u' | 'á' | 'é' | 'í' | 'ó' | 'ú' | 'ü'
    )
}

fn es_vocal_fuerte(c: char) -> bool {
    matches!(
        c.to_lowercase().next().unwrap_or(c),
        'a' | 'e' | 'o' | 'á' | 'é' | 'ó'
    )
}

fn es_vocal_debil_acentuada(c: char) -> bool {
    matches!(c.to_lowercase().next().unwrap_or(c), 'í' | 'ú')
}

fn tiene_tilde(c: char) -> bool {
    matches!(
        c.to_lowercase().next().unwrap_or(c),
        'á' | 'é' | 'í' | 'ó' | 'ú'
    )
}

pub fn vocal_base(c: char) -> char {
    match c.to_lowercase().next().unwrap_or(c) {
        'á' | 'à' | 'ä' | 'â' => 'a',
        'é' | 'è' | 'ë' | 'ê' => 'e',
        'í' | 'ì' | 'ï' | 'î' => 'i',
        'ó' | 'ò' | 'ö' | 'ô' => 'o',
        'ú' | 'ù' | 'ü' | 'û' => 'u',
        'y' => 'i',
        other => other,
    }
}

/// Determina si una `u` en la posición `idx` de `chars` es muda (`que`, `qui`, `gue`, `gui`).
fn es_u_muda(chars: &[char], idx: usize) -> bool {
    if idx == 0 || idx + 1 >= chars.len() {
        return false;
    }
    let cur = chars[idx].to_lowercase().next().unwrap_or(chars[idx]);
    if cur != 'u' {
        // `ü` nunca es muda.
        return false;
    }
    let prev = chars[idx - 1]
        .to_lowercase()
        .next()
        .unwrap_or(chars[idx - 1]);
    let next = chars[idx + 1]
        .to_lowercase()
        .next()
        .unwrap_or(chars[idx + 1]);
    matches!(prev, 'q' | 'g') && matches!(next, 'e' | 'i' | 'é' | 'í')
}

/// `true` si el par consonántico forma un ataque indivisible en español (`bl`, `br`, `cl`, …).
fn es_ataque_inseparable(c1: char, c2: char) -> bool {
    let a = c1.to_lowercase().next().unwrap_or(c1);
    let b = c2.to_lowercase().next().unwrap_or(c2);
    matches!(
        (a, b),
        ('c', 'h')
            | ('l', 'l')
            | ('r', 'r')
            | ('b', 'l')
            | ('b', 'r')
            | ('c', 'l')
            | ('c', 'r')
            | ('d', 'r')
            | ('f', 'l')
            | ('f', 'r')
            | ('g', 'l')
            | ('g', 'r')
            | ('p', 'l')
            | ('p', 'r')
            | ('t', 'r')
    )
}

/// `true` si dos vocales consecutivas forman hiato (se separan en sílabas distintas).
fn forman_hiato(v1: char, v2: char) -> bool {
    if es_vocal_fuerte(v1) && es_vocal_fuerte(v2) {
        return true;
    }
    if es_vocal_debil_acentuada(v1) || es_vocal_debil_acentuada(v2) {
        return true;
    }
    // Dos vocales iguales cerradas (`ii`, `uu`) también se separan.
    vocal_base(v1) == vocal_base(v2) && !es_vocal_fuerte(v1)
}

/// Silabea una sola palabra española y determina su sílaba tónica y acento.
pub fn silabear_palabra(palabra: &str, offset_base: usize, palabra_idx: usize) -> PalabraSilabeada {
    let chars: Vec<(usize, char)> = palabra.char_indices().collect();
    let solo_chars: Vec<char> = chars.iter().map(|&(_, c)| c).collect();
    let n = solo_chars.len();

    // Posiciones de núcleos vocálicos (cada vocal pronunciada; `y` aislada o al final tras
    // consonante/vocal actúa como vocal).
    let es_nuc = |i: usize| -> bool {
        let c = solo_chars[i];
        if es_vocal(c) {
            return !es_u_muda(&solo_chars, i);
        }
        let low = c.to_lowercase().next().unwrap_or(c);
        if low == 'y' {
            // `y` conjunción sola o al final de palabra/antes de consonante (`rey`, `hoy`, `muy`).
            return n == 1 || i + 1 == n || !es_vocal(solo_chars[i + 1]);
        }
        false
    };

    // Agrupar vocales en núcleos silábicos (juntando diptongos y triptongos, separando hiatos).
    // Cada grupo es `(inicio_char, fin_char_exclusivo)`.
    let mut nucleos: Vec<(usize, usize)> = Vec::new();
    let mut i = 0usize;
    while i < n {
        if !es_nuc(i) {
            i += 1;
            continue;
        }
        let ini = i;
        let mut fin = i + 1;
        while fin < n {
            // Permitir `h` intercalada transparente entre vocales solo si forman diptongo (`ahumado`).
            let next_v =
                if solo_chars[fin].eq_ignore_ascii_case(&'h') && fin + 1 < n && es_nuc(fin + 1) {
                    fin + 1
                } else if es_nuc(fin) {
                    fin
                } else {
                    break;
                };
            let prev_v = solo_chars[fin - 1];
            let cur_v = solo_chars[next_v];
            if forman_hiato(prev_v, cur_v) {
                break;
            }
            // Máximo 3 vocales (triptongo).
            if next_v - ini >= 3 {
                break;
            }
            fin = next_v + 1;
        }
        nucleos.push((ini, fin));
        i = fin;
    }

    if nucleos.is_empty() {
        let s = Silaba {
            texto: palabra.to_owned(),
            rango: offset_base..offset_base + palabra.len(),
            nucleo: 'a',
            tonica: false,
            palabra_idx,
        };
        return PalabraSilabeada {
            texto: palabra.to_owned(),
            rango: offset_base..offset_base + palabra.len(),
            silabas: vec![s],
            acento: Acento::Aguda,
            tonica_idx: 0,
            atona: true,
        };
    }

    // Calcular cortes entre núcleos sucesivos según las reglas consonánticas del español.
    let mut cortes: Vec<usize> = Vec::with_capacity(nucleos.len() + 1);
    cortes.push(0);
    for par in nucleos.windows(2) {
        let prev_fin = par[0].1;
        let sig_ini = par[1].0;
        let cons = sig_ini.saturating_sub(prev_fin);
        let corte = match cons {
            0 => sig_ini,
            1 => prev_fin, // V-CV
            2 => {
                let c1 = solo_chars[prev_fin];
                let c2 = solo_chars[prev_fin + 1];
                if es_ataque_inseparable(c1, c2) {
                    prev_fin // V-CCV (`a-brir`, `ca-lle`, `pe-rro`)
                } else {
                    prev_fin + 1 // VC-CV (`can-tar`, `al-ma`)
                }
            }
            3 => {
                let c2 = solo_chars[prev_fin + 1];
                let c3 = solo_chars[prev_fin + 2];
                if es_ataque_inseparable(c2, c3) {
                    prev_fin + 1 // VC-CCV (`en-trar`, `es-tre-lla`)
                } else {
                    prev_fin + 2 // VCC-CV (`ins-tan-te`, `trans-por-te`)
                }
            }
            _ => {
                // 4 consonantes: VCC-CCV (`ins-truir`, `abs-trac-to`).
                prev_fin + 2
            }
        };
        cortes.push(corte);
    }
    cortes.push(n);

    // Determinar la sílaba tónica.
    let num_sil = nucleos.len();
    let mut tonica_idx = None;
    for (idx, &(ini_c, fin_c)) in nucleos.iter().enumerate() {
        if solo_chars[ini_c..fin_c].iter().any(|&c| tiene_tilde(c)) {
            tonica_idx = Some(idx);
            break;
        }
    }
    let lower = palabra.to_lowercase();
    let tonica_idx = tonica_idx.unwrap_or_else(|| {
        if num_sil == 1 {
            0
        } else if lower.ends_with("mente") && num_sil >= 3 {
            // Adverbios en `-mente`: acento secundario en la raíz y primario al final (`-men-te`).
            num_sil - 2
        } else {
            let ultima = lower.chars().last().unwrap_or(' ');
            if matches!(ultima, 'a' | 'e' | 'i' | 'o' | 'u' | 'n' | 's') {
                num_sil - 2 // grave / llana
            } else {
                num_sil - 1 // aguda (`amor`, `verdad`, `papel`, `reloj`, `estoy`)
            }
        }
    });

    let desde_final = num_sil.saturating_sub(1).saturating_sub(tonica_idx);
    let acento = match desde_final {
        0 => Acento::Aguda,
        1 => Acento::Grave,
        2 => Acento::Esdrujula,
        _ => Acento::Sobresdrujula,
    };

    let mut silabas = Vec::with_capacity(num_sil);
    for idx in 0..num_sil {
        let c_ini = cortes[idx];
        let c_fin = cortes[idx + 1];
        let b_ini = chars[c_ini].0;
        let b_fin = if c_fin < n {
            chars[c_fin].0
        } else {
            palabra.len()
        };
        let texto_sil = &palabra[b_ini..b_fin];
        let (n_ini, n_fin) = nucleos[idx];
        let nucleo = extraer_vocal_nuclear(&solo_chars[n_ini..n_fin]);
        silabas.push(Silaba {
            texto: texto_sil.to_owned(),
            rango: (offset_base + b_ini)..(offset_base + b_fin),
            nucleo,
            tonica: idx == tonica_idx,
            palabra_idx,
        });
    }

    let atona = es_palabra_atona(&lower);
    PalabraSilabeada {
        texto: palabra.to_owned(),
        rango: offset_base..offset_base + palabra.len(),
        silabas,
        acento,
        tonica_idx,
        atona,
    }
}

/// Vocal nuclear dominante de una sílaba: si hay vocal fuerte (`a`, `e`, `o`) o con tilde, domina;
/// si solo hay cerradas (`iu`, `ui`), domina la segunda (o la única).
fn extraer_vocal_nuclear(slice: &[char]) -> char {
    if let Some(&c) = slice.iter().find(|&&c| tiene_tilde(c)) {
        return vocal_base(c);
    }
    if let Some(&c) = slice.iter().find(|&&c| es_vocal_fuerte(c)) {
        return vocal_base(c);
    }
    // Diptongo de cerradas (`iu`, `ui`): la segunda suele llevar el núcleo (`ciudad`→`u`, `ruido`→`i`).
    slice
        .iter()
        .rev()
        .find(|&&c| es_vocal(c) || c.eq_ignore_ascii_case(&'y'))
        .map(|&c| vocal_base(c))
        .unwrap_or('a')
}

/// Palabras proclíticas/átonas habituales en español (no llevan acento rítmico principal salvo
/// al final del verso).
fn es_palabra_atona(lower: &str) -> bool {
    matches!(
        lower,
        "el" | "la"
            | "los"
            | "las"
            | "un"
            | "una"
            | "unos"
            | "unas"
            | "de"
            | "del"
            | "al"
            | "a"
            | "en"
            | "con"
            | "por"
            | "para"
            | "sin"
            | "sobre"
            | "entre"
            | "hasta"
            | "desde"
            | "hacia"
            | "y"
            | "e"
            | "o"
            | "u"
            | "ni"
            | "que"
            | "si"
            | "me"
            | "te"
            | "se"
            | "nos"
            | "os"
            | "le"
            | "les"
            | "lo"
            | "mi"
            | "mis"
            | "tu"
            | "tus"
            | "su"
            | "sus"
            | "como"
            | "pero"
            | "mas"
            | "cuando"
            | "donde"
            | "aunque"
            | "porque"
    )
}

/// Analiza la métrica completa de un verso: palabras, sílabas, sinalefas, ley final y acentos.
pub fn analizar_verso(linea: &str) -> MetricaVerso {
    let mut palabras = Vec::new();
    let mut inicio: Option<usize> = None;

    for (idx, ch) in linea.char_indices() {
        if ch.is_alphabetic() {
            if inicio.is_none() {
                inicio = Some(idx);
            }
        } else if let Some(ini) = inicio.take() {
            let p_idx = palabras.len();
            palabras.push(silabear_palabra(&linea[ini..idx], ini, p_idx));
        }
    }
    if let Some(ini) = inicio {
        let p_idx = palabras.len();
        palabras.push(silabear_palabra(&linea[ini..], ini, p_idx));
    }

    if palabras.is_empty() {
        return MetricaVerso {
            palabras,
            silabas: Vec::new(),
            silabas_gramaticales: 0,
            sinalefas: 0,
            posiciones_sinalefa: Vec::new(),
            ajuste_final: 0,
            silabas_metricas: 0,
            acentos_ritmicos: Vec::new(),
            acento_final: None,
            texto_escandido: String::new(),
        };
    }

    // Detectar sinalefas entre palabras consecutivas.
    let mut posiciones_sinalefa = Vec::new();
    for idx in 0..palabras.len().saturating_sub(1) {
        let p1 = &palabras[idx];
        let p2 = &palabras[idx + 1];
        let entre = &linea[p1.rango.end..p2.rango.start];
        // Una pausa fuerte (coma, punto y coma, dos puntos, punto, guion largo) suele bloquear la sinalefa.
        let hay_pausa_fuerte = entre
            .chars()
            .any(|c| matches!(c, '.' | ';' | ':' | '!' | '?' | '—' | '–'));
        if hay_pausa_fuerte {
            continue;
        }
        if termina_en_sonido_vocal(&p1.texto) && empieza_en_sonido_vocal(&p2.texto) {
            posiciones_sinalefa.push(idx);
        }
    }

    let mut silabas = Vec::new();
    let mut acentos_ritmicos = Vec::new();
    let mut pos_metrica = 0usize;
    for (p_idx, p) in palabras.iter().enumerate() {
        let es_ultima_palabra = p_idx + 1 == palabras.len();
        let hay_sinalefa_antes = p_idx > 0 && posiciones_sinalefa.contains(&(p_idx - 1));
        for (s_idx, s) in p.silabas.iter().enumerate() {
            if !(s_idx == 0 && hay_sinalefa_antes) {
                pos_metrica += 1;
            }
            if s.tonica
                && (!p.atona || es_ultima_palabra)
                && !acentos_ritmicos.contains(&pos_metrica)
            {
                acentos_ritmicos.push(pos_metrica);
            }
            silabas.push(s.clone());
        }
    }

    let silabas_gramaticales = silabas.len();
    let sinalefas = posiciones_sinalefa.len();
    let acento_final = palabras.last().map(|p| p.acento);
    let ajuste_final = acento_final.map_or(0, Acento::ajuste_final);
    let base = silabas_gramaticales.saturating_sub(sinalefas) as isize + ajuste_final as isize;
    let silabas_metricas = base.max(0) as usize;

    // Armar texto escandido con marcas `‿` en las sinalefas.
    let mut texto_escandido = String::with_capacity(linea.len() + sinalefas * 3);
    for (p_idx, p) in palabras.iter().enumerate() {
        if p_idx > 0 {
            if posiciones_sinalefa.contains(&(p_idx - 1)) {
                texto_escandido.push('‿');
            } else {
                texto_escandido.push(' ');
            }
        }
        texto_escandido.push_str(&p.texto);
    }

    MetricaVerso {
        palabras,
        silabas,
        silabas_gramaticales,
        sinalefas,
        posiciones_sinalefa,
        ajuste_final,
        silabas_metricas,
        acentos_ritmicos,
        acento_final,
        texto_escandido,
    }
}

fn termina_en_sonido_vocal(palabra: &str) -> bool {
    let Some(ultima) = palabra.chars().last() else {
        return false;
    };
    es_vocal(ultima) || ultima.eq_ignore_ascii_case(&'y')
}

fn empieza_en_sonido_vocal(palabra: &str) -> bool {
    let mut chars = palabra.chars();
    let Some(c0) = chars.next() else {
        return false;
    };
    if es_vocal(c0) {
        return true;
    }
    if c0.eq_ignore_ascii_case(&'h') {
        // Excluir `hie-`, `hue-` donde la h puede sonar consonantizada, aunque en métrica
        // clásica suele hacer sinalefa igual salvo `hue-` inicial.
        if let Some(c1) = chars.next() {
            return es_vocal(c1);
        }
    }
    false
}

/// Nombre tradicional del verso según sus sílabas métricas.
pub fn nombre_metro(silabas: usize) -> &'static str {
    match silabas {
        0 => "vacío",
        1 => "monosílabo",
        2 => "bisílabo",
        3 => "trisílabo",
        4 => "tetrasílabo",
        5 => "pentasílabo",
        6 => "hexasílabo",
        7 => "heptasílabo",
        8 => "octosílabo",
        9 => "eneasílabo",
        10 => "decasílabo",
        11 => "endecasílabo",
        12 => "dodecasílabo",
        13 => "tridecasílabo",
        14 => "alejandrino",
        15 => "pentadecasílabo",
        16 => "octonario",
        _ => "verso largo",
    }
}

/// Subtipo rítmico clásico de un endecasílabo según sus acentos.
pub fn ritmo_endecasilabo(acentos: &[usize]) -> Option<&'static str> {
    let tiene = |n: usize| acentos.contains(&n);
    if tiene(6) {
        if tiene(2) {
            Some("heroico (2-6-10)")
        } else if tiene(3) {
            Some("melódico (3-6-10)")
        } else if tiene(1) {
            Some("enfático (1-6-10)")
        } else {
            Some("común (6-10)")
        }
    } else if tiene(4) && tiene(8) {
        Some("sáfico (4-8-10)")
    } else {
        None
    }
}
