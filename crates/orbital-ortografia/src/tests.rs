use std::fs;
use std::path::PathBuf;
use std::time::Instant;

use super::*;

fn temp_dir(nombre: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "orbital-ortografia-{nombre}-{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// Crea dos diccionarios Hunspell reales (español UTF-8 e inglés UTF-8) en una carpeta temporal.
fn crear_diccionarios_prueba(dir: &std::path::Path) {
    fs::write(
        dir.join("es_AR.aff"),
        "SET UTF-8\nTRY esianrtolcdugmphbyfvqóáéíúñzjxkw\nMAP 5\nMAP aá\nMAP eé\nMAP ií\nMAP oó\nMAP uú\n",
    )
    .unwrap();
    fs::write(
        dir.join("es_AR.dic"),
        "18\n\
         hola\n\
         mundo\n\
         canción\n\
         árbol\n\
         palabra\n\
         correcta\n\
         texto\n\
         teórico\n\
         práctico\n\
         nota\n\
         prueba\n\
         casa\n\
         el\n\
         la\n\
         una\n\
         es\n\
         con\n\
         y\n",
    )
    .unwrap();

    fs::write(
        dir.join("en_US.aff"),
        "SET UTF-8\nTRY esianrtolcdugmphbyfvkwz\n",
    )
    .unwrap();
    fs::write(
        dir.join("en_US.dic"),
        "10\n\
         hello\n\
         world\n\
         notebook\n\
         kernel\n\
         render\n\
         spelling\n\
         is\n\
         fast\n\
         well\n\
         known\n",
    )
    .unwrap();
}

#[test]
fn markdown_salta_sintaxis_tecnica_y_conserva_offsets() {
    let doc = "\
---
title: Prueba
lang: es_AR
---

# Encabezado con **palbra**

Texto con `codigo_raro`, $x^2 + \\alpha$, [[NotaInexistente]], [[Nota|alias visible]], [enlace visible](https://ejemplo.com/ruta_rara), #etiqueta/rara, :estrella:, {{plantilla}}, {rojo:coloreado} y ~{ofuscado}. ^id-bloque

```rust
let palbra_en_codigo = 42;
```

> [!note]+ Título del callout
> Cuerpo del callout.
";
    let parrafos = markdown::extraer_parrafos(doc);
    let unido: String = parrafos
        .iter()
        .map(|p| p.texto.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(unido.contains("Encabezado con palbra"));
    assert!(unido.contains("alias visible"));
    assert!(unido.contains("enlace visible"));
    assert!(unido.contains("coloreado"));
    assert!(unido.contains("ofuscado"));
    assert!(unido.contains("Título del callout"));
    assert!(unido.contains("Cuerpo del callout."));
    assert!(!unido.contains("title: Prueba"));
    assert!(!unido.contains("codigo_raro"));
    assert!(!unido.contains("palbra_en_codigo"));
    assert!(!unido.contains("NotaInexistente"));
    assert!(!unido.contains("https://ejemplo.com"));
    assert!(!unido.contains("etiqueta/rara"));
    assert!(!unido.contains("estrella"));
    assert!(!unido.contains("plantilla"));
    assert!(!unido.contains("id-bloque"));

    // Verificar mapeo exacto de `palbra` al fuente.
    let p0 = &parrafos[0];
    let pos = p0.texto.find("palbra").unwrap();
    let src = p0.rango_fuente(pos..pos + "palbra".len()).unwrap();
    assert_eq!(&doc[src], "palbra");
}

#[test]
fn idiomas_desde_frontmatter() {
    let md = "---\ntitle: Test\nlang: [es_AR, en_US]\n---\nHola";
    assert_eq!(markdown::idiomas_frontmatter(md), vec!["es_AR", "en_US"]);

    let md2 = "---\nidioma: en_GB\n---\nHello";
    assert_eq!(markdown::idiomas_frontmatter(md2), vec!["en_GB"]);

    let md3 = "---\nidiomas:\n  - es_ES\n  - pt_BR\n---\nTexto";
    assert_eq!(markdown::idiomas_frontmatter(md3), vec!["es_ES", "pt_BR"]);
}

#[test]
fn reglas_sintaxis_espanol_completas() {
    let mut motor = MotorOrtografia::con_rutas(&[], DiccionarioPersonal::default());
    let cfg = ConfigAnalisis {
        ortografia: false,
        sintaxis: true,
        idiomas: vec!["es_AR".into()],
        ..ConfigAnalisis::default()
    };

    let texto = "\
El el problema  existe , sinembargo se arregla. otra oración empieza mal. HOla mundo..
Fuimos a el parque de el centro con padre y hijo, siete o ocho veces, y bebimos la agua.
¿Donde está? ¿Por que pasó? Haber si viene a cerca de esto, más mejor.
Texto con (paréntesis sin cerrar y pregunta sin abrir?
";
    let res = motor.analizar(texto, &cfg);
    let reglas: Vec<&str> = res.diagnosticos.iter().map(|d| d.regla.as_str()).collect();
    assert!(reglas.contains(&"palabra-repetida"), "{reglas:?}");
    assert!(reglas.contains(&"espacio-multiple"), "{reglas:?}");
    assert!(reglas.contains(&"espacio-antes-puntuacion"), "{reglas:?}");
    assert!(reglas.contains(&"locucion-espanol"), "{reglas:?}");
    assert!(reglas.contains(&"mayuscula-inicio-oracion"), "{reglas:?}");
    assert!(reglas.contains(&"doble-mayuscula"), "{reglas:?}");
    assert!(reglas.contains(&"puntuacion-duplicada"), "{reglas:?}");
    assert!(reglas.contains(&"contraccion-obligatoria"), "{reglas:?}");
    assert!(reglas.contains(&"eufonia-conjuncion"), "{reglas:?}");
    assert!(reglas.contains(&"articulo-a-tonica"), "{reglas:?}");
    assert!(reglas.contains(&"tilde-interrogativo"), "{reglas:?}");
    assert!(reglas.contains(&"signo-sin-cerrar"), "{reglas:?}");
    assert!(reglas.contains(&"signo-sin-abrir"), "{reglas:?}");

    // Comprobar que cada rango apunta exactamente al texto esperado en el fuente.
    let rep = res
        .diagnosticos
        .iter()
        .find(|d| d.regla == "palabra-repetida")
        .unwrap();
    assert_eq!(&texto[rep.rango.clone()], "El el");
    assert_eq!(rep.sugerencias, vec!["El"]);

    let agua = res
        .diagnosticos
        .iter()
        .find(|d| d.regla == "articulo-a-tonica")
        .unwrap();
    assert_eq!(&texto[agua.rango.clone()], "la agua");
    assert_eq!(agua.sugerencias, vec!["el agua"]);

    let por_que = res
        .diagnosticos
        .iter()
        .find(|d| d.regla == "tilde-interrogativo" && &texto[d.rango.clone()] == "Por que")
        .unwrap();
    assert_eq!(por_que.sugerencias, vec!["Por qué"]);
}

#[test]
fn sin_falsos_positivos_en_texto_espanol_valido() {
    let mut motor = MotorOrtografia::con_rutas(&[], DiccionarioPersonal::default());
    let cfg = ConfigAnalisis {
        ortografia: false,
        sintaxis: true,
        idiomas: vec!["es_AR".into()],
        ..ConfigAnalisis::default()
    };
    let limpio = "\
Hola mundo, p. ej. con el Dr. Pérez y etc. que trabaja con hierro y hielo.
Viajamos a El Salvador... y vimos una pantalla de 15\" con GTK4, HTML y GtkTextView.
¿Cómo estás? ¡Todo bien! (Un paréntesis cerrado y «comillas cerradas»).
En [[Nota]], usamos `cargo` y $x = 1$ a las 12:30 con factor 3,14.
";
    let res = motor.analizar(limpio, &cfg);
    assert!(
        res.diagnosticos.is_empty(),
        "No debería haber avisos en texto limpio: {:?}",
        res.diagnosticos
    );
}

#[test]
fn bilingue_no_marca_preposicion_a_espanola_como_ingles() {
    let mut motor = MotorOrtografia::con_rutas(&[], DiccionarioPersonal::default());
    let cfg = ConfigAnalisis {
        ortografia: false,
        sintaxis: true,
        idiomas: vec!["es_AR".into(), "en_US".into()],
        ..ConfigAnalisis::default()
    };
    let es = "Voy a aprender español y a escribir notas en Orbital.\n";
    let res_es = motor.analizar(es, &cfg);
    assert!(
        res_es.diagnosticos.is_empty(),
        "No debe disparar a/an sobre español: {:?}",
        res_es.diagnosticos
    );

    let en = "We should of tested a apple and an book.\n";
    let res_en = motor.analizar(en, &cfg);
    let reglas: Vec<&str> = res_en
        .diagnosticos
        .iter()
        .map(|d| d.regla.as_str())
        .collect();
    assert!(reglas.contains(&"ingles-modal-of"), "{reglas:?}");
    assert!(reglas.contains(&"ingles-a-an"), "{reglas:?}");
}

#[test]
fn hunspell_multilingue_sugerencias_y_diccionario_personal() {
    if !hunspell::disponible() {
        // Entorno sin libhunspell: verificar degradación elegante.
        let mut motor = MotorOrtografia::con_rutas(&[], DiccionarioPersonal::default());
        let res = motor.analizar("Hola palbra", &ConfigAnalisis::default());
        assert!(res.sin_diccionarios);
        return;
    }

    let dir = temp_dir("hunspell");
    crear_diccionarios_prueba(&dir);
    let personal_path = dir.join("diccionario.txt");
    let personal = DiccionarioPersonal::cargar_desde(personal_path.clone());
    let mut motor = MotorOrtografia::con_rutas(std::slice::from_ref(&dir), personal);

    assert_eq!(motor.disponibles().len(), 2);

    let cfg = ConfigAnalisis {
        ortografia: true,
        sintaxis: false,
        idiomas: vec!["es_AR".into(), "en_US".into()],
        ..ConfigAnalisis::default()
    };

    // Mezcla de español + inglés + palabra con guion + error de tilde (`cancion`) + error real (`palbra`).
    let texto = "Hola notebook teórico-práctico well-known cancion palbra";
    let res = motor.analizar(texto, &cfg);
    assert!(!res.sin_diccionarios);
    assert_eq!(res.idiomas_activos.len(), 2);
    let errores: Vec<&str> = res
        .diagnosticos
        .iter()
        .map(|d| &texto[d.rango.clone()])
        .collect();
    assert_eq!(errores, vec!["cancion", "palbra"]);

    // Ranking acentual bajo demanda: `canción` debe ser la primera sugerencia para `cancion`.
    let sugs_cancion = motor.sugerir("cancion", &cfg.idiomas, 6);
    assert_eq!(sugs_cancion.first().map(String::as_str), Some("canción"));
    let sugs_palbra = motor.sugerir("palbra", &cfg.idiomas, 6);
    assert!(sugs_palbra.iter().any(|s| s == "palabra"));

    // Agregar al diccionario personal del usuario y persistir en disco.
    assert!(motor.agregar_al_personal("palbra").unwrap());
    let res2 = motor.analizar(texto, &cfg);
    let errores2: Vec<&str> = res2
        .diagnosticos
        .iter()
        .map(|d| &texto[d.rango.clone()])
        .collect();
    assert_eq!(errores2, vec!["cancion"]);

    // Recargar desde disco: la palabra sigue guardada.
    let recargado = DiccionarioPersonal::cargar_desde(personal_path);
    assert!(recargado.contiene("palbra"));
    assert!(recargado.contiene("Palbra"));

    let _ = fs::remove_dir_all(dir);
}

#[test]
fn rendimiento_analisis_100kb() {
    let dir = temp_dir("bench100k");
    crear_diccionarios_prueba(&dir);
    let mut motor =
        MotorOrtografia::con_rutas(std::slice::from_ref(&dir), DiccionarioPersonal::default());
    let bloque = "Hola mundo, esta es una nota de prueba con palabra correcta y notebook fast.\n\n";
    let mut grande = String::with_capacity(105_000);
    while grande.len() < 100_000 {
        grande.push_str(bloque);
    }
    let cfg = ConfigAnalisis {
        ortografia: true,
        sintaxis: true,
        idiomas: vec!["es_AR".into(), "en_US".into()],
        ..ConfigAnalisis::default()
    };
    // Calentar carga de diccionarios (ocurre una sola vez al abrir la primera nota).
    let _ = motor.analizar("Hola", &cfg);

    let t0 = Instant::now();
    let res = motor.analizar(&grande, &cfg);
    let dt = t0.elapsed();
    println!(
        "Análisis 100 KB (ortografía + sintaxis, 2 idiomas): {:.2} ms ({} avisos)",
        dt.as_secs_f64() * 1000.0,
        res.diagnosticos.len()
    );
    assert!(
        dt.as_millis() < 2000,
        "El análisis de 100 KB tardó demasiado en modo debug: {dt:?} (avisos: {})",
        res.diagnosticos.len()
    );
    let _ = fs::remove_dir_all(dir);
}
