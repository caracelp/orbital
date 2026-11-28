//! Detección de estrofas, formas poéticas clásicas españolas (inspirado en `rantanplan`,
//! Apache-2.0) y estructura de secciones / patrones de 4 barras / balance de flow para rap (020a).

use crate::rimas::TipoRima;
use crate::silabas::nombre_metro;

/// Datos resumidos de un verso dentro de una estrofa para clasificar su forma.
pub struct DatosVersoForma<'a> {
    pub silabas: usize,
    pub letra: &'a str,
    pub tipo_rima: TipoRima,
}

/// Clasifica una estrofa individual según su cantidad de versos, sílabas y esquema de rima.
pub fn clasificar_estrofa(versos: &[DatosVersoForma<'_>]) -> String {
    let n = versos.len();
    if n == 0 {
        return "Vacía".into();
    }
    let sils: Vec<usize> = versos.iter().map(|v| v.silabas).collect();
    let esquema_norm = normalizar_esquema(versos);
    let todo_mayor = sils.iter().all(|&s| s >= 9);
    let todo_menor = sils.iter().all(|&s| (2..=8).contains(&s));
    let es_cons = versos
        .iter()
        .filter(|v| v.letra != "-")
        .all(|v| v.tipo_rima == TipoRima::Consonante);

    match n {
        2 => {
            if esquema_norm == "aa" {
                return "Pareado".into();
            }
        }
        3 => {
            if sils == [5, 7, 5] {
                return "Haiku (5-7-5)".into();
            }
            if matches!(esquema_norm.as_str(), "aba" | "aaa") && todo_mayor {
                return "Terceto".into();
            }
            if matches!(esquema_norm.as_str(), "aba" | "aaa" | "-a-") && todo_menor {
                return "Tercetillo / Soleá".into();
            }
        }
        4 => {
            if sils == [7, 5, 7, 5] && esquema_norm == "-a-a" {
                return "Seguidilla".into();
            }
            if esquema_norm == "abba" {
                return if todo_mayor {
                    "Cuarteto".into()
                } else {
                    "Redondilla".into()
                };
            }
            if esquema_norm == "abab" {
                return if todo_mayor {
                    "Serventesio".into()
                } else {
                    "Cuarteta".into()
                };
            }
            if esquema_norm == "-a-a" && todo_menor {
                return "Copla".into();
            }
            if esquema_norm == "aaaa" && sils.iter().all(|&s| s == 14) {
                return "Cuaderna vía".into();
            }
        }
        5 => {
            if sils == [5, 7, 5, 7, 7] {
                return "Tanka (5-7-5-7-7)".into();
            }
            if sils == [7, 11, 7, 7, 11] && esquema_norm == "ababb" {
                return "Lira".into();
            }
            if es_cons && !esquema_norm.contains('-') {
                return if todo_mayor {
                    "Quinteto".into()
                } else {
                    "Quintilla".into()
                };
            }
        }
        6 => {
            if sils == [8, 8, 4, 8, 8, 4] && esquema_norm == "abcabc" {
                return "Copla de pie quebrado (manriqueña)".into();
            }
            if es_cons && !esquema_norm.contains('-') {
                return if todo_mayor {
                    "Sexteto".into()
                } else {
                    "Sextilla".into()
                };
            }
        }
        8 => {
            if esquema_norm == "abababcc" && todo_mayor {
                return "Octava real".into();
            }
            if sils.iter().all(|&s| s == 8) && es_patron_romance(versos) {
                return "Romance".into();
            }
            if todo_menor && !esquema_norm.contains('-') {
                return "Octavilla".into();
            }
        }
        10 => {
            if esquema_norm == "abbaaccddc" && todo_menor {
                return "Décima espinela".into();
            }
        }
        _ => {
            if n >= 6 && sils.iter().all(|&s| (7..=9).contains(&s)) && es_patron_romance(versos) {
                return "Romance".into();
            }
            if n >= 6 && sils.iter().all(|&s| s == 7 || s == 11) {
                return "Silva".into();
            }
        }
    }

    let dom = metro_predominante(&sils);
    if dom > 0 {
        format!("Estrofa de {n} versos ({})", nombre_metro(dom))
    } else {
        format!("Estrofa de {n} versos")
    }
}

/// Clasifica el poema completo combinando sus estrofas.
pub fn clasificar_poema(estrofas: &[Vec<DatosVersoForma<'_>>]) -> String {
    let total_versos: usize = estrofas.iter().map(Vec::len).sum();
    if total_versos == 0 {
        return "Sin versos".into();
    }
    let todos: Vec<&DatosVersoForma<'_>> = estrofas.iter().flat_map(|e| e.iter()).collect();
    let sils: Vec<usize> = todos.iter().map(|v| v.silabas).collect();

    // Soneto: 14 versos (4+4+3+3 o un bloque de 14) de arte mayor (endecasílabos o alejandrinos).
    let tamanos: Vec<usize> = estrofas.iter().map(Vec::len).collect();
    if total_versos == 14 && (tamanos == [4, 4, 3, 3] || tamanos == [14]) {
        let ende = sils.iter().filter(|&&s| (10..=12).contains(&s)).count() >= 11;
        let alej = sils.iter().filter(|&&s| (13..=15).contains(&s)).count() >= 11;
        if ende {
            return "Soneto endecasílabo".into();
        }
        if alej {
            return "Soneto alejandrino".into();
        }
        if sils.iter().all(|&s| s >= 9) {
            return "Soneto".into();
        }
    }

    if total_versos == 3 && sils == [5, 7, 5] {
        return "Haiku (5-7-5)".into();
    }
    if total_versos == 5 && sils == [5, 7, 5, 7, 7] {
        return "Tanka (5-7-5-7-7)".into();
    }
    if estrofas.len() == 1 {
        return clasificar_estrofa(&estrofas[0]);
    }

    // Romance extendido (varias estrofas octosílabas con rima en pares).
    let octos = sils.iter().filter(|&&s| (7..=9).contains(&s)).count();
    if total_versos >= 6
        && octos * 10 >= total_versos * 8
        && todos
            .iter()
            .enumerate()
            .filter(|(i, _)| i % 2 == 1)
            .all(|(_, v)| v.letra != "-")
    {
        return "Romance".into();
    }

    // Comprobar si hay metro regular o verso libre.
    let dom = metro_predominante(&sils);
    let cercanos = sils.iter().filter(|&&s| s.abs_diff(dom) <= 1).count();
    let con_rima = todos.iter().filter(|v| v.letra != "-").count();
    if cercanos * 10 >= total_versos * 7 {
        if con_rima * 10 >= total_versos * 5 {
            format!("Poema {} rimado", nombre_metro(dom))
        } else {
            format!("Verso blanco ({})", nombre_metro(dom))
        }
    } else if con_rima * 10 >= total_versos * 5 {
        "Poema polimétrico rimado".into()
    } else {
        "Verso libre".into()
    }
}

/// Normaliza letras de rima dentro de una estrofa a `a`, `b`, `c`, `-` desde el inicio de la estrofa.
fn normalizar_esquema(versos: &[DatosVersoForma<'_>]) -> String {
    let mut mapa: Vec<(&str, char)> = Vec::new();
    let mut out = String::with_capacity(versos.len());
    for v in versos {
        if v.letra == "-" {
            out.push('-');
            continue;
        }
        let low = v.letra;
        if let Some(&(_, ch)) = mapa.iter().find(|&&(k, _)| k.eq_ignore_ascii_case(low)) {
            out.push(ch);
        } else {
            let ch = (b'a' + (mapa.len() % 26) as u8) as char;
            mapa.push((low, ch));
            out.push(ch);
        }
    }
    out
}

fn es_patron_romance(versos: &[DatosVersoForma<'_>]) -> bool {
    let pares_riman = versos
        .iter()
        .enumerate()
        .filter(|(i, _)| i % 2 == 1)
        .all(|(_, v)| v.letra != "-");
    let impares_sueltos = versos
        .iter()
        .enumerate()
        .filter(|(i, _)| i % 2 == 0)
        .filter(|(_, v)| v.letra == "-")
        .count();
    pares_riman && impares_sueltos * 2 >= versos.len() / 2
}

/// Metro más frecuente en una lista de conteos silábicos.
pub fn metro_predominante(sils: &[usize]) -> usize {
    let mut counts: std::collections::HashMap<usize, usize> = std::collections::HashMap::new();
    for &s in sils {
        if s > 0 {
            *counts.entry(s).or_insert(0) += 1;
        }
    }
    counts
        .into_iter()
        .max_by(|a, b| a.1.cmp(&b.1).then_with(|| a.0.cmp(&b.0)))
        .map_or(0, |(s, _)| s)
}

/// Detecta una cabecera de sección de letra/rap (`[Intro]`, `[Verso 1]`, `[Estribillo]`, …).
pub fn detectar_cabecera_seccion(linea: &str) -> Option<String> {
    let t = linea.trim();
    if let Some(inner) = t.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
        let limpio = inner.trim();
        if !limpio.is_empty() && limpio.len() <= 40 && !limpio.contains('[') {
            return Some(limpio.to_owned());
        }
    }
    None
}

/// Estado de balance de flow de una barra de rap respecto de la mediana de su sección/estrofa.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BalanceFlow {
    Equilibrada,
    Corta,
    Larga,
}

impl BalanceFlow {
    pub fn aviso(self) -> Option<&'static str> {
        match self {
            Self::Equilibrada => None,
            Self::Corta => Some("barra corta respecto al flow"),
            Self::Larga => Some("barra larga: podría apretar el flow"),
        }
    }
}

/// Evalúa el balance de sílabas de cada barra dentro de una estrofa de rap.
pub fn evaluar_balance_flow(silabas_por_barra: &[usize]) -> Vec<BalanceFlow> {
    if silabas_por_barra.len() < 3 {
        return vec![BalanceFlow::Equilibrada; silabas_por_barra.len()];
    }
    let mut ordenadas: Vec<usize> = silabas_por_barra
        .iter()
        .copied()
        .filter(|&s| s > 0)
        .collect();
    if ordenadas.is_empty() {
        return vec![BalanceFlow::Equilibrada; silabas_por_barra.len()];
    }
    ordenadas.sort_unstable();
    let mediana = ordenadas[ordenadas.len() / 2];
    let margen = (mediana / 3).max(3);
    silabas_por_barra
        .iter()
        .map(|&s| {
            if s == 0 {
                BalanceFlow::Equilibrada
            } else if s + margen < mediana {
                BalanceFlow::Corta
            } else if s > mediana + margen {
                BalanceFlow::Larga
            } else {
                BalanceFlow::Equilibrada
            }
        })
        .collect()
}
