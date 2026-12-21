//! Pruebas GTK en proceso de la 061a: la ventana con una bóveda conectada al **servidor falso** de
//! Drive (nunca una cuenta real ni el estado de la usuaria).

use super::*;
use orbital_drive::cliente::{Cliente, Credenciales, Direcciones};
use orbital_drive::falso::{CUENTA, ServidorFalso};
use orbital_drive::motor::{Config, Destino, Sincronizador, conectar};

fn app_de_prueba() -> adw::Application {
    adw::init().expect("se necesita acceso GTK");
    adw::Application::builder()
        .application_id("io.github.caracelp.Orbital.DriveTest")
        .flags(gio::ApplicationFlags::NON_UNIQUE)
        .build()
}

fn cliente(url: &str) -> Cliente {
    Cliente::new(
        Direcciones::locales(url),
        Credenciales {
            client_id: "x".into(),
            client_secret: "x".into(),
            refresh_token: "x".into(),
        },
    )
}

async fn esperar(que: &str, mut f: impl FnMut() -> bool) {
    for _ in 0..300 {
        if f() {
            return;
        }
        glib::timeout_future(std::time::Duration::from_millis(50)).await;
    }
    panic!("no pasó: {que}");
}

/// Bóveda sincronizada con una nota en conflicto (como la deja `preparar-prueba`).
fn preparar(srv: &ServidorFalso) -> (PathBuf, PathBuf, String) {
    let base = std::env::temp_dir().join(format!("orbital-061-gtk-{}", glib::uuid_string_random()));
    let root = base.join("boveda");
    let dir = base.join("estado");
    let escribir = |r: &str, t: &str| {
        let p = root.join(r);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, t).unwrap();
    };
    escribir("wiki/Proyecto.md", "# Proyecto\n\nbase\n");
    escribir("wiki/Lecturas/Libro.md", "# Libro\n");
    escribir("wiki/privado/Diario.md", "# Diario\n");
    let mut c = cliente(&srv.url);
    conectar(&mut c, &root, &dir, CUENTA, Destino::Nueva("Prueba".into())).unwrap();
    let mut con = orbital_drive::Conexion::leer(&root).unwrap().unwrap();
    con.poner_local("wiki/privado/", true);
    con.guardar(&root).unwrap();
    let cfg = Config {
        papelera: orbital_drive::Papelera::Boveda,
        dir_estado: dir.clone(),
        ..Config::new(&root)
    };
    let mut s = Sincronizador::new(
        cfg,
        cliente(&srv.url),
        orbital_drive::Estado::leer(&dir).unwrap().unwrap(),
        con,
        Box::new(|_| {}),
    );
    s.ciclo().unwrap();
    let raiz = s.estado.raiz.clone();
    let id = srv.datos().buscar("wiki/Proyecto.md", &raiz).unwrap();
    srv.datos()
        .editar(&id, b"# Proyecto\n\nde Drive\n", "Celular");
    std::thread::sleep(std::time::Duration::from_millis(5));
    escribir("wiki/Proyecto.md", "# Proyecto\n\nde este equipo\n");
    s.pedir_completa();
    s.ciclo().unwrap();
    assert_eq!(s.estado.conflictos.len(), 1);
    (root, dir, raiz)
}

/// US1, US3, US5: el motor arranca solo con la bóveda conectada, el explorador muestra el
/// estado de cada fila (y lo dice en el nombre accesible), la barra de estado resume, el menú de
/// la nota ofrece resolver, y un cambio guardado llega a Drive.
#[test]
#[ignore = "requiere GTK"]
fn drive_explorador_barra_y_conflicto() {
    let app = app_de_prueba();
    app.register(None::<&gio::Cancellable>).unwrap();
    glib::MainContext::default().block_on(async {
        let srv = ServidorFalso::iniciar();
        let (root, dir, raiz) = preparar(&srv);
        *drive::PRUEBA.lock().unwrap() = Some((srv.url.clone(), dir));
        let window = Window::new(&app);
        window.set_persist(false);
        window.0.window.set_default_size(1100, 800);
        window.present();
        let (v, tree, meta) = prepare(orbital_vault::open(&root).unwrap());
        window.show_vault(v, tree, meta);
        esperar("el motor arranca", || window.drive_activo()).await;
        let w = window.clone();
        esperar("el estado de la nota llega", move || {
            w.drive_estado("wiki/Lecturas/Libro.md")
                == Some(drive::EstadoFila::Drive(
                    orbital_drive::EstadoArchivo::Ambos,
                ))
        })
        .await;
        assert_eq!(
            window.drive_estado("wiki/Proyecto.md"),
            Some(drive::EstadoFila::Drive(
                orbital_drive::EstadoArchivo::Conflicto
            ))
        );
        assert_eq!(
            window.drive_estado("wiki/privado"),
            Some(drive::EstadoFila::Local)
        );
        // La carpeta resume el peor estado de su contenido.
        assert_eq!(
            window.drive_estado("wiki"),
            Some(drive::EstadoFila::Drive(
                orbital_drive::EstadoArchivo::Conflicto
            ))
        );
        // Filas visibles: ícono y nombre accesible con el estado.
        let w = window.clone();
        esperar("las filas pintadas", move || {
            w.0.drive_filas.borrow().get("wiki").is_some_and(|f| {
                f.icono.upgrade().is_some_and(|i| {
                    i.is_visible() && i.icon_name().as_deref() == Some("dialog-warning-symbolic")
                })
            })
        })
        .await;
        let etiqueta = window.0.drive_filas.borrow()["wiki"]
            .item
            .upgrade()
            .unwrap()
            .accessible_label()
            .to_string();
        assert_eq!(etiqueta, "Carpeta wiki, en conflicto con Drive");
        // Barra de estado.
        let boton = window.0.status.drive_boton().clone();
        let b = boton.clone();
        esperar("la barra de estado", move || {
            b.is_visible() && b.tooltip_text().is_some_and(|t| t.contains("1 conflicto"))
        })
        .await;
        // Menú de la nota en conflicto.
        let entry = window.entry("wiki/Proyecto.md").unwrap();
        window.show_entry(entry);
        let w = window.clone();
        esperar("la nota abierta", move || {
            w.0.current_entry
                .borrow()
                .as_ref()
                .is_some_and(|e| e.path.as_str() == "wiki/Proyecto.md")
        })
        .await;
        let items: Vec<String> = window
            .items_menu_nota()
            .into_iter()
            .map(|i| i.label)
            .collect();
        assert!(
            items
                .iter()
                .any(|i| i == "Resolver el conflicto con Drive…"),
            "{items:?}"
        );
        assert!(items.iter().any(|i| i == "Copiar enlace de Drive"));
        // «Conservar la de este equipo»: Drive queda con la de este equipo.
        window.drive_orden(orbital_drive::Orden::Resolver {
            ruta: "wiki/Proyecto.md".into(),
            mia: true,
        });
        let (s2, r2) = (srv.datos.clone(), raiz.clone());
        esperar("la resolución llega a Drive", move || {
            let d = s2.lock().unwrap();
            d.buscar("wiki/Proyecto.md", &r2)
                .is_some_and(|id| d.archivos[&id].contenido == b"# Proyecto\n\nde este equipo\n")
        })
        .await;
        let w = window.clone();
        esperar("sin conflictos", move || {
            w.0.drive.borrow().conflictos.is_empty()
        })
        .await;
        // Un archivo nuevo en el disco llega a Drive (vigilante → motor).
        std::fs::write(root.join("wiki/Lecturas/Nueva.md"), "# Nueva\n").unwrap();
        let (s2, r2) = (srv.datos.clone(), raiz.clone());
        esperar("la nota nueva llega a Drive", move || {
            s2.lock()
                .unwrap()
                .buscar("wiki/Lecturas/Nueva.md", &r2)
                .is_some()
        })
        .await;
        // Captura para el quickstart.
        if let Ok(d) = std::env::var("ORBITAL_CAPTURA_DIR") {
            glib::timeout_future(std::time::Duration::from_millis(600)).await;
            window
                .capture(&Path::new(&d).join("061-explorador.png"))
                .unwrap();
        }
        window.0.window.destroy();
        *drive::PRUEBA.lock().unwrap() = None;
        let _ = std::fs::remove_dir_all(root.parent().unwrap());
    });
}

/// FR-015 y SC-001: una bóveda sin `drive.yaml` no arranca ningún motor ni muestra nada de Drive.
#[test]
#[ignore = "requiere GTK"]
fn drive_sin_conectar_no_carga_nada() {
    let app = app_de_prueba();
    app.register(None::<&gio::Cancellable>).unwrap();
    glib::MainContext::default().block_on(async {
        let root =
            std::env::temp_dir().join(format!("orbital-061-sin-{}", glib::uuid_string_random()));
        std::fs::create_dir_all(root.join("wiki")).unwrap();
        std::fs::write(root.join("wiki/a.md"), "# A\n").unwrap();
        let window = Window::new(&app);
        window.set_persist(false);
        window.present();
        let (v, tree, meta) = prepare(orbital_vault::open(&root).unwrap());
        window.show_vault(v, tree, meta);
        glib::timeout_future(std::time::Duration::from_millis(800)).await;
        assert!(!window.drive_activo());
        assert!(!window.0.status.drive_boton().is_visible());
        assert_eq!(window.drive_estado("wiki/a.md"), None);
        assert!(
            !root.join(".orbital").exists(),
            "no escribió nada en la bóveda"
        );
        assert!(window.items_menu_drive().is_empty());
        window.0.window.destroy();
        let _ = std::fs::remove_dir_all(root);
    });
}

/// Una bóveda conectada en la que «lo nuevo en Drive» queda «solo en Drive» (061b): una nota y
/// una imagen creadas en la web, más una nota de este equipo que incrusta la imagen.
fn preparar_solo_drive(srv: &ServidorFalso) -> (PathBuf, PathBuf, String) {
    let base =
        std::env::temp_dir().join(format!("orbital-061b-gtk-{}", glib::uuid_string_random()));
    let root = base.join("boveda");
    let dir = base.join("estado");
    std::fs::create_dir_all(root.join("wiki")).unwrap();
    std::fs::create_dir_all(root.join("raw")).unwrap();
    std::fs::write(root.join("wiki/Visible.md"), "# Visible\n\n![[foto.png]]\n").unwrap();
    let mut c = cliente(&srv.url);
    conectar(&mut c, &root, &dir, CUENTA, Destino::Nueva("Prueba".into())).unwrap();
    let cfg = Config {
        papelera: orbital_drive::Papelera::Boveda,
        dir_estado: dir.clone(),
        dir_cache: dir.join("cache"),
        ..Config::new(&root)
    };
    let mut s = Sincronizador::new(
        cfg,
        cliente(&srv.url),
        orbital_drive::Estado::leer(&dir).unwrap().unwrap(),
        orbital_drive::Conexion::leer(&root).unwrap().unwrap(),
        Box::new(|_| {}),
    );
    s.predeterminados(
        orbital_drive::reglas::Ubicacion::Ambos,
        orbital_drive::reglas::Ubicacion::SoloDrive,
    );
    s.ciclo().unwrap();
    let raiz = s.estado.raiz.clone();
    {
        let mut d = srv.datos();
        let wiki = d.buscar("wiki", &raiz).unwrap();
        let raw = d.buscar("raw", &raiz).unwrap();
        d.crear(
            &wiki,
            "Remota.md",
            "# Remota\n\npalabrarara y [[Visible]] #nube\n".as_bytes(),
            "Web",
        );
        let png =
            include_bytes!("../../data/icons/hicolor/scalable/apps/io.github.caracelp.Orbital.svg");
        d.crear(&raw, "foto.png", &png[..], "Web");
    }
    s.pedir_completa();
    s.ciclo().unwrap();
    s.ciclo().unwrap();
    assert_eq!(s.estado.marcadores().len(), 2);
    (root, dir, raiz)
}

/// US2 y US4: lo «solo en Drive» aparece en el explorador desde el escaneo (sin red), con su
/// ícono y su estado en el nombre accesible; sin conexión se ve bloqueado y no se abre; con
/// conexión se baja a la caché y se abre; lo editado se sube; el selector «Ubicación» marca la
/// actual y «En ambos» lo trae a la bóveda.
#[test]
#[ignore = "requiere GTK"]
fn drive_solo_en_drive_marcadores_y_apertura() {
    let app = app_de_prueba();
    app.register(None::<&gio::Cancellable>).unwrap();
    glib::MainContext::default().block_on(async {
        use orbital_drive::reglas::Ubicacion;
        let srv = ServidorFalso::iniciar();
        let (root, dir, raiz) = preparar_solo_drive(&srv);
        *drive::PRUEBA.lock().unwrap() = Some((srv.url.clone(), dir.clone()));
        let window = Window::new(&app);
        window.set_persist(false);
        window.0.window.set_default_size(1100, 800);
        window.present();
        let (v, tree, meta) = prepare(orbital_vault::open(&root).unwrap());
        assert!(
            !root.join("wiki/Remota.md").exists(),
            "no está en la bóveda"
        );
        window.show_vault(v, tree, meta);
        // Desde el escaneo, antes que el motor: la entrada y su marca.
        assert!(window.entry("wiki/Remota.md").is_some());
        assert!(window.drive_es_marcador("raw/foto.png"));
        esperar("el motor arranca", || window.drive_activo()).await;
        let w = window.clone();
        esperar("el resumen llega", move || {
            w.0.drive.borrow().resumen.is_some()
        })
        .await;
        assert_eq!(
            window.drive_estado("wiki/Remota.md"),
            Some(drive::EstadoFila::Drive(
                orbital_drive::EstadoArchivo::SoloDrive
            ))
        );
        // El selector marca la ubicación actual.
        let items = window.items_ubicacion("wiki/Remota.md", false);
        let marcada: Vec<&str> = items
            .iter()
            .filter(|i| i.marcado == Some(true))
            .map(|i| i.label.as_str())
            .collect();
        assert_eq!(marcada, ["Ubicación: Solo en Drive"]);
        assert_eq!(
            window.items_ubicacion("wiki/Visible.md", false)[2].marcado,
            Some(true),
            "«En ambos»"
        );
        // El menú contextual del explorador (captura del menú abierto).
        let lista = window.0.list_view.clone();
        let menu = window
            .menu_contextual("wiki/Remota.md", lista.upcast_ref(), None)
            .expect("con la bóveda conectada hay menú");
        if let Ok(d) = std::env::var("ORBITAL_CAPTURA_DIR") {
            let w = menu.clone();
            esperar("el menú dibujado", move || w.is_mapped() && w.width() > 1).await;
            glib::timeout_future(std::time::Duration::from_millis(600)).await;
            window
                .capture_widget(
                    menu.upcast_ref(),
                    &Path::new(&d).join("061b-menu-ubicacion.png"),
                )
                .unwrap();
        }
        menu.popdown();
        // La fila de la nota «solo en Drive», con su estado en el nombre accesible.
        window.mostrar_en_explorador("wiki/Remota.md");
        let w = window.clone();
        esperar("la fila pintada", move || {
            w.0.drive_filas
                .borrow()
                .get("wiki/Remota.md")
                .is_some_and(|f| {
                    f.icono.upgrade().is_some_and(|i| {
                        i.is_visible() && i.icon_name().as_deref() == Some("folder-remote-symbolic")
                    })
                })
        })
        .await;
        let etiqueta = |w: &Window| {
            w.0.drive_filas.borrow()["wiki/Remota.md"]
                .item
                .upgrade()
                .unwrap()
                .accessible_label()
                .to_string()
        };
        assert_eq!(etiqueta(&window), "Nota Remota.md, solo en Drive");
        if let Ok(d) = std::env::var("ORBITAL_CAPTURA_DIR") {
            glib::timeout_future(std::time::Duration::from_millis(400)).await;
            window
                .capture(&Path::new(&d).join("061b-explorador.png"))
                .unwrap();
        }
        // Sin conexión: bloqueado, y abrirla explica por qué no.
        srv.datos().caido = true;
        window.drive_orden(orbital_drive::Orden::Red(false));
        let w = window.clone();
        esperar("bloqueada", move || {
            w.drive_estado("wiki/Remota.md") == Some(drive::EstadoFila::Bloqueado)
        })
        .await;
        let w = window.clone();
        esperar("la fila dice bloqueada", move || {
            etiqueta(&w) == "Nota Remota.md, solo en Drive, bloqueado sin conexión"
        })
        .await;
        window.show_entry(window.entry("wiki/Remota.md").unwrap());
        let w = window.clone();
        esperar("la página que lo explica", move || {
            w.0.content_stack
                .child_by_name("vacio")
                .and_downcast::<adw::StatusPage>()
                .is_some_and(|p| p.title() == "Solo en Drive")
                && w.0.content_stack.visible_child_name().as_deref() == Some("vacio")
        })
        .await;
        assert!(window.0.current_entry.borrow().is_none());
        if let Ok(d) = std::env::var("ORBITAL_CAPTURA_DIR") {
            glib::timeout_future(std::time::Duration::from_millis(400)).await;
            window
                .capture(&Path::new(&d).join("061b-bloqueado.png"))
                .unwrap();
        }
        // Con conexión: se baja a la caché y se abre.
        srv.datos().caido = false;
        window.drive_orden(orbital_drive::Orden::Red(true));
        let w = window.clone();
        esperar("en línea", move || w.drive_en_linea()).await;
        window.show_entry(window.entry("wiki/Remota.md").unwrap());
        let w = window.clone();
        esperar("la nota abierta", move || {
            w.0.current_entry
                .borrow()
                .as_ref()
                .is_some_and(|e| e.path.as_str() == "wiki/Remota.md")
        })
        .await;
        let copia = RelPath::new("wiki/Remota.md").unwrap().to_path(&root);
        assert!(
            copia.starts_with(dir.join("cache")),
            "la copia está en la caché"
        );
        assert!(!root.join("wiki/Remota.md").exists(), "y no en la bóveda");
        // Lo editado (como lo guarda el editor: en la copia) se sube y sigue «solo en Drive».
        std::thread::sleep(std::time::Duration::from_millis(5));
        std::fs::write(&copia, "# Remota\n\neditada en este equipo\n").unwrap();
        window.drive_orden(orbital_drive::Orden::Cambios(vec!["wiki/Remota.md".into()]));
        let (s2, r2) = (srv.datos.clone(), raiz.clone());
        esperar("el cambio llega a Drive", move || {
            let d = s2.lock().unwrap();
            d.buscar("wiki/Remota.md", &r2).is_some_and(|id| {
                d.archivos[&id].contenido == b"# Remota\n\neditada en este equipo\n"
            })
        })
        .await;
        assert!(!root.join("wiki/Remota.md").exists());
        // «En ambos»: vuelve a la bóveda.
        window.drive_ubicar("wiki/Remota.md", false, Ubicacion::Ambos);
        let r = root.clone();
        esperar("en la bóveda", move || r.join("wiki/Remota.md").is_file()).await;
        let w = window.clone();
        esperar("ya no es un marcador", move || {
            !w.drive_es_marcador("wiki/Remota.md")
        })
        .await;
        window.0.window.destroy();
        *drive::PRUEBA.lock().unwrap() = None;
        let _ = std::fs::remove_dir_all(root.parent().unwrap());
    });
}

/// Las parciales (bajadas a medias) de la caché de la prueba.
fn parciales(dir: &Path) -> Vec<String> {
    std::fs::read_dir(dir.join("cache/parcial"))
        .map(|rd| {
            rd.flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default()
}

/// Pendientes de la 061b: bajar algo grande para abrirlo muestra el progreso y se cancela sin
/// dejar nada a medias; «Abrir con otra aplicación» lo baja antes (diálogo con el mismo progreso)
/// y sube lo que esa aplicación guarda; sin conexión, renombrar lo «solo en Drive» queda en cola
/// («pendiente» en el explorador) y se aplica al volver la red.
#[test]
#[ignore = "requiere GTK"]
fn drive_pendientes_progreso_cola_y_abrir_con() {
    let app = app_de_prueba();
    app.register(None::<&gio::Cancellable>).unwrap();
    glib::MainContext::default().block_on(async {
        let srv = ServidorFalso::iniciar();
        let (root, dir, raiz) = preparar_solo_drive(&srv);
        // Un video grande «solo en Drive», creado en la web.
        {
            let mut d = srv.datos();
            let raw = d.buscar("raw", &raiz).unwrap();
            let v: Vec<u8> = (0..3_000_000u32).map(|i| (i % 251) as u8).collect();
            d.crear(&raw, "Viaje.mp4", &v, "Web");
        }
        *drive::PRUEBA.lock().unwrap() = Some((srv.url.clone(), dir.clone()));
        let window = Window::new(&app);
        window.set_persist(false);
        window.0.window.set_default_size(1100, 800);
        window.present();
        let (v, tree, meta) = prepare(orbital_vault::open(&root).unwrap());
        window.show_vault(v, tree, meta);
        esperar("el motor arranca", || window.drive_activo()).await;
        let w = window.clone();
        esperar("el video llega como marcador", move || {
            w.drive_es_marcador("raw/Viaje.mp4") && w.entry("raw/Viaje.mp4").is_some()
        })
        .await;
        let w = window.clone();
        esperar("en línea", move || w.drive_en_linea()).await;
        let captura = std::env::var("ORBITAL_CAPTURA_DIR").ok();

        // 1. Abrir: el progreso real en el centro, con «Cancelar».
        srv.datos().ritmo_bajada = Some((32 * 1024, std::time::Duration::from_millis(30)));
        window.show_entry(window.entry("raw/Viaje.mp4").unwrap());
        let w = window.clone();
        esperar("avanza", move || {
            w.0.drive
                .borrow()
                .bajada
                .as_ref()
                .is_some_and(|b| b.barra_fraccion() > 0.0)
        })
        .await;
        assert_eq!(
            window.0.content_stack.visible_child_name().as_deref(),
            Some("drive-bajada")
        );
        if let Some(d) = &captura {
            glib::timeout_future(std::time::Duration::from_millis(1800)).await;
            window
                .capture(&Path::new(d).join("061b-progreso.png"))
                .unwrap();
        }
        let (texto, boton) = {
            let d = window.0.drive.borrow();
            let b = d.bajada.as_ref().unwrap();
            (b.barra_texto(), b.cancelar.clone())
        };
        assert!(texto.ends_with('%'), "{texto}");
        assert_eq!(boton.label().as_deref(), Some("Cancelar"));
        boton.emit_clicked();
        let w = window.clone();
        esperar("la página dice cancelada", move || {
            w.0.content_stack
                .child_by_name("vacio")
                .and_downcast::<adw::StatusPage>()
                .is_some_and(|p| p.title() == "Bajada cancelada")
        })
        .await;
        let d2 = dir.clone();
        esperar("nada a medias", move || parciales(&d2).is_empty()).await;
        assert!(window.0.current_entry.borrow().is_none());
        // El motor sigue sano: el resumen sigue llegando y sin errores.
        window.drive_orden(orbital_drive::Orden::Ahora);
        let w = window.clone();
        esperar("ciclo sin error", move || {
            w.0.drive
                .borrow()
                .resumen
                .as_ref()
                .is_some_and(|r| r.error.is_none() && !r.sincronizando)
        })
        .await;

        // 2. «Abrir con otra aplicación»: lo baja antes, en un diálogo con el mismo progreso.
        window.abrir_con_otra("raw/Viaje.mp4");
        let w = window.clone();
        esperar("el diálogo avanza", move || {
            w.0.drive.borrow().bajada.as_ref().is_some_and(|b| {
                b.para == drive_bajada::ParaQue::AbrirCon && b.barra_fraccion() > 0.0
            })
        })
        .await;
        if let Some(d) = &captura {
            glib::timeout_future(std::time::Duration::from_millis(1800)).await;
            window
                .capture(&Path::new(d).join("061b-abrir-con.png"))
                .unwrap();
        }
        srv.datos().ritmo_bajada = None;
        esperar("se abrió la copia", || {
            drive_bajada::LANZADAS.with(|l| !l.borrow().is_empty())
        })
        .await;
        let copia = drive_bajada::LANZADAS.with(|l| l.borrow()[0].clone());
        assert!(copia.starts_with(dir.join("cache")), "la copia de la caché");
        assert_eq!(std::fs::metadata(&copia).unwrap().len(), 3_000_000);
        assert!(!root.join("raw/Viaje.mp4").exists());
        // La otra aplicación guarda la copia (escribiendo otro archivo y renombrándolo encima):
        // el cambio sube.
        glib::timeout_future(std::time::Duration::from_millis(300)).await;
        let tmp = copia.with_extension("tmp");
        std::fs::write(&tmp, b"video recortado por otra app").unwrap();
        std::fs::rename(&tmp, &copia).unwrap();
        let (s2, r2) = (srv.datos.clone(), raiz.clone());
        esperar("el cambio llega a Drive", move || {
            let d = s2.lock().unwrap();
            d.buscar("raw/Viaje.mp4", &r2)
                .is_some_and(|id| d.archivos[&id].contenido == b"video recortado por otra app")
        })
        .await;

        // 3. Sin conexión: renombrar queda en cola, «pendiente».
        srv.datos().caido = true;
        window.drive_orden(orbital_drive::Orden::Red(false));
        let w = window.clone();
        esperar("sin conexión", move || !w.drive_en_linea()).await;
        window
            .do_rename(
                RelPath::new("wiki/Remota.md").unwrap(),
                RelPath::new("wiki/Remota en cola.md").unwrap(),
                false,
            )
            .await;
        let w = window.clone();
        esperar("la fila nueva, pendiente", move || {
            w.entry("wiki/Remota en cola.md").is_some()
                && w.drive_estado("wiki/Remota en cola.md")
                    == Some(drive::EstadoFila::Drive(
                        orbital_drive::EstadoArchivo::Pendiente,
                    ))
        })
        .await;
        assert!(window.entry("wiki/Remota.md").is_none());
        window.mostrar_en_explorador("wiki/Remota en cola.md");
        let w = window.clone();
        esperar("la fila pintada pendiente", move || {
            w.0.drive_filas
                .borrow()
                .get("wiki/Remota en cola.md")
                .is_some_and(|f| {
                    f.icono.upgrade().is_some_and(|i| {
                        i.icon_name().as_deref() == Some("document-open-recent-symbolic")
                    }) && f
                        .item
                        .upgrade()
                        .is_some_and(|it| it.accessible_label().contains("cambio pendiente"))
                })
        })
        .await;
        if let Some(d) = &captura {
            glib::timeout_future(std::time::Duration::from_millis(400)).await;
            window
                .capture(&Path::new(d).join("061b-pendiente.png"))
                .unwrap();
        }
        // Vuelve la red: se aplica en Drive (mismo id) y deja de estar pendiente.
        let id = srv.datos().buscar("wiki/Remota.md", &raiz).unwrap();
        srv.datos().caido = false;
        window.drive_orden(orbital_drive::Orden::Red(true));
        let (s2, r2, id2) = (srv.datos.clone(), raiz.clone(), id.clone());
        esperar("renombrada en Drive", move || {
            s2.lock().unwrap().buscar("wiki/Remota en cola.md", &r2) == Some(id2.clone())
        })
        .await;
        let w = window.clone();
        esperar("ya no pendiente", move || {
            w.drive_estado("wiki/Remota en cola.md")
                == Some(drive::EstadoFila::Drive(
                    orbital_drive::EstadoArchivo::SoloDrive,
                ))
        })
        .await;
        window.0.window.destroy();
        *drive::PRUEBA.lock().unwrap() = None;
        let _ = std::fs::remove_dir_all(root.parent().unwrap());
    });
}

/// 082 (T042): la portada de una obra está «solo en Drive». Sin conexión la grilla muestra el
/// bloque de color y no pide nada; con conexión, abrir la ficha baja esa portada sola.
#[test]
#[ignore = "requiere GTK"]
fn drive_portada_de_garden_solo_en_drive() {
    let app = app_de_prueba();
    app.register(None::<&gio::Cancellable>).unwrap();
    glib::MainContext::default().block_on(async {
        let srv = ServidorFalso::iniciar();
        let base =
            std::env::temp_dir().join(format!("orbital-082-drive-{}", glib::uuid_string_random()));
        let root = base.join("boveda");
        let dir = base.join("estado");
        let pelis = root.join("wiki/garden/medios/peliculas");
        std::fs::create_dir_all(&pelis).unwrap();
        std::fs::create_dir_all(root.join("raw")).unwrap();
        let obra = |titulo: &str, portada: &str| {
            std::fs::write(
                pelis.join(format!("{titulo}.md")),
                format!(
                    "---\ntype: obra\nmedio: pelicula\ntitle: {titulo}\nportada: \"[[{portada}]]\"\n---\n"
                ),
            )
            .unwrap();
        };
        obra("Nosferatu", "Nosferatu.png");
        obra("Metropolis", "Metropolis.png");
        let mut c = cliente(&srv.url);
        conectar(&mut c, &root, &dir, CUENTA, Destino::Nueva("Prueba".into())).unwrap();
        let cfg = Config {
            papelera: orbital_drive::Papelera::Boveda,
            dir_estado: dir.clone(),
            dir_cache: dir.join("cache"),
            ..Config::new(&root)
        };
        let mut s = Sincronizador::new(
            cfg,
            cliente(&srv.url),
            orbital_drive::Estado::leer(&dir).unwrap().unwrap(),
            orbital_drive::Conexion::leer(&root).unwrap().unwrap(),
            Box::new(|_| {}),
        );
        s.predeterminados(
            orbital_drive::reglas::Ubicacion::Ambos,
            orbital_drive::reglas::Ubicacion::SoloDrive,
        );
        s.ciclo().unwrap();
        let raiz = s.estado.raiz.clone();
        // Dos portadas subidas desde otro equipo: quedan «solo en Drive».
        let png = gtk::gdk_pixbuf::Pixbuf::new(gtk::gdk_pixbuf::Colorspace::Rgb, false, 8, 60, 90)
            .unwrap();
        png.fill(0xd0_40_80_ff);
        let png = png.save_to_bufferv("png", &[]).unwrap();
        {
            let mut d = srv.datos();
            let medios = d.buscar("wiki/garden/medios", &raiz).unwrap();
            d.crear(&medios, "Nosferatu.png", &png, "Web");
            d.crear(&medios, "Metropolis.png", &png, "Web");
        }
        s.pedir_completa();
        s.ciclo().unwrap();
        s.ciclo().unwrap();
        assert_eq!(s.estado.marcadores().len(), 2);
        drop(s);
        *drive::PRUEBA.lock().unwrap() = Some((srv.url.clone(), dir.clone()));
        let window = Window::new(&app);
        window.set_persist(false);
        window.0.window.set_default_size(1100, 800);
        window.present();
        let (v, tree, meta) = prepare(orbital_vault::open(&root).unwrap());
        window.show_vault(v, tree, meta);
        esperar("el motor arranca", || window.drive_activo()).await;
        let w = window.clone();
        esperar("el resumen llega", move || {
            w.0.drive.borrow().resumen.is_some()
        })
        .await;
        // Sin conexión: la grilla con bloques de color, sin pedidos.
        srv.datos().caido = true;
        window.drive_orden(orbital_drive::Orden::Red(false));
        let w = window.clone();
        esperar("sin conexión", move || !w.drive_en_linea()).await;
        let medios = window.entrar_garden().expect("hay bóveda");
        esperar("la colección", || medios.resultados() == 2).await;
        glib::timeout_future(std::time::Duration::from_millis(500)).await;
        assert!(window.0.drive.borrow().pedidos.is_empty(), "la grilla no baja nada");
        let copia = RelPath::new("wiki/garden/medios/Nosferatu.png")
            .unwrap()
            .to_path(&root);
        assert!(!copia.exists());
        // Con conexión, la ficha de Nosferatu baja su portada (y solo esa).
        srv.datos().caido = false;
        window.drive_orden(orbital_drive::Orden::Red(true));
        let w = window.clone();
        esperar("en línea", move || w.drive_en_linea()).await;
        glib::timeout_future(std::time::Duration::from_millis(300)).await;
        assert!(window.0.drive.borrow().pedidos.is_empty(), "ni al volver la red");
        let n = medios
            .indice_de("wiki/garden/medios/peliculas/Nosferatu.md")
            .unwrap();
        medios.prueba_abrir_ficha(n);
        let c2 = copia.clone();
        esperar("la portada bajada", move || c2.is_file()).await;
        let m = medios.clone();
        esperar("la ficha la muestra", move || m.prueba_portada_visible()).await;
        assert!(
            !RelPath::new("wiki/garden/medios/Metropolis.png")
                .unwrap()
                .to_path(&root)
                .exists(),
            "la otra portada sigue sin bajar"
        );
        window.0.window.destroy();
        *drive::PRUEBA.lock().unwrap() = None;
        let _ = std::fs::remove_dir_all(base);
    });
}
