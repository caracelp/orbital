//! Rangos de páginas (081): `45-67`, `45--67` o `45–67`, con raya o guion y abreviados como pide
//! cada estilo.

/// Cómo se abrevia el segundo número de un rango.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Abreviar {
    /// Completo: `112–120` (APA).
    No,
    /// *Chicago Manual of Style* 9.61: `112–20`, `101–8`, `100–104`, `1496–1504`.
    Chicago,
    /// MLA 9: hasta 99 completo; después, las dos últimas cifras o las que hagan falta:
    /// `112–20`, `1496–504`.
    Mla,
    /// NLM (Vancouver): sin las cifras que se repiten: `112-20`, `123-9`.
    Nlm,
}

/// Da formato a un campo `page`. Cada parte separada por comas se trata aparte; lo que no es un
/// rango de números (`e123`, `xii-xv`) queda como está, salvo el separador.
pub fn formatear(page: &str, raya: bool, abreviar: Abreviar) -> String {
    let sep = if raya { "–" } else { "-" };
    let mut out = String::new();
    for (i, parte) in page.split(',').enumerate() {
        if i > 0 {
            out.push_str(", ");
        }
        let parte = parte.trim();
        match rango(parte) {
            Some((a, b)) => {
                out.push_str(a);
                out.push_str(sep);
                out.push_str(&segundo(a, b, abreviar));
            }
            None => out.push_str(parte),
        }
    }
    out
}

/// Si el campo es un rango (tiene un separador).
pub fn es_rango(page: &str) -> bool {
    page.contains(',') || page.split(',').any(|p| rango(p.trim()).is_some())
}

/// `("45", "67")` desde `45-67`, `45--67`, `45–67` o `45—67`, con o sin espacios.
fn rango(p: &str) -> Option<(&str, &str)> {
    let i = p.find(['-', '–', '—'])?;
    let a = p[..i].trim();
    let b = p[i..].trim_start_matches(['-', '–', '—', ' ']).trim();
    (!a.is_empty() && !b.is_empty()).then_some((a, b))
}

fn segundo(a: &str, b: &str, modo: Abreviar) -> String {
    let (Ok(na), Ok(nb)) = (a.parse::<u64>(), b.parse::<u64>()) else {
        return b.to_owned();
    };
    if modo == Abreviar::No || nb <= na || b.len() != a.len() {
        return b.to_owned();
    }
    // Cifras iguales al principio.
    let comunes = a.bytes().zip(b.bytes()).take_while(|(x, y)| x == y).count();
    let distintas = &b[comunes..];
    match modo {
        Abreviar::No => b.to_owned(),
        Abreviar::Nlm => distintas.to_owned(),
        Abreviar::Mla => {
            if na < 100 {
                b.to_owned()
            } else {
                b[b.len() - distintas.len().max(2)..].to_owned()
            }
        }
        Abreviar::Chicago => {
            if na < 100 || na % 100 == 0 {
                b.to_owned()
            } else if na % 100 < 10 {
                distintas.to_owned()
            } else if a.len() == 4 && distintas.len() >= 3 {
                b.to_owned()
            } else {
                b[b.len() - distintas.len().max(2)..].to_owned()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chicago() {
        let f = |p| formatear(p, true, Abreviar::Chicago);
        assert_eq!(f("45-67"), "45–67");
        assert_eq!(f("112--120"), "112–20");
        assert_eq!(f("100-104"), "100–104");
        assert_eq!(f("101-108"), "101–8");
        assert_eq!(f("321-328"), "321–28");
        assert_eq!(f("498-532"), "498–532");
        assert_eq!(f("1087-1089"), "1087–89");
        assert_eq!(f("1496-1504"), "1496–1504");
        assert_eq!(f("96-117"), "96–117");
    }

    #[test]
    fn mla_nlm_y_apa() {
        assert_eq!(formatear("112-120", true, Abreviar::Mla), "112–20");
        assert_eq!(formatear("1496-1504", true, Abreviar::Mla), "1496–504");
        assert_eq!(formatear("45-67", true, Abreviar::Mla), "45–67");
        assert_eq!(formatear("112-120", false, Abreviar::Nlm), "112-20");
        assert_eq!(formatear("123-129", false, Abreviar::Nlm), "123-9");
        assert_eq!(formatear("45-67", false, Abreviar::Nlm), "45-67");
        assert_eq!(formatear("112-120", true, Abreviar::No), "112–120");
        assert_eq!(formatear("e123", true, Abreviar::No), "e123");
        assert_eq!(formatear("3-5, 9", true, Abreviar::No), "3–5, 9");
        assert!(es_rango("45-67"));
        assert!(!es_rango("23"));
    }
}
