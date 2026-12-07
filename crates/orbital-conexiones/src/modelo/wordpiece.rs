//! Tokenizador del modelo (080, R2): normalizador y pretokenizador BERT, trozos de 100 caracteres
//! y WordPiece de coincidencia más larga, con los tokens agregados buscados antes sobre el texto
//! crudo. Reproduce el `tokenizer.json` de `blink-multilingual-64M-int8`:
//!
//! - Normalizador: quita los caracteres de control, cambia los espacios por ` `, rodea con
//!   espacios los ideogramas CJK y pasa a minúsculas. **No** quita tildes.
//! - Pretokenizador: corta por espacios y aísla cada signo de puntuación; cada palabra se divide
//!   en trozos de 100 caracteres.
//! - WordPiece: la pieza más larga desde el principio y después las `##` más largas; si una parte
//!   no está en el vocabulario, la palabra entera es `[UNK]`.

use std::collections::{HashMap, HashSet};

use super::unicode::{OTROS, PUNTUACION};

/// Largo de los trozos del pretokenizador y largo máximo de una palabra.
const TROZO: usize = 100;

fn en_tabla(tabla: &[(u32, u32)], c: char) -> bool {
    let cp = c as u32;
    tabla
        .binary_search_by(|&(a, b)| {
            if b < cp {
                std::cmp::Ordering::Less
            } else if a > cp {
                std::cmp::Ordering::Greater
            } else {
                std::cmp::Ordering::Equal
            }
        })
        .is_ok()
}

fn es_control(c: char) -> bool {
    !matches!(c, '\t' | '\n' | '\r') && en_tabla(OTROS, c)
}

fn es_espacio(c: char) -> bool {
    matches!(c, '\t' | '\n' | '\r') || c.is_whitespace()
}

fn es_puntuacion(c: char) -> bool {
    c.is_ascii_punctuation() || (!c.is_ascii() && en_tabla(PUNTUACION, c))
}

/// Los rangos CJK del normalizador BERT (los mismos que el original, incluido su corte en
/// `0x2B920`).
fn es_cjk(c: char) -> bool {
    matches!(c as u32,
        0x4E00..=0x9FFF
        | 0x3400..=0x4DBF
        | 0x20000..=0x2A6DF
        | 0x2A700..=0x2B73F
        | 0x2B740..=0x2B81F
        | 0x2B920..=0x2CEAF
        | 0xF900..=0xFAFF
        | 0x2F800..=0x2FA1F)
}

/// Normaliza `texto` y lo agrega a `out`.
fn normalizar(texto: &str, out: &mut String) {
    for c in texto.chars() {
        if c == '\0' || c == '\u{fffd}' || es_control(c) {
            continue;
        }
        if es_espacio(c) {
            out.push(' ');
        } else if es_cjk(c) {
            out.push(' ');
            out.push(c);
            out.push(' ');
        } else if c.is_ascii() {
            out.push(c.to_ascii_lowercase());
        } else {
            out.extend(c.to_lowercase());
        }
    }
}

/// Llama a `f` con cada palabra: corta por espacios y aísla cada signo de puntuación.
fn pretokenizar<'a>(s: &'a str, mut f: impl FnMut(&'a str)) {
    let mut inicio: Option<usize> = None;
    for (i, c) in s.char_indices() {
        if es_espacio(c) {
            if let Some(a) = inicio.take() {
                f(&s[a..i]);
            }
        } else if es_puntuacion(c) {
            if let Some(a) = inicio.take() {
                f(&s[a..i]);
            }
            f(&s[i..i + c.len_utf8()]);
        } else if inicio.is_none() {
            inicio = Some(i);
        }
    }
    if let Some(a) = inicio {
        f(&s[a..]);
    }
}

/// Clase de un token del vocabulario.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Clase {
    /// Pieza del principio de una palabra.
    Inicio,
    /// Pieza de continuación (`##x`, guardada sin el prefijo).
    Continuacion,
    /// Token agregado, buscado sobre el texto crudo.
    Agregado,
}

pub struct Tokenizador {
    inicio: HashMap<Box<str>, u32>,
    continuacion: HashMap<Box<str>, u32>,
    agregados: HashMap<Box<str>, u32>,
    /// Primer carácter de algún token agregado.
    primeros: HashSet<char>,
    /// Largo máximo de un token agregado, en caracteres.
    largo_agregado: usize,
    /// Largo máximo de una pieza, en bytes.
    largo_pieza: usize,
    unk: u32,
}

impl Tokenizador {
    /// Arma el tokenizador con `(texto, id, clase)`; las continuaciones van sin `##`.
    pub fn new<'a>(tokens: impl IntoIterator<Item = (&'a str, u32, Clase)>, unk: u32) -> Self {
        let mut t = Self {
            inicio: HashMap::new(),
            continuacion: HashMap::new(),
            agregados: HashMap::new(),
            primeros: HashSet::new(),
            largo_agregado: 0,
            largo_pieza: 0,
            unk,
        };
        for (texto, id, clase) in tokens {
            if texto.is_empty() {
                continue;
            }
            match clase {
                Clase::Inicio => {
                    t.largo_pieza = t.largo_pieza.max(texto.len());
                    t.inicio.insert(texto.into(), id);
                }
                Clase::Continuacion => {
                    t.largo_pieza = t.largo_pieza.max(texto.len());
                    t.continuacion.insert(texto.into(), id);
                }
                Clase::Agregado => {
                    t.largo_agregado = t.largo_agregado.max(texto.chars().count());
                    if let Some(c) = texto.chars().next() {
                        t.primeros.insert(c);
                    }
                    t.agregados.insert(texto.into(), id);
                }
            }
        }
        t
    }

    pub fn unk(&self) -> u32 {
        self.unk
    }

    /// Los ids de `texto`, en orden, con `[UNK]` incluido.
    pub fn ids(&self, texto: &str, out: &mut Vec<u32>) {
        let mut normal = String::new();
        let mut desde = 0;
        let mut i = 0;
        while i < texto.len() {
            let c = texto[i..].chars().next().unwrap_or(' ');
            if self.primeros.contains(&c)
                && let Some((id, largo)) = self.agregado_en(&texto[i..])
            {
                self.tramo(&texto[desde..i], &mut normal, out);
                out.push(id);
                i += largo;
                desde = i;
            } else {
                i += c.len_utf8();
            }
        }
        self.tramo(&texto[desde..], &mut normal, out);
    }

    /// El token agregado más largo al principio de `s`: `(id, bytes)`.
    fn agregado_en(&self, s: &str) -> Option<(u32, usize)> {
        let fines: Vec<usize> = s
            .char_indices()
            .skip(1)
            .map(|(i, _)| i)
            .chain(std::iter::once(s.len()))
            .take(self.largo_agregado)
            .collect();
        fines
            .into_iter()
            .rev()
            .find_map(|f| self.agregados.get(&s[..f]).map(|&id| (id, f)))
    }

    /// Normaliza, pretokeniza y pasa por WordPiece un tramo sin tokens agregados.
    fn tramo(&self, tramo: &str, normal: &mut String, out: &mut Vec<u32>) {
        if tramo.is_empty() {
            return;
        }
        normal.clear();
        normalizar(tramo, normal);
        pretokenizar(normal, |palabra| {
            let mut resto = palabra;
            while let Some((corte, _)) = resto.char_indices().nth(TROZO) {
                self.palabra(&resto[..corte], out);
                resto = &resto[corte..];
            }
            self.palabra(resto, out);
        });
    }

    /// WordPiece de una palabra (de hasta 100 caracteres).
    fn palabra(&self, palabra: &str, out: &mut Vec<u32>) {
        if palabra.chars().count() > TROZO {
            out.push(self.unk);
            return;
        }
        let marca = out.len();
        let mut a = 0;
        while a < palabra.len() {
            let mapa = if a == 0 {
                &self.inicio
            } else {
                &self.continuacion
            };
            let resto = &palabra[a..];
            let tope = resto.len().min(self.largo_pieza);
            let pieza = (1..=tope)
                .rev()
                .filter(|&f| resto.is_char_boundary(f))
                .find_map(|f| mapa.get(&resto[..f]).map(|&id| (id, f)));
            match pieza {
                Some((id, f)) => {
                    out.push(id);
                    a += f;
                }
                None => {
                    out.truncate(marca);
                    out.push(self.unk);
                    return;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tok() -> Tokenizador {
        let v = [
            ("[UNK]", 1, Clase::Agregado),
            ("[PAD]", 0, Clase::Agregado),
            ("can", 10, Clase::Inicio),
            ("ción", 11, Clase::Continuacion),
            ("canción", 12, Clase::Inicio),
            ("perro", 13, Clase::Inicio),
            ("s", 14, Clase::Continuacion),
            (",", 15, Clase::Inicio),
            ("¿", 16, Clase::Inicio),
            ("?", 17, Clase::Inicio),
            ("hola", 18, Clase::Inicio),
            ("一个", 20, Clase::Agregado),
            ("一", 21, Clase::Inicio),
            ("个", 22, Clase::Inicio),
            ("a", 23, Clase::Inicio),
            ("é", 24, Clase::Inicio),
        ];
        Tokenizador::new(v, 1)
    }

    fn ids(t: &Tokenizador, s: &str) -> Vec<u32> {
        let mut v = Vec::new();
        t.ids(s, &mut v);
        v
    }

    #[test]
    fn normaliza_sin_quitar_tildes() {
        let mut s = String::new();
        normalizar("Canción\tÉl\u{200b}x\u{0}一", &mut s);
        assert_eq!(s, "canción élx 一 ");
    }

    #[test]
    fn pretokeniza_espacios_y_puntuacion() {
        let mut v = Vec::new();
        pretokenizar("¿hola,  perro?«x»", |p| v.push(p));
        assert_eq!(v, ["¿", "hola", ",", "perro", "?", "«", "x", "»"]);
    }

    #[test]
    fn wordpiece_mas_largo_y_unk() {
        let t = tok();
        assert_eq!(ids(&t, "Canción"), [12]);
        assert_eq!(ids(&t, "perros"), [13, 14]);
        assert_eq!(ids(&t, "cancións"), [12, 14]);
        // Una parte desconocida vuelve [UNK] la palabra entera.
        assert_eq!(ids(&t, "perrox"), [1]);
        assert_eq!(ids(&t, "¿Hola, perro?"), [16, 18, 15, 13, 17]);
    }

    #[test]
    fn agregados_sobre_el_texto_crudo() {
        let t = tok();
        // «一个» es un token agregado; sin él, el normalizador separaría los ideogramas.
        assert_eq!(ids(&t, "hola一个perro"), [18, 20, 13]);
        assert_eq!(ids(&t, "一 个"), [21, 22]);
        assert_eq!(ids(&t, "x[UNK]a"), [1, 1, 23]);
    }

    #[test]
    fn trozos_de_cien_caracteres() {
        let t = tok();
        // 150 «a»: un trozo de 100 y otro de 50; ninguno está en el vocabulario.
        assert_eq!(ids(&t, &"a".repeat(150)), [1, 1]);
        assert_eq!(ids(&t, "a"), [23]);
        // Las tildes cuentan como un carácter.
        assert_eq!(ids(&t, "é"), [24]);
    }
}
