//! Estadísticas de estudio estilo Anki: mapa de calor (*heatmap*), racha diaria, pronóstico
//! de vencimientos a 30 días, tasa de retención real y distribución de madurez.

use std::collections::HashMap;

use crate::almacen::AlmacenSrs;
use crate::fsrs::EstadoTarjeta;
use crate::parser::Tarjeta;

/// Distribución de estado/madurez de las tarjetas de la bóveda.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DistribucionMadurez {
    pub nuevas: usize,
    pub aprendiendo: usize,
    pub jovenes: usize,
    pub maduras: usize,
    pub suspendidas: usize,
    pub sanguijuelas: usize,
}

/// Estadísticas agregadas listas para dibujar en Cairo o mostrar en etiquetas.
#[derive(Clone, Debug, PartialEq)]
pub struct EstadisticasEstudio {
    pub total_tarjetas: usize,
    pub repasos_hoy: usize,
    pub repasos_totales: usize,
    pub tasa_retencion_pct: f64,
    pub tiempo_medio_ms: u32,
    pub racha_actual: u32,
    pub mejor_racha: u32,
    pub distribucion: DistribucionMadurez,
    /// Conteo de repasos por día de los últimos `N` días (del más antiguo a `hoy`).
    pub mapa_calor: Vec<(u32, u32)>,
    /// Tarjetas que vencen en cada uno de los próximos 30 días (`offset 0..30`).
    pub pronostico_30d: Vec<(u32, usize)>,
}

/// Calcula todas las métricas de estudio en una sola pasada O(T + H).
pub fn calcular_estadisticas(
    tarjetas: &[Tarjeta],
    almacen: &AlmacenSrs,
    hoy: u32,
    dias_heatmap: u32,
) -> EstadisticasEstudio {
    let mut dist = DistribucionMadurez::default();
    let mut venc_por_offset = vec![0usize; 30];

    for t in tarjetas {
        let p = almacen.programacion(&t.id);
        if p.sanguijuela {
            dist.sanguijuelas += 1;
        }
        if p.suspendida {
            dist.suspendidas += 1;
            continue;
        }
        match p.estado {
            EstadoTarjeta::Nueva => dist.nuevas += 1,
            EstadoTarjeta::Aprendiendo | EstadoTarjeta::Reaprendiendo => {
                dist.aprendiendo += 1;
                venc_por_offset[0] += 1;
            }
            EstadoTarjeta::Repaso => {
                if p.es_madura() {
                    dist.maduras += 1;
                } else {
                    dist.jovenes += 1;
                }
                let off = p.vence_dia.saturating_sub(hoy) as usize;
                if off < 30 {
                    venc_por_offset[off] += 1;
                }
            }
        }
    }

    let mut por_dia: HashMap<u32, u32> = HashMap::new();
    let mut exitos = 0usize;
    let mut suma_ms = 0u64;
    let mut con_tiempo = 0u64;

    for h in &almacen.historial {
        *por_dia.entry(h.dia).or_insert(0) += 1;
        if h.calificacion >= 2 {
            exitos += 1;
        }
        if h.duracion_ms > 0 {
            suma_ms += u64::from(h.duracion_ms.min(120_000));
            con_tiempo += 1;
        }
    }

    let repasos_totales = almacen.historial.len();
    let repasos_hoy = por_dia.get(&hoy).copied().unwrap_or(0) as usize;
    let tasa_retencion_pct = if repasos_totales == 0 {
        0.0
    } else {
        (exitos as f64 / repasos_totales as f64) * 100.0
    };
    let tiempo_medio_ms = suma_ms.checked_div(con_tiempo).unwrap_or(0) as u32;

    // Calcular racha actual (contando desde hoy o ayer si todavía no repasó hoy).
    let mut racha_actual = 0u32;
    let mut cursor = if por_dia.contains_key(&hoy) {
        hoy
    } else {
        hoy.saturating_sub(1)
    };
    while por_dia.contains_key(&cursor) {
        racha_actual += 1;
        if cursor == 0 {
            break;
        }
        cursor -= 1;
    }

    // Calcular mejor racha histórica.
    let mut dias_activos: Vec<u32> = por_dia.keys().copied().collect();
    dias_activos.sort_unstable();
    let mut mejor_racha = 0u32;
    let mut run = 0u32;
    let mut prev: Option<u32> = None;
    for d in dias_activos {
        if prev.is_some_and(|p| d == p + 1) {
            run += 1;
        } else {
            run = 1;
        }
        if run > mejor_racha {
            mejor_racha = run;
        }
        prev = Some(d);
    }

    let n_heat = dias_heatmap.max(7);
    let ini_heat = hoy.saturating_sub(n_heat - 1);
    let mapa_calor: Vec<(u32, u32)> = (ini_heat..=hoy)
        .map(|d| (d, por_dia.get(&d).copied().unwrap_or(0)))
        .collect();

    let pronostico_30d: Vec<(u32, usize)> = venc_por_offset
        .into_iter()
        .enumerate()
        .map(|(off, c)| (off as u32, c))
        .collect();

    EstadisticasEstudio {
        total_tarjetas: tarjetas.len(),
        repasos_hoy,
        repasos_totales,
        tasa_retencion_pct,
        tiempo_medio_ms,
        racha_actual,
        mejor_racha,
        distribucion: dist,
        mapa_calor,
        pronostico_30d,
    }
}
