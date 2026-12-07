//! Pruebas GTK en proceso de Notas parecidas (080): sin elegir el modo no se arma nada; con el
//! modo a la vista, la lista sigue a la nota abierta; una nota corta muestra su estado vacío; un
//! cambio guardado entra al motor.

use super::*;
use std::time::Duration;

async fn esperar(mut f: impl FnMut() -> bool) -> bool {
    for _ in 0..300 {
        if f() {
            return true;
        }
        glib::timeout_future(Duration::from_millis(20)).await;
    }
    false
}

fn app(nombre: &str) -> adw::Application {
    adw::init().expect("se necesita acceso a GTK");
    crate::style::apply();
    let app = adw::Application::builder()
        .application_id(format!("io.github.caracelp.Orbital.Parecidas080.{nombre}"))
        .flags(gio::ApplicationFlags::NON_UNIQUE)
        .build();
    app.register(None::<&gio::Cancellable>).unwrap();
    app
}

fn copiar(desde: &Path, hasta: &Path) {
    std::fs::create_dir_all(hasta).unwrap();
    for e in std::fs::read_dir(desde).unwrap().flatten() {
        let destino = hasta.join(e.file_name());
        if e.path().is_dir() {
            copiar(&e.path(), &destino);
        } else {
            std::fs::copy(e.path(), destino).unwrap();
        }
    }
}

/// Copia de la bóveda temática del núcleo, con un nombre no ASCII.
fn boveda(nombre: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!(
        "orbital-080-{nombre}-Bóveda ñandú-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    copiar(
        &Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("crates/orbital-conexiones/tests/boveda-tematica"),
        &root,
    );
    std::fs::write(root.join("corta.md"), "Hola.\n").unwrap();
    root
}

async fn ventana(app: &adw::Application, root: &Path) -> Window {
    let window = Window::new(app);
    window.set_persist(false);
    window.0.window.set_default_size(1440, 900);
    let v = orbital_vault::open(root).unwrap();
    let tree = build_tree(v.entries());
    window.show_vault(v, tree, orbital_vault::NoteMeta::default());
    window.0.window.present();
    let w = window.clone();
    assert!(
        esperar(|| w.0.search_index.borrow().is_some()).await,
        "se arma el índice de búsqueda"
    );
    window
}

async fn abrir(window: &Window, ruta: &str) {
    window.show_path(ruta);
    let w = window.clone();
    assert!(
        esperar(|| w
            .0
            .current_entry
            .borrow()
            .as_ref()
            .is_some_and(|e| e.path.as_str() == ruta))
        .await,
        "se abre {ruta}"
    );
}

/// Con `ORBITAL_CAPTURA_DIR`, guarda la ventana como PNG.
async fn captura(window: &Window, nombre: &str) {
    let Some(dir) = std::env::var_os("ORBITAL_CAPTURA_DIR") else {
        return;
    };
    glib::timeout_future(Duration::from_millis(400)).await;
    let v = &window.0.window;
    let pintable = gtk::WidgetPaintable::new(Some(v));
    let snap = gtk::Snapshot::new();
    pintable.snapshot(&snap, f64::from(v.width()), f64::from(v.height()));
    let png = Path::new(&dir).join(format!("{nombre}.png"));
    v.renderer()
        .unwrap()
        .render_texture(snap.to_node().expect("cuadro"), None)
        .save_to_png(&png)
        .unwrap();
    println!("Captura: {}", png.display());
}

fn carpeta(r: &str) -> &str {
    r.split_once('/').map_or("", |(c, _)| c)
}

#[test]
#[ignore = "requiere GTK"]
fn parecidas_sigue_a_la_nota_y_se_arma_al_elegirlo() {
    let app = app("Sigue");
    glib::MainContext::default().block_on(async {
        let root = boveda("sigue");
        let window = ventana(&app, &root).await;
        abrir(&window, "calculo/Derivadas.md").await;
        glib::timeout_future(Duration::from_millis(200)).await;
        assert!(
            window.0.panel.parecidas().is_none(),
            "el panel no existe hasta elegirlo"
        );
        assert!(
            window.0.parecidas.motor().lock().unwrap().is_none(),
            "sin elegir el modo no se arma el motor"
        );

        gio::prelude::ActionGroupExt::activate_action(&window.0.window, "panel-parecidas", None);
        let p = window.0.panel.parecidas().expect("panel creado");
        assert!(
            esperar(|| !p.rutas().is_empty()).await,
            "llegan sugerencias"
        );
        let rutas = p.rutas();
        assert!(rutas.len() <= 20);
        assert!(!rutas.iter().any(|r| r == "calculo/Derivadas.md"));
        assert_eq!(carpeta(&rutas[0]), "calculo", "{rutas:?}");
        captura(&window, "080-parecidas").await;

        // Otra nota: la lista la sigue.
        abrir(&window, "mascotas/Mi perro Tango.md").await;
        assert!(
            esperar(|| p.rutas().first().is_some_and(|r| carpeta(r) == "mascotas")).await,
            "{:?}",
            p.rutas()
        );

        // Una nota muy corta muestra su estado vacío.
        abrir(&window, "corta.md").await;
        assert!(
            esperar(|| p.titulo_vacio().as_deref() == Some("Nota demasiado corta")).await,
            "{:?}",
            p.titulo_vacio()
        );

        // Un cambio en disco entra al motor: «corta» pasa a hablar de cocina.
        std::fs::write(
            root.join("corta.md"),
            "Para la masa de la pizza se mezcla harina, agua, sal y levadura y se deja levar.\n",
        )
        .unwrap();
        window.update_search_index(RelPath::new("corta.md").unwrap(), false);
        let w = window.clone();
        assert!(
            esperar(|| {
                w.refresh_panel_parecidas();
                p.rutas()
                    .first()
                    .is_some_and(|r| carpeta(r) == "cocina" || r == "apuntes mixtos.md")
            })
            .await,
            "{:?}",
            p.rutas()
        );
        let _ = std::fs::remove_dir_all(&root);
    });
}

/// Alcance Sección: la lista cambia según la sección del cursor (US3).
#[test]
#[ignore = "requiere GTK"]
fn parecidas_por_seccion_sigue_al_cursor() {
    let app = app("Seccion");
    glib::MainContext::default().block_on(async {
        let root = boveda("seccion");
        let window = ventana(&app, &root).await;
        abrir(&window, "apuntes mixtos.md").await;
        gio::prelude::ActionGroupExt::activate_action(&window.0.window, "parecidas-seccion", None);
        let p = window.0.panel.parecidas().expect("panel creado");
        assert!(esperar(|| p.por_seccion()).await, "queda en Sección");
        let buf = window.0.code_editor.buffer();
        let mover = |linea: i32| {
            let it = buf.iter_at_line(linea - 1).expect("línea");
            buf.place_cursor(&it);
        };
        mover(8);
        assert!(
            esperar(|| p.rutas().first().is_some_and(|r| carpeta(r) == "calculo")).await,
            "Límites: {:?}",
            p.rutas()
        );
        mover(12);
        assert!(
            esperar(|| p.rutas().first().is_some_and(|r| carpeta(r) == "cocina")).await,
            "Receta: {:?}",
            p.rutas()
        );
        let _ = std::fs::remove_dir_all(&root);
    });
}

/// US4: insertar un enlace y agregar una conexión con tipo; Ctrl+Z los deshace.
#[test]
#[ignore = "requiere GTK"]
fn parecidas_enlaza_y_conecta_con_deshacer() {
    let app = app("Conecta");
    glib::MainContext::default().block_on(async {
        let root = boveda("conecta");
        let window = ventana(&app, &root).await;
        abrir(&window, "calculo/Derivadas.md").await;
        gio::prelude::ActionGroupExt::activate_action(&window.0.window, "panel-parecidas", None);
        let p = window.0.panel.parecidas().expect("panel creado");
        assert!(esperar(|| !p.rutas().is_empty()).await);
        let s = p.sugerencias()[0].clone();
        let buf = window.0.code_editor.buffer().clone();
        let texto = || {
            buf.text(&buf.start_iter(), &buf.end_iter(), true)
                .to_string()
        };
        let original = texto();
        let nombre = s.ruta.file_name().trim_end_matches(".md").to_owned();

        // Insertar enlace al final.
        buf.place_cursor(&buf.end_iter());
        window.insertar_enlace_parecida(&s);
        assert!(texto().ends_with(&format!("[[{nombre}]]")), "{}", texto());
        assert_eq!(
            p.sugerencias()[0].estado,
            orbital_conexiones::Estado::Enlazada
        );
        buf.undo();
        assert_eq!(texto(), original);

        // Agregar conexión: crea la parte al pie, la lee la 049 y se deshace de una vez.
        window.escribir_conexion(
            s.ruta.as_str(),
            &nombre,
            "amplía",
            Some("la regla de la cadena"),
        );
        let con = texto();
        let rel = orbital_vault::relaciones::relaciones(&con);
        assert_eq!(rel.len(), 1, "{con}");
        assert_eq!(rel[0].info.tipo, "amplía");
        assert_eq!(rel[0].info.motivo.as_deref(), Some("la regla de la cadena"));
        assert!(con.contains(&format!("- amplía:: [[{nombre}]] — la regla de la cadena")));
        assert_eq!(
            p.sugerencias()[0].estado,
            orbital_conexiones::Estado::Conectada("amplía".into())
        );
        buf.undo();
        assert_eq!(texto(), original);
        let _ = std::fs::remove_dir_all(&root);
    });
}

/// US5: con el modelo pedido y presente, se carga en otro hilo, se guarda la caché y se suelta
/// sin uso con el panel cerrado. Necesita el modelo preparado (`ORBITAL_MODELO_DIR`).
#[test]
#[ignore = "requiere GTK y ORBITAL_MODELO_DIR"]
fn parecidas_modelo_se_carga_y_se_suelta() {
    let Some(dir) = std::env::var_os("ORBITAL_MODELO_DIR") else {
        eprintln!("sin ORBITAL_MODELO_DIR: se salta");
        return;
    };
    // SAFETY: la prueba corre sola en su proceso, antes de que nadie lea el entorno.
    unsafe { std::env::set_var("ORBITAL_CONEXIONES_LIBERAR_SEG", "1") };
    let app = app("Modelo");
    glib::MainContext::default().block_on(async {
        let root = boveda("modelo");
        let cache = root.with_extension("cache");
        *crate::parecidas_panel::DIRS_PRUEBA.lock().unwrap() =
            Some((PathBuf::from(&dir), cache.clone()));
        let window = ventana(&app, &root).await;
        abrir(&window, "mascotas/Mi perro Tango.md").await;
        gio::prelude::ActionGroupExt::activate_action(&window.0.window, "panel-parecidas", None);
        let p = window.0.panel.parecidas().expect("panel creado");
        window.pedir_modelo_parecidas();
        let w = window.clone();
        assert!(
            esperar(|| w.modelo_parecidas_activo()).await,
            "se carga el modelo: {}",
            p.estado()
        );
        assert!(
            esperar(|| p.estado().contains("significado")).await,
            "{}",
            p.estado()
        );
        assert!(!p.rutas().is_empty());
        let archivo = crate::parecidas_panel::archivo_cache(&root);
        assert!(
            archivo.exists(),
            "se guardó la caché en {}",
            archivo.display()
        );

        // Con el panel cerrado y sin uso, se suelta (la caché queda).
        window.0.right_split.set_show_sidebar(false);
        let w = window.clone();
        let mut sigue = true;
        for _ in 0..80 {
            glib::timeout_future(Duration::from_millis(100)).await;
            if !w.modelo_parecidas_activo() {
                sigue = false;
                break;
            }
        }
        assert!(!sigue, "el modelo se suelta");
        assert!(archivo.exists());
        *crate::parecidas_panel::DIRS_PRUEBA.lock().unwrap() = None;
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&cache);
    });
}
