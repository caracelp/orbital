//! Bloques de spoiler (`spoiler`, `spoiler-markdown`, `spoiler-env`) (067).
//!
//! Sin HTML ni JavaScript en disco: el archivo conserva el bloque cercado estándar y Orbital lo
//! oculta/revela de forma nativa en Lectura, Dividida, OnStage y al exportar HTML.

use crate::render::{Block, render_markdown};

/// Tipo de bloque spoiler.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpoilerKind {
    /// ```` ```spoiler ````: texto plano ocultable.
    Texto,
    /// ```` ```spoiler-markdown ````: Markdown completo ocultable.
    Markdown,
    /// ```` ```spoiler-env ````: pares `CLAVE=VALOR` con secretos ocultables.
    Env,
}

/// Bloque spoiler analizado.
#[derive(Clone, Debug, PartialEq)]
pub struct Spoiler {
    pub kind: SpoilerKind,
    /// Texto fuente del interior del bloque (lo que copia «Copiar»).
    pub raw: String,
    /// Bloques Markdown internos cuando `kind == SpoilerKind::Markdown`.
    pub body: Vec<Block>,
    /// Pares `(clave, valor)` cuando `kind == SpoilerKind::Env`.
    pub env: Vec<(String, String)>,
}

/// Reconoce los lenguajes de bloque spoiler.
pub fn es_lenguaje(lang: &str) -> Option<SpoilerKind> {
    match lang.trim().to_ascii_lowercase().as_str() {
        "spoiler" => Some(SpoilerKind::Texto),
        "spoiler-markdown" | "spoiler-md" => Some(SpoilerKind::Markdown),
        "spoiler-env" => Some(SpoilerKind::Env),
        _ => None,
    }
}

/// Analiza un bloque spoiler según su tipo.
pub fn parse(kind: SpoilerKind, raw: &str) -> Spoiler {
    let clean = raw.trim_end_matches('\n').to_owned();
    let (body, env) = match kind {
        SpoilerKind::Texto => (Vec::new(), Vec::new()),
        SpoilerKind::Markdown => (render_markdown(&clean).blocks, Vec::new()),
        SpoilerKind::Env => (Vec::new(), parse_env(&clean)),
    };
    Spoiler {
        kind,
        raw: clean,
        body,
        env,
    }
}

/// Analiza pares `CLAVE=VALOR` (ignora líneas vacías y comentarios `#`; soporta valores entre
/// backticks `` `...` `` o comillas `"..."` / `'...'`, incluso multilínea).
pub fn parse_env(raw: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let lines: Vec<&str> = raw.lines().collect();
    let mut i = 0;
    while i < lines.len() {
        let trimmed = lines[i].trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            i += 1;
            continue;
        }
        let Some((k, v_start)) = trimmed.split_once('=') else {
            i += 1;
            continue;
        };
        let key = k.trim();
        if key.is_empty() {
            i += 1;
            continue;
        }
        let v_raw = v_start.trim_start();
        let delim = v_raw
            .chars()
            .next()
            .filter(|c| matches!(c, '`' | '"' | '\''));
        if let Some(d) = delim {
            let after_open = &v_raw[d.len_utf8()..];
            if let Some(end_pos) = after_open.find(d) {
                out.push((key.to_owned(), after_open[..end_pos].to_owned()));
                i += 1;
            } else {
                // Valor multilínea hasta el cierre `d`.
                let mut acc = String::from(after_open);
                i += 1;
                while i < lines.len() {
                    let l = lines[i];
                    if let Some(end_pos) = l.find(d) {
                        acc.push('\n');
                        acc.push_str(&l[..end_pos]);
                        i += 1;
                        break;
                    }
                    acc.push('\n');
                    acc.push_str(l);
                    i += 1;
                }
                out.push((key.to_owned(), acc));
            }
        } else {
            out.push((key.to_owned(), v_raw.trim_end().to_owned()));
            i += 1;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::{BlockKind, Inline};

    #[test]
    fn parsea_env_simple_y_multilinea() {
        let raw = "\
# comentario
API_KEY=secreto123
TOKEN=\"valor con espacios\"
CERT=`linea 1
linea 2`
";
        let env = parse_env(raw);
        assert_eq!(
            env,
            vec![
                ("API_KEY".into(), "secreto123".into()),
                ("TOKEN".into(), "valor con espacios".into()),
                ("CERT".into(), "linea 1\nlinea 2".into()),
            ]
        );
    }

    #[test]
    fn render_bloques_y_spoilers_en_linea() {
        let md = "\
Un texto con ||secreto **oculto**|| y \\||literal||.

```spoiler
Respuesta secreta
```

```spoiler-markdown
## Título oculto
- Ítem 1
```

```spoiler-env
CLAVE=1234
```
";
        let doc = render_markdown(md);
        assert!(matches!(
            &doc.blocks[0].kind,
            BlockKind::Paragraph(inls) if inls.iter().any(|i| matches!(i, Inline::Spoiler(_)))
        ));
        assert!(matches!(
            &doc.blocks[1].kind,
            BlockKind::Spoiler(s) if s.kind == SpoilerKind::Texto && s.raw == "Respuesta secreta"
        ));
        assert!(matches!(
            &doc.blocks[2].kind,
            BlockKind::Spoiler(s) if s.kind == SpoilerKind::Markdown && s.body.len() == 2
        ));
        assert!(matches!(
            &doc.blocks[3].kind,
            BlockKind::Spoiler(s) if s.kind == SpoilerKind::Env && s.env == vec![("CLAVE".into(), "1234".into())]
        ));
    }
}
