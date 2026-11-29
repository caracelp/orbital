//! Pruebas GTK en proceso de Flashcards SRS (`024a` y `024b`):
//! - Carga de mazos virtuales, sesión FSRS-5, volteo, calificación y resumen diario.
//! - Visor interactivo de oclusión de imagen en sesión de repaso.

use adw::prelude::*;
use gtk::glib;
use orbital_flashcards::{AlmacenSrs, Calificacion, extraer_tarjetas_nota};

use super::VistaFlashcards;

#[test]
#[ignore = "requiere una sesión gráfica; tools/pruebas-gtk.sh"]
fn sesion_estudio_fsrs_y_estadisticas_en_gtk() {
    adw::init().expect("Se necesita una sesión gráfica GTK");
    crate::style::apply();

    let md = "\
# Cálculo

:::flashcard id=fc-1 tipo=escribir
Derivada de x^2
---
2x
:::

La integral de $1/x$ es {{c1::ln|x| + C::logaritmo natural}}.
";
    let tarjetas = extraer_tarjetas_nota("wiki/calculo.md", md);
    assert_eq!(tarjetas.len(), 2);

    let vista = VistaFlashcards::new();
    let guardado = std::rc::Rc::new(std::cell::Cell::new(false));
    let g_cl = guardado.clone();
    vista.connect_guardar(move |_| {
        g_cl.set(true);
    });
    vista.cargar_datos(None, tarjetas, Vec::new(), AlmacenSrs::default());
    assert!(vista.conteo_mazos() >= 1);

    let win = gtk::Window::builder()
        .default_width(960)
        .default_height(680)
        .child(vista.widget())
        .build();
    win.present();

    glib::MainContext::default().block_on(async {
        vista.iniciar_sesion("todas", false, None);
        glib::timeout_future(std::time::Duration::from_millis(120)).await;
        assert!(vista.estado_sesion_texto().contains("Tarjeta 1 de 2"));

        vista.revelar_respuesta();
        vista.calificar_actual(Calificacion::Bien);
        glib::timeout_future(std::time::Duration::from_millis(120)).await;
        assert!(
            guardado.get(),
            "Calificar debe disparar el guardado atómico"
        );
        assert!(vista.estado_sesion_texto().contains("Tarjeta 2 de 2"));

        let resumen = vista.resumen_diario_markdown();
        assert!(resumen.contains("[!summary] Repaso de Flashcards"));
    });

    win.destroy();
}

#[test]
#[ignore = "requiere una sesión gráfica; tools/pruebas-gtk.sh"]
fn oclusion_en_sesion_repaso_gtk() {
    adw::init().expect("Se necesita una sesión gráfica GTK");
    crate::style::apply();

    let md = "\
:::oclusion id=oc-1 imagen=\"corazon.png\"
1: 0.1, 0.2, 0.3, 0.2 | Aurícula
:::
";
    let tarjetas = extraer_tarjetas_nota("wiki/anat.md", md);
    assert_eq!(tarjetas.len(), 1);

    let vista = VistaFlashcards::new();
    vista.cargar_datos(None, tarjetas, Vec::new(), AlmacenSrs::default());
    let win = gtk::Window::builder()
        .default_width(900)
        .default_height(640)
        .child(vista.widget())
        .build();
    win.present();

    glib::MainContext::default().block_on(async {
        vista.iniciar_sesion("todas", false, None);
        glib::timeout_future(std::time::Duration::from_millis(100)).await;
        assert!(vista.estado_sesion_texto().contains("Tarjeta 1 de 1"));
        vista.revelar_respuesta();
        glib::timeout_future(std::time::Duration::from_millis(80)).await;
    });

    win.destroy();
}
