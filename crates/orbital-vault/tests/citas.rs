//! 081: citas de Pandoc en el render (`Inline::Cita`).

use orbital_vault::render::{BlockKind, Inline, render_markdown};

fn inlines(fuente: &str) -> Vec<Inline> {
    let doc = render_markdown(fuente);
    let mut out = Vec::new();
    for block in doc.blocks {
        if let BlockKind::Paragraph(i) = block.kind {
            out.extend(i);
        }
    }
    out
}

fn citas(inl: &[Inline], out: &mut Vec<String>) {
    for i in inl {
        match i {
            Inline::Cita(c) => out.push(c.texto.clone()),
            Inline::Strong(c)
            | Inline::Emph(c)
            | Inline::Strike(c)
            | Inline::Spoiler(c)
            | Inline::Link { children: c, .. }
            | Inline::Styled { children: c, .. } => citas(c, out),
            _ => {}
        }
    }
}

fn textos_de_citas(fuente: &str) -> Vec<String> {
    let mut out = Vec::new();
    citas(&inlines(fuente), &mut out);
    out
}

fn texto_plano(fuente: &str) -> String {
    orbital_vault::render::plain_text(&inlines(fuente))
}

#[test]
fn citas_entre_corchetes_y_narrativas() {
    assert_eq!(
        textos_de_citas("Según [@perez2020, p. 23] y @kafka1985 [cap. 2], **también [@a; @b]**."),
        ["[@perez2020, p. 23]", "@kafka1985 [cap. 2]", "[@a; @b]"]
    );
    assert_eq!(textos_de_citas("# Título con [@x]\n"), Vec::<String>::new());
    let doc = render_markdown("# Título con [@x]\n");
    assert!(
        doc.blocks
            .iter()
            .any(|b| matches!(&b.kind, BlockKind::Heading { inlines, .. } if inlines.iter().any(|i| matches!(i, Inline::Cita(_)))))
    );
}

#[test]
fn donde_no_hay_citas() {
    assert!(textos_de_citas("`[@codigo]` y ana@example.org").is_empty());
    assert!(textos_de_citas("[@a](https://example.org)").is_empty());
    assert!(textos_de_citas("```\n[@bloque]\n```\n").is_empty());
    assert!(textos_de_citas("$x = @y$").is_empty());
}

#[test]
fn escapes_son_literales() {
    assert!(textos_de_citas("\\[@perez2020] y \\@otra").is_empty());
    assert_eq!(
        texto_plano("\\[@perez2020] y \\@otra"),
        "[@perez2020] y @otra"
    );
}

#[test]
fn texto_alrededor_se_conserva() {
    assert_eq!(texto_plano("Antes [@a] después."), "Antes [@a] después.");
}
