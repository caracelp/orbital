//! Persistencia atómica sin dependencias externas en `.orbital/flashcards.yaml`.
//!
//! El Markdown de tus notas nunca se ensucia con estado SRS: toda la programación, los objetivos
//! de examen y el historial de repasos se guardan acá con escritura atómica (temporal + rename).

use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::fsrs::{AlgoritmoSrs, ConfigSrs, EstadoTarjeta, ProgramacionTarjeta, RegistroRepaso};
use crate::mazos::ObjetivoExamen;

/// Estado completo de flashcards SRS de una bóveda.
#[derive(Clone, Debug, Default)]
pub struct AlmacenSrs {
    pub config: ConfigSrs,
    pub tarjetas: HashMap<String, ProgramacionTarjeta>,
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
        let contenido = self.a_texto();
        let tmp = ruta.with_extension("yaml.tmp");
        fs::write(&tmp, contenido.as_bytes())?;
        fs::rename(&tmp, ruta)?;
        Ok(())
    }

    pub fn programacion(&self, id: &str) -> ProgramacionTarjeta {
        self.tarjetas.get(id).cloned().unwrap_or_default()
    }

    /// Serialización limpia, determinista y legible por humanos.
    pub fn a_texto(&self) -> String {
        let mut out = String::from("# Orbital Flashcards SRS (024)\nversion: 1\n");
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
