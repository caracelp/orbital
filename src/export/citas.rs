//! Citas del exportador: conserva el resto del fuente y comparte el formato con Lectura.
use orbital_vault::{
    SearchIndex,
    props::PropEntry,
    render::{Block, BlockKind, Generated, GeneratedKind, Inline, RenderDoc},
};
use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};
use std::ops::Range;

pub(super) const CSS: &str = ".bibliografia>p{padding-left:2em;text-indent:-2em}.bibliografia>ol{padding-left:2em}.bibliografia li{padding-left:0.3em;margin-bottom:0.75em}";

fn paragraph(text: &str, source: Range<usize>) -> Option<Block> {
    let found = orbital_vault::citas::buscar(text);
    if found.is_empty() {
        return None;
    }
    let mut inlines = Vec::new();
    let mut end = 0;
    for (range, cita) in found {
        inlines.push(Inline::Text(
            orbital_vault::citas::sin_escapes(&text[end..range.start]).into_owned(),
        ));
        inlines.push(Inline::Cita(Box::new(cita)));
        end = range.end;
    }
    inlines.push(Inline::Text(
        orbital_vault::citas::sin_escapes(&text[end..]).into_owned(),
    ));
    Some(Block {
        kind: BlockKind::Paragraph(inlines),
        source,
        line: 0,
        id: None,
    })
}
fn generated(raw: String, source: Range<usize>) -> Block {
    Block {
        kind: BlockKind::Generated(Generated {
            kind: GeneratedKind::Bibliografia,
            params: Vec::new(),
            raw,
            source: source.clone(),
        }),
        source,
        line: 0,
        id: None,
    }
}
fn is_bib(lang: &str) -> bool {
    matches!(
        lang,
        "bibliografia" | "bibliografía" | "referencias" | "bibliography"
    )
}

pub(super) fn markdown(text: &str, index: Option<&SearchIndex>, yaml: &[PropEntry]) -> String {
    if index.is_none() || (!text.contains('@') && !text.contains("```") && !text.contains("~~~")) {
        return text.into();
    }
    let mut blocks = Vec::new();
    let mut run = String::new();
    let mut range = 0..0;
    let mut excluded = 0usize;
    let mut bib: Option<(Range<usize>, String)> = None;
    let flush = |run: &mut String, range: &Range<usize>, blocks: &mut Vec<Block>| {
        if let Some(b) = paragraph(run, range.clone()) {
            blocks.push(b);
        }
        run.clear();
    };
    for (event, r) in Parser::new_ext(
        text,
        Options::ENABLE_TABLES
            | Options::ENABLE_STRIKETHROUGH
            | Options::ENABLE_MATH
            | Options::ENABLE_FOOTNOTES,
    )
    .into_offset_iter()
    {
        if let Some((source, raw)) = &mut bib {
            match event {
                Event::Text(t) => raw.push_str(&t),
                Event::End(TagEnd::CodeBlock) => {
                    source.end = r.end;
                    let (source, raw) = bib.take().unwrap();
                    blocks.push(generated(raw, source));
                }
                _ => {}
            }
            continue;
        }
        match event {
            Event::Text(t) if excluded == 0 => {
                let preceding = text[..r.start]
                    .bytes()
                    .rev()
                    .take_while(|b| *b == b'\\')
                    .count();
                let escaped = t.starts_with(['@', '['])
                    && (text[r.clone()].starts_with('\\') || preceding % 2 == 1);
                if run.is_empty() {
                    range.start = if escaped && preceding % 2 == 1 {
                        r.start - 1
                    } else {
                        r.start
                    };
                }
                range.end = r.end;
                if escaped {
                    run.push(orbital_vault::citas::ESCAPE);
                }
                run.push_str(&t);
            }
            event => {
                flush(&mut run, &range, &mut blocks);
                match event {
                    Event::Start(Tag::CodeBlock(pulldown_cmark::CodeBlockKind::Fenced(
                        ref lang,
                    ))) if is_bib(lang.trim()) => bib = Some((r, String::new())),
                    Event::Start(Tag::CodeBlock(_) | Tag::Link { .. } | Tag::Image { .. }) => {
                        excluded += 1
                    }
                    Event::End(TagEnd::CodeBlock | TagEnd::Link | TagEnd::Image) => {
                        excluded = excluded.saturating_sub(1)
                    }
                    _ => {}
                }
            }
        }
    }
    flush(&mut run, &range, &mut blocks);
    apply(text, blocks, index, yaml, false)
}

pub(super) fn html(text: &str, index: Option<&SearchIndex>) -> String {
    if index.is_none() {
        return text.into();
    }
    let yaml = orbital_vault::props::html::scan(text)
        .block
        .and_then(|r| orbital_vault::props::yaml::parse_block(&text[r]).ok())
        .unwrap_or_default();
    let mut blocks = Vec::new();
    let body = orbital_vault::html_edit::body_range(text).unwrap_or(0..text.len());
    for r in orbital_formulas::html::tramos(text) {
        if r.start < body.start || r.end > body.end {
            continue;
        }
        let decoded = orbital_vault::html_text::decode_entities(&text[r.clone()]);
        let decoded = decoded
            .replace("\\@", &format!("\\{}@", orbital_vault::citas::ESCAPE))
            .replace("\\[", &format!("\\{}[", orbital_vault::citas::ESCAPE));
        if let Some(b) = paragraph(&decoded, r) {
            blocks.push(b);
        }
    }
    for lang in [
        "bibliografia",
        "bibliografía",
        "referencias",
        "bibliography",
    ] {
        for block in orbital_graficos::html::bloques(&text[body.clone()], lang) {
            blocks.push(generated(
                block.fuente,
                body.start + block.rango.start..body.start + block.rango.end,
            ));
        }
    }
    blocks.sort_by_key(|b| b.source.start);
    blocks.dedup_by(|a, b| a.source == b.source);
    let out = apply(text, blocks, index, &yaml, true);
    if out == text {
        return out;
    }
    let css = format!(
        "{}{CSS}",
        orbital_vault::html_edit::orbital_style(&out).unwrap_or("")
    );
    if let Some(styled) = orbital_vault::html_edit::upsert_orbital_style(&out, &css) {
        return styled;
    }
    let pos = orbital_vault::html_edit::body_range(&out).map_or(0, |r| r.start);
    format!("{}<style>{CSS}</style>{}", &out[..pos], &out[pos..])
}

fn apply(
    text: &str,
    blocks: Vec<Block>,
    index: Option<&SearchIndex>,
    yaml: &[PropEntry],
    html: bool,
) -> String {
    if blocks.is_empty() {
        return text.into();
    }
    let count = blocks.len();
    let mut doc = RenderDoc { blocks };
    let mut hashes = vec![0; count];
    crate::citas::aplicar(&mut doc, &mut hashes, index, yaml);
    let numbered =
        crate::citas::estilo_de_nota(yaml).0 == orbital_citas::estilos::Estilo::Vancouver;
    let mut out = String::new();
    let mut end = 0;
    for b in &doc.blocks[..count] {
        out.push_str(&text[end..b.source.start]);
        match &b.kind {
            BlockKind::Paragraph(inlines) => out.push_str(&inline_html(inlines)),
            BlockKind::Group(body) => out.push_str(&bibliography(body, numbered)),
            _ => {}
        }
        end = b.source.end;
    }
    let insertion = if html {
        orbital_vault::html_edit::body_range(text).map_or(text.len(), |r| r.end)
    } else {
        text.len()
    };
    out.push_str(&text[end..insertion]);
    for b in &doc.blocks[count..] {
        if let BlockKind::Group(body) = &b.kind {
            out.push_str(&bibliography(body, numbered));
        }
    }
    out.push_str(&text[insertion..]);
    out
}

fn bibliography(blocks: &[Block], numbered: bool) -> String {
    let mut out = String::from("\n\n<section class=\"bibliografia\">");
    let mut list = false;
    for b in blocks {
        match &b.kind {
            BlockKind::Heading { level, inlines } => {
                out.push_str(&format!("<h{level}>{}</h{level}>", inline_html(inlines)))
            }
            BlockKind::Paragraph(inlines) => {
                // La entrada viene envuelta en la marca de sangría francesa de la Lectura.
                let inlines = match inlines.as_slice() {
                    [
                        Inline::Styled {
                            raw_spec, children, ..
                        },
                    ] if raw_spec == crate::citas::ENTRADA => children.as_slice(),
                    otro => otro,
                };
                // Solo las entradas Vancouver empiezan con el número que añadió aplicar().
                let numbered_entry = numbered
                    && matches!(inlines.first(),Some(Inline::Text(t)) if t.strip_suffix(". ").is_some_and(|n|n.parse::<usize>().is_ok()));
                if numbered_entry {
                    if !list {
                        out.push_str("<ol>");
                        list = true;
                    }
                    out.push_str(&format!("<li>{}</li>", inline_html(&inlines[1..])));
                } else {
                    out.push_str(&format!("<p>{}</p>", inline_html(inlines)));
                }
            }
            _ => {}
        }
    }
    if list {
        out.push_str("</ol>");
    }
    out.push_str("</section>\n\n");
    out
}
fn inline_html(inlines: &[Inline]) -> String {
    let mut out = String::new();
    for i in inlines {
        match i {
            Inline::Text(t) => out.push_str(&orbital_formulas::html::escapar_atributo(t)),
            Inline::Emph(c) => out.push_str(&format!("<em>{}</em>", inline_html(c))),
            Inline::Strong(c) => out.push_str(&format!("<strong>{}</strong>", inline_html(c))),
            Inline::Strike(c) => out.push_str(&format!("<s>{}</s>", inline_html(c))),
            Inline::Link { url, children }
                if url.starts_with(crate::citas::URL_CITA)
                    || url.starts_with(crate::citas::URL_CITA_FALTA) =>
            {
                out.push_str(&format!(
                    "<span class=\"cita\">{}</span>",
                    inline_html(children)
                ))
            }
            Inline::Link { url, children } => out.push_str(&format!(
                "<a href=\"{}\">{}</a>",
                orbital_formulas::html::escapar_atributo(url),
                inline_html(children)
            )),
            _ => {}
        }
    }
    out
}

#[cfg(test)]
mod tests;
