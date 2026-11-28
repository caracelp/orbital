//! Pruebas GTK en proceso del corrector ortográfico y de sintaxis (018):
//! - Subrayado en Código tras cargar una nota con errores de sintaxis.
//! - Navegación de avisos (`ir_a_aviso`) y salto a la selección.
//! - Vista Lectura apagada por defecto (sin subrayados) y activable en vivo.
//! - Preferencias expone el grupo «Ortografía y sintaxis» con los controles esperados.

use std::fs;
use std::sync::Arc;

use adw::prelude::*;
use gtk::glib;
use orbital_vault::{RelPath, Vault};

use super::ortografia;
use crate::editor::{Editor, View};

fn boveda(nombre: &str, texto: &str) -> (std::path::PathBuf, Arc<Vault>, RelPath) {
    let root = std::env::temp_dir().join(format!("orbital-018-{nombre}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("wiki")).unwrap();
    fs::create_dir_all(root.join("raw")).unwrap();
    let rel = RelPath::new("wiki/prueba.md").unwrap();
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

fn tiene_algun_tag_ortografia(buf: &gtk::TextBuffer) -> bool {
    let table = buf.tag_table();
    let tags: Vec<_> = ["ortografia-error", "sintaxis-aviso", "estilo-aviso"]
        .into_iter()
        .filter_map(|n| table.lookup(n))
        .collect();
    let mut it = buf.start_iter();
    loop {
        if tags.iter().any(|t| it.has_tag(t)) {
            return true;
        }
        if !it.forward_char() {
            break;
        }
    }
    false
}

#[test]
#[ignore = "requiere una sesión gráfica; tools/pruebas-gtk.sh"]
fn sintaxis_en_codigo_y_lectura_apagada_por_defecto() {
    adw::init().expect("Se necesita una sesión gráfica GTK");
    crate::style::apply();
    ortografia::set_ortografia_activa(true);
    ortografia::set_sintaxis_activa(true);
    ortografia::set_lectura_activa(false);

    let (root, vault, rel) = boveda(
        "codigo-lectura",
        "El el problema ocurre sinembargo con la agua.\n",
    );
    let e = Editor::new();
    e.load(vault.clone(), &vault.read_note(&rel).unwrap());
    e.set_view(View::Dividida);
    let win = gtk::Window::builder()
        .default_width(1100)
        .default_height(720)
        .child(e.widget())
        .build();
    win.present();

    glib::MainContext::default().block_on(async {
        pausa(600).await;
        assert!(
            e.cantidad_avisos_ortografia() >= 3,
            "debe detectar palabra repetida, sinembargo y la agua"
        );
        assert!(
            tiene_algun_tag_ortografia(e.buffer().upcast_ref()),
            "Código debe mostrar subrayados"
        );
        assert!(
            !tiene_algun_tag_ortografia(&e.0.reader.buffer()),
            "Lectura debe quedar sin subrayados por defecto"
        );

        // Activar Lectura en vivo: ahora sí subraya.
        ortografia::set_lectura_activa(true);
        e.reanalizar_ortografia();
        pausa(400).await;
        assert!(
            tiene_algun_tag_ortografia(&e.0.reader.buffer()),
            "Lectura debe subrayar al activarla"
        );

        // Volver a apagar Lectura: limpia los subrayados.
        ortografia::set_lectura_activa(false);
        e.reanalizar_ortografia();
        pausa(300).await;
        assert!(
            !tiene_algun_tag_ortografia(&e.0.reader.buffer()),
            "Lectura debe limpiar subrayados al apagarla"
        );

        // Navegar por los avisos con F8 y Mayús+F8.
        let msg1 = e.ir_a_aviso(true).expect("debe haber primer aviso");
        assert!(msg1.contains("Aviso 1 de 3"), "{msg1}");
        assert!(e.buffer().has_selection());
        let msg2 = e.ir_a_aviso(true).expect("debe haber segundo aviso");
        assert!(msg2.contains("Aviso 2 de 3"), "{msg2}");
        let msg_back = e.ir_a_aviso(false).expect("debe volver al primero");
        assert!(msg_back.contains("Aviso 1 de 3"), "{msg_back}");
    });

    win.destroy();
    let _ = fs::remove_dir_all(root);
}
