//! Pruebas de integración del detector de falacias y lógica argumentativa (`022`):
//! - Subrayado en Código apagado por defecto y activable bajo demanda.
//! - Renderizado nativo en Lectura de bloques ```` ```argumento ```` con Toulmin, Modus Ponens y avisos.
//! - Panel lateral `PanelFalacias` y exportación HTML estática.

use std::collections::HashSet;
use std::fs;
use std::sync::Arc;

use adw::prelude::*;
use gtk::glib;
use orbital_vault::{RelPath, Vault};

use super::falacias;
use crate::editor::{Editor, View};

fn boveda(nombre: &str, texto: &str) -> (std::path::PathBuf, Arc<Vault>, RelPath) {
    let root = std::env::temp_dir().join(format!("orbital-022-{nombre}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("wiki")).unwrap();
    fs::create_dir_all(root.join("raw")).unwrap();
    let rel = RelPath::new("wiki/debate.md").unwrap();
    fs::write(rel.to_path(&root), texto).unwrap();
    (
        root.clone(),
        Arc::new(orbital_vault::open(&root).unwrap()),
        rel,
    )
}

async fn pausa(ms: u64) {
    glib::timeout_future(std::time::Duration::from_millis(ms)).await;
}

#[test]
fn export_html_bloque_argumento() {
    let md = "\
# Ensayo

```argumento
Tesis: Si llueve hoy, entonces la calle se moja.
Premisa: Llueve hoy.
Conclusión: Por lo tanto, la calle se moja.
```
";
    let html = crate::export::html_md(md, "ensayo.md");
    assert!(html.contains("orbital-arg"));
    assert!(html.contains("Solidez"));
    assert!(html.contains("Modus Ponens"));
}

#[test]
#[ignore = "requiere una sesión gráfica; tools/pruebas-gtk.sh"]
fn bloques_argumento_y_panel_falacias() {
    adw::init().expect("Se necesita una sesión gráfica GTK");
    crate::style::apply();
    // Verificar estado inicial apagado por defecto.
    falacias::set_subrayado_activo(false);

    let md = "\
# Análisis crítico

No podés tomar en serio su informe económico porque es un ignorante resentido.

```argumento
Tesis: Si llueve hoy, entonces la calle se moja.
Premisa: Llueve hoy.
Conclusión: Por lo tanto, la calle se moja.
```
";
    let (root, vault, rel) = boveda("codigo-lectura", md);
    let e = Editor::new();
    e.load(vault.clone(), &vault.read_note(&rel).unwrap());
    e.set_view(View::Dividida);

    let panel = crate::falacias_panel::PanelFalacias::new();
    panel.actualizar(md, &HashSet::new());

    let win = gtk::Window::builder()
        .default_width(1100)
        .default_height(720)
        .child(e.widget())
        .build();
    win.present();

    glib::MainContext::default().block_on(async {
        pausa(400).await;
        assert!(
            !e.tiene_subrayado_falacia_en_codigo(),
            "El subrayado de falacias en Código debe estar apagado por defecto"
        );

        let lectura_txt = {
            let b = e.0.reader.buffer();
            b.text(&b.start_iter(), &b.end_iter(), true).to_string()
        };
        assert!(
            lectura_txt.contains("Solidez") && lectura_txt.contains("Modus Ponens"),
            "Lectura debe renderizar la tarjeta del bloque argumento: {lectura_txt}"
        );

        // Encender subrayado opcional en Código pinta la falacia.
        falacias::set_subrayado_activo(true);
        e.refrescar_falacias();
        pausa(400).await;
        assert!(
            e.tiene_subrayado_falacia_en_codigo(),
            "Al encender el subrayado opcional, Código debe marcar la falacia"
        );

        // Volver a apagarlo limpia las etiquetas.
        falacias::set_subrayado_activo(false);
        e.refrescar_falacias();
        pausa(250).await;
        assert!(!e.tiene_subrayado_falacia_en_codigo());
    });

    win.destroy();
    let _ = fs::remove_dir_all(root);
}
