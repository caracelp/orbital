//! Pruebas GTK en proceso de Poesía y Rap (`020a`):
//! - Resaltado de rimas multisilábicas en Código dentro de ` ```letra ` y ` ```poema `.
//! - Renderizado nativo en Lectura con cabecera de forma y métricas.
//! - Panel lateral `PanelPoesia` analizando bloques sin bloquear GTK.

use std::fs;
use std::sync::Arc;

use adw::prelude::*;
use gtk::glib;
use orbital_vault::{RelPath, Vault};

use super::poesia;
use crate::editor::{Editor, View};

fn boveda(nombre: &str, texto: &str) -> (std::path::PathBuf, Arc<Vault>, RelPath) {
    let root = std::env::temp_dir().join(format!("orbital-020a-{nombre}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("wiki")).unwrap();
    fs::create_dir_all(root.join("raw")).unwrap();
    let rel = RelPath::new("wiki/letras.md").unwrap();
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
#[ignore = "requiere una sesión gráfica; tools/pruebas-gtk.sh"]
fn bloques_poema_y_letra_en_codigo_lectura_y_panel() {
    adw::init().expect("Se necesita una sesión gráfica GTK");
    crate::style::apply();
    poesia::set_resaltado_activo(true);
    poesia::set_seseo_activo(true);

    let md = "\
# Cuaderno lírico

```letra
[Verso 1]
En el barrio camino lento
el salario casi no siento
```

```poema
Noche serena
la luna sobre el agua
brilla en silencio
```
";
    let (root, vault, rel) = boveda("codigo-lectura", md);
    let e = Editor::new();
    e.load(vault.clone(), &vault.read_note(&rel).unwrap());
    e.set_view(View::Dividida);

    let panel = crate::poesia_panel::PanelPoesia::new();
    panel.actualizar(md, 4);

    let win = gtk::Window::builder()
        .default_width(1100)
        .default_height(720)
        .child(e.widget())
        .build();
    win.present();

    glib::MainContext::default().block_on(async {
        pausa(500).await;
        assert!(
            e.tiene_resaltado_rima_en_codigo(),
            "Código debe pintar las familias de rima dentro de ```letra / ```poema"
        );
        let lectura_txt = {
            let b = e.0.reader.buffer();
            b.text(&b.start_iter(), &b.end_iter(), true).to_string()
        };
        assert!(
            lectura_txt.contains("Letra / Rap") && lectura_txt.contains("Haiku"),
            "Lectura debe renderizar las tarjetas de letra y poema: {lectura_txt}"
        );

        // Apagar resaltado en vivo quita las etiquetas en Código.
        poesia::set_resaltado_activo(false);
        e.refrescar_poesia();
        pausa(250).await;
        assert!(!e.tiene_resaltado_rima_en_codigo());
        poesia::set_resaltado_activo(true);
    });

    win.destroy();
    let _ = fs::remove_dir_all(root);
}
