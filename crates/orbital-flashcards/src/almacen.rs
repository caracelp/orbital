//! Persistencia atómica sin dependencias externas en `.orbital/flashcards.yaml`.
//!
//! El Markdown de tus notas nunca se ensucia con estado SRS: toda la programación, los objetivos
//! de examen y el historial de repasos se guardan acá con escritura atómica (temporal + rename).
//!
//! Formato 2: la clave de cada tarjeta es `<ruta de la nota>//<id>` ([`crate::clave_tarjeta`]).
//! En el formato 1 la clave era solo el id de la nota (`fc-001`), que se repite entre notas, y
//! todas las `fc-001` de la bóveda compartían un avance. [`AlmacenSrs::cargar_migrando`] pasa un
//! almacén viejo al formato 2 con las tarjetas como nuevas, después de guardar una copia.

use std::collections::HashMap;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use crate::fsrs::{
    AlgoritmoSrs, ConfigSrs, EstadoTarjeta, ProgramacionTarjeta, RegistroRepaso, dia_actual_unix,
};
use crate::mazos::ObjetivoExamen;
use crate::parser::clave_renombrada;

/// Versión del formato que escribe esta versión de Orbital.
pub const VERSION_FORMATO: u32 = 2;

/// Hash de las claves del almacén: de a 8 bytes con multiplicación (como el de rustc), sin
/// semilla. Las claves `ruta//id` miden decenas de bytes y SipHash (el de `HashMap` por
/// defecto) casi triplicaba la búsqueda de 5000 tarjetas frente a las claves cortas del
/// formato 1; con este queda por debajo de aquella. Las claves salen de la bóveda propia, así
/// que la resistencia a colisiones provocadas de SipHash no hace falta.
#[derive(Clone, Copy, Debug, Default)]
pub struct ClavesRapidas;

impl std::hash::BuildHasher for ClavesRapidas {
    type Hasher = HashClave;
    fn build_hasher(&self) -> HashClave {
        HashClave(0)
    }
}

/// Ver [`ClavesRapidas`].
#[derive(Clone, Copy, Debug)]
pub struct HashClave(u64);

impl HashClave {
    const K: u64 = 0x517c_c1b7_2722_0a95;
    #[inline]
    fn mezclar(&mut self, palabra: u64) {
        self.0 = (self.0.rotate_left(5) ^ palabra).wrapping_mul(Self::K);
    }
}

impl std::hash::Hasher for HashClave {
    #[inline]
    fn write(&mut self, bytes: &[u8]) {
        let (trozos, resto) = bytes.as_chunks::<8>();
        for t in trozos {
            self.mezclar(u64::from_le_bytes(*t));
        }
        if !resto.is_empty() {
            let mut ultimo = [0u8; 8];
            ultimo[..resto.len()].copy_from_slice(resto);
            self.mezclar(u64::from_le_bytes(ultimo));
        }
    }
    #[inline]
    fn write_u8(&mut self, b: u8) {
        self.mezclar(u64::from(b));
    }
    #[inline]
    fn finish(&self) -> u64 {
        // La multiplicación deja los bits bajos flojos y la tabla elige el balde por ellos: se
        // traen los altos abajo.
        self.0.rotate_left(26)
    }
}

/// Resultado de pasar un almacén del formato 1 al 2.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MigracionAlmacen {
    /// Copia intacta del almacén viejo (`.orbital/flashcards.anterior-AAAA-MM-DD.yaml`).
    pub copia: PathBuf,
    /// Programaciones del formato 1 que se descartaron (las tarjetas empiezan como nuevas).
    pub descartadas: usize,
}

/// Estado completo de flashcards SRS de una bóveda.
#[derive(Clone, Debug, Default)]
pub struct AlmacenSrs {
    pub config: ConfigSrs,
    pub tarjetas: HashMap<String, ProgramacionTarjeta, ClavesRapidas>,
    pub examenes: Vec<ObjetivoExamen>,
    pub historial: Vec<RegistroRepaso>,
}

impl AlmacenSrs {
    /// Ruta estándar del almacén dentro de la bóveda: `<boveda>/.orbital/flashcards.yaml`.
    pub fn ruta_boveda(raiz_boveda: &Path) -> PathBuf {
        raiz_boveda.join(".orbital").join("flashcards.yaml")
    }

    /// Carga el almacén desde disco; si no existe, devuelve el estado vacío por defecto.
    pub fn cargar(ruta: &Path) -> Self {
        match fs::read_to_string(ruta) {
            Ok(txt) => Self::desde_texto(&txt),
            Err(_) => Self::default(),
        }
    }

    /// Guarda de forma atómica (`archivo.tmp` + `rename`).
    pub fn guardar(&self, ruta: &Path) -> io::Result<()> {
        if let Some(dir) = ruta.parent() {
            fs::create_dir_all(dir)?;
        }
        escribir_atomico(ruta, self.a_texto().as_bytes(), false)
    }

    /// Como [`Self::cargar`], pero si el archivo es del formato 1 lo pasa al 2 (ver
    /// [`Self::migrar_archivo`]). Lo que no se puede leer se trata como un almacén vacío, igual
    /// que `cargar`; un error al escribir la migración se devuelve sin tocar el archivo viejo.
    pub fn cargar_migrando(ruta: &Path) -> io::Result<(Self, Option<MigracionAlmacen>)> {
        Self::migrar_archivo(ruta, dia_actual_unix())
    }

    /// Migración del formato 1 al 2, idempotente y segura ante un corte:
    ///
    /// 1. Copia el archivo viejo, tal cual, a `flashcards.anterior-AAAA-MM-DD.yaml` (con `-2`,
    ///    `-3`… si ya hay otra copia distinta ese día; si la hay idéntica, la reusa) y la fuerza
    ///    a disco.
    /// 2. Escribe el almacén nuevo de forma atómica: la configuración, los exámenes y el
    ///    historial se conservan; las programaciones se descartan (decisión de la usuaria: con
    ///    la clave vieja estaban mezcladas entre notas, así que las tarjetas empiezan de cero).
    ///
    /// Un corte antes del paso 2 deja el archivo viejo entero y la próxima carga repite todo
    /// (reusando la copia). Un archivo ya en formato 2 se carga sin cambios.
    pub fn migrar_archivo(ruta: &Path, hoy: u32) -> io::Result<(Self, Option<MigracionAlmacen>)> {
        let texto = match fs::read_to_string(ruta) {
            Ok(t) => t,
            Err(_) => return Ok((Self::default(), None)),
        };
        if texto.trim().is_empty() || version_de(&texto) >= VERSION_FORMATO {
            return Ok((Self::desde_texto(&texto), None));
        }
        let viejo = Self::desde_texto(&texto);
        let copia = guardar_copia(ruta, &texto, hoy)?;
        let nuevo = Self {
            config: viejo.config,
            tarjetas: HashMap::default(),
            examenes: viejo.examenes,
            historial: viejo.historial,
        };
        escribir_atomico(ruta, nuevo.a_texto().as_bytes(), true)?;
        Ok((
            nuevo,
            Some(MigracionAlmacen {
                copia,
                descartadas: viejo.tarjetas.len(),
            }),
        ))
    }

    pub fn programacion(&self, id: &str) -> ProgramacionTarjeta {
        self.tarjetas.get(id).cloned().unwrap_or_default()
    }

    /// Una nota o una carpeta cambió de ruta (`desde` → `hasta`, rutas relativas de la bóveda):
    /// sus tarjetas conservan la programación y el historial. Devuelve si cambió algo.
    pub fn renombrar_ruta(&mut self, desde: &str, hasta: &str) -> bool {
        if desde.is_empty() || desde == hasta {
            return false;
        }
        // Las claves son `ruta//id`: nunca son iguales a la ruta sola.
        let nueva = |clave: &str| clave_renombrada(clave, desde, hasta);
        let mover: Vec<(String, String)> = self
            .tarjetas
            .keys()
            .filter_map(|k| nueva(k).map(|n| (k.clone(), n)))
            .collect();
        let mut cambio = !mover.is_empty();
        for (vieja, n) in mover {
            if let Some(p) = self.tarjetas.remove(&vieja) {
                self.tarjetas.insert(n, p);
            }
        }
        for h in &mut self.historial {
            if let Some(n) = nueva(&h.id_tarjeta) {
                h.id_tarjeta = n;
                cambio = true;
            }
        }
        cambio
    }

    /// Serialización limpia, determinista y legible por humanos.
    pub fn a_texto(&self) -> String {
        let mut out = format!("# Orbital Flashcards SRS (024)\nversion: {VERSION_FORMATO}\n");
        let c = &self.config;
        out.push_str("config:\n");
        out.push_str(&format!("  algoritmo: {}\n", c.algoritmo.clave()));
        out.push_str(&format!("  retencion: {:.4}\n", c.retencion_objetivo));
        out.push_str(&format!("  intervalo_max: {}\n", c.intervalo_max_dias));
        out.push_str(&format!("  nuevas_dia: {}\n", c.nuevas_por_dia));
        out.push_str(&format!("  repasos_dia: {}\n", c.repasos_por_dia));
        out.push_str(&format!("  sanguijuela: {}\n", c.umbral_sanguijuela));
        out.push_str(&format!("  enterrar_hermanas: {}\n", c.enterrar_hermanas));
        out.push_str(&format!("  topo_srs: {}\n", c.topo_srs));
        out.push_str(&format!("  intercalar: {}\n", c.intercalar));

        out.push_str("examenes:\n");
        for ex in &self.examenes {
            out.push_str(&format!(
                "  - {}|{}|{}|{}|{:.3}\n",
                escapar(&ex.id),
                escapar(&ex.nombre),
                escapar(&ex.filtro_mazo),
                ex.fecha_examen_dia,
                ex.retencion_objetivo
            ));
        }

        out.push_str("tarjetas:\n");
        let mut claves: Vec<&String> = self.tarjetas.keys().collect();
        claves.sort();
        for id in claves {
            let p = &self.tarjetas[id];
            out.push_str(&format!(
                "  - {}|{}|{:.4}|{:.4}|{:.4}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}\n",
                escapar(id),
                p.estado.clave(),
                p.estabilidad,
                p.dificultad,
                p.facilidad_sm2,
                p.repeticiones,
                p.lapsos,
                p.intervalo_dias,
                p.vence_dia,
                p.ultimo_repaso_dia,
                p.paso_aprendizaje,
                u8::from(p.suspendida),
                p.enterrada_hasta_dia,
                p.bandera,
                u8::from(p.sanguijuela),
            ));
        }

        // Conservar los últimos 50.000 registros de historial (más que suficiente para años).
        out.push_str("historial:\n");
        let inicio = self.historial.len().saturating_sub(50_000);
        for h in &self.historial[inicio..] {
            out.push_str(&format!(
                "  - {}|{}|{}|{}|{}\n",
                escapar(&h.id_tarjeta),
                h.dia,
                h.calificacion,
                h.duracion_ms,
                h.intervalo_resultante
            ));
        }
        out
    }

    pub fn desde_texto(texto: &str) -> Self {
        let mut s = Self::default();
        let mut seccion = "";
        for raw in texto.lines() {
            let l = raw.trim();
            if l.is_empty() || l.starts_with('#') {
                continue;
            }
            if !raw.starts_with(' ') {
                if let Some((k, _)) = l.split_once(':') {
                    seccion = k.trim();
                }
                continue;
            }
            match seccion {
                "config" => {
                    if let Some((k, v)) = l.split_once(':') {
                        let v = v.trim();
                        match k.trim() {
                            "algoritmo" => s.config.algoritmo = AlgoritmoSrs::desde_clave(v),
                            "retencion" => {
                                if let Ok(x) = v.parse::<f64>() {
                                    s.config.retencion_objetivo = x.clamp(0.70, 0.97);
                                }
                            }
                            "intervalo_max" => {
                                if let Ok(x) = v.parse() {
                                    s.config.intervalo_max_dias = x;
                                }
                            }
                            "nuevas_dia" => {
                                if let Ok(x) = v.parse() {
                                    s.config.nuevas_por_dia = x;
                                }
                            }
                            "repasos_dia" => {
                                if let Ok(x) = v.parse() {
                                    s.config.repasos_por_dia = x;
                                }
                            }
                            "sanguijuela" => {
                                if let Ok(x) = v.parse() {
                                    s.config.umbral_sanguijuela = x;
                                }
                            }
                            "enterrar_hermanas" => s.config.enterrar_hermanas = v == "true",
                            "topo_srs" => s.config.topo_srs = v == "true",
                            "intercalar" => s.config.intercalar = v == "true",
                            _ => {}
                        }
                    }
                }
                "examenes" => {
                    if let Some(rest) = l.strip_prefix("- ") {
                        let p: Vec<&str> = rest.split('|').collect();
                        if p.len() >= 5 {
                            s.examenes.push(ObjetivoExamen {
                                id: desescapar(p[0]),
                                nombre: desescapar(p[1]),
                                filtro_mazo: desescapar(p[2]),
                                fecha_examen_dia: p[3].parse().unwrap_or(0),
                                retencion_objetivo: p[4].parse().unwrap_or(0.92),
                            });
                        }
                    }
                }
                "tarjetas" => {
                    if let Some(rest) = l.strip_prefix("- ") {
                        let p: Vec<&str> = rest.split('|').collect();
                        if p.len() >= 15 {
                            let id = desescapar(p[0]);
                            let prog = ProgramacionTarjeta {
                                estado: EstadoTarjeta::desde_clave(p[1]),
                                estabilidad: p[2].parse().unwrap_or(0.0),
                                dificultad: p[3].parse().unwrap_or(5.0),
                                facilidad_sm2: p[4].parse().unwrap_or(2.5),
                                repeticiones: p[5].parse().unwrap_or(0),
                                lapsos: p[6].parse().unwrap_or(0),
                                intervalo_dias: p[7].parse().unwrap_or(0),
                                vence_dia: p[8].parse().unwrap_or(0),
                                ultimo_repaso_dia: p[9].parse().unwrap_or(0),
                                paso_aprendizaje: p[10].parse().unwrap_or(0),
                                suspendida: p[11] == "1",
                                enterrada_hasta_dia: p[12].parse().unwrap_or(0),
                                bandera: p[13].parse().unwrap_or(0),
                                sanguijuela: p[14] == "1",
                            };
                            s.tarjetas.insert(id, prog);
                        }
                    }
                }
                "historial" => {
                    if let Some(rest) = l.strip_prefix("- ") {
                        let p: Vec<&str> = rest.split('|').collect();
                        if p.len() >= 5 {
                            s.historial.push(RegistroRepaso {
                                id_tarjeta: desescapar(p[0]),
                                dia: p[1].parse().unwrap_or(0),
                                calificacion: p[2].parse().unwrap_or(3),
                                duracion_ms: p[3].parse().unwrap_or(0),
                                intervalo_resultante: p[4].parse().unwrap_or(0),
                            });
                        }
                    }
                }
                _ => {}
            }
        }
        s
    }
}

/// Versión declarada por el archivo (`version: N`); sin la línea, 1 (el primer formato).
fn version_de(texto: &str) -> u32 {
    texto
        .lines()
        .find_map(|l| l.strip_prefix("version:"))
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(1)
}

/// Escribe en un temporal al lado y lo renombra encima. Con `sincronizar`, fuerza el contenido
/// y el directorio a disco (para la migración: la copia tiene que existir antes de reemplazar).
fn escribir_atomico(ruta: &Path, bytes: &[u8], sincronizar: bool) -> io::Result<()> {
    let dir = ruta.parent();
    if let Some(dir) = dir {
        fs::create_dir_all(dir)?;
    }
    let mut nombre_tmp = ruta.as_os_str().to_owned();
    nombre_tmp.push(".tmp");
    let tmp = PathBuf::from(nombre_tmp);
    {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        if sincronizar {
            f.sync_all()?;
        }
    }
    fs::rename(&tmp, ruta)?;
    if sincronizar && let Some(dir) = dir {
        // Sin esto, un corte puede perder el `rename` aunque el contenido ya esté en disco.
        let _ = fs::File::open(dir).and_then(|d| d.sync_all());
    }
    Ok(())
}

/// Guarda `texto` como copia del almacén viejo, junto al archivo. Reusa una copia idéntica del
/// mismo día (una migración cortada que se repite no deja copias de más).
fn guardar_copia(ruta: &Path, texto: &str, hoy: u32) -> io::Result<PathBuf> {
    let dir = ruta.parent().unwrap_or(Path::new("."));
    let base = ruta
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("flashcards");
    let fecha = fecha_iso(hoy);
    for n in 1u32.. {
        let nombre = if n == 1 {
            format!("{base}.anterior-{fecha}.yaml")
        } else {
            format!("{base}.anterior-{fecha}-{n}.yaml")
        };
        let copia = dir.join(nombre);
        match fs::read(&copia) {
            Ok(existente) if existente == texto.as_bytes() => return Ok(copia),
            Ok(_) => continue,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                escribir_atomico(&copia, texto.as_bytes(), true)?;
                return Ok(copia);
            }
            Err(e) => return Err(e),
        }
    }
    unreachable!("siempre hay un nombre libre")
}

/// `AAAA-MM-DD` de un día contado desde 1970-01-01 (algoritmo `civil_from_days`).
fn fecha_iso(dias: u32) -> String {
    let z = i64::from(dias) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

fn escapar(s: &str) -> String {
    s.replace('%', "%25")
        .replace('|', "%7C")
        .replace('\n', "%0A")
}

fn desescapar(s: &str) -> String {
    s.replace("%0A", "\n")
        .replace("%7C", "|")
        .replace("%25", "%")
}
