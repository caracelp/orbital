//! Fechas de una fuente (081): `issued` y `accessed`.

/// `AAAA`, `AAAA-MM` o `AAAA-MM-DD`; cualquier otro texto queda literal («circa 1900»).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fecha {
    Partes {
        anio: i32,
        mes: Option<u8>,
        dia: Option<u8>,
    },
    Literal(String),
}

pub const MESES: [&str; 12] = [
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
    pub fn leer(texto: &str) -> Option<Fecha> {
        let t = texto.trim();
        if t.is_empty() {
            return None;
        }
        let mut partes = t.splitn(3, '-');
        let anio = partes
            .next()
            .and_then(|a| (a.len() == 4).then(|| a.parse::<i32>().ok()).flatten());
        let Some(anio) = anio else {
            return Some(Fecha::Literal(t.to_owned()));
        };
        let mut num = |max: u8| -> Result<Option<u8>, ()> {
            match partes.next() {
                None => Ok(None),
                Some(p) => match p.parse::<u8>() {
                    Ok(n) if (1..=max).contains(&n) && p.len() <= 2 => Ok(Some(n)),
                    _ => Err(()),
                },
            }
        };
        match (num(12), num(31)) {
            (Ok(mes), Ok(dia)) if !(mes.is_none() && dia.is_some()) => {
                Some(Fecha::Partes { anio, mes, dia })
            }
            _ => Some(Fecha::Literal(t.to_owned())),
        }
    }

    /// El texto de la propiedad: `2023-03-05`.
    pub fn escribir(&self) -> String {
        match self {
            Fecha::Literal(t) => t.clone(),
            Fecha::Partes {
                anio, mes: None, ..
            } => format!("{anio:04}"),
            Fecha::Partes {
                anio,
                mes: Some(m),
                dia: None,
            } => format!("{anio:04}-{m:02}"),
            Fecha::Partes {
                anio,
                mes: Some(m),
                dia: Some(d),
            } => format!("{anio:04}-{m:02}-{d:02}"),
        }
    }

    pub fn anio(&self) -> Option<i32> {
        match self {
            Fecha::Partes { anio, .. } => Some(*anio),
            Fecha::Literal(_) => None,
        }
    }

    /// «5 de marzo de 2023», «marzo de 2023», «2023» (Chicago, MLA, Vancouver).
    pub fn larga(&self) -> String {
        match self {
            Fecha::Literal(t) => t.clone(),
            Fecha::Partes {
                anio, mes: None, ..
            } => anio.to_string(),
            Fecha::Partes {
                anio,
                mes: Some(m),
                dia: None,
            } => format!("{} de {anio}", mes_nombre(*m)),
            Fecha::Partes {
                anio,
                mes: Some(m),
                dia: Some(d),
            } => {
                format!("{d} de {} de {anio}", mes_nombre(*m))
            }
        }
    }

    /// «2023, 5 de marzo», «2023, marzo», «2023» (APA).
    pub fn apa(&self) -> String {
        match self {
            Fecha::Literal(t) => t.clone(),
            Fecha::Partes {
                anio, mes: None, ..
            } => anio.to_string(),
            Fecha::Partes {
                anio,
                mes: Some(m),
                dia: None,
            } => format!("{anio}, {}", mes_nombre(*m)),
            Fecha::Partes {
                anio,
                mes: Some(m),
                dia: Some(d),
            } => {
                format!("{anio}, {d} de {}", mes_nombre(*m))
            }
        }
    }
}

pub fn mes_nombre(m: u8) -> &'static str {
    MESES[usize::from(m.clamp(1, 12) - 1)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lee_y_escribe() {
        let f = Fecha::leer("2023-03-05").unwrap();
        assert_eq!(
            f,
            Fecha::Partes {
                anio: 2023,
                mes: Some(3),
                dia: Some(5)
            }
        );
        assert_eq!(f.escribir(), "2023-03-05");
        assert_eq!(f.larga(), "5 de marzo de 2023");
        assert_eq!(f.apa(), "2023, 5 de marzo");
        assert_eq!(Fecha::leer("1985").unwrap().anio(), Some(1985));
        assert_eq!(Fecha::leer("2024-02").unwrap().larga(), "febrero de 2024");
        assert_eq!(
            Fecha::leer("circa 1900"),
            Some(Fecha::Literal("circa 1900".into()))
        );
        assert_eq!(
            Fecha::leer("2023-13-01"),
            Some(Fecha::Literal("2023-13-01".into()))
        );
        assert_eq!(Fecha::leer(""), None);
    }
}
