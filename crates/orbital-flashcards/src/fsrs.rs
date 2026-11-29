//! Algoritmos de repetición espaciada **FSRS-5** (por defecto, igual que Anki 23.10+) y **SM-2**
//! clásico, implementados en Rust puro sin dependencias externas.

/// Parámetros estándar por defecto de FSRS-5 (19 pesos validados empíricamente).
const W_FSRS5: [f64; 19] = [
    0.40255, 1.18385, 3.173, 15.69105, 7.1949, 0.5345, 1.4604, 0.0046, 1.54575, 0.1192, 1.01925,
    1.9395, 0.11, 0.29605, 2.2698, 0.2315, 2.9898, 0.51655, 0.6621,
];

const FSRS_FACTOR: f64 = 19.0 / 81.0;
const FSRS_DECAY: f64 = -0.5;

/// Algoritmo de programación elegido por la usuaria.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum AlgoritmoSrs {
    #[default]
    Fsrs5,
    Sm2,
}

impl AlgoritmoSrs {
    pub fn clave(self) -> &'static str {
        match self {
            Self::Fsrs5 => "fsrs5",
            Self::Sm2 => "sm2",
        }
    }

    pub fn desde_clave(s: &str) -> Self {
        if s.eq_ignore_ascii_case("sm2") {
            Self::Sm2
        } else {
            Self::Fsrs5
        }
    }

    pub fn etiqueta(self) -> &'static str {
        match self {
            Self::Fsrs5 => "FSRS-5 (recomendado)",
            Self::Sm2 => "SM-2 clásico",
        }
    }
}

/// Las 4 calificaciones clásicas de Anki (`1`..`4`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Calificacion {
    OtraVez = 1,
    Dificil = 2,
    Bien = 3,
    Facil = 4,
}

impl Calificacion {
    pub fn numero(self) -> u8 {
        self as u8
    }

    pub fn desde_u8(v: u8) -> Option<Self> {
        match v {
            1 => Some(Self::OtraVez),
            2 => Some(Self::Dificil),
            3 => Some(Self::Bien),
            4 => Some(Self::Facil),
            _ => None,
        }
    }

    pub fn etiqueta(self) -> &'static str {
        match self {
            Self::OtraVez => "Otra vez",
            Self::Dificil => "Difícil",
            Self::Bien => "Bien",
            Self::Facil => "Fácil",
        }
    }
}

/// Estado de aprendizaje de la tarjeta.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum EstadoTarjeta {
    #[default]
    Nueva,
    Aprendiendo,
    Repaso,
    Reaprendiendo,
}

impl EstadoTarjeta {
    pub fn clave(self) -> &'static str {
        match self {
            Self::Nueva => "nueva",
            Self::Aprendiendo => "aprendiendo",
            Self::Repaso => "repaso",
            Self::Reaprendiendo => "reaprendiendo",
        }
    }

    pub fn desde_clave(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "aprendiendo" => Self::Aprendiendo,
            "repaso" => Self::Repaso,
            "reaprendiendo" => Self::Reaprendiendo,
            _ => Self::Nueva,
        }
    }

    pub fn etiqueta(self) -> &'static str {
        match self {
            Self::Nueva => "Nueva",
            Self::Aprendiendo => "Aprendiendo",
            Self::Repaso => "Repaso",
            Self::Reaprendiendo => "Reaprendiendo",
        }
    }
}

/// Configuración global del planificador SRS por bóveda.
#[derive(Clone, Debug, PartialEq)]
pub struct ConfigSrs {
    pub algoritmo: AlgoritmoSrs,
    /// Retención objetivo para FSRS-5 (`0.70..=0.97`, por defecto `0.90`).
    pub retencion_objetivo: f64,
    /// Máximo intervalo en días (por defecto 3650 = 10 años).
    pub intervalo_max_dias: u32,
    /// Límite diario de tarjetas nuevas por defecto.
    pub nuevas_por_dia: usize,
    /// Límite diario de repasos por defecto.
    pub repasos_por_dia: usize,
    /// Cantidad de lapsos (`Otra vez`) para marcar automáticamente como sanguijuela (*leech*).
    pub umbral_sanguijuela: u32,
    /// Enterrar hermanas (Cloze / doble) automáticamente hasta mañana.
    pub enterrar_hermanas: bool,
    /// Priorizar prerrequisitos del grafo (Topo-SRS).
    pub topo_srs: bool,
    /// Mezclar tarjetas de notas vecinas (*Interleaving*).
    pub intercalar: bool,
}

impl Default for ConfigSrs {
    fn default() -> Self {
        Self {
            algoritmo: AlgoritmoSrs::Fsrs5,
            retencion_objetivo: 0.90,
            intervalo_max_dias: 3650,
            nuevas_por_dia: 20,
            repasos_por_dia: 200,
            umbral_sanguijuela: 6,
            enterrar_hermanas: true,
            topo_srs: true,
            intercalar: false,
        }
    }
}

/// Estado SRS persistido para una tarjeta individual (fuera del Markdown).
#[derive(Clone, Debug, PartialEq)]
pub struct ProgramacionTarjeta {
    pub estado: EstadoTarjeta,
    /// Estabilidad FSRS en días (o intervalo base en SM-2).
    pub estabilidad: f64,
    /// Dificultad FSRS (`1.0..=10.0`).
    pub dificultad: f64,
    /// Factor de facilidad SM-2 (`1.3..=3.0`, por defecto `2.5`).
    pub facilidad_sm2: f64,
    pub repeticiones: u32,
    pub lapsos: u32,
    /// Último intervalo programado en días (`0` si está en pasos intra-día).
    pub intervalo_dias: u32,
    /// Día UNIX (días desde 1970-01-01) en que vence la tarjeta (`0` = sin programar aún).
    pub vence_dia: u32,
    /// Día UNIX del último repaso.
    pub ultimo_repaso_dia: u32,
    /// Paso intra-día actual (`0` = ninguno, `1` = 10 min).
    pub paso_aprendizaje: u8,
    pub suspendida: bool,
    /// Si `enterrada_hasta_dia > hoy`, se omite por hoy.
    pub enterrada_hasta_dia: u32,
    /// Bandera de color estilo Anki (`0` = ninguna, `1` = rojo, `2` = naranja, `3` = verde, `4` = azul).
    pub bandera: u8,
    pub sanguijuela: bool,
}

impl Default for ProgramacionTarjeta {
    fn default() -> Self {
        Self {
            estado: EstadoTarjeta::Nueva,
            estabilidad: 0.0,
            dificultad: 5.0,
            facilidad_sm2: 2.5,
            repeticiones: 0,
            lapsos: 0,
            intervalo_dias: 0,
            vence_dia: 0,
            ultimo_repaso_dia: 0,
            paso_aprendizaje: 0,
            suspendida: false,
            enterrada_hasta_dia: 0,
            bandera: 0,
            sanguijuela: false,
        }
    }
}

impl ProgramacionTarjeta {
    /// Probabilidad estimada de recuerdo (*retrievability*, `0.0..=1.0`) en el día `dia`.
    pub fn retrievability(&self, dia: u32) -> f64 {
        if self.estado == EstadoTarjeta::Nueva || self.estabilidad <= 0.0 {
            return 0.0;
        }
        let transcurridos = dia.saturating_sub(self.ultimo_repaso_dia) as f64;
        retrievability_fsrs(transcurridos, self.estabilidad)
    }

    pub fn esta_vencida(&self, hoy: u32) -> bool {
        !self.suspendida
            && self.enterrada_hasta_dia <= hoy
            && self.estado != EstadoTarjeta::Nueva
            && self.vence_dia <= hoy
    }

    pub fn esta_disponible_nueva(&self, hoy: u32) -> bool {
        !self.suspendida && self.enterrada_hasta_dia <= hoy && self.estado == EstadoTarjeta::Nueva
    }

    pub fn es_madura(&self) -> bool {
        self.estado == EstadoTarjeta::Repaso && self.intervalo_dias >= 21
    }
}

/// Evento histórico de un repaso (para estadísticas, heatmap y retención).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RegistroRepaso {
    pub id_tarjeta: String,
    pub dia: u32,
    pub calificacion: u8,
    pub duracion_ms: u32,
    pub intervalo_resultante: u32,
}

/// Día UNIX actual (días enteros desde 1970-01-01 UTC).
pub fn dia_actual_unix() -> u32 {
    use std::time::{SystemTime, UNIX_EPOCH};
    let seg = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    (seg / 86_400) as u32
}

/// Fórmula FSRS-5 de retrievability `R(t, S)`.
pub fn retrievability_fsrs(dias_transcurridos: f64, estabilidad: f64) -> f64 {
    let s = estabilidad.max(0.01);
    let t = dias_transcurridos.max(0.0);
    (1.0 + FSRS_FACTOR * t / s).powf(FSRS_DECAY).clamp(0.0, 1.0)
}

/// Convierte estabilidad y retención objetivo en intervalo óptimo de días.
fn intervalo_para_retencion(estabilidad: f64, retencion: f64, max_dias: u32) -> u32 {
    let r = retencion.clamp(0.70, 0.97);
    let dias = (estabilidad / FSRS_FACTOR) * (r.powf(1.0 / FSRS_DECAY) - 1.0);
    (dias.round() as u32).clamp(1, max_dias.max(1))
}

fn dificultad_inicial(g: f64) -> f64 {
    let d0 = W_FSRS5[4] - (W_FSRS5[5] * (g - 1.0)).exp() + 1.0;
    d0.clamp(1.0, 10.0)
}

fn estabilidad_inicial(g: usize) -> f64 {
    W_FSRS5[g.saturating_sub(1).min(3)].max(0.1)
}

fn siguiente_dificultad(d: f64, g: f64) -> f64 {
    let delta = -W_FSRS5[6] * (g - 3.0);
    let d_prima = d + delta * (10.0 - d) / 9.0;
    let d0_facil = dificultad_inicial(4.0);
    let mean_rev = W_FSRS5[7] * d0_facil + (1.0 - W_FSRS5[7]) * d_prima;
    mean_rev.clamp(1.0, 10.0)
}

fn estabilidad_tras_exito(d: f64, s: f64, r: f64, cal: Calificacion) -> f64 {
    let hard_penalty = if cal == Calificacion::Dificil {
        W_FSRS5[15]
    } else {
        1.0
    };
    let easy_bonus = if cal == Calificacion::Facil {
        W_FSRS5[16]
    } else {
        1.0
    };
    let inc = W_FSRS5[8].exp()
        * (11.0 - d)
        * s.powf(-W_FSRS5[9])
        * (((1.0 - r) * W_FSRS5[10]).exp() - 1.0)
        * hard_penalty
        * easy_bonus;
    (s * (1.0 + inc.max(0.0))).max(0.1)
}

fn estabilidad_tras_olvido(d: f64, s: f64, r: f64) -> f64 {
    let s_new = W_FSRS5[11]
        * d.powf(-W_FSRS5[12])
        * ((s + 1.0).powf(W_FSRS5[13]) - 1.0)
        * ((1.0 - r) * W_FSRS5[14]).exp();
    s_new.clamp(0.1, s.max(0.1))
}

/// Fuzzing determinista liviano (±5 % en intervalos ≥ 5 días) para no apilar vencimientos.
fn aplicar_fuzz(intervalo: u32, semilla: u64, max_dias: u32) -> u32 {
    if intervalo < 5 {
        return intervalo;
    }
    let rango = ((intervalo as f64) * 0.05).round().max(1.0) as i64;
    let hash = semilla
        .wrapping_mul(6364136223846793005)
        .wrapping_add(1442695040888963407);
    let delta = ((hash % (2 * rango as u64 + 1)) as i64) - rango;
    (intervalo as i64 + delta).clamp(1, max_dias as i64) as u32
}

/// Calcula la nueva programación de una tarjeta tras calificarla en `hoy`.
/// `tope_examen_dia`: opcional (del Planificador de Examen), limita el vencimiento para llegar
/// repasada antes del día del examen.
pub fn calificar(
    actual: &ProgramacionTarjeta,
    cal: Calificacion,
    hoy: u32,
    cfg: &ConfigSrs,
    duracion_ms: u32,
    id_tarjeta: &str,
    tope_examen_dia: Option<u32>,
) -> (ProgramacionTarjeta, RegistroRepaso) {
    let mut sig = actual.clone();
    sig.repeticiones = sig.repeticiones.saturating_add(1);
    sig.enterrada_hasta_dia = 0;

    let g = cal.numero() as f64;
    let dias_desde = if actual.ultimo_repaso_dia == 0 {
        0.0
    } else {
        hoy.saturating_sub(actual.ultimo_repaso_dia) as f64
    };

    match cfg.algoritmo {
        AlgoritmoSrs::Fsrs5 => {
            if actual.estado == EstadoTarjeta::Nueva || actual.estabilidad <= 0.0 {
                sig.dificultad = dificultad_inicial(g);
                sig.estabilidad = estabilidad_inicial(cal.numero() as usize);
            } else if dias_desde < 1.0 {
                // Repaso en el mismo día (ecuación de corto plazo de FSRS-5).
                sig.estabilidad =
                    (actual.estabilidad * (W_FSRS5[17] * (g - 3.0 + W_FSRS5[18])).exp()).max(0.1);
                sig.dificultad = siguiente_dificultad(actual.dificultad, g);
            } else {
                let r = retrievability_fsrs(dias_desde, actual.estabilidad);
                sig.dificultad = siguiente_dificultad(actual.dificultad, g);
                if cal == Calificacion::OtraVez {
                    sig.estabilidad =
                        estabilidad_tras_olvido(actual.dificultad, actual.estabilidad, r);
                } else {
                    sig.estabilidad =
                        estabilidad_tras_exito(actual.dificultad, actual.estabilidad, r, cal);
                }
            }

            if cal == Calificacion::OtraVez {
                sig.lapsos = sig.lapsos.saturating_add(1);
                sig.estado = if actual.estado == EstadoTarjeta::Nueva {
                    EstadoTarjeta::Aprendiendo
                } else {
                    EstadoTarjeta::Reaprendiendo
                };
                sig.paso_aprendizaje = 1;
                sig.intervalo_dias = 0;
                sig.vence_dia = hoy;
            } else {
                let raw_ivl = intervalo_para_retencion(
                    sig.estabilidad,
                    cfg.retencion_objetivo,
                    cfg.intervalo_max_dias,
                );
                let semilla = hoy as u64
                    ^ (sig.repeticiones as u64).rotate_left(17)
                    ^ id_tarjeta.len() as u64;
                let mut ivl =
                    if actual.estado == EstadoTarjeta::Nueva && cal == Calificacion::Dificil {
                        1
                    } else {
                        aplicar_fuzz(raw_ivl, semilla, cfg.intervalo_max_dias)
                    };
                if cal == Calificacion::Facil && ivl <= actual.intervalo_dias {
                    ivl = actual
                        .intervalo_dias
                        .saturating_add(1)
                        .min(cfg.intervalo_max_dias);
                }
                sig.estado = EstadoTarjeta::Repaso;
                sig.paso_aprendizaje = 0;
                sig.intervalo_dias = ivl;
                sig.vence_dia = hoy.saturating_add(ivl);
            }
        }
        AlgoritmoSrs::Sm2 => {
            if cal == Calificacion::OtraVez {
                sig.lapsos = sig.lapsos.saturating_add(1);
                sig.facilidad_sm2 = (actual.facilidad_sm2 - 0.20).max(1.3);
                sig.estado = EstadoTarjeta::Reaprendiendo;
                sig.paso_aprendizaje = 1;
                sig.intervalo_dias = 0;
                sig.vence_dia = hoy;
            } else {
                let q = match cal {
                    Calificacion::OtraVez => 1.0,
                    Calificacion::Dificil => 3.0,
                    Calificacion::Bien => 4.0,
                    Calificacion::Facil => 5.0,
                };
                let ef = actual.facilidad_sm2 + (0.1 - (5.0 - q) * (0.08 + (5.0 - q) * 0.02));
                sig.facilidad_sm2 = ef.clamp(1.3, 3.0);
                let ivl = if actual.intervalo_dias == 0 {
                    match cal {
                        Calificacion::Dificil => 1,
                        Calificacion::Bien => 1,
                        Calificacion::Facil => 4,
                        Calificacion::OtraVez => 0,
                    }
                } else if actual.intervalo_dias == 1 {
                    match cal {
                        Calificacion::Dificil => 2,
                        Calificacion::Bien => 6,
                        Calificacion::Facil => 8,
                        Calificacion::OtraVez => 0,
                    }
                } else {
                    let mult = match cal {
                        Calificacion::Dificil => 1.2,
                        Calificacion::Bien => sig.facilidad_sm2,
                        Calificacion::Facil => sig.facilidad_sm2 * 1.3,
                        Calificacion::OtraVez => 0.0,
                    };
                    ((actual.intervalo_dias as f64) * mult).round() as u32
                }
                .clamp(1, cfg.intervalo_max_dias);
                sig.estado = EstadoTarjeta::Repaso;
                sig.paso_aprendizaje = 0;
                sig.intervalo_dias = ivl;
                sig.estabilidad = ivl as f64;
                sig.vence_dia = hoy.saturating_add(ivl);
            }
        }
    }

    // Si hay examen activo, limitar el vencimiento antes del día del examen.
    if let Some(dia_ex) = tope_examen_dia
        && dia_ex > hoy
        && sig.vence_dia > dia_ex
    {
        let dias_rest = dia_ex - hoy;
        let tope = (dias_rest.saturating_sub(1)).max(1);
        sig.intervalo_dias = sig.intervalo_dias.min(tope);
        sig.vence_dia = hoy + sig.intervalo_dias;
    }

    sig.ultimo_repaso_dia = hoy;
    if cfg.umbral_sanguijuela > 0 && sig.lapsos >= cfg.umbral_sanguijuela {
        sig.sanguijuela = true;
    }

    let registro = RegistroRepaso {
        id_tarjeta: id_tarjeta.to_owned(),
        dia: hoy,
        calificacion: cal.numero(),
        duracion_ms,
        intervalo_resultante: sig.intervalo_dias,
    };
    (sig, registro)
}

/// Texto corto de intervalo para los botones de calificación (`10 min`, `1 d`, `2 sem`, `3 m`).
pub fn formatear_intervalo(dias: u32) -> String {
    if dias == 0 {
        "10 min".to_owned()
    } else if dias == 1 {
        "1 día".to_owned()
    } else if dias < 14 {
        format!("{dias} d")
    } else if dias < 60 {
        format!("{} sem", (dias as f64 / 7.0).round() as u32)
    } else if dias < 365 {
        format!("{} mes", (dias as f64 / 30.0).round() as u32)
    } else {
        format!("{:.1} a", dias as f64 / 365.0)
    }
}

/// Vista previa de intervalos para los 4 botones (`[Otra vez, Difícil, Bien, Fácil]`).
pub fn vista_previa_intervalos(
    actual: &ProgramacionTarjeta,
    hoy: u32,
    cfg: &ConfigSrs,
    id_tarjeta: &str,
    tope_examen_dia: Option<u32>,
) -> [String; 4] {
    let cals = [
        Calificacion::OtraVez,
        Calificacion::Dificil,
        Calificacion::Bien,
        Calificacion::Facil,
    ];
    std::array::from_fn(|idx| {
        let (sig, _) = calificar(actual, cals[idx], hoy, cfg, 0, id_tarjeta, tope_examen_dia);
        formatear_intervalo(sig.intervalo_dias)
    })
}
