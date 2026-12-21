//! Orden alfabético en español (081, research R8; en `orbital-vault` desde la 082, que también lo
//! usa): sin distinguir tildes ni mayúsculas, con la «ñ» después de la «n», y la forma sin tilde
//! antes que la con tilde cuando el resto es igual.

/// Clave primaria de orden: minúsculas, sin tildes, la «ñ» después de la «n», sin la
/// puntuación. Las palabras se comparan una por una («nada antes que algo»: «Brown» antes que
/// «Browning») porque el espacio ordena antes que cualquier letra.
pub fn clave(texto: &str) -> String {
    let mut out = String::with_capacity(texto.len());
    for c in texto.chars() {
        for l in c.to_lowercase() {
            match l {
                'á' | 'à' | 'â' | 'ä' | 'ã' | 'å' => out.push('a'),
                'é' | 'è' | 'ê' | 'ë' => out.push('e'),
                'í' | 'ì' | 'î' | 'ï' => out.push('i'),
                'ó' | 'ò' | 'ô' | 'ö' | 'õ' | 'ø' => out.push('o'),
                'ú' | 'ù' | 'û' | 'ü' => out.push('u'),
                'ç' => out.push('c'),
                'ñ' => {
                    out.push('n');
                    out.push('\u{7f}');
                }
                c if c.is_alphanumeric() => out.push(c),
                c if c.is_whitespace() && !out.ends_with(' ') && !out.is_empty() => {
                    out.push(' ');
                }
                _ => {}
            }
        }
    }
    if out.ends_with(' ') {
        out.pop();
    }
    out
}

/// Compara dos textos en español: primero sin tildes; si son iguales, la forma sin tilde va
/// antes.
pub fn comparar(a: &str, b: &str) -> std::cmp::Ordering {
    clave(a)
        .cmp(&clave(b))
        .then_with(|| a.to_lowercase().cmp(&b.to_lowercase()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cmp::Ordering::Less;

    #[test]
    fn enie_tildes_y_palabras() {
        assert_eq!(comparar("Núñez", "Ñandú"), Less);
        assert_eq!(comparar("Nuñez", "Núñez"), Less);
        assert_eq!(comparar("Nuñez", "Nuo"), Less);
        assert_eq!(comparar("Ñandú", "Oro"), Less);
        assert_eq!(comparar("Álvarez", "Benítez"), Less);
        assert_eq!(comparar("Brown", "Browning"), Less);
        assert_eq!(comparar("de la Fuente", "del Valle"), Less);
        assert_eq!(clave("  Ana  María "), "ana maria");
    }
}
