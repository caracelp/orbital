//! Pruebas puras: ninguna inicializa GTK ni abre una ventana.
use super::*;
use crate::export::{Medios, html_md_con, html_passthrough_con};
use std::fs;

struct Vault {
    root: std::path::PathBuf,
    index: SearchIndex,
}
impl Vault {
    fn new() -> Self {
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let root = std::env::temp_dir().join(format!(
            "orbital-export-citas-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        fs::create_dir(&root).unwrap();
        fs::create_dir(root.join("wiki")).unwrap();
        fs::create_dir(root.join("raw")).unwrap();
        fs::write(root.join("wiki/borges.md"),"---\ntype: fuente\ncitekey: borges1944\ncsl-type: book\ntitle: Ficciones\nauthor: [\"Borges, Jorge Luis\"]\nissued: 1944\npublisher: Sur\n---\n").unwrap();
        let vault = orbital_vault::open(&root).unwrap();
        let index = SearchIndex::build(&vault);
        Self { root, index }
    }
}
impl Drop for Vault {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.root).unwrap();
    }
}
#[test]
fn markdown_estilos_y_pdf_comparten_html() {
    let vault = Vault::new();
    for style in ["apa", "chicago", "mla", "vancouver"] {
        let note = format!("---\ncsl: {style}\n---\nCita [@borges1944, p. 12] y [@ausente].\n");
        let medios = Medios {
            reproducibles: true,
            indice: Some(&vault.index),
            ..Default::default()
        };
        let html = html_md_con(&note, "nota.md", &medios);
        assert!(html.contains("<span class=\"cita\">"), "{html}");
        assert!(html.contains("<section class=\"bibliografia\">"));
        assert_eq!(html.contains("<em>Ficciones</em>"), style != "vancouver");
        assert!(html.contains("padding-left:2em;text-indent:-2em"));
        assert!(!html.contains("href=\"orbital-cita"));
        assert_eq!(html.contains("<ol>"), style == "vancouver");
        if style == "vancouver" {
            assert!(html.contains("<li>Borges JL."));
            assert!(!html.contains("<li>1. "));
        }
        let pdf = html_md_con(
            &note,
            "nota.md",
            &Medios {
                reproducibles: false,
                indice: Some(&vault.index),
                ..Default::default()
            },
        );
        assert_eq!(html, pdf);
    }
}
#[test]
fn markdown_codigo_enlaces_escapes_y_formato() {
    let vault = Vault::new();
    let note = r#"*Cita [@borges1944]* y narrativa @borges1944 [p. 12].

\[@borges1944] y \@borges1944 y `[@borges1944]`.

[[@borges1944]](https://example.org) y ana@example.org.

```text
[@borges1944]
```
"#;
    let html = html_md_con(
        note,
        "nota.md",
        &Medios {
            indice: Some(&vault.index),
            ..Default::default()
        },
    );
    assert_eq!(html.matches("<span class=\"cita\">").count(), 2, "{html}");
    assert!(html.contains("<em>Cita <span"));
    assert!(html.contains("<code>[@borges1944]</code>"));
    assert!(html.contains("ana@example.org"));
}
#[test]
fn markdown_bloques_aliases_titulo_y_supresion() {
    let vault = Vault::new();
    let medios = Medios {
        indice: Some(&vault.index),
        ..Default::default()
    };
    for lang in ["bibliografia", "bibliography", "referencias"] {
        let note =
            format!("[@borges1944]\n\n```{lang}\ntitulo: Fuentes & lecturas\n```\n\nFinal.\n");
        let html = html_md_con(&note, "nota.md", &medios);
        assert!(html.contains("<h2>Fuentes &amp; lecturas</h2>"), "{html}");
        assert!(
            html.find("<section class=\"bibliografia\">").unwrap() < html.find("Final.").unwrap()
        );
        assert_eq!(html.matches("<section class=\"bibliografia\">").count(), 1);
    }
    let html = html_md_con(
        "---\nsuppress-bibliography: true\n---\n[@borges1944]",
        "n.md",
        &medios,
    );
    assert!(html.contains("<span class=\"cita\">"));
    assert!(!html.contains("<section class=\"bibliografia\">"));
    let html = html_md_con(
        "[@borges1944]\n\n```bibliografia\ntitulo: no\n```",
        "n.md",
        &medios,
    );
    assert!(!html.contains("<h2>"));
    assert!(html.contains("<em>Ficciones</em>"));
}
#[test]
fn html_solo_nodos_visibles_entidades_y_bibliografia_en_cuerpo() {
    let vault = Vault::new();
    let note = r#"<!doctype html><html><head><title>[@borges1944]</title><style>.x{content:'[@borges1944]'}</style><script>"[@borges1944]"</script></head><body><p data-ref="[@borges1944]">&#91;@borges1944&#93; &amp; texto</p><pre>[@borges1944]</pre><code>[@borges1944]</code><!-- [@borges1944] --></body></html>"#;
    let html = html_passthrough_con(
        note,
        &Medios {
            indice: Some(&vault.index),
            ..Default::default()
        },
    );
    assert_eq!(html.matches("<span class=\"cita\">").count(), 1, "{html}");
    assert!(html.contains("<pre>[@borges1944]</pre>"));
    assert!(html.contains("<code>[@borges1944]</code>"));
    assert!(html.contains("data-ref=\"[@borges1944]\""));
    assert!(html.contains("<title>[@borges1944]</title>"));
    assert!(html.find("<section class=\"bibliografia\">").unwrap() < html.find("</body>").unwrap());
    assert!(html.contains(" &amp; texto"));
}
#[test]
fn html_bloque_vancouver_y_sin_citas_intacto() {
    let vault = Vault::new();
    let medios = Medios {
        indice: Some(&vault.index),
        ..Default::default()
    };
    let note = "<html><head><script type=\"application/yaml\">csl: vancouver</script></head><body><p>[@borges1944]</p><pre><code class=\"language-bibliografia\">titulo: Fuentes</code></pre><p>Final</p></body></html>";
    let html = html_passthrough_con(note, &medios);
    assert!(html.contains("<h2>Fuentes</h2><ol>"), "{html}");
    assert!(html.find("</section>").unwrap() < html.find("<p>Final</p>").unwrap());
    assert!(!html.contains("orbital-bibliografia-export"));
    let note = "<p>Sin referencias &amp; sin cambios.</p><pre>[@borges1944]</pre>";
    assert_eq!(html_passthrough_con(note, &medios), note);
}

#[test]
fn html_supresion_y_escapes() {
    let vault = Vault::new();
    let note = r#"<html><head><script type="application/yaml">suppress-bibliography: true</script></head><body><p>\[@borges1944] y [@borges1944]</p><pre><code class="language-rust">[@borges1944]</code></pre></body></html>"#;
    let html = html_passthrough_con(
        note,
        &Medios {
            indice: Some(&vault.index),
            ..Default::default()
        },
    );
    assert_eq!(html.matches("<span class=\"cita\">").count(), 1, "{html}");
    assert!(html.contains(r"\[@borges1944]"));
    assert!(!html.contains("<section class=\"bibliografia\">"));
}

#[test]
fn bibliografia_separa_parrafo_sin_salto_final_y_conserva_css_html() {
    let vault = Vault::new();
    let medios = Medios {
        indice: Some(&vault.index),
        ..Default::default()
    };
    let html = html_md_con("[@borges1944]", "n.md", &medios);
    assert!(
        html.contains("</span></p>\n<section class=\"bibliografia\">"),
        "{html}"
    );
    let note = "<html><head><style data-orbital>.propio{color:red}</style><script>const x = '</head>';</script></head><body>[@borges1944]</body></html>";
    let html = html_passthrough_con(note, &medios);
    assert!(html.contains(".propio{color:red}.bibliografia"));
    assert!(html.contains("<script>const x = '</head>';</script>"));
}

#[test]
fn html_no_busca_citas_dentro_de_formulas() {
    let vault = Vault::new();
    let html = html_passthrough_con(
        "<p>$x_{@borges1944}$</p>",
        &Medios {
            indice: Some(&vault.index),
            ..Default::default()
        },
    );
    assert!(!html.contains("<span class=\"cita\">"), "{html}");
    assert!(!html.contains("<section class=\"bibliografia\">"));
}

#[test]
fn markdown_mezcla_escapes_y_citas_en_el_mismo_tramo() {
    let vault = Vault::new();
    let html = html_md_con(
        r"\[@borges1944] y \@borges1944, pero [@borges1944].",
        "n.md",
        &Medios {
            indice: Some(&vault.index),
            ..Default::default()
        },
    );
    assert_eq!(html.matches("<span class=\"cita\">").count(), 1, "{html}");
    assert!(
        html.contains("<p>[@borges1944] y @borges1944, pero <span"),
        "{html}"
    );
    assert!(!html.contains("&lt;span"));
}
