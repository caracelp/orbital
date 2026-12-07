//! Sintaxis de citas de Pandoc (081, research R5): `[@clave]`, `[véase @a, p. 23; @b]`,
//! `[-@clave]`, `@clave` narrativa y `@clave [p. 23]`. Solo la sintaxis: el formato de cada estilo
//! está en el crate `orbital-citas`.

use std::ops::Range;

/// Marca que el render pone delante de un `@` o un `[` escritos con barra (`\@`, `\[`): ese
/// carácter es literal y no abre una cita. [`buscar`] la reconoce y [`sin_escapes`] la saca.
pub const ESCAPE: char = '\u{E000}';

/// Una cita: un grupo entre corchetes o una cita narrativa.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cita {
    /// El texto original, para mostrarlo tal cual si falta la fuente.
    pub texto: String,
    /// `@clave` sin corchetes: «Pérez (2020)».
    pub narrativa: bool,
    pub items: Vec<ItemCita>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemCita {
    pub clave: String,
    /// El texto antes de la clave: «véase».
    pub prefijo: String,
    /// `(Pagina, "23")`, `(Capitulo, "2")`.
    pub localizador: Option<(Localizador, String)>,
    /// Lo que sigue después del localizador: «, con énfasis».
    pub sufijo: String,
    /// `-@clave`: sin el autor, solo el año.
    pub sin_autor: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Localizador {
    Pagina,
    Capitulo,
    Seccion,
    Volumen,
    Nota,
    Figura,
    Parte,
    Libro,
    Verso,
    Parrafo,
}

/// Términos reconocidos al principio del sufijo, en minúscula. Los más largos primero, para que
/// «páginas» no se lea como «p».
const TERMINOS: &[(&str, Localizador)] = &[
    ("páginas", Localizador::Pagina),
    ("página", Localizador::Pagina),
    ("pages", Localizador::Pagina),
    ("page", Localizador::Pagina),
    ("págs.", Localizador::Pagina),
    ("pág.", Localizador::Pagina),
    ("pp.", Localizador::Pagina),
    ("p.", Localizador::Pagina),
    ("capítulos", Localizador::Capitulo),
    ("capítulo", Localizador::Capitulo),
    ("chapters", Localizador::Capitulo),
    ("chapter", Localizador::Capitulo),
    ("caps.", Localizador::Capitulo),
    ("cap.", Localizador::Capitulo),
    ("chap.", Localizador::Capitulo),
    ("secciones", Localizador::Seccion),
    ("sección", Localizador::Seccion),
    ("sections", Localizador::Seccion),
    ("section", Localizador::Seccion),
    ("secs.", Localizador::Seccion),
    ("sec.", Localizador::Seccion),
    ("§§", Localizador::Seccion),
    ("§", Localizador::Seccion),
    ("volúmenes", Localizador::Volumen),
    ("volumen", Localizador::Volumen),
    ("volumes", Localizador::Volumen),
    ("volume", Localizador::Volumen),
    ("vols.", Localizador::Volumen),
    ("vol.", Localizador::Volumen),
    ("notas", Localizador::Nota),
    ("nota", Localizador::Nota),
    ("notes", Localizador::Nota),
    ("note", Localizador::Nota),
    ("nn.", Localizador::Nota),
    ("n.", Localizador::Nota),
    ("figuras", Localizador::Figura),
    ("figura", Localizador::Figura),
    ("figures", Localizador::Figura),
    ("figure", Localizador::Figura),
    ("figs.", Localizador::Figura),
    ("fig.", Localizador::Figura),
    ("partes", Localizador::Parte),
    ("parte", Localizador::Parte),
    ("parts", Localizador::Parte),
    ("part", Localizador::Parte),
    ("libros", Localizador::Libro),
    ("libro", Localizador::Libro),
    ("books", Localizador::Libro),
    ("book", Localizador::Libro),
    ("versos", Localizador::Verso),
    ("verso", Localizador::Verso),
    ("lines", Localizador::Verso),
    ("line", Localizador::Verso),
    ("vv.", Localizador::Verso),
    ("v.", Localizador::Verso),
    ("párrafos", Localizador::Parrafo),
    ("párrafo", Localizador::Parrafo),
    ("párrs.", Localizador::Parrafo),
    ("párr.", Localizador::Parrafo),
    ("paras.", Localizador::Parrafo),
    ("para.", Localizador::Parrafo),
];

/// Todas las citas de un tramo de texto plano (sin código: el render y el índice lo separan
/// antes), con su rango en bytes dentro de `texto`. Sale enseguida si no hay `@`.
pub fn buscar(texto: &str) -> Vec<(Range<usize>, Cita)> {
    let mut out = Vec::new();
    if !texto.as_bytes().contains(&b'@') {
        return out;
    }
    let b = texto.as_bytes();
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'[' if !escapado(texto, i) => {
                if let Some((fin, cita)) = grupo(texto, i) {
                    out.push((i..fin, cita));
                    i = fin;
                    continue;
                }
                // El texto de un enlace (`[@a](url)`, `[@a][ref]`) no tiene citas.
                if let Some(cierre) = texto[i + 1..].find(']')
                    && matches!(b.get(i + 1 + cierre + 1), Some(b'(' | b'['))
                    && !texto[i + 1..i + 1 + cierre].contains('[')
                {
                    i += 1 + cierre + 1;
                    continue;
                }
            }
            b'@' if puede_abrir_narrativa(texto, i) => {
                if let Some((fin, cita)) = narrativa(texto, i) {
                    out.push((i..fin, cita));
                    i = fin;
                    continue;
                }
            }
            _ => {}
        }
        i += 1;
    }
    out
}

/// Las claves citadas en un texto, sin repetir y en orden de aparición.
pub fn claves(texto: &str) -> Vec<Box<str>> {
    let mut out: Vec<Box<str>> = Vec::new();
    for (_, cita) in buscar(texto) {
        for item in cita.items {
            if !out.iter().any(|c| **c == *item.clave) {
                out.push(item.clave.into_boxed_str());
            }
        }
    }
    out
}

/// Las claves citadas en una nota Markdown entera, para el índice (081, `Doc::citas`): sin el
/// frontmatter, los bloques de código, el código en línea ni los escapes `\@` / `\[`. Sale
/// enseguida si la nota no tiene `@`.
pub fn claves_markdown(texto: &str) -> Vec<Box<str>> {
    if !texto.as_bytes().contains(&b'@') {
        return Vec::new();
    }
    let cuerpo = match crate::props::markdown::locate(texto) {
        Some(r) => &texto[r.end.min(texto.len())..],
        None => texto,
    };
    let mut out: Vec<Box<str>> = Vec::new();
    let mut cerca: Option<&str> = None;
    let mut linea_limpia = String::new();
    for linea in cuerpo.lines() {
        let t = linea.trim_start();
        if let Some(marca) = cerca {
            if t.starts_with(marca) {
                cerca = None;
            }
            continue;
        }
        if t.starts_with("```") {
            cerca = Some("```");
            continue;
        }
        if t.starts_with("~~~") {
            cerca = Some("~~~");
            continue;
        }
        if !linea.contains('@') || linea.starts_with("    ") || linea.starts_with('\t') {
            continue;
        }
        linea_limpia.clear();
        let mut en_codigo = false;
        let mut previo = ' ';
        for c in linea.chars() {
            if c == '`' {
                en_codigo = !en_codigo;
                linea_limpia.push(' ');
            } else if en_codigo {
                linea_limpia.push(' ');
            } else if previo == '\\' && matches!(c, '@' | '[') {
                linea_limpia.pop();
                linea_limpia.push(ESCAPE);
                linea_limpia.push(c);
            } else {
                linea_limpia.push(c);
            }
            previo = c;
        }
        for clave in claves(&linea_limpia) {
            if !out.contains(&clave) {
                out.push(clave);
            }
        }
    }
    out
}

/// El texto sin las marcas de [`ESCAPE`].
pub fn sin_escapes(texto: &str) -> std::borrow::Cow<'_, str> {
    if texto.contains(ESCAPE) {
        texto.replace(ESCAPE, "").into()
    } else {
        texto.into()
    }
}

fn escapado(texto: &str, i: usize) -> bool {
    texto[..i].ends_with(ESCAPE)
}

/// Un `@` abre una cita narrativa si no va pegado a una palabra (los correos no son citas), si
/// no está escapado y si no sigue a un `[` escapado (`\[@a]` es literal).
fn puede_abrir_narrativa(texto: &str, i: usize) -> bool {
    let antes = &texto[..i];
    match antes.chars().next_back() {
        None => true,
        Some(ESCAPE) => false,
        Some('[') => !escapado(texto, i - 1),
        Some(c) => !(c.is_alphanumeric() || matches!(c, '_' | '@' | '.' | '/' | '\\' | '-')),
    }
}

/// Lee una clave desde `i` (justo después del `@`). Devuelve la clave y dónde termina.
fn clave(texto: &str, i: usize) -> Option<(String, usize)> {
    let resto = &texto[i..];
    if let Some(dentro) = resto.strip_prefix('{') {
        let fin = dentro.find('}')?;
        let c = dentro[..fin].trim();
        return (!c.is_empty()).then(|| (c.to_owned(), i + 1 + fin + 1));
    }
    let mut chars = resto.char_indices().peekable();
    let (_, primero) = *chars.peek()?;
    if !(primero.is_alphanumeric() || primero == '_') {
        return None;
    }
    let mut fin = 0;
    while let Some((pos, c)) = chars.next() {
        // La puntuación interna vale solo si la sigue una letra o un dígito: `doe:99`, pero no
        // el punto final de `@doe.`.
        let interna = ":.#$%&-+?<>~/".contains(c)
            && chars
                .peek()
                .is_some_and(|&(_, n)| n.is_alphanumeric() || n == '_');
        if c.is_alphanumeric() || c == '_' || interna {
            fin = pos + c.len_utf8();
        } else {
            break;
        }
    }
    Some((resto[..fin].to_owned(), i + fin))
}

/// `[…]` con uno o más ítems separados por `;`, cada uno con su `@clave`.
fn grupo(texto: &str, inicio: usize) -> Option<(usize, Cita)> {
    let resto = &texto[inicio + 1..];
    let cierre = resto.find(']')?;
    let dentro = &resto[..cierre];
    if dentro.contains('[') || !dentro.contains('@') {
        return None;
    }
    let fin = inicio + 1 + cierre + 1;
    // `[@a](url)` y `[@a][ref]` son enlaces, no citas.
    if matches!(texto.as_bytes().get(fin), Some(b'(' | b'[')) {
        return None;
    }
    let base = inicio + 1;
    let mut items = Vec::new();
    let mut desde = 0;
    for parte in dentro.split(';') {
        items.push(item(texto, base + desde, parte)?);
        desde += parte.len() + 1;
    }
    Some((
        fin,
        Cita {
            texto: sin_escapes(&texto[inicio..fin]).into_owned(),
            narrativa: false,
            items,
        },
    ))
}

/// Un ítem de un grupo: `prefijo @clave sufijo` o `prefijo -@clave sufijo`.
fn item(texto: &str, base: usize, parte: &str) -> Option<ItemCita> {
    let mut busca = 0;
    let arroba = loop {
        let rel = parte[busca..].find('@')? + busca;
        let previo = parte[..rel].chars().next_back();
        let ok = match previo {
            None => true,
            Some('-') => parte[..rel - 1]
                .chars()
                .next_back()
                .is_none_or(char::is_whitespace),
            Some(c) => c.is_whitespace(),
        };
        if ok && !escapado(texto, base + rel) {
            break rel;
        }
        busca = rel + 1;
    };
    let sin_autor = parte[..arroba].ends_with('-')
        && parte[..arroba - 1]
            .chars()
            .next_back()
            .is_none_or(char::is_whitespace);
    let fin_prefijo = if sin_autor { arroba - 1 } else { arroba };
    let (clave, fin) = clave(texto, base + arroba + 1)?;
    let sufijo = &texto[fin..base + parte.len()];
    let (localizador, sufijo) = localizador(sufijo);
    Some(ItemCita {
        clave,
        prefijo: sin_escapes(parte[..fin_prefijo].trim()).into_owned(),
        localizador,
        sufijo,
        sin_autor,
    })
}

/// `@clave` y, si sigue, ` [p. 23]`.
fn narrativa(texto: &str, inicio: usize) -> Option<(usize, Cita)> {
    let (clave, mut fin) = clave(texto, inicio + 1)?;
    let mut localizador_y_sufijo = (None, String::new());
    if let Some(r) = texto[fin..].strip_prefix(" [")
        && let Some(cierre) = r.find(']')
        && !r[..cierre].contains(['@', '['])
        && !matches!(
            texto.as_bytes().get(fin + 2 + cierre + 1),
            Some(b'(' | b'[')
        )
    {
        localizador_y_sufijo = localizador(&r[..cierre]);
        fin += 2 + cierre + 1;
    }
    let (localizador, sufijo) = localizador_y_sufijo;
    Some((
        fin,
        Cita {
            texto: sin_escapes(&texto[inicio..fin]).into_owned(),
            narrativa: true,
            items: vec![ItemCita {
                clave,
                prefijo: String::new(),
                localizador,
                sufijo,
                sin_autor: false,
            }],
        },
    ))
}

/// Separa el localizador del principio del sufijo: `", p. 23, con énfasis"` →
/// `(Pagina, "23")` y `", con énfasis"`. Un número solo es una página.
fn localizador(sufijo: &str) -> (Option<(Localizador, String)>, String) {
    let limpio = sin_escapes(sufijo);
    let s = limpio.trim_start();
    let s = s.strip_prefix(',').unwrap_or(s).trim_start();
    let minus = s.to_lowercase();
    let mut tipo = None;
    let mut resto = s;
    for (termino, loc) in TERMINOS {
        if minus.starts_with(termino) {
            let tras = &s[termino.len()..];
            // «p.» puede ir pegado al número; las palabras necesitan un espacio.
            let pegado_ok = termino.ends_with('.') || termino.starts_with('§');
            if tras.starts_with(' ') || (pegado_ok && tras.starts_with(|c: char| c.is_numeric())) {
                tipo = Some(*loc);
                resto = tras.trim_start();
                break;
            }
        }
    }
    let (valor, despues) = valor_localizador(resto);
    match (tipo, valor.is_empty()) {
        (Some(t), false) => (Some((t, valor.to_owned())), despues.to_owned()),
        (None, false) => (
            Some((Localizador::Pagina, valor.to_owned())),
            despues.to_owned(),
        ),
        _ => (None, limpio.trim().to_owned()),
    }
}

/// El valor de un localizador: números (también romanos en minúscula), rangos y listas
/// (`23`, `23-25`, `23–25`, `xii`, `3, 7`). Devuelve el valor y lo que queda.
fn valor_localizador(s: &str) -> (&str, &str) {
    let b = s.as_bytes();
    if !b
        .first()
        .is_some_and(|c| c.is_ascii_digit() || b"ivxlc".contains(c))
    {
        return ("", s);
    }
    let mut fin = 0;
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c.is_ascii_alphanumeric() {
            i += 1;
            fin = i;
        } else if c == b'-' || c == b'/' {
            i += 1;
        } else if s[i..].starts_with('–') {
            i += '–'.len_utf8();
        } else if c == b','
            && s[i + 1..]
                .trim_start()
                .starts_with(|d: char| d.is_ascii_digit())
        {
            i += 1;
            while b.get(i) == Some(&b' ') {
                i += 1;
            }
        } else {
            break;
        }
    }
    let valor = &s[..fin];
    // Una palabra que empieza con una letra romana («con») no es un localizador.
    if valor.starts_with(|c: char| c.is_ascii_alphabetic())
        && !valor.bytes().all(|c| b"ivxlcdm".contains(&c))
    {
        return ("", s);
    }
    (valor, &s[fin..])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn una(texto: &str) -> Cita {
        let mut v = buscar(texto);
        assert_eq!(v.len(), 1, "{texto}: {v:?}");
        v.pop().unwrap().1
    }

    fn item(clave: &str) -> ItemCita {
        ItemCita {
            clave: clave.into(),
            prefijo: String::new(),
            localizador: None,
            sufijo: String::new(),
            sin_autor: false,
        }
    }

    #[test]
    fn grupo_simple_y_con_localizador() {
        let c = una("Según [@perez2020].");
        assert!(!c.narrativa);
        assert_eq!(c.texto, "[@perez2020]");
        assert_eq!(c.items, vec![item("perez2020")]);

        let c = una("[@perez2020, p. 23]");
        assert_eq!(
            c.items[0].localizador,
            Some((Localizador::Pagina, "23".into()))
        );
        assert_eq!(c.items[0].sufijo, "");

        let c = una("[@perez2020, pp. 23-25]");
        assert_eq!(
            c.items[0].localizador,
            Some((Localizador::Pagina, "23-25".into()))
        );
        let c = una("[@x, 23]");
        assert_eq!(
            c.items[0].localizador,
            Some((Localizador::Pagina, "23".into()))
        );
    }

    #[test]
    fn prefijo_sufijo_y_varios() {
        let c = una("[véase @perez2020, cap. 2]");
        assert_eq!(c.items[0].prefijo, "véase");
        assert_eq!(
            c.items[0].localizador,
            Some((Localizador::Capitulo, "2".into()))
        );

        let c = una("[@perez2020; @callen1985]");
        assert_eq!(c.items, vec![item("perez2020"), item("callen1985")]);

        let c = una("[@a, p. 4, con énfasis; también @b]");
        assert_eq!(c.items[0].sufijo, ", con énfasis");
        assert_eq!(c.items[1].prefijo, "también");

        let c = una("[@a, con énfasis]");
        assert_eq!(c.items[0].localizador, None);
        assert_eq!(c.items[0].sufijo, ", con énfasis");
    }

    #[test]
    fn sin_autor_y_narrativa() {
        let c = una("[-@perez2020]");
        assert!(c.items[0].sin_autor);
        assert_eq!(c.items[0].prefijo, "");

        let c = una("Como dice @perez2020, el sistema…");
        assert!(c.narrativa);
        assert_eq!(c.texto, "@perez2020");

        let c = una("@perez2020 [p. 23] sostiene");
        assert!(c.narrativa);
        assert_eq!(c.texto, "@perez2020 [p. 23]");
        assert_eq!(
            c.items[0].localizador,
            Some((Localizador::Pagina, "23".into()))
        );
    }

    #[test]
    fn claves_puntuacion_y_llaves() {
        assert_eq!(una("Ver @perez2020.").items[0].clave, "perez2020");
        assert_eq!(una("(@doe:99, dijo)").items[0].clave, "doe:99");
        assert_eq!(
            una("[@{clave con espacios}]").items[0].clave,
            "clave con espacios"
        );
        assert_eq!(una("@a.b.c?").items[0].clave, "a.b.c");
        assert_eq!(
            claves("[@a; @b] y @a, y @c"),
            vec!["a".into(), "b".into(), "c".into()] as Vec<Box<str>>
        );
    }

    #[test]
    fn lo_que_no_es_cita() {
        assert!(buscar("escribime a ana@example.org").is_empty());
        assert!(buscar("sin arroba [x]").is_empty());
        assert!(buscar("[@a](https://example.org)").is_empty());
        assert!(buscar("@ suelto").is_empty());
        assert!(buscar("[@]").is_empty());
        // Escapes, como los marca el render.
        assert!(buscar(&format!("{ESCAPE}@x")).is_empty());
        assert!(buscar(&format!("{ESCAPE}[@x]")).is_empty());
        assert!(claves("").is_empty());
    }

    #[test]
    fn claves_de_una_nota() {
        let nota = "---\ncorreo: \"@frontmatter\"\n---\nTexto [@a, p. 2] y @b.\n\n```\n[@codigo]\n```\n`@enlinea` \\@escapada \\[@tambien] [@c; @a]\n    @indentado\n";
        assert_eq!(
            claves_markdown(nota),
            vec!["a".into(), "b".into(), "c".into()] as Vec<Box<str>>
        );
        assert!(claves_markdown("sin arrobas").is_empty());
    }

    #[test]
    fn rangos() {
        let t = "Uno [@a] y dos @b.";
        let v = buscar(t);
        assert_eq!(&t[v[0].0.clone()], "[@a]");
        assert_eq!(&t[v[1].0.clone()], "@b");
    }
}
