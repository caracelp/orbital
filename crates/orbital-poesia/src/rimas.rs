//! Motor dual de rimas en español (020a):
//! 1. **Rima final clásica** (consonante y asonante, arte mayor `A/B` y arte menor `a/b`, con
//!    normalización fonética y soporte configurable de seseo/yeísmo rioplatense).
//! 2. **Rimas multisilábicas e internas** (cadenas vocálicas de 2, 3, 4+ sílabas incluso entre
//!    varias palabras, estilo rap en español, más rimas internas tónicas consonantes).

use std::collections::{HashMap, HashSet};
use std::ops::Range;

use crate::silabas::{MetricaVerso, PalabraSilabeada, Silaba, es_vocal, vocal_base};

/// Cantidad máxima de colores distintos para familias de rima.
pub const MAX_COLORES_RIMA: usize = 8;

/// Tipo de rima final detectada entre versos.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TipoRima {
    Consonante,
    Asonante,
    Libre,
}

impl TipoRima {
    pub fn etiqueta(self) -> &'static str {
        match self {
            Self::Consonante => "consonante",
            Self::Asonante => "asonante",
            Self::Libre => "suelto",
        }
    }
}

/// Un tramo coloreado dentro de un verso (rima multisilábica, interna o final).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RimaTramo {
    /// Rango en bytes relativo a la línea del verso.
    pub rango: Range<usize>,
    /// Índice de color de familia (`0..MAX_COLORES_RIMA`).
    pub familia: usize,
    /// Cantidad de sílabas de la cadena (1 = rima simple/interna, ≥2 = multisilábica).
    pub longitud_silabas: usize,
    /// `true` si ocurre antes del final del verso.
    pub es_interna: bool,
    /// Patrón vocálico (p. ej. `a-i-o-e-o`).
    pub patron: String,
}

/// Clave fonética de terminación de una palabra desde su última vocal tónica.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClaveRima {
    /// Terminación fonética normalizada desde la vocal tónica (`-ón`, `-ento`, `-asa`).
    pub consonante: String,
    /// Esqueleto vocálico desde la vocal tónica (`o`, `e-o`, `a-a`).
    pub asonante: String,
}

/// Extrae la clave consonante y asonante de una palabra silabeada.
pub fn clave_rima_palabra(p: &PalabraSilabeada, seseo_yeismo: bool) -> ClaveRima {
    let mut desde_tonica = String::new();
    let mut vocales = Vec::new();
    for (idx, s) in p.silabas.iter().enumerate() {
        if idx < p.tonica_idx {
            continue;
        }
        vocales.push(s.nucleo);
        if idx == p.tonica_idx {
            // Tomar desde la primera vocal de la sílaba tónica en adelante.
            if let Some(pos_v) = s
                .texto
                .char_indices()
                .find(|&(_, c)| es_vocal(c))
                .map(|(i, _)| i)
            {
                desde_tonica.push_str(&s.texto[pos_v..]);
            } else {
                desde_tonica.push_str(&s.texto);
            }
        } else {
            desde_tonica.push_str(&s.texto);
        }
    }
    let consonante = normalizar_fonetica(&desde_tonica, seseo_yeismo);
    // En métrica clásica, en palabras esdrújulas la vocal postónica media no cuenta en la asonancia
    // (solo tónica + final), p. ej. `música` → `u-a`.
    let asonante = if vocales.len() >= 3 {
        format!("{}-{}", vocales[0], vocales[vocales.len() - 1])
    } else {
        vocales
            .iter()
            .map(|c| c.to_string())
            .collect::<Vec<_>>()
            .join("-")
    };
    ClaveRima {
        consonante,
        asonante,
    }
}

/// Normaliza grafemas españoles a una representación fonética para rima real.
pub fn normalizar_fonetica(texto: &str, seseo_yeismo: bool) -> String {
    let chars: Vec<char> = texto.to_lowercase().chars().collect();
    let mut out = String::with_capacity(texto.len());
    let n = chars.len();
    let mut i = 0usize;
    while i < n {
        let c = chars[i];
        let next = chars.get(i + 1).copied();
        // `h` muda (salvo `ch`).
        if c == 'c' && next == Some('h') {
            out.push('č');
            i += 2;
            continue;
        }
        if c == 'h' {
            i += 1;
            continue;
        }
        // `qu` + e/i → `k`.
        if c == 'q' && next == Some('u') {
            out.push('k');
            i += 2;
            continue;
        }
        // `gu` + e/i → `g`.
        if c == 'g'
            && next == Some('u')
            && chars
                .get(i + 2)
                .is_some_and(|&nc| matches!(nc, 'e' | 'i' | 'é' | 'í'))
        {
            out.push('g');
            i += 2;
            continue;
        }
        // `ll` → `y` con yeísmo, o `λ` sin yeísmo.
        if c == 'l' && next == Some('l') {
            out.push(if seseo_yeismo { 'y' } else { 'λ' });
            i += 2;
            continue;
        }
        // `rr` → `R`.
        if c == 'r' && next == Some('r') {
            out.push('R');
            i += 2;
            continue;
        }
        // `v` ↔ `b`.
        if c == 'v' {
            out.push('b');
            i += 1;
            continue;
        }
        // `g` ante e/i → `j`.
        if c == 'g' && next.is_some_and(|nc| matches!(nc, 'e' | 'i' | 'é' | 'í')) {
            out.push('j');
            i += 1;
            continue;
        }
        // `c` ante e/i → `s` (seseo) o `θ` (distinción); ante otra letra → `k`.
        if c == 'c' {
            if next.is_some_and(|nc| matches!(nc, 'e' | 'i' | 'é' | 'í')) {
                out.push(if seseo_yeismo { 's' } else { 'θ' });
            } else {
                out.push('k');
            }
            i += 1;
            continue;
        }
        // `z` → `s` (seseo) o `θ`.
        if c == 'z' {
            out.push(if seseo_yeismo { 's' } else { 'θ' });
            i += 1;
            continue;
        }
        // `y` vocálica al final (`rey`, `hoy`) → `i`.
        if c == 'y' && i + 1 == n {
            out.push('i');
            i += 1;
            continue;
        }
        if es_vocal(c) {
            out.push(vocal_base(c));
        } else if c.is_alphabetic() {
            out.push(c);
        }
        i += 1;
    }
    out
}

/// Resultado del esquema de rima final para una lista de versos no vacíos.
#[derive(Clone, Debug)]
pub struct EsquemaRimaFinal {
    /// Letra por verso (`"A"`, `"b"`, `"-"`).
    pub letras: Vec<String>,
    /// Tipo de rima por verso.
    pub tipos: Vec<TipoRima>,
    /// Color de familia por verso (`None` si es verso suelto).
    pub colores: Vec<Option<usize>>,
    /// Tipo predominante del poema (`Consonante`, `Asonante` o `Libre`).
    pub predominante: TipoRima,
}

/// Calcula el esquema de rima final de todos los versos del poema/letra.
pub fn esquema_rima_final(versos: &[&MetricaVerso], seseo_yeismo: bool) -> EsquemaRimaFinal {
    let claves: Vec<Option<ClaveRima>> = versos
        .iter()
        .map(|v| {
            v.palabras
                .last()
                .map(|p| clave_rima_palabra(p, seseo_yeismo))
        })
        .collect();

    let mut conteo_cons: HashMap<&str, usize> = HashMap::new();
    let mut conteo_ason: HashMap<&str, usize> = HashMap::new();
    for c in claves.iter().flatten() {
        *conteo_cons.entry(c.consonante.as_str()).or_insert(0) += 1;
        *conteo_ason.entry(c.asonante.as_str()).or_insert(0) += 1;
    }

    let mut letras = Vec::with_capacity(versos.len());
    let mut tipos = Vec::with_capacity(versos.len());
    let mut colores = Vec::with_capacity(versos.len());
    let mut mapa_letra: HashMap<String, usize> = HashMap::new();
    let mut familia_por_asonante: HashMap<String, usize> = HashMap::new();
    let mut n_cons = 0usize;
    let mut n_ason = 0usize;

    for (idx, clave_opt) in claves.iter().enumerate() {
        let Some(clave) = clave_opt else {
            letras.push("-".into());
            tipos.push(TipoRima::Libre);
            colores.push(None);
            continue;
        };
        let es_cons = conteo_cons
            .get(clave.consonante.as_str())
            .copied()
            .unwrap_or(0)
            >= 2;
        let es_ason = !es_cons
            && conteo_ason
                .get(clave.asonante.as_str())
                .copied()
                .unwrap_or(0)
                >= 2;
        let (tipo, fam_id) = if es_cons {
            n_cons += 1;
            let llave = format!("C:{}", clave.consonante);
            let next_id = mapa_letra.len();
            let id = *mapa_letra.entry(llave).or_insert(next_id);
            familia_por_asonante
                .entry(clave.asonante.clone())
                .or_insert(id);
            (TipoRima::Consonante, id)
        } else if es_ason {
            n_ason += 1;
            // Si ya existe una familia consonante con las mismas vocales (p. ej. `gesto`/`enhiesto`),
            // compartir su letra en lugar de crear una letra huérfana.
            let id = if let Some(&existente) = familia_por_asonante.get(&clave.asonante) {
                existente
            } else {
                let llave = format!("A:{}", clave.asonante);
                let next_id = mapa_letra.len();
                let nuevo = *mapa_letra.entry(llave).or_insert(next_id);
                familia_por_asonante
                    .entry(clave.asonante.clone())
                    .or_insert(nuevo);
                nuevo
            };
            (TipoRima::Asonante, id)
        } else {
            letras.push("-".into());
            tipos.push(TipoRima::Libre);
            colores.push(None);
            continue;
        };

        let base_char = (b'a' + (fam_id % 26) as u8) as char;
        let arte_mayor = versos[idx].silabas_metricas >= 9;
        let letra = if arte_mayor {
            base_char.to_ascii_uppercase().to_string()
        } else {
            base_char.to_string()
        };
        letras.push(letra);
        tipos.push(tipo);
        colores.push(Some(fam_id % MAX_COLORES_RIMA));
    }

    let predominante = if n_cons >= n_ason && n_cons > 0 {
        TipoRima::Consonante
    } else if n_ason > 0 {
        TipoRima::Asonante
    } else {
        TipoRima::Libre
    };

    EsquemaRimaFinal {
        letras,
        tipos,
        colores,
        predominante,
    }
}

/// Representación interna de una ocurrencia de cadena silábica en un verso.
#[derive(Clone, Debug)]
struct OcurrenciaCadena {
    verso_idx: usize,
    sil_ini: usize,
    sil_fin: usize,
    rango_linea: Range<usize>,
    patron: String,
    es_interna: bool,
}

/// Detecta cadenas **multisilábicas** (2..=5 sílabas, incluso cruzando palabras) y **rimas
/// internas/finales** sobre todos los versos de un bloque ` ```letra ` o ` ```poema `.
///
/// Devuelve, por cada verso, los tramos no solapados listos para colorear en Código y Lectura,
/// junto con la longitud máxima de multisilábica encontrada y la densidad de sílabas que riman.
pub fn detectar_rimas_multisilabicas(
    versos: &[&MetricaVerso],
    esquema_final: &EsquemaRimaFinal,
    seseo_yeismo: bool,
    modo_rap: bool,
) -> (Vec<Vec<RimaTramo>>, usize, f32) {
    let mut tramos_por_verso: Vec<Vec<RimaTramo>> = vec![Vec::new(); versos.len()];
    if versos.is_empty() {
        return (tramos_por_verso, 0, 0.0);
    }

    // Marcar sílabas ya asignadas a una cadena más larga para no solapar colores.
    let mut usadas: Vec<Vec<bool>> = versos
        .iter()
        .map(|v| vec![false; v.silabas.len()])
        .collect();

    let mut siguiente_familia = 0usize;
    let mut familia_por_patron: HashMap<String, usize> = HashMap::new();
    let mut max_multi = 0usize;

    // 1. En modo Rap (y opcionalmente en poemas largos), detectar cadenas vocálicas multisilábicas
    //    de longitud 5 down to 2 (priorizando las cadenas más largas!).
    let ventana_versos = if modo_rap { 6usize } else { 4usize };
    let min_multi = if modo_rap { 2usize } else { 3usize };

    for longitud in (min_multi..=5).rev() {
        let mut por_patron: HashMap<String, Vec<OcurrenciaCadena>> = HashMap::new();

        for (v_idx, v) in versos.iter().enumerate() {
            if v.silabas.len() < longitud {
                continue;
            }
            for s_ini in 0..=v.silabas.len() - longitud {
                let s_fin = s_ini + longitud;
                if usadas[v_idx][s_ini..s_fin].iter().any(|&u| u) {
                    continue;
                }
                let slice = &v.silabas[s_ini..s_fin];
                // Exigir al menos una sílaba tónica real (evita cadenas de puras preposiciones
                // átonas como `de la` / `en el`).
                let tiene_tonica_real = slice.iter().any(|s| {
                    s.tonica
                        && v.palabras
                            .get(s.palabra_idx)
                            .is_some_and(|p| !p.atona || s.palabra_idx + 1 == v.palabras.len())
                });
                if !tiene_tonica_real {
                    continue;
                }
                let patron = patron_vocalico(slice);
                // Evitar secuencias triviales de la misma vocal repetida 2 veces (`a-a`, `e-e`)
                // en medio del verso salvo que estén al final.
                let es_final = s_fin == v.silabas.len();
                if longitud == 2 && !es_final && slice[0].nucleo == slice[1].nucleo {
                    continue;
                }
                let rango = slice[0].rango.start..slice[slice.len() - 1].rango.end;
                por_patron
                    .entry(patron.clone())
                    .or_default()
                    .push(OcurrenciaCadena {
                        verso_idx: v_idx,
                        sil_ini: s_ini,
                        sil_fin: s_fin,
                        rango_linea: rango,
                        patron,
                        es_interna: !es_final,
                    });
            }
        }

        // Ordenar patrones para asignación determinista de colores (los más frecuentes primero).
        let mut grupos: Vec<(String, Vec<OcurrenciaCadena>)> = por_patron
            .into_iter()
            .filter(|(_, ocs)| ocs.len() >= 2)
            .collect();
        grupos.sort_by(|a, b| b.1.len().cmp(&a.1.len()).then_with(|| a.0.cmp(&b.0)));

        for (patron, ocs) in grupos {
            // Filtrar ocurrencias que tengan al menos una pareja dentro de `ventana_versos` y
            // que no sean literalmente la misma palabra repetida (salvo rima real distinta).
            let mut validas = Vec::new();
            for (idx_a, a) in ocs.iter().enumerate() {
                if usadas[a.verso_idx][a.sil_ini..a.sil_fin].iter().any(|&u| u) {
                    continue;
                }
                let texto_a = texto_silabas(&versos[a.verso_idx].silabas[a.sil_ini..a.sil_fin]);
                let tiene_pareja = ocs.iter().enumerate().any(|(idx_b, b)| {
                    if idx_a == idx_b {
                        return false;
                    }
                    let dist_v = a.verso_idx.abs_diff(b.verso_idx);
                    if dist_v > ventana_versos {
                        return false;
                    }
                    // No solapar consigo misma en el mismo verso.
                    if a.verso_idx == b.verso_idx && a.sil_ini < b.sil_fin && b.sil_ini < a.sil_fin
                    {
                        return false;
                    }
                    let texto_b = texto_silabas(&versos[b.verso_idx].silabas[b.sil_ini..b.sil_fin]);
                    texto_a != texto_b
                });
                if tiene_pareja {
                    validas.push(a.clone());
                }
            }
            if validas.len() < 2 {
                continue;
            }
            let fam = *familia_por_patron.entry(patron.clone()).or_insert_with(|| {
                let id = siguiente_familia % MAX_COLORES_RIMA;
                siguiente_familia += 1;
                id
            });
            max_multi = max_multi.max(longitud);
            for oc in validas {
                // Comprobar de nuevo solapamiento (dos ocurrencias del mismo grupo en el mismo verso).
                if usadas[oc.verso_idx][oc.sil_ini..oc.sil_fin]
                    .iter()
                    .any(|&u| u)
                {
                    continue;
                }
                for slot in &mut usadas[oc.verso_idx][oc.sil_ini..oc.sil_fin] {
                    *slot = true;
                }
                tramos_por_verso[oc.verso_idx].push(RimaTramo {
                    rango: oc.rango_linea,
                    familia: fam,
                    longitud_silabas: longitud,
                    es_interna: oc.es_interna,
                    patron: oc.patron,
                });
            }
        }
    }

    // 2. Rimas finales que todavía no fueron cubiertas por una multisilábica.
    for (v_idx, v) in versos.iter().enumerate() {
        let Some(color) = esquema_final.colores.get(v_idx).copied().flatten() else {
            continue;
        };
        let Some(ultima) = v.palabras.last() else {
            continue;
        };
        let s_ini = v.silabas.len().saturating_sub(ultima.silabas.len()) + ultima.tonica_idx;
        let s_fin = v.silabas.len();
        if s_ini >= s_fin || usadas[v_idx][s_ini..s_fin].iter().any(|&u| u) {
            continue;
        }
        let slice = &v.silabas[s_ini..s_fin];
        let rango = slice[0].rango.start..slice[slice.len() - 1].rango.end;
        let patron = patron_vocalico(slice);
        for slot in &mut usadas[v_idx][s_ini..s_fin] {
            *slot = true;
        }
        tramos_por_verso[v_idx].push(RimaTramo {
            rango,
            familia: color % MAX_COLORES_RIMA,
            longitud_silabas: s_fin - s_ini,
            es_interna: false,
            patron,
        });
    }

    // 3. En modo Rap, rimas internas tónicas consonantes de 1 sílaba (ej. `sol / gol`, `luz / cruz`).
    if modo_rap {
        type OcurrenciaInterna = (usize, usize, Range<usize>, String);
        let mut por_clave: HashMap<String, Vec<OcurrenciaInterna>> = HashMap::new();
        for (v_idx, v) in versos.iter().enumerate() {
            let mut sil_offset = 0usize;
            for p in &v.palabras {
                let s_ton = sil_offset + p.tonica_idx;
                sil_offset += p.silabas.len();
                if p.atona || p.silabas.len() != 1 || usadas[v_idx][s_ton] {
                    continue;
                }
                let clave = clave_rima_palabra(p, seseo_yeismo);
                // Exigir consonante de cierre (≥2 chars fonéticos, p. ej. `ol`, `uz`, `as`, `on`).
                if clave.consonante.chars().count() < 2 {
                    continue;
                }
                por_clave
                    .entry(clave.consonante.clone())
                    .or_default()
                    .push((v_idx, s_ton, p.rango.clone(), clave.asonante));
            }
        }
        for (llave, ocs) in por_clave {
            let distintos: HashSet<&str> = ocs
                .iter()
                .map(|(v_idx, s_idx, _, _)| versos[*v_idx].silabas[*s_idx].texto.as_str())
                .collect();
            if ocs.len() < 2 || distintos.len() < 2 {
                continue;
            }
            let fam = *familia_por_patron
                .entry(format!("I:{llave}"))
                .or_insert_with(|| {
                    let id = siguiente_familia % MAX_COLORES_RIMA;
                    siguiente_familia += 1;
                    id
                });
            for (v_idx, s_idx, rango, patron) in ocs {
                if usadas[v_idx][s_idx] {
                    continue;
                }
                usadas[v_idx][s_idx] = true;
                tramos_por_verso[v_idx].push(RimaTramo {
                    rango,
                    familia: fam,
                    longitud_silabas: 1,
                    es_interna: s_idx + 1 < versos[v_idx].silabas.len(),
                    patron,
                });
            }
        }
    }

    // Ordenar tramos dentro de cada verso por offset de inicio.
    for lista in &mut tramos_por_verso {
        lista.sort_by_key(|t| t.rango.start);
    }

    let total_sil: usize = usadas.iter().map(Vec::len).sum();
    let rimadas: usize = usadas.iter().flat_map(|v| v.iter()).filter(|&&u| u).count();
    let densidad = if total_sil == 0 {
        0.0
    } else {
        (rimadas as f32 / total_sil as f32) * 100.0
    };

    (tramos_por_verso, max_multi, densidad)
}

fn patron_vocalico(silabas: &[Silaba]) -> String {
    silabas
        .iter()
        .map(|s| s.nucleo.to_string())
        .collect::<Vec<_>>()
        .join("-")
}

fn texto_silabas(silabas: &[Silaba]) -> String {
    silabas
        .iter()
        .map(|s| s.texto.to_lowercase())
        .collect::<String>()
}
