//! Lectura y escritura de BibTeX/BibLaTeX sin dependencias adicionales.
use crate::{
    fecha::Fecha,
    persona::Persona,
    registro::{Lectura, ProblemaLectura, Registro, Valor},
};
use std::collections::HashMap;

struct Parser<'a> {
    text: &'a str,
    pos: usize,
    macros: HashMap<String, String>,
}
impl Parser<'_> {
    fn peek(&self) -> Option<char> {
        self.text[self.pos..].chars().next()
    }
    fn take(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.pos += c.len_utf8();
        Some(c)
    }
    fn space(&mut self) {
        loop {
            while self.peek().is_some_and(char::is_whitespace) {
                self.take();
            }
            if self.peek() != Some('%') {
                break;
            }
            while self.take().is_some_and(|c| c != '\n') {}
        }
    }
    fn word(&mut self) -> String {
        self.space();
        let start = self.pos;
        while self
            .peek()
            .is_some_and(|c| !c.is_whitespace() && !"=,{}()#\"".contains(c))
        {
            self.take();
        }
        self.text[start..self.pos].to_owned()
    }
    fn expect(&mut self, c: char) -> Result<(), String> {
        self.space();
        if self.take() == Some(c) {
            Ok(())
        } else {
            Err(format!("Se esperaba «{c}»"))
        }
    }
    fn group(&mut self, end: char) -> Result<String, String> {
        let start = self.pos;
        let mut depth = 0;
        while let Some(c) = self.take() {
            match c {
                '\\' => {
                    self.take();
                }
                '{' => depth += 1,
                '}' if depth > 0 => depth -= 1,
                _ if c == end && depth == 0 => {
                    return Ok(self.text[start..self.pos - c.len_utf8()].to_owned());
                }
                _ => {}
            }
        }
        Err("Valor sin cerrar".into())
    }
    fn value(&mut self) -> Result<String, String> {
        let mut out = String::new();
        loop {
            self.space();
            let v = match self.peek() {
                Some('{') => {
                    self.take();
                    self.group('}')?
                }
                Some('"') => {
                    self.take();
                    self.group('"')?
                }
                Some(_) => {
                    let w = self.word();
                    if w.is_empty() {
                        return Err("Falta el valor".into());
                    }
                    if w.chars().all(|c| c.is_ascii_digit()) {
                        w
                    } else {
                        self.macros
                            .get(&w.to_lowercase())
                            .cloned()
                            .ok_or_else(|| format!("Macro desconocida: {w}"))?
                    }
                }
                None => return Err("Falta el valor".into()),
            };
            out.push_str(&v);
            self.space();
            if self.peek() != Some('#') {
                break;
            }
            self.take();
        }
        Ok(out)
    }
    fn entry(&mut self) -> Result<Option<Registro>, String> {
        let kind = self.word().to_lowercase();
        self.space();
        let end = match self.take() {
            Some('{') => '}',
            Some('(') => ')',
            _ => return Err("Falta la apertura de entrada".into()),
        };
        if kind == "comment" {
            self.group(end)?;
            return Ok(None);
        }
        if kind == "preamble" {
            self.value()?;
            self.expect(end)?;
            return Ok(None);
        }
        if kind == "string" {
            let name = self.word().to_lowercase();
            self.expect('=')?;
            let value = self.value()?;
            self.macros.insert(name, value);
            self.space();
            if self.peek() == Some(',') {
                self.take();
            }
            self.expect(end)?;
            return Ok(None);
        }
        let key = self.word();
        if key.is_empty() {
            return Err("Falta la clave".into());
        }
        self.expect(',')?;
        let mut fields = Vec::new();
        loop {
            self.space();
            if self.peek() == Some(end) {
                self.take();
                break;
            }
            let name = self.word().to_lowercase();
            if name.is_empty() {
                return Err("Falta el campo".into());
            }
            self.expect('=')?;
            let value = self.value()?;
            if let Some((_, old)) = fields.iter_mut().find(|(n, _)| n == &name) {
                *old = value
            } else {
                fields.push((name, value));
            }
            self.space();
            if self.peek() == Some(',') {
                self.take();
            } else if self.peek() != Some(end) {
                return Err("Falta una coma".into());
            }
        }
        Ok(Some(convert(key, &kind, fields)))
    }
}

pub fn leer(texto: &str) -> Lectura {
    let mut p = Parser {
        text: texto,
        pos: 0,
        macros: HashMap::new(),
    };
    for (i, m) in [
        "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
    ]
    .iter()
    .enumerate()
    {
        p.macros.insert((*m).into(), format!("{:02}", i + 1));
    }
    let mut result = Lectura::default();
    while p.pos < texto.len() {
        p.space();
        if p.peek() != Some('@') {
            p.take();
            continue;
        }
        let start = p.pos;
        p.take();
        if let Err(message) = p.entry().map(|r| {
            if let Some(r) = r {
                result.registros.push(r)
            }
        }) {
            result.problemas.push(ProblemaLectura {
                linea: texto[..start].bytes().filter(|b| *b == b'\n').count() + 1,
                clave: None,
                mensaje: message,
            });
            // Recuperar desde el comienzo de la entrada: incluso una llave sin cerrar puede consumir EOF.
            p.pos = start + 1;
            if let Some(next) = texto[p.pos..].find('@') {
                p.pos += next
            } else {
                break;
            }
        }
    }
    result
}
fn convert(key: String, kind: &str, fields: Vec<(String, String)>) -> Registro {
    let get = |n: &str| fields.iter().find(|(k, _)| k == n).map(|(_, v)| v.as_str());
    let tipo = match kind {
        "book" | "collection" => "book",
        "incollection" | "inbook" => "chapter",
        "article" => match get("entrysubtype") {
            Some("newspaper") => "article-newspaper",
            Some("magazine") => "article-magazine",
            _ => "article-journal",
        },
        "inproceedings" | "conference" => "paper-conference",
        "phdthesis" | "mastersthesis" | "thesis" => "thesis",
        "techreport" | "report" => "report",
        "online" if get("journaltitle").is_some() => "article-newspaper",
        "online" => "webpage",
        "misc"
            if get("url").is_some() && get("publisher").is_none() && get("journal").is_none() =>
        {
            "webpage"
        }
        _ => "manuscript",
    }
    .to_owned();
    let date = get("date").map(str::to_owned).or_else(|| {
        get("year").map(|y| {
            let mut d = y.to_owned();
            if let Some(m) = get("month") {
                d.push('-');
                d.push_str(m);
            }
            d
        })
    });
    let mut r = Registro {
        clave: key,
        tipo,
        campos: Vec::new(),
    };
    for (name, value) in fields {
        if matches!(name.as_str(), "year" | "month" | "date") {
            continue;
        }
        if name == "entrysubtype" && matches!(value.as_str(), "newspaper" | "magazine") {
            continue;
        }
        let mapped = match name.as_str() {
            "journal" | "journaltitle" | "booktitle" => "container-title",
            "address" | "location" => "publisher-place",
            "school" | "institution" => "publisher",
            "pages" => "page",
            "doi" => "DOI",
            "url" => "URL",
            "isbn" => "ISBN",
            "issn" => "ISSN",
            "urldate" => "accessed",
            "type" => "genre",
            "series" => "collection-title",
            "number" if r.tipo.starts_with("article-") => "issue",
            _ => &name,
        }
        .to_owned();
        let decoded = decode(&value);
        let v = match mapped.as_str() {
            "author" | "editor" | "translator" => Valor::Personas(persons(&value)),
            "accessed" => Valor::Fecha(Fecha::leer(&decoded).unwrap_or(Fecha::Literal(decoded))),
            "page" => Valor::Texto(decoded.replace('–', "-").replace("--", "-")),
            "DOI" => Valor::Texto(decoded.trim_start_matches("https://doi.org/").to_owned()),
            _ => Valor::Texto(decoded),
        };
        if let Some((_, old)) = r.campos.iter_mut().find(|(n, _)| n == &mapped) {
            *old = v
        } else {
            r.campos.push((mapped, v));
        }
    }
    if let Some(d) = date.and_then(|d| Fecha::leer(&decode(&d))) {
        r.campos.push(("issued".into(), Valor::Fecha(d)));
    }
    r
}
fn persons(s: &str) -> Vec<Persona> {
    let mut parts = Vec::new();
    let mut depth = 0;
    let mut start = 0;
    let mut escaped = false;
    for (i, c) in s.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if c == '\\' {
            escaped = true;
            continue;
        }
        if c == '{' {
            depth += 1
        } else if c == '}' {
            depth -= 1
        } else if depth == 0 && s[i..].starts_with(" and ") {
            parts.push(&s[start..i]);
            start = i + 5;
        }
    }
    parts.push(&s[start..]);
    parts
        .into_iter()
        .filter_map(|p| {
            let p = p.trim();
            if p.starts_with('{') && p.ends_with('}') {
                return Some(Persona::Institucional(decode(&p[1..p.len() - 1])));
            }
            let d = decode(p);
            if d.contains(',') {
                return Persona::leer(&d);
            }
            let words: Vec<_> = d.split_whitespace().collect();
            let last = words.len().checked_sub(1)?;
            let split = words[..last]
                .iter()
                .position(|w| w.chars().next().is_some_and(char::is_lowercase))
                .unwrap_or(last);
            Persona::leer(&format!(
                "{}, {}",
                words[split..].join(" "),
                words[..split].join(" ")
            ))
        })
        .collect()
}
fn decode(s: &str) -> String {
    let mut it = s.chars().peekable();
    let mut out = String::new();
    while let Some(c) = it.next() {
        match c {
            '{' | '}' => {}
            '~' => out.push(' '),
            '-' if it.peek() == Some(&'-') => {
                it.next();
                if it.peek() == Some(&'-') {
                    it.next();
                    out.push('—')
                } else {
                    out.push('–')
                }
            }
            '\\' => {
                let Some(c) = it.next() else {
                    out.push('\\');
                    break;
                };
                if "'`^\"~cvu=.Hr".contains(c)
                    && !(c.is_ascii_alphabetic()
                        && it.peek().is_some_and(char::is_ascii_alphabetic))
                {
                    while it.peek().is_some_and(|c| *c == '{' || c.is_whitespace()) {
                        it.next();
                    }
                    let mut base = it.next().unwrap_or(' ');
                    if base == '\\' {
                        base = it.next().unwrap_or(' ');
                        if base == 'i' {
                            base = 'i'
                        } else if base == 'j' {
                            base = 'j'
                        }
                    }
                    out.push_str(&accent(c, base));
                } else if c.is_alphabetic() {
                    let mut cmd = c.to_string();
                    while it.peek().is_some_and(|c| c.is_ascii_alphabetic()) {
                        cmd.push(it.next().unwrap());
                    }
                    out.push_str(match cmd.as_str() {
                        "ss" => "ß",
                        "o" => "ø",
                        "O" => "Ø",
                        "ae" => "æ",
                        "AE" => "Æ",
                        "l" => "ł",
                        "L" => "Ł",
                        "i" => "ı",
                        "j" => "ȷ",
                        "textbackslash" => "\\",
                        "textasciitilde" => "~",
                        "textasciicircum" => "^",
                        _ => "",
                    });
                } else {
                    out.push(c)
                }
            }
            _ => out.push(c),
        }
    }
    out
}
fn accent(mark: char, base: char) -> String {
    let (plain, composed) = match mark {
        '\'' => ("aAeEiIoOuUyYcCnNsSzZ", "áÁéÉíÍóÓúÚýÝćĆńŃśŚźŹ"),
        '`' => ("aAeEiIoOuU", "àÀèÈìÌòÒùÙ"),
        '^' => ("aAeEiIoOuUjJ", "âÂêÊîÎôÔûÛĵĴ"),
        '"' => ("aAeEiIoOuUyY", "äÄëËïÏöÖüÜÿŸ"),
        '~' => ("aAnNoO", "ãÃñÑõÕ"),
        'c' => ("cCsS", "çÇşŞ"),
        'v' => ("sSzZcCrRnNeE", "šŠžŽčČřŘňŇěĚ"),
        'u' => ("aAgG", "ăĂğĞ"),
        '=' => ("aAeEiIoOuU", "āĀēĒīĪōŌūŪ"),
        '.' => ("zZeEgG", "żŻėĖġĠ"),
        'H' => ("oOuU", "őŐűŰ"),
        'r' => ("aAuU", "åÅůŮ"),
        _ => ("", ""),
    };
    plain
        .chars()
        .position(|c| c == base)
        .and_then(|i| composed.chars().nth(i))
        .map(|c| c.to_string())
        .unwrap_or_else(|| {
            let combining = match mark {
                '\'' => '\u{301}',
                '`' => '\u{300}',
                '^' => '\u{302}',
                '"' => '\u{308}',
                '~' => '\u{303}',
                'c' => '\u{327}',
                'v' => '\u{30c}',
                'u' => '\u{306}',
                '=' => '\u{304}',
                '.' => '\u{307}',
                'H' => '\u{30b}',
                _ => '\u{30a}',
            };
            format!("{base}{combining}")
        })
}
fn escape(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\textbackslash{}"),
            '~' => out.push_str("\\textasciitilde{}"),
            '^' => out.push_str("\\textasciicircum{}"),
            c if "{}%&$#_".contains(c) => {
                out.push('\\');
                out.push(c)
            }
            _ => out.push(c),
        }
    }
    out
}
pub fn escribir(registros: &[Registro]) -> String {
    let mut out = String::new();
    for r in registros {
        let kind = match r.tipo.as_str() {
            "book" => "book",
            "chapter" => "incollection",
            "article-journal" | "article-newspaper" | "article-magazine" => "article",
            "paper-conference" => "inproceedings",
            "thesis" => "thesis",
            "report" => "report",
            "webpage" => "online",
            _ => "unpublished",
        };
        out.push_str(&format!("@{kind}{{{},\n", r.clave));
        if matches!(r.tipo.as_str(), "article-newspaper" | "article-magazine") {
            out.push_str(&format!(
                "  entrysubtype = {{{}}},\n",
                r.tipo.strip_prefix("article-").unwrap()
            ));
        }
        for (n, v) in &r.campos {
            let name = match n.as_str() {
                "container-title" if r.tipo.starts_with("article-") => "journaltitle",
                "container-title" => "booktitle",
                "publisher-place" => "location",
                "collection-title" => "series",
                "page" => "pages",
                "issued" => "date",
                "accessed" => "urldate",
                "genre" => "type",
                "issue" => "number",
                _ => n,
            };
            let text = match v {
                Valor::Texto(t) => escape(t),
                Valor::Fecha(d) => escape(&d.escribir()),
                Valor::Personas(ps) => ps
                    .iter()
                    .map(|p| match p {
                        Persona::Institucional(t) => format!("{{{}}}", escape(t)),
                        _ => escape(&p.escribir()),
                    })
                    .collect::<Vec<_>>()
                    .join(" and "),
            };
            out.push_str(&format!("  {name} = {{{text}}},\n"));
            if n == "issued"
                && let Valor::Fecha(d) = v
                && let Some(year) = d.anio()
            {
                out.push_str(&format!("  year = {{{year:04}}},\n"));
            }
        }
        out.push_str("}\n\n");
    }
    out
}
