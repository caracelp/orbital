//! Oclusión de imagen (*Image Occlusion*, `024b`):
//!
//! ```markdown
//! :::oclusion id=oc-001 imagen="adjuntos/corazon.png"
//! 1: 0.12, 0.20, 0.25, 0.10 | Aurícula derecha
//! 2: 0.55, 0.40, 0.22, 0.12 | Ventrículo izquierdo
//! :::
//! ```
//!
//! Coordenadas normalizadas (`0.0..=1.0`) para adaptarse a cualquier tamaño de pantalla.

/// Rectángulo normalizado que tapa una región de la imagen.
#[derive(Clone, Debug, PartialEq)]
pub struct CajaOclusion {
    pub id_caja: u32,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub etiqueta: String,
}

/// Datos de oclusión asociados a una tarjeta (`TipoTarjeta::Oclusion`).
#[derive(Clone, Debug, PartialEq)]
pub struct DatosOclusion {
    pub imagen: String,
    pub cajas: Vec<CajaOclusion>,
    /// Índice dentro de `cajas` que se oculta y se evalúa en esta tarjeta.
    pub caja_activa: usize,
}

/// Serializa un conjunto de cajas en un bloque Markdown `:::oclusion` limpio.
pub fn serializar_bloque_oclusion(id: &str, imagen: &str, cajas: &[CajaOclusion]) -> String {
    let mut out = format!("\n:::oclusion id={id} imagen=\"{imagen}\"\n");
    for (idx, c) in cajas.iter().enumerate() {
        let num = if c.id_caja == 0 {
            (idx + 1) as u32
        } else {
            c.id_caja
        };
        let etq = c.etiqueta.trim();
        if etq.is_empty() {
            out.push_str(&format!(
                "{num}: {:.4}, {:.4}, {:.4}, {:.4}\n",
                c.x.clamp(0.0, 1.0),
                c.y.clamp(0.0, 1.0),
                c.w.clamp(0.01, 1.0),
                c.h.clamp(0.01, 1.0),
            ));
        } else {
            out.push_str(&format!(
                "{num}: {:.4}, {:.4}, {:.4}, {:.4} | {etq}\n",
                c.x.clamp(0.0, 1.0),
                c.y.clamp(0.0, 1.0),
                c.w.clamp(0.01, 1.0),
                c.h.clamp(0.01, 1.0),
            ));
        }
    }
    out.push_str(":::\n");
    out
}

/// Parsea una línea `1: 0.12, 0.20, 0.25, 0.10 | Etiqueta opcional`.
pub(crate) fn parsear_linea_caja(linea: &str, defecto_id: u32) -> Option<CajaOclusion> {
    let trim = linea.trim();
    if trim.is_empty() || trim.starts_with('#') {
        return None;
    }
    let (id_caja, resto) = if let Some((izq, der)) = trim.split_once(':') {
        if let Ok(n) = izq.trim().parse::<u32>() {
            (n, der.trim())
        } else {
            (defecto_id, trim)
        }
    } else {
        (defecto_id, trim)
    };
    let (coords_str, etiqueta) = match resto.split_once('|') {
        Some((c, e)) => (c.trim(), e.trim().to_owned()),
        None => (resto, String::new()),
    };
    let nums: Vec<f64> = coords_str
        .split(',')
        .filter_map(|p| p.trim().parse::<f64>().ok())
        .collect();
    if nums.len() < 4 {
        return None;
    }
    let (x, y, w, h) = (
        nums[0].clamp(0.0, 1.0),
        nums[1].clamp(0.0, 1.0),
        nums[2].clamp(0.01, 1.0),
        nums[3].clamp(0.01, 1.0),
    );
    Some(CajaOclusion {
        id_caja,
        x,
        y,
        w,
        h,
        etiqueta,
    })
}
