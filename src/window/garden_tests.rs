//! Pruebas GTK de Ground/Garden y Medios (082). `#[ignore]`: necesitan sesión gráfica. Correr
//! con `XDG_CONFIG_HOME` en una carpeta temporal para no tocar el estado real.

use super::*;
use crate::garden::Modo;

fn app_de_prueba(nombre: &str) -> adw::Application {
    adw::init().expect("se necesita acceso GTK");
    adw::Application::builder()
        .application_id(format!("io.github.caracelp.Orbital.GardenTest.{nombre}"))
        .flags(gio::ApplicationFlags::NON_UNIQUE)
        .build()
}

fn boveda_de_prueba(nombre: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!(
        "orbital-082-{nombre}-{}",
        glib::uuid_string_random()
    ));
    std::fs::create_dir_all(root.join("wiki/garden/medios/peliculas")).unwrap();
    std::fs::create_dir_all(root.join("raw")).unwrap();
    std::fs::write(root.join("wiki/nota.md"), "# Nota común\n\nTexto.\n").unwrap();
    let obra = |archivo: &str, texto: &str| {
        std::fs::write(
            root.join("wiki/garden/medios/peliculas").join(archivo),
            texto,
        )
        .unwrap();
    };
    obra(
        "Nosferatu (1922).md",
        "---\ntype: obra\nmedio: pelicula\ntitle: Nosferatu\nanio: 1922\npuntuacion: 4.5\nme-gusta: true\nestado: terminada\nregistros: [2026-10-31]\n---\nLa sombra.\n",
    );
    obra(
        "Metropolis (1927).md",
        "---\ntype: obra\nmedio: pelicula\ntitle: Metropolis\nanio: 1927\npuntuacion: 3\n---\n",
    );
    obra(
        "Häxan (1922).md",
        "---\ntype: obra\nmedio: pelicula\ntitle: Häxan\nanio: 1922\nestado: pendiente\n---\n",
    );
    root
}

async fn esperar(mut f: impl FnMut() -> bool) -> bool {
    for _ in 0..250 {
        if f() {
            return true;
        }
        glib::timeout_future(std::time::Duration::from_millis(20)).await;
    }
    false
}

fn abrir(app: &adw::Application, root: &Path) -> Window {
    let window = Window::new(app);
    window.set_persist(false);
    window.show_vault(
        orbital_vault::open(root).unwrap(),
        Tree::default(),
        orbital_vault::NoteMeta::default(),
    );
    window.present();
    window
}

/// US1: Garden no se construye hasta entrar; alternar conserva Ground (nota abierta y acciones)
/// y en Garden las acciones de la nota quedan desactivadas.
#[test]
#[ignore = "requiere GTK/DBus; tools/verificar-082-us1.sh"]
fn garden_alternar_conserva_ground() {
    let app = app_de_prueba("Alternar");
    app.register(None::<&gio::Cancellable>).unwrap();
    glib::MainContext::default().block_on(async {
        let root = boveda_de_prueba("alternar");
        let window = abrir(&app, &root);
        let vault = orbital_vault::open(&root).unwrap();
        let entry = vault
            .entries()
            .iter()
            .find(|e| e.path.as_str() == "wiki/nota.md")
            .cloned()
            .unwrap();
        window.show_entry(Arc::new(entry));
        assert!(
            esperar(|| window.0.current_entry.borrow().is_some()).await,
            "la nota abre"
        );
        assert!(!window.garden_construido(), "Garden es perezoso");
        let w = &window.0.window;
        let trash_antes = w.lookup_action("trash").unwrap().is_enabled();
        gtk::prelude::ActionGroupExt::activate_action(w, "alternar-garden", None);
        assert!(window.garden_construido());
        assert_eq!(window.modo_garden(), Modo::Garden);
        assert!(!w.lookup_action("trash").unwrap().is_enabled());
        assert!(w.lookup_action("quick-open").unwrap().is_enabled());
        assert_eq!(
            window.0.garden.piezas.modo.visible_child_name().as_deref(),
            Some("garden")
        );
        gtk::prelude::ActionGroupExt::activate_action(w, "alternar-garden", None);
        assert_eq!(window.modo_garden(), Modo::Ground);
        assert_eq!(w.lookup_action("trash").unwrap().is_enabled(), trash_antes);
        assert_eq!(
            window
                .0
                .current_entry
                .borrow()
                .as_ref()
                .map(|e| e.path.as_str().to_owned())
                .as_deref(),
            Some("wiki/nota.md"),
            "la nota sigue abierta"
        );
        // Una acción que lleva a Ground vuelve desde Garden.
        gtk::prelude::ActionGroupExt::activate_action(w, "alternar-garden", None);
        gtk::prelude::ActionGroupExt::activate_action(w, "ver-grafo", None);
        assert_eq!(window.modo_garden(), Modo::Ground);
        let _ = std::fs::remove_dir_all(root);
    });
}

/// US2/US3: la colección carga desde el índice, filtra y ordena; puntuar escribe la nota.
#[test]
#[ignore = "requiere GTK/DBus; tools/verificar-082-us3.sh"]
fn garden_filtros_orden_y_puntuar() {
    let app = app_de_prueba("Coleccion");
    app.register(None::<&gio::Cancellable>).unwrap();
    glib::MainContext::default().block_on(async {
        let root = boveda_de_prueba("coleccion");
        let window = abrir(&app, &root);
        let medios = window.entrar_garden().expect("hay bóveda");
        assert!(
            esperar(|| medios.resultados() == 3).await,
            "carga la colección"
        );
        assert_eq!(medios.contador(), "3 obras");
        medios.consultar_con(|q| {
            q.orden = orbital_garden::Orden::Titulo;
            q.descendente = false;
        });
        assert_eq!(medios.titulo_en(0).as_deref(), Some("Häxan"));
        medios.consultar_con(|q| q.puntuacion_min = orbital_garden::Puntuacion::leer("4"));
        assert_eq!(medios.resultados(), 1);
        assert_eq!(medios.contador(), "1 de 3");
        medios.consultar_con(|q| {
            q.puntuacion_min = None;
            q.estados = orbital_garden::Estado::Pendiente.bit();
        });
        assert_eq!(medios.titulo_en(0).as_deref(), Some("Häxan"));
        medios.consultar_con(|q| q.estados = 0);
        // Puntuar Metropolis con 4 ½.
        let n = medios
            .indice_de("wiki/garden/medios/peliculas/Metropolis (1927).md")
            .unwrap();
        medios.cambiar(
            n,
            orbital_garden::Campo::Puntuacion(orbital_garden::Puntuacion::leer("4.5")),
        );
        let archivo = root.join("wiki/garden/medios/peliculas/Metropolis (1927).md");
        assert!(
            esperar(|| std::fs::read_to_string(&archivo)
                .unwrap()
                .contains("puntuacion: 4.5"))
            .await,
            "la puntuación se escribe en la nota"
        );
        // Y la colección se pone al día sola.
        medios.consultar_con(|q| q.puntuacion_min = orbital_garden::Puntuacion::leer("4"));
        assert!(esperar(|| medios.resultados() == 2).await);
        // Registrar hoy una pendiente la pasa a terminada.
        let h = medios
            .indice_de("wiki/garden/medios/peliculas/Häxan (1922).md")
            .unwrap();
        medios.registrar_hoy(h);
        let haxan = root.join("wiki/garden/medios/peliculas/Häxan (1922).md");
        assert!(
            esperar(|| {
                let t = std::fs::read_to_string(&haxan).unwrap();
                t.contains("estado: terminada") && t.contains("registros:")
            })
            .await
        );
        let _ = std::fs::remove_dir_all(root);
    });
}
