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

fn lineas_distintas(a: &str, b: &str) -> Vec<(String, String)> {
    let (a, b): (Vec<&str>, Vec<&str>) = (a.lines().collect(), b.lines().collect());
    assert_eq!(a.len(), b.len(), "la cantidad de líneas no cambia");
    a.iter()
        .zip(&b)
        .filter(|(x, y)| x != y)
        .map(|(x, y)| ((*x).to_owned(), (*y).to_owned()))
        .collect()
}

/// US2 (T027, SC-006): una película nueva completa; puntuar y «me gusta» cambian solo su línea;
/// una edición a mano del archivo llega a la ficha.
#[test]
#[ignore = "requiere GTK/DBus; tools/verificar-082-us2.sh"]
fn garden_obra_nueva_y_edicion() {
    let app = app_de_prueba("Nueva");
    app.register(None::<&gio::Cancellable>).unwrap();
    glib::MainContext::default().block_on(async {
        let root = boveda_de_prueba("nueva");
        let window = abrir(&app, &root);
        let medios = window.entrar_garden().expect("hay bóveda");
        assert!(esperar(|| medios.resultados() == 3).await);
        medios.nueva_obra();
        medios.prueba_borrador(|b| {
            b.titulo = "La noche del cazador".into();
            b.anio = Some(1955);
            b.creador = vec!["Charles Laughton".into()];
            b.generos = vec!["drama".into(), "suspenso".into()];
            b.puntuacion = orbital_garden::Puntuacion::leer("4.5");
            b.me_gusta = true;
            b.estado = Some(orbital_garden::Estado::Terminada);
            b.registros = vec![orbital_garden::Fecha::leer("2026-03-01").unwrap()];
            b.agregada = orbital_garden::Fecha::leer("2026-03-02");
        });
        medios.prueba_guardar_nueva();
        let archivo = root.join("wiki/garden/medios/peliculas/La noche del cazador (1955).md");
        assert!(esperar(|| archivo.is_file()).await, "crea la nota");
        let texto = std::fs::read_to_string(&archivo).unwrap();
        assert_eq!(
            texto,
            "---\ntype: obra\nmedio: pelicula\ntitle: La noche del cazador\nanio: 1955\ncreador: [Charles Laughton]\ngeneros: [drama, suspenso]\nestado: terminada\npuntuacion: 4.5\nme-gusta: true\nregistros: [2026-03-01]\nagregada: 2026-03-02\n---\n"
        );
        let ruta = "wiki/garden/medios/peliculas/La noche del cazador (1955).md";
        assert!(
            esperar(|| medios.prueba_ficha().0.as_ref().map(RelPath::as_str) == Some(ruta)).await,
            "la ficha queda sobre la obra creada"
        );
        assert_eq!(medios.resultados(), 4);
        // Tres estrellas: cambia solo la línea de la puntuación.
        medios.prueba_estrellas(6);
        assert!(
            esperar(|| std::fs::read_to_string(&archivo)
                .unwrap()
                .contains("puntuacion: 3\n"))
            .await
        );
        let tras_puntuar = std::fs::read_to_string(&archivo).unwrap();
        assert_eq!(
            lineas_distintas(&texto, &tras_puntuar),
            vec![("puntuacion: 4.5".into(), "puntuacion: 3".into())]
        );
        assert_eq!(texto.len() - tras_puntuar.len(), 2, "solo esos bytes");
        // «Me gusta» apagado: se quita esa línea (sin «me gusta» no se escribe la clave).
        medios.prueba_me_gusta(false);
        assert!(
            esperar(|| !std::fs::read_to_string(&archivo)
                .unwrap()
                .contains("me-gusta"))
            .await
        );
        let tras_gusta = std::fs::read_to_string(&archivo).unwrap();
        assert_eq!(tras_gusta, tras_puntuar.replace("me-gusta: true\n", ""));
        // Una edición a mano (otro programa) llega a la ficha.
        glib::timeout_future(std::time::Duration::from_millis(300)).await;
        std::fs::write(&archivo, tras_gusta.replace("anio: 1955", "anio: 1956")).unwrap();
        assert!(
            esperar(|| medios.prueba_ficha().2.contains("1956")).await,
            "la ficha muestra el año nuevo: {:?}",
            medios.prueba_ficha()
        );
        let _ = std::fs::remove_dir_all(root);
    });
}

/// Una bóveda con `n` obras de los cinco tipos (como la del ejemplo `generar-medios`).
fn boveda_grande(nombre: &str, n: usize) -> PathBuf {
    let root = std::env::temp_dir().join(format!(
        "orbital-082-{nombre}-{}",
        glib::uuid_string_random()
    ));
    let medios = root.join("wiki/garden/medios");
    std::fs::create_dir_all(&medios).unwrap();
    std::fs::create_dir_all(root.join("raw")).unwrap();
    let tipos = ["pelicula", "serie", "cancion", "videojuego", "libro"];
    let generos = ["terror", "drama", "comedia", "misterio"];
    let estados = ["pendiente", "en-curso", "terminada", "abandonada"];
    for i in 0..n {
        let mut t = format!(
            "---\ntype: obra\nmedio: {}\ntitle: Obra {} {}\nanio: {}\ngeneros: [{}]\nestado: {}\n",
            tipos[i % 5],
            ["La", "El", "Una", "Otra"][i % 4],
            (i * 7919) % 10007,
            1920 + (i * 13) % 100,
            generos[i % 4],
            estados[(i / 5) % 4],
        );
        if i % 3 != 0 {
            t.push_str(&format!("puntuacion: {}\n", (i % 10 + 1) as f32 / 2.0));
        }
        if i % 4 == 0 {
            t.push_str("me-gusta: true\n");
        }
        t.push_str(&format!(
            "registros: [2026-{:02}-{:02}]\nagregada: 2025-01-01\n---\n",
            i % 12 + 1,
            i % 28 + 1
        ));
        std::fs::write(medios.join(format!("Obra {i}.md")), t).unwrap();
    }
    root
}

/// US3 (T032): con 2000 obras, cada filtro y orden de la grilla es lo que da
/// `Coleccion::consultar`; `Intro` en una celda abre su ficha.
#[test]
#[ignore = "requiere GTK/DBus; tools/verificar-082-us3.sh"]
fn garden_filtros_y_orden() {
    use orbital_garden::{Estado, Medio, Orden, Puntuacion};
    let app = app_de_prueba("Filtros");
    app.register(None::<&gio::Cancellable>).unwrap();
    glib::MainContext::default().block_on(async {
        let root = boveda_grande("filtros", 2000);
        let window = abrir(&app, &root);
        let medios = window.entrar_garden().expect("hay bóveda");
        assert!(
            esperar(|| medios.resultados() == 2000).await,
            "carga la colección"
        );
        type Paso = fn(&mut orbital_garden::Consulta);
        let pasos: [Paso; 12] = [
            |q| q.medio = Some(Medio::Pelicula),
            |q| q.medio = Some(Medio::Libro),
            |q| q.medio = None,
            |q| q.orden = Orden::Titulo,
            |q| q.descendente = true,
            |q| q.orden = Orden::Anio,
            |q| q.orden = Orden::Puntuacion,
            |q| q.orden = Orden::Agregada,
            |q| q.puntuacion_min = Puntuacion::leer("3"),
            |q| q.estados = Estado::Terminada.bit() | Estado::EnCurso.bit(),
            |q| q.solo_me_gusta = true,
            |q| q.texto = "la obra 1".into(),
        ];
        for (k, paso) in pasos.into_iter().enumerate() {
            medios.consultar_con(paso);
            let (modelo, esperado) = medios.prueba_resultado();
            assert_eq!(modelo, esperado, "paso {k}");
        }
        medios.consultar_con(|q| *q = orbital_garden::Consulta::default());
        medios.consultar_con(|q| q.generos = vec!["terror".into()]);
        let (modelo, esperado) = medios.prueba_resultado();
        assert_eq!(modelo.len(), 500);
        assert_eq!(modelo, esperado);
        // Intro sobre la cuarta celda abre su ficha.
        let titulo = medios.titulo_en(3).unwrap();
        medios.prueba_activar(3);
        assert!(esperar(|| medios.prueba_ficha().1 == titulo).await);
        let _ = std::fs::remove_dir_all(root);
    });
}

/// US4 (T037): tres fechas de una película y una de un libro, del más nuevo al más viejo, con
/// un encabezado por mes y «otra vez» en las repetidas.
#[test]
#[ignore = "requiere GTK/DBus; tools/verificar-082-us4.sh"]
fn garden_diario() {
    let app = app_de_prueba("Diario");
    app.register(None::<&gio::Cancellable>).unwrap();
    glib::MainContext::default().block_on(async {
        let root = boveda_de_prueba("diario");
        std::fs::write(
            root.join("wiki/garden/medios/peliculas/Nosferatu (1922).md"),
            "---\ntype: obra\nmedio: pelicula\ntitle: Nosferatu\nanio: 1922\nregistros: [2026-10-31, 2025-10-31, 2024-03-02]\n---\n",
        )
        .unwrap();
        std::fs::create_dir_all(root.join("wiki/garden/medios/libros")).unwrap();
        std::fs::write(
            root.join("wiki/garden/medios/libros/Drácula (1897).md"),
            "---\ntype: obra\nmedio: libro\ntitle: Drácula\nanio: 1897\nregistros: [2026-10-15]\n---\n",
        )
        .unwrap();
        let window = abrir(&app, &root);
        let medios = window.entrar_garden().expect("hay bóveda");
        assert!(esperar(|| medios.resultados() == 4).await);
        let filas = medios.prueba_diario();
        let f = |s: &str| orbital_garden::Fecha::leer(s).unwrap();
        let o = |t: &str| Some(t.to_owned());
        assert_eq!(
            filas,
            vec![
                (None, f("2026-10-31"), false),
                (o("Nosferatu"), f("2026-10-31"), true),
                (o("Drácula"), f("2026-10-15"), false),
                (None, f("2025-10-31"), false),
                (o("Nosferatu"), f("2025-10-31"), true),
                (None, f("2024-03-02"), false),
                (o("Nosferatu"), f("2024-03-02"), false),
            ]
        );
        let _ = std::fs::remove_dir_all(root);
    });
}

/// US5 (T040): reordenar con `Alt+↓` reescribe la lista; renombrar una obra en Ground actualiza
/// los enlaces de dos listas.
#[test]
#[ignore = "requiere GTK/DBus; tools/verificar-082-us5.sh"]
fn garden_listas() {
    let app = app_de_prueba("Listas");
    app.register(None::<&gio::Cancellable>).unwrap();
    glib::MainContext::default().block_on(async {
        let root = boveda_de_prueba("listas");
        let dir = root.join("wiki/garden/medios/listas");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("Terror de los 20.md"),
            "---\ntype: lista-medios\ntitle: Terror de los 20\nnumerada: true\n---\nLo mejor del expresionismo.\n\n1. [[Nosferatu (1922)]] — la escalera\n2. [[Häxan (1922)]]\n3. [[Metropolis (1927)]]\n\nNotas al pie.\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("Para volver a ver.md"),
            "---\ntype: lista-medios\ntitle: Para volver a ver\n---\n- [[Nosferatu (1922)]]\n",
        )
        .unwrap();
        let window = abrir(&app, &root);
        let medios = window.entrar_garden().expect("hay bóveda");
        assert!(esperar(|| medios.prueba_listas().0 == 2).await);
        let terror = dir.join("Terror de los 20.md");
        medios.prueba_elegir_lista("wiki/garden/medios/listas/Terror de los 20.md");
        assert_eq!(medios.prueba_listas().1, 3);
        // Alt+↓ en la primera: Nosferatu pasa al segundo lugar.
        medios.prueba_mover(0, 1);
        assert!(
            esperar(|| std::fs::read_to_string(&terror)
                .unwrap()
                .contains("1. [[Häxan (1922)]]\n2. [[Nosferatu (1922)]] — la escalera\n"))
            .await
        );
        let t = std::fs::read_to_string(&terror).unwrap();
        assert!(t.starts_with("---\ntype: lista-medios\ntitle: Terror de los 20\n"));
        assert!(t.contains("Lo mejor del expresionismo.\n"));
        assert!(t.ends_with("\nNotas al pie.\n"), "lo demás se conserva: {t}");
        // Renombrar la obra en Ground.
        let de = RelPath::new("wiki/garden/medios/peliculas/Nosferatu (1922).md").unwrap();
        let a = RelPath::new("wiki/garden/medios/peliculas/Nosferatu, una sinfonía (1922).md")
            .unwrap();
        // Lo que hace «Renombrar» al responder «Actualizar» en el aviso de los enlaces.
        let vault = window.0.vault.borrow().clone().unwrap();
        let plan = vault.plan_link_updates(&de, &a, None);
        assert_eq!(plan.files(), 2, "los enlaces de las dos listas");
        window.do_rename(de, a, false).await;
        let ctx = crate::write_ctx::now(Some(vault.config()));
        let (_, fallidos) = vault.apply_link_updates(&plan, &ctx);
        assert!(fallidos.is_empty());
        let volver = dir.join("Para volver a ver.md");
        assert!(
            esperar(|| {
                std::fs::read_to_string(&terror)
                    .unwrap()
                    .contains("[[Nosferatu, una sinfonía (1922)]] — la escalera")
                    && std::fs::read_to_string(&volver)
                        .unwrap()
                        .contains("- [[Nosferatu, una sinfonía (1922)]]")
            })
            .await,
            "los enlaces de las dos listas siguen a la obra: {} / {} / {:?}",
            std::fs::read_to_string(&terror).unwrap(),
            std::fs::read_to_string(dir.join("Para volver a ver.md")).unwrap(),
            std::fs::read_dir(root.join("wiki/garden/medios/peliculas"))
                .unwrap()
                .flatten()
                .map(|e| e.file_name())
                .collect::<Vec<_>>()
        );
        // Y la lista la sigue encontrando.
        assert!(
            esperar(|| {
                medios.prueba_elegir_lista("wiki/garden/medios/listas/Terror de los 20.md");
                medios.prueba_listas().1 == 3 && medios.lista_sin_faltantes()
            })
            .await
        );
        let _ = std::fs::remove_dir_all(root);
    });
}

/// SC-005: elegir como portada una foto de 4000×6000 no traba la ventana (ningún cuadro de más
/// de 50 ms mientras se copia reducida y se muestra) y la copia pesa menos de 300 KB.
#[test]
#[ignore = "requiere GTK/DBus; arma una imagen de 24 Mpx"]
fn garden_portada_grande_no_traba() {
    let app = app_de_prueba("PortadaGrande");
    app.register(None::<&gio::Cancellable>).unwrap();
    glib::MainContext::default().block_on(async {
        let root = boveda_de_prueba("portada-grande");
        let fuera = root.with_extension("fuentes");
        std::fs::create_dir_all(&fuera).unwrap();
        let foto = fuera.join("foto.jpg");
        crate::garden::medios::portada::foto_de_prueba(&foto, 4000, 6000);
        let window = abrir(&app, &root);
        let medios = window.entrar_garden().expect("hay bóveda");
        assert!(esperar(|| medios.resultados() == 3).await);
        medios.prueba_abrir_ficha(0);
        let (ruta, _, _) = medios.prueba_ficha();
        let nota = ruta.expect("la ficha tiene obra").to_path(&root);
        glib::timeout_future(std::time::Duration::from_millis(500)).await;
        // Cada cuadro anota cuánto pasó desde el anterior.
        let peor = std::rc::Rc::new(Cell::new(std::time::Duration::ZERO));
        let cuadros = std::rc::Rc::new(Cell::new(0u32));
        let anterior = Cell::new(None::<std::time::Instant>);
        let (p, c) = (peor.clone(), cuadros.clone());
        let id = window.0.window.add_tick_callback(move |_, _| {
            let ahora = std::time::Instant::now();
            if let Some(a) = anterior.replace(Some(ahora)) {
                p.set(p.get().max(ahora - a));
                c.set(c.get() + 1);
            }
            glib::ControlFlow::Continue
        });
        let t = std::time::Instant::now();
        medios.prueba_portada_desde(&foto);
        assert!(
            esperar(|| medios.prueba_portada_visible()
                && std::fs::read_to_string(&nota).unwrap().contains("portada:"))
            .await,
            "la portada se copia, se enlaza y se ve"
        );
        let tiempo = t.elapsed();
        // Unos cuadros más: la imagen nueva ya dibujada.
        glib::timeout_future(std::time::Duration::from_millis(200)).await;
        id.remove();
        let copia = std::fs::read_dir(root.join("wiki/garden/medios/portadas"))
            .unwrap()
            .flatten()
            .next()
            .expect("la copia")
            .path();
        let peso = std::fs::metadata(&copia).unwrap().len();
        eprintln!(
            "SC-005: portada lista en {tiempo:?}; {} cuadros, el más largo {:?}; copia de {} KiB",
            cuadros.get(),
            peor.get(),
            peso / 1024
        );
        assert!(cuadros.get() > 5, "la ventana siguió dibujando");
        assert!(
            peor.get() < std::time::Duration::from_millis(50),
            "ningún cuadro de más de 50 ms: {:?}",
            peor.get()
        );
        assert!(peso < crate::garden::medios::portada::PESO);
        let _ = std::fs::remove_dir_all(root);
        let _ = std::fs::remove_dir_all(fuera);
    });
}

/// Capturas de Garden (082) a 1440×900: la grilla, la ficha, el Diario y las Listas.
/// `ORBITAL_CAPTURA_BOVEDA=<bóveda> ORBITAL_CAPTURA_DIR=<carpeta>` (una bóveda temporal con obras
/// y listas, por ejemplo la de `generar-medios`).
#[test]
#[ignore = "captura de desarrollo; requiere GTK"]
fn garden_capturas() {
    let (Some(boveda), Some(dir)) = (
        std::env::var_os("ORBITAL_CAPTURA_BOVEDA"),
        std::env::var_os("ORBITAL_CAPTURA_DIR"),
    ) else {
        return;
    };
    let app = app_de_prueba("Capturas");
    crate::style::apply();
    app.register(None::<&gio::Cancellable>).unwrap();
    glib::MainContext::default().block_on(async {
        let window = Window::new(&app);
        window.set_persist(false);
        window.0.window.set_default_size(1440, 900);
        let v = orbital_vault::open(Path::new(&boveda)).unwrap();
        let tree = build_tree(v.entries());
        window.show_vault(v, tree, orbital_vault::NoteMeta::default());
        window.0.window.present();
        let medios = window.entrar_garden().expect("hay bóveda");
        assert!(esperar(|| medios.resultados() > 0).await);
        let guardar = |nombre: &str| {
            let (ancho, alto) = (window.0.window.width(), window.0.window.height());
            let pintable = gtk::WidgetPaintable::new(Some(&window.0.window));
            let snap = gtk::Snapshot::new();
            pintable.snapshot(&snap, f64::from(ancho), f64::from(alto));
            let node = snap.to_node().expect("cuadro");
            window
                .0
                .window
                .renderer()
                .unwrap()
                .render_texture(&node, None)
                .save_to_png(Path::new(&dir).join(format!("{nombre}.png")))
                .unwrap();
        };
        let pausa = |ms| glib::timeout_future(std::time::Duration::from_millis(ms));
        pausa(1500).await;
        guardar("grilla");
        medios.prueba_activar(0);
        pausa(1200).await;
        guardar("ficha");
        medios.prueba_cerrar_ficha();
        medios.mostrar_vista("diario");
        pausa(900).await;
        guardar("diario");
        medios.mostrar_vista("listas");
        if let Ok(l) = std::env::var("ORBITAL_CAPTURA_LISTA") {
            medios.prueba_elegir_lista(&l);
        }
        pausa(900).await;
        guardar("listas");
        window.0.window.destroy();
    });
}
