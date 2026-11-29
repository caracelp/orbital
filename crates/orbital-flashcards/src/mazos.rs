//! Mazos virtuales, cola de estudio, **Topo-SRS por prerrequisitos**, **Planificador de Examen**
//! y **Modo Intercalado (*Interleaving*)**.

use std::collections::{BTreeMap, HashMap, HashSet};

use crate::almacen::AlmacenSrs;
use crate::fsrs::{ConfigSrs, EstadoTarjeta};
use crate::parser::Tarjeta;

/// Cómo se agrupan las tarjetas en mazos automáticos.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AgrupacionMazo {
    Todas,
    Carpeta,
    Etiqueta,
    Nota,
}

/// Resumen de un mazo virtual (para la lista de mazos estilo Anki).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResumenMazo {
    pub clave: String,
    pub nombre: String,
    pub total: usize,
    pub nuevas: usize,
    pub aprendiendo: usize,
    pub vencidas: usize,
    pub sanguijuelas: usize,
}

/// Objetivo del **Planificador de Examen** (cuenta regresiva y proyección FSRS).
#[derive(Clone, Debug, PartialEq)]
pub struct ObjetivoExamen {
    pub id: String,
    pub nombre: String,
    /// Clave de mazo o filtro (`""` = todas, `carpeta:...`, `tag:...`, `nota:...`).
    pub filtro_mazo: String,
    /// Día UNIX del examen.
    pub fecha_examen_dia: u32,
    pub retencion_objetivo: f64,
}

/// Estado calculado de preparación para un examen.
#[derive(Clone, Debug, PartialEq)]
pub struct EstadoExamen {
    pub dias_restantes: u32,
    pub total_tarjetas: usize,
    pub nuevas_pendientes: usize,
    pub nuevas_sugeridas_por_dia: usize,
    /// Porcentaje proyectado (`0..=100`) de recuerdo promedio para la fecha del examen.
    pub preparacion_pct: u8,
}

/// Arista de prerrequisito del grafo de la bóveda: `nota_avanzada` depende de `nota_prerrequisito`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PrerrequisitoNota {
    pub nota_avanzada: String,
    pub nota_prerrequisito: String,
}

/// Filtro de tarjetas por clave de mazo virtual (`""`, `carpeta:...`, `tag:...`, `nota:...`, `mazo:...`, `sanguijuelas`).
pub fn tarjeta_pertenece_a_mazo(t: &Tarjeta, almacen: &AlmacenSrs, filtro: &str) -> bool {
    if filtro.is_empty() || filtro == "todas" {
        return true;
    }
    if filtro == "sanguijuelas" {
        return almacen.programacion(&t.id).sanguijuela;
    }
    if let Some(c) = filtro.strip_prefix("carpeta:") {
        return t.carpeta == c || t.carpeta.starts_with(&format!("{c}/"));
    }
    if let Some(tag) = filtro.strip_prefix("tag:") {
        return t
            .etiquetas
            .iter()
            .any(|e| e == tag || e.starts_with(&format!("{tag}/")));
    }
    if let Some(nota) = filtro.strip_prefix("nota:") {
        return t.ruta_nota == nota;
    }
    if let Some(m) = filtro.strip_prefix("mazo:") {
        return t.mazo_explicito.as_deref() == Some(m);
    }
    let q = filtro.to_lowercase();
    t.anverso.to_lowercase().contains(&q)
        || t.reverso.to_lowercase().contains(&q)
        || t.ruta_nota.to_lowercase().contains(&q)
        || t.etiquetas.iter().any(|e| e.contains(&q))
}

/// Arma la lista de mazos virtuales con contadores (nuevas, aprendiendo, vencidas, sanguijuelas).
pub fn construir_mazos(
    tarjetas: &[Tarjeta],
    almacen: &AlmacenSrs,
    hoy: u32,
    agrupacion: AgrupacionMazo,
) -> Vec<ResumenMazo> {
    let mut grupos: BTreeMap<String, (String, Vec<&Tarjeta>)> = BTreeMap::new();
    match agrupacion {
        AgrupacionMazo::Todas => {
            grupos.insert(
                "todas".to_owned(),
                ("Toda la bóveda".to_owned(), tarjetas.iter().collect()),
            );
        }
        AgrupacionMazo::Carpeta => {
            for t in tarjetas {
                let clave = if let Some(m) = &t.mazo_explicito {
                    format!("mazo:{m}")
                } else {
                    format!("carpeta:{}", t.carpeta)
                };
                let nombre = t
                    .mazo_explicito
                    .clone()
                    .unwrap_or_else(|| t.carpeta.clone());
                grupos
                    .entry(clave)
                    .or_insert_with(|| (nombre, Vec::new()))
                    .1
                    .push(t);
            }
        }
        AgrupacionMazo::Etiqueta => {
            for t in tarjetas {
                if t.etiquetas.is_empty() {
                    grupos
                        .entry("todas".to_owned())
                        .or_insert_with(|| ("Sin etiqueta".to_owned(), Vec::new()))
                        .1
                        .push(t);
                } else {
                    for tag in &t.etiquetas {
                        let clave = format!("tag:{tag}");
                        grupos
                            .entry(clave)
                            .or_insert_with(|| (format!("#{tag}"), Vec::new()))
                            .1
                            .push(t);
                    }
                }
            }
        }
        AgrupacionMazo::Nota => {
            for t in tarjetas {
                let clave = format!("nota:{}", t.ruta_nota);
                let nombre = t
                    .ruta_nota
                    .rsplit('/')
                    .next()
                    .unwrap_or(&t.ruta_nota)
                    .trim_end_matches(".md")
                    .to_owned();
                grupos
                    .entry(clave)
                    .or_insert_with(|| (nombre, Vec::new()))
                    .1
                    .push(t);
            }
        }
    }

    let mut out: Vec<ResumenMazo> = grupos
        .into_iter()
        .map(|(clave, (nombre, items))| {
            let mut nuevas = 0;
            let mut aprendiendo = 0;
            let mut vencidas = 0;
            let mut sanguijuelas = 0;
            for t in &items {
                let p = almacen.programacion(&t.id);
                if p.sanguijuela {
                    sanguijuelas += 1;
                }
                if p.suspendida || p.enterrada_hasta_dia > hoy {
                    continue;
                }
                match p.estado {
                    EstadoTarjeta::Nueva => nuevas += 1,
                    EstadoTarjeta::Aprendiendo | EstadoTarjeta::Reaprendiendo => aprendiendo += 1,
                    EstadoTarjeta::Repaso if p.vence_dia <= hoy => vencidas += 1,
                    EstadoTarjeta::Repaso => {}
                }
            }
            ResumenMazo {
                clave,
                nombre,
                total: items.len(),
                nuevas,
                aprendiendo,
                vencidas,
                sanguijuelas,
            }
        })
        .collect();

    out.sort_by(|a, b| {
        (b.aprendiendo + b.vencidas + b.nuevas)
            .cmp(&(a.aprendiendo + a.vencidas + a.nuevas))
            .then_with(|| a.nombre.cmp(&b.nombre))
    });
    out
}

/// Profundidad topológica por nota (`0` = nota base sin prerrequisitos; mayor = más avanzada).
fn profundidad_topologica(prereqs: &[PrerrequisitoNota]) -> HashMap<String, usize> {
    let mut deps: HashMap<&str, Vec<&str>> = HashMap::new();
    for p in prereqs {
        deps.entry(p.nota_avanzada.as_str())
            .or_default()
            .push(p.nota_prerrequisito.as_str());
    }
    let mut memo: HashMap<String, usize> = HashMap::new();
    fn dfs<'a>(
        nodo: &'a str,
        deps: &HashMap<&'a str, Vec<&'a str>>,
        memo: &mut HashMap<String, usize>,
        visitando: &mut HashSet<&'a str>,
    ) -> usize {
        if let Some(&d) = memo.get(nodo) {
            return d;
        }
        if !visitando.insert(nodo) {
            return 0; // ciclo: cortar con seguridad
        }
        let d = deps
            .get(nodo)
            .map(|padres| {
                padres
                    .iter()
                    .map(|&p| 1 + dfs(p, deps, memo, visitando))
                    .max()
                    .unwrap_or(0)
            })
            .unwrap_or(0);
        visitando.remove(nodo);
        memo.insert(nodo.to_owned(), d);
        d
    }
    for &nodo in deps.keys() {
        let mut vis = HashSet::new();
        dfs(nodo, &deps, &mut memo, &mut vis);
    }
    memo
}

/// Construye la cola de estudio del día respetando límites diarios, orden Topo-SRS por
/// prerrequisitos, modo Intercalado (*Interleaving*) y modo Cram.
pub fn construir_cola_estudio(
    tarjetas: &[Tarjeta],
    almacen: &AlmacenSrs,
    filtro_mazo: &str,
    hoy: u32,
    cfg: &ConfigSrs,
    prereqs: &[PrerrequisitoNota],
    modo_cram: bool,
) -> Vec<Tarjeta> {
    let candidatas: Vec<Tarjeta> = tarjetas
        .iter()
        .filter(|t| tarjeta_pertenece_a_mazo(t, almacen, filtro_mazo))
        .cloned()
        .collect();

    if modo_cram {
        let mut cola = candidatas;
        if cfg.intercalar {
            cola = intercalar_por_nota(cola);
        }
        return cola;
    }

    let mut aprendiendo: Vec<Tarjeta> = Vec::new();
    let mut vencidas: Vec<Tarjeta> = Vec::new();
    let mut nuevas: Vec<Tarjeta> = Vec::new();

    // Contar cuántas nuevas y repasos se hicieron hoy.
    let repasos_hoy = almacen.historial.iter().filter(|h| h.dia == hoy).count();
    let cupo_repasos = cfg.repasos_por_dia.saturating_sub(repasos_hoy);

    for t in candidatas {
        let p = almacen.programacion(&t.id);
        if p.suspendida || p.enterrada_hasta_dia > hoy {
            continue;
        }
        match p.estado {
            EstadoTarjeta::Aprendiendo | EstadoTarjeta::Reaprendiendo => aprendiendo.push(t),
            EstadoTarjeta::Repaso if p.vence_dia <= hoy => vencidas.push(t),
            EstadoTarjeta::Nueva => nuevas.push(t),
            EstadoTarjeta::Repaso => {}
        }
    }

    if cfg.topo_srs && !prereqs.is_empty() {
        let prof = profundidad_topologica(prereqs);
        let ordenar_topo = |v: &mut Vec<Tarjeta>| {
            v.sort_by(|a, b| {
                let da = prof.get(&a.ruta_nota).copied().unwrap_or(0);
                let db = prof.get(&b.ruta_nota).copied().unwrap_or(0);
                da.cmp(&db).then_with(|| a.linea.cmp(&b.linea))
            });
        };
        ordenar_topo(&mut vencidas);
        ordenar_topo(&mut nuevas);
    }

    vencidas.truncate(cupo_repasos);
    nuevas.truncate(cfg.nuevas_por_dia);

    if cfg.intercalar {
        vencidas = intercalar_por_nota(vencidas);
        nuevas = intercalar_por_nota(nuevas);
    }

    let mut cola = Vec::with_capacity(aprendiendo.len() + vencidas.len() + nuevas.len());
    cola.extend(aprendiendo);
    cola.extend(vencidas);
    cola.extend(nuevas);
    cola
}

/// **Topo-SRS reactivo**: cuando la usuaria falla (`OtraVez`) una tarjeta de `nota_fallada`, busca
/// tarjetas de sus notas prerrequisito que todavía no estén en la cola y tengan baja retención
/// para reforzar la base enseguida.
pub fn tarjetas_prerrequisito_refuerzo(
    nota_fallada: &str,
    todas: &[Tarjeta],
    almacen: &AlmacenSrs,
    prereqs: &[PrerrequisitoNota],
    ya_en_cola: &HashSet<String>,
    hoy: u32,
    limite: usize,
) -> Vec<Tarjeta> {
    let notas_base: HashSet<&str> = prereqs
        .iter()
        .filter(|p| p.nota_avanzada == nota_fallada)
        .map(|p| p.nota_prerrequisito.as_str())
        .collect();
    if notas_base.is_empty() {
        return Vec::new();
    }
    let mut cand: Vec<(f64, Tarjeta)> = todas
        .iter()
        .filter(|t| notas_base.contains(t.ruta_nota.as_str()) && !ya_en_cola.contains(&t.id))
        .filter_map(|t| {
            let p = almacen.programacion(&t.id);
            if p.suspendida {
                return None;
            }
            let r = p.retrievability(hoy);
            // Priorizar tarjetas nuevas o con probabilidad de recuerdo < 88 %.
            (p.estado == EstadoTarjeta::Nueva || r < 0.88).then(|| (r, t.clone()))
        })
        .collect();
    cand.sort_by(|a, b| a.0.total_cmp(&b.0));
    cand.into_iter().take(limite).map(|(_, t)| t).collect()
}

/// **Modo Intercalado (*Interleaving*)**: round-robin entre notas distintas para no repasar
/// bloques largos de la misma nota seguidos.
pub fn intercalar_por_nota(tarjetas: Vec<Tarjeta>) -> Vec<Tarjeta> {
    let mut por_nota: BTreeMap<String, Vec<Tarjeta>> = BTreeMap::new();
    for t in tarjetas {
        por_nota.entry(t.ruta_nota.clone()).or_default().push(t);
    }
    let mut colas: Vec<std::collections::VecDeque<Tarjeta>> = por_nota
        .into_values()
        .map(std::collections::VecDeque::from)
        .collect();
    let mut out = Vec::new();
    loop {
        let mut progreso = false;
        for q in &mut colas {
            if let Some(item) = q.pop_front() {
                out.push(item);
                progreso = true;
            }
        }
        if !progreso {
            break;
        }
    }
    out
}

/// Calcula el estado de preparación proyectado para un objetivo del **Planificador de Examen**.
pub fn evaluar_examen(
    examen: &ObjetivoExamen,
    tarjetas: &[Tarjeta],
    almacen: &AlmacenSrs,
    hoy: u32,
) -> EstadoExamen {
    let del_mazo: Vec<&Tarjeta> = tarjetas
        .iter()
        .filter(|t| tarjeta_pertenece_a_mazo(t, almacen, &examen.filtro_mazo))
        .collect();
    let total = del_mazo.len();
    let dias_rest = examen.fecha_examen_dia.saturating_sub(hoy);
    if total == 0 {
        return EstadoExamen {
            dias_restantes: dias_rest,
            total_tarjetas: 0,
            nuevas_pendientes: 0,
            nuevas_sugeridas_por_dia: 0,
            preparacion_pct: 100,
        };
    }

    let mut nuevas = 0usize;
    let mut suma_r = 0.0f64;
    for t in &del_mazo {
        let p = almacen.programacion(&t.id);
        if p.estado == EstadoTarjeta::Nueva {
            nuevas += 1;
        } else {
            suma_r += p.retrievability(examen.fecha_examen_dia.max(hoy));
        }
    }
    let dias_estudio = dias_rest.saturating_sub(1).max(1) as usize;
    let nuevas_dia = nuevas.div_ceil(dias_estudio);
    let prep = ((suma_r / total as f64) * 100.0).round().clamp(0.0, 100.0) as u8;

    EstadoExamen {
        dias_restantes: dias_rest,
        total_tarjetas: total,
        nuevas_pendientes: nuevas,
        nuevas_sugeridas_por_dia: nuevas_dia,
        preparacion_pct: prep,
    }
}
