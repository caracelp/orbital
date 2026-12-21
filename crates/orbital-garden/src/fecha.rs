//! Fechas de calendario de Garden (`AAAA-MM-DD`): registros y fecha de alta.

use std::fmt;

/// Un día. El orden derivado (año, mes, día) es el cronológico.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Fecha {
    pub anio: u16,
    pub mes: u8,
    pub dia: u8,
}

const MESES: [&str; 12] = [
    "enero",
    "febrero",
    "marzo",
    "abril",
    "mayo",
    "junio",
    "julio",
    "agosto",
    "septiembre",
    "octubre",
    "noviembre",
    "diciembre",
];

impl Fecha {
    pub fn new(anio: u16, mes: u8, dia: u8) -> Option<Self> {
        let f = Self { anio, mes, dia };
        (anio >= 1 && (1..=12).contains(&mes) && dia >= 1 && dia <= dias_del_mes(anio, mes))
            .then_some(f)
    }

    /// `AAAA-MM-DD`, o el comienzo de una fecha y hora ISO (`AAAA-MM-DDThh:mm…`).
    pub fn leer(texto: &str) -> Option<Self> {
        let t = texto.trim().trim_matches(['"', '\'']);
        let b = t.as_bytes();
        if b.len() < 10 || b[4] != b'-' || b[7] != b'-' || (b.len() > 10 && b[10] != b'T') {
            return None;
        }
        let n = |r: std::ops::Range<usize>| t.get(r)?.parse::<u16>().ok();
        Self::new(
            n(0..4)?,
            u8::try_from(n(5..7)?).ok()?,
            u8::try_from(n(8..10)?).ok()?,
        )
    }

    /// Nombre del mes en minúscula.
    pub fn nombre_mes(self) -> &'static str {
        MESES[usize::from(self.mes - 1)]
    }

    /// «31 de octubre de 2026».
    pub fn larga(self) -> String {
        format!("{} de {} de {}", self.dia, self.nombre_mes(), self.anio)
    }
}

impl fmt::Display for Fecha {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:04}-{:02}-{:02}", self.anio, self.mes, self.dia)
    }
}

fn dias_del_mes(anio: u16, mes: u8) -> u8 {
    match mes {
        2 if (anio.is_multiple_of(4) && !anio.is_multiple_of(100)) || anio.is_multiple_of(400) => {
            29
        }
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leer_y_mostrar() {
        let f = Fecha::leer("2026-10-31").unwrap();
        assert_eq!(f.to_string(), "2026-10-31");
        assert_eq!(f.larga(), "31 de octubre de 2026");
        assert_eq!(Fecha::leer("2026-10-31T10:00:00Z"), Some(f));
        assert_eq!(Fecha::leer("2026-02-29"), None);
        assert!(Fecha::leer("2024-02-29").is_some());
        assert_eq!(Fecha::leer("2026-13-01"), None);
        assert_eq!(Fecha::leer("ayer"), None);
        assert!(Fecha::leer("2024-01-02") < Fecha::leer("2024-10-01"));
    }
}
