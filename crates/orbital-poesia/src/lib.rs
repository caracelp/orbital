//! Motor offline de poesía española y escritura de letras de rap para Orbital (`020a`).
//!
//! Opera sobre bloques Markdown cercados **` ```poema `** (alias `poesia`) y **` ```letra `**
//! (alias `rap`, `cancion`), sin dependencias externas ni acceso a red.

pub mod buscador;
pub mod estructuras;
pub mod recursos;
pub mod rimas;
pub mod silabas;

use std::collections::HashSet;
use std::ops::Range;

use estructuras::{
    BalanceFlow, DatosVersoForma, clasificar_estrofa, clasificar_poema, detectar_cabecera_seccion,
    evaluar_balance_flow, metro_predominante,
};
use recursos::{RecursoDetectado, VersoEntrada, detectar_recursos};
use rimas::{RimaTramo, TipoRima, detectar_rimas_multisilabicas, esquema_rima_final};
use silabas::{MetricaVerso, analizar_verso, nombre_metro, ritmo_endecasilabo};

/// Modo de análisis del bloque cercado.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModoLirico {
    /// Bloque ` ```poema ` / ` ```poesia `: foco en métrica clásica, estrofas y recursos literarios.
    Poema,
    /// Bloque ` ```letra ` / ` ```rap ` / ` ```cancion `: foco en rimas multisilábicas, internas,
    /// barras 4/4 y balance de flow.
    Letra,
}

impl ModoLirico {
    /// Reconoce si un lenguaje de bloque cercado corresponde a poesía o letra/rap.
    pub fn desde_lenguaje(lang: &str) -> Option<Self> {
        let base = lang
            .split_whitespace()
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();
        match base.as_str() {
            "poema" | "poesia" | "poesía" => Some(Self::Poema),
            "letra" | "rap" | "cancion" | "canción" | "lyrics" => Some(Self::Letra),
            _ => None,
        }
    }

    pub fn etiqueta(self) -> &'static str {
        match self {
            Self::Poema => "Poema",
            Self::Letra => "Letra / Rap",
        }
    }
}

/// Un bloque cercado ` ```poema ` o ` ```letra ` encontrado en una nota Markdown.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BloqueLirico {
    pub modo: ModoLirico,
    /// Rango en bytes del cuerpo interno del bloque (excluyendo las líneas ` ``` `).
    pub rango_cuerpo: Range<usize>,
    /// Número de línea (1-based) donde empieza el cuerpo del bloque en la nota.
    pub linea_inicio: usize,
    /// Texto crudo del cuerpo del bloque.
    pub texto: String,
}

/// Opciones de análisis lírico.
#[derive(Clone, Copy, Debug)]
pub struct ConfigLirica {
    /// Unifica `s`/`c(+e,i)`/`z` y `ll`/`y` en la rima (pronunciación rioplatense/latinoamericana).
    pub seseo_yeismo: bool,
}

impl Default for ConfigLirica {
    fn default() -> Self {
        Self { seseo_yeismo: true }
    }
}

/// Una línea analizada dentro del bloque.
#[derive(Clone, Debug)]
pub struct LineaAnalizada {
    /// Índice de línea 0-based relativo al cuerpo del bloque.
    pub indice_linea: usize,
    /// Rango en bytes de esta línea relativo al cuerpo del bloque.
    pub rango_en_bloque: Range<usize>,
    /// Número de verso/barra (1-based) si no es línea vacía ni cabecera `[Sección]`.
    pub numero_verso: Option<usize>,
    /// Cabecera de sección (`Intro`, `Verso 1`, `Estribillo`…) si la línea es `[…]`.
    pub seccion: Option<String>,
    /// Texto crudo de la línea.
    pub texto: String,
    /// Métrica del verso (`None` en líneas vacías o cabeceras).
    pub metrica: Option<MetricaVerso>,
    /// Letra de rima final (`"A"`, `"b"`, `"-"`).
    pub letra_rima: String,
    /// Tipo de rima final.
    pub tipo_rima: TipoRima,
    /// Color de la rima final (`0..8`).
    pub color_final: Option<usize>,
    /// Ritmo endecasílabo si aplica (`heroico`, `melódico`, `sáfico`, `enfático`).
    pub ritmo: Option<String>,
    /// Balance de flow (en modo `Letra`).
    pub balance_flow: BalanceFlow,
    /// Tramos de rima coloreables (multisilábicas, internas y finales) relativos a `texto`.
    pub tramos_rima: Vec<RimaTramo>,
}

/// Resumen de una estrofa o sección del bloque.
#[derive(Clone, Debug)]
pub struct EstrofaResumen {
    pub titulo: String,
    pub forma: String,
    pub esquema: String,
    pub cantidad_versos: usize,
    pub linea_inicio: usize,
}

/// Métricas específicas para escritura de rap y canciones.
#[derive(Clone, Debug, Default)]
pub struct MetricasRap {
    pub total_barras: usize,
    pub patrones_4_barras: usize,
    pub promedio_silabas: f32,
    /// Porcentaje de sílabas que forman parte de alguna cadena de rima (0..100).
    pub densidad_rima_pct: f32,
    /// Longitud en sílabas de la rima multisilábica más larga encontrada.
    pub multi_mas_larga: usize,
    /// Variedad léxica (% de palabras únicas sobre el total).
    pub variedad_lexica_pct: f32,
    pub barras_desbalanceadas: usize,
}

/// Resultado completo del análisis de un bloque ` ```poema ` o ` ```letra `.
#[derive(Clone, Debug)]
pub struct AnalisisLirico {
    pub modo: ModoLirico,
    pub forma_general: String,
    pub metro_dominante: usize,
    pub nombre_metro_dominante: String,
    pub tipo_rima_predominante: TipoRima,
    pub esquema_completo: String,
    pub total_versos: usize,
    pub lineas: Vec<LineaAnalizada>,
    pub estrofas: Vec<EstrofaResumen>,
    pub recursos: Vec<RecursoDetectado>,
    pub rap: MetricasRap,
}

/// Extrae todos los bloques ` ```poema ` / ` ```letra ` de una nota Markdown con sus offsets
/// exactos en bytes y líneas.
pub fn extraer_bloques_markdown(texto: &str) -> Vec<BloqueLirico> {
    let mut out = Vec::new();
    let mut pos = 0usize;
    let mut num_linea = 1usize;

    let mut abierto: Option<(ModoLirico, u8, usize, usize, usize)> = None; // (modo, ch, cant, body_start, body_line)

    while pos <= texto.len() {
        let fin_linea = texto[pos..].find('\n').map_or(texto.len(), |n| pos + n);
        let sig_pos = if fin_linea < texto.len() {
            fin_linea + 1
        } else {
            texto.len() + 1
        };
        let linea = texto[pos..fin_linea]
            .strip_suffix('\r')
            .unwrap_or(&texto[pos..fin_linea]);
        let trimmed = linea.trim_start();

        if let Some((modo, ch, cant, body_start, body_line)) = abierto {
            let n_ch = trimmed.bytes().take_while(|&b| b == ch).count();
            if n_ch >= cant && trimmed[n_ch..].trim().is_empty() {
                let body_end = pos;
                let cuerpo = texto.get(body_start..body_end).unwrap_or("").to_owned();
                out.push(BloqueLirico {
                    modo,
                    rango_cuerpo: body_start..body_end,
                    linea_inicio: body_line,
                    texto: cuerpo,
                });
                abierto = None;
            }
        } else if let Some(&first) = trimmed.as_bytes().first()
            && (first == b'`' || first == b'~')
        {
            let cant = trimmed.bytes().take_while(|&b| b == first).count();
            if cant >= 3 {
                let info = trimmed[cant..].trim();
                if let Some(modo) = ModoLirico::desde_lenguaje(info) {
                    let body_start = sig_pos.min(texto.len());
                    abierto = Some((modo, first, cant, body_start, num_linea + 1));
                }
            }
        }

        if fin_linea >= texto.len() {
            break;
        }
        pos = sig_pos;
        num_linea += 1;
    }

    // Si el bloque aún no tiene cierre ` ``` ` mientras la usuaria escribe, analizarlo igual.
    if let Some((modo, _, _, body_start, body_line)) = abierto
        && body_start <= texto.len()
    {
        let cuerpo = texto[body_start..].to_owned();
        out.push(BloqueLirico {
            modo,
            rango_cuerpo: body_start..texto.len(),
            linea_inicio: body_line,
            texto: cuerpo,
        });
    }

    out
}

/// Analiza el cuerpo de un bloque ` ```poema ` o ` ```letra `.
pub fn analizar_bloque(cuerpo: &str, modo: ModoLirico, cfg: ConfigLirica) -> AnalisisLirico {
    // 1. Separar líneas conservando sus rangos exactos en bytes dentro de `cuerpo`.
    let mut lineas_raw: Vec<(usize, Range<usize>, &str)> = Vec::new();
    let mut pos = 0usize;
    let mut idx_l = 0usize;
    while pos < cuerpo.len() {
        let fin = cuerpo[pos..].find('\n').map_or(cuerpo.len(), |n| pos + n);
        let raw = &cuerpo[pos..fin];
        let sin_cr = raw.strip_suffix('\r').unwrap_or(raw);
        lineas_raw.push((idx_l, pos..(pos + sin_cr.len()), sin_cr));
        pos = if fin < cuerpo.len() {
            fin + 1
        } else {
            cuerpo.len()
        };
        idx_l += 1;
    }

    // 2. Identificar versos, secciones `[…]` y cortes de estrofa.
    let mut lineas = Vec::with_capacity(lineas_raw.len());
    let mut indices_versos: Vec<usize> = Vec::new();
    let mut estrofa_de_verso: Vec<usize> = Vec::new();
    let mut seccion_de_estrofa: Vec<Option<String>> = Vec::new();
    let mut estrofa_actual = 0usize;
    let mut en_estrofa = false;
    let mut seccion_pendiente: Option<String> = None;

    for (i_l, rango, texto) in lineas_raw {
        let trimmed = texto.trim();
        if trimmed.is_empty() {
            if en_estrofa {
                estrofa_actual += 1;
                en_estrofa = false;
            }
            lineas.push(LineaAnalizada {
                indice_linea: i_l,
                rango_en_bloque: rango,
                numero_verso: None,
                seccion: None,
                texto: texto.to_owned(),
                metrica: None,
                letra_rima: String::new(),
                tipo_rima: TipoRima::Libre,
                color_final: None,
                ritmo: None,
                balance_flow: BalanceFlow::Equilibrada,
                tramos_rima: Vec::new(),
            });
            continue;
        }
        if let Some(sec) = detectar_cabecera_seccion(trimmed) {
            if en_estrofa {
                estrofa_actual += 1;
                en_estrofa = false;
            }
            seccion_pendiente = Some(sec.clone());
            lineas.push(LineaAnalizada {
                indice_linea: i_l,
                rango_en_bloque: rango,
                numero_verso: None,
                seccion: Some(sec),
                texto: texto.to_owned(),
                metrica: None,
                letra_rima: String::new(),
                tipo_rima: TipoRima::Libre,
                color_final: None,
                ritmo: None,
                balance_flow: BalanceFlow::Equilibrada,
                tramos_rima: Vec::new(),
            });
            continue;
        }

        if !en_estrofa {
            en_estrofa = true;
            while seccion_de_estrofa.len() <= estrofa_actual {
                seccion_de_estrofa.push(None);
            }
            seccion_de_estrofa[estrofa_actual] = seccion_pendiente.take();
        }
        let metrica = analizar_verso(texto);
        let num_verso = indices_versos.len() + 1;
        let ritmo = (metrica.silabas_metricas == 11)
            .then(|| ritmo_endecasilabo(&metrica.acentos_ritmicos).map(str::to_owned))
            .flatten();
        indices_versos.push(lineas.len());
        estrofa_de_verso.push(estrofa_actual);
        lineas.push(LineaAnalizada {
            indice_linea: i_l,
            rango_en_bloque: rango,
            numero_verso: Some(num_verso),
            seccion: None,
            texto: texto.to_owned(),
            metrica: Some(metrica),
            letra_rima: "-".into(),
            tipo_rima: TipoRima::Libre,
            color_final: None,
            ritmo,
            balance_flow: BalanceFlow::Equilibrada,
            tramos_rima: Vec::new(),
        });
    }

    // 3. Rimas finales + cadenas multisilábicas e internas.
    let metricas_refs: Vec<&MetricaVerso> = indices_versos
        .iter()
        .filter_map(|&idx| lineas[idx].metrica.as_ref())
        .collect();
    let esquema = esquema_rima_final(&metricas_refs, cfg.seseo_yeismo);
    let (tramos_por_verso, max_multi, densidad_rima_pct) = detectar_rimas_multisilabicas(
        &metricas_refs,
        &esquema,
        cfg.seseo_yeismo,
        modo == ModoLirico::Letra,
    );

    for (v_pos, &l_idx) in indices_versos.iter().enumerate() {
        lineas[l_idx].letra_rima = esquema.letras[v_pos].clone();
        lineas[l_idx].tipo_rima = esquema.tipos[v_pos];
        lineas[l_idx].color_final = esquema.colores[v_pos];
        lineas[l_idx].tramos_rima = tramos_por_verso[v_pos].clone();
    }

    // 4. Agrupar por estrofas para forma poética y balance de flow.
    let cant_estrofas = estrofa_de_verso.iter().copied().max().map_or(0, |m| m + 1);
    let mut grupos_indices: Vec<Vec<usize>> = vec![Vec::new(); cant_estrofas];
    for (v_pos, &e_idx) in estrofa_de_verso.iter().enumerate() {
        grupos_indices[e_idx].push(indices_versos[v_pos]);
    }

    let mut estrofas_forma: Vec<Vec<DatosVersoForma<'_>>> = Vec::new();
    let mut estrofas_resumen: Vec<EstrofaResumen> = Vec::new();
    let mut barras_desbalanceadas = 0usize;

    // Primero evaluar balance de flow en modo Letra.
    if modo == ModoLirico::Letra {
        for grupo in &grupos_indices {
            if grupo.is_empty() {
                continue;
            }
            let sils: Vec<usize> = grupo
                .iter()
                .map(|&li| {
                    lineas[li]
                        .metrica
                        .as_ref()
                        .map_or(0, |m| m.silabas_metricas)
                })
                .collect();
            let balances = evaluar_balance_flow(&sils);
            for (&li, bal) in grupo.iter().zip(balances) {
                lineas[li].balance_flow = bal;
                if bal != BalanceFlow::Equilibrada {
                    barras_desbalanceadas += 1;
                }
            }
        }
    }

    for (e_idx, grupo) in grupos_indices.iter().enumerate() {
        if grupo.is_empty() {
            continue;
        }
        let datos: Vec<DatosVersoForma<'_>> = grupo
            .iter()
            .map(|&li| DatosVersoForma {
                silabas: lineas[li]
                    .metrica
                    .as_ref()
                    .map_or(0, |m| m.silabas_metricas),
                letra: lineas[li].letra_rima.as_str(),
                tipo_rima: lineas[li].tipo_rima,
            })
            .collect();
        let forma = clasificar_estrofa(&datos);
        let esq_estrofa: String = datos.iter().map(|d| d.letra).collect();
        let titulo = seccion_de_estrofa
            .get(e_idx)
            .and_then(|s| s.clone())
            .unwrap_or_else(|| format!("Estrofa {}", estrofas_resumen.len() + 1));
        estrofas_resumen.push(EstrofaResumen {
            titulo,
            forma,
            esquema: esq_estrofa,
            cantidad_versos: grupo.len(),
            linea_inicio: lineas[grupo[0]].indice_linea + 1,
        });
        estrofas_forma.push(datos);
    }

    let forma_general = match modo {
        ModoLirico::Poema => clasificar_poema(&estrofas_forma),
        ModoLirico::Letra => {
            let n = indices_versos.len();
            if n == 0 {
                "Letra vacía".into()
            } else {
                let patrones = n.div_ceil(4);
                format!(
                    "{n} {} ({patrones} {})",
                    if n == 1 { "barra" } else { "barras" },
                    if patrones == 1 {
                        "patrón 4/4"
                    } else {
                        "patrones 4/4"
                    }
                )
            }
        }
    };

    // 5. Recursos literarios.
    let entradas_rec: Vec<VersoEntrada<'_>> = indices_versos
        .iter()
        .enumerate()
        .filter_map(|(v_pos, &li)| {
            let m = lineas[li].metrica.as_ref()?;
            Some(VersoEntrada {
                linea_bloque: lineas[li].indice_linea + 1,
                texto: lineas[li].texto.as_str(),
                metrica: m,
                estrofa_idx: estrofa_de_verso[v_pos],
            })
        })
        .collect();
    let recursos = detectar_recursos(&entradas_rec);

    // 6. Resumen métrico y de rap.
    let todas_sils: Vec<usize> = indices_versos
        .iter()
        .filter_map(|&li| lineas[li].metrica.as_ref().map(|m| m.silabas_metricas))
        .collect();
    let metro_dom = metro_predominante(&todas_sils);
    let esquema_completo = estrofas_resumen
        .iter()
        .map(|e| e.esquema.as_str())
        .collect::<Vec<_>>()
        .join(" ");

    let mut total_palabras = 0usize;
    let mut unicas: HashSet<String> = HashSet::new();
    for &li in &indices_versos {
        if let Some(m) = &lineas[li].metrica {
            for p in &m.palabras {
                total_palabras += 1;
                unicas.insert(p.texto.to_lowercase());
            }
        }
    }
    let promedio_silabas = if todas_sils.is_empty() {
        0.0
    } else {
        todas_sils.iter().sum::<usize>() as f32 / todas_sils.len() as f32
    };
    let variedad_lexica_pct = if total_palabras == 0 {
        0.0
    } else {
        (unicas.len() as f32 / total_palabras as f32) * 100.0
    };

    let rap = MetricasRap {
        total_barras: indices_versos.len(),
        patrones_4_barras: indices_versos.len().div_ceil(4),
        promedio_silabas,
        densidad_rima_pct,
        multi_mas_larga: max_multi,
        variedad_lexica_pct,
        barras_desbalanceadas,
    };

    AnalisisLirico {
        modo,
        forma_general,
        metro_dominante: metro_dom,
        nombre_metro_dominante: nombre_metro(metro_dom).to_owned(),
        tipo_rima_predominante: esquema.predominante,
        esquema_completo,
        total_versos: indices_versos.len(),
        lineas,
        estrofas: estrofas_resumen,
        recursos,
        rap,
    }
}

#[cfg(test)]
mod tests;
