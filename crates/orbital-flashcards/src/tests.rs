use std::collections::HashSet;
use std::time::Instant;

use crate::{
    AgrupacionMazo, AlgoritmoSrs, AlmacenSrs, Calificacion, ConfigSrs, EstadoTarjeta,
    ObjetivoExamen, PrerrequisitoNota, ProgramacionTarjeta, SegmentoDiff, TipoTarjeta,
    calcular_estadisticas, calificar, comparar_respuesta_escrita, construir_cola_estudio,
    construir_mazos, evaluar_examen, extraer_tarjetas_nota, recomendar_calificacion_feynman,
    tarjetas_prerrequisito_refuerzo, vista_previa_intervalos,
};

#[test]
fn fsrs5_y_sm2_programan_intervalos_crecientes_y_sanguijuelas() {
    let cfg = ConfigSrs::default();
    let hoy = 20_500;
    let mut prog = ProgramacionTarjeta::default();

    let prev = vista_previa_intervalos(&prog, hoy, &cfg, "fc-1", None);
    assert_eq!(prev[0], "10 min");

    let (p1, _) = calificar(&prog, Calificacion::Bien, hoy, &cfg, 2500, "fc-1", None);
    assert_eq!(p1.estado, EstadoTarjeta::Repaso);
    assert!(p1.intervalo_dias >= 1);
    assert!(p1.estabilidad > 1.0);

    let (p2, _) = calificar(
        &p1,
        Calificacion::Bien,
        p1.vence_dia,
        &cfg,
        2000,
        "fc-1",
        None,
    );
    assert!(
        p2.intervalo_dias > p1.intervalo_dias,
        "el intervalo debe crecer: {} -> {}",
        p1.intervalo_dias,
        p2.intervalo_dias
    );

    // 6 lapsos marcan automáticamente sanguijuela.
    prog = p2;
    for i in 0..6 {
        let (pn, _) = calificar(
            &prog,
            Calificacion::OtraVez,
            hoy + 20 + i,
            &cfg,
            1500,
            "fc-1",
            None,
        );
        prog = pn;
    }
    assert!(prog.sanguijuela);

    // Verificar SM-2 también funciona.
    let cfg_sm2 = ConfigSrs {
        algoritmo: AlgoritmoSrs::Sm2,
        ..Default::default()
    };
    let (s1, _) = calificar(
        &ProgramacionTarjeta::default(),
        Calificacion::Facil,
        hoy,
        &cfg_sm2,
        1000,
        "fc-2",
        None,
    );
    assert_eq!(s1.intervalo_dias, 4);
}

#[test]
fn parser_soporta_todos_los_tipos_y_no_choca_con_campos_orbital() {
    let md = "\
---
title: Álgebra
---
autor:: Euler
tema:: Teoría de números

# Inducción

:::flashcard id=fc-1 tipo=doble mazo=Algebra
¿Qué es el caso base?
???
Pensá en el menor natural
---
La verificación para n=0 o n=1.
:::

:::flashcard id=fc-2 tipo=escribir
Comando para ver el estado de Git
---
git status
:::

:::flashcard id=fc-3
Explicá la fotosíntesis
---
- [ ] Absorbe luz solar
- [ ] Convierte CO2 y agua en glucosa
- [ ] Libera oxígeno
:::

La capital de Argentina es {{c1::Buenos Aires::ciudad porteña}} y su moneda es el {{c2::peso}}.

¿Cuántos bits tiene un byte? :: 8 bits
TCP ::: Protocolo orientado a conexión

```rust
// Ignorado: No :: tarjeta
:::flashcard id=no
A
---
B
:::
```
";
    let tarjetas = extraer_tarjetas_nota("wiki/algebra.md", md);
    // fc-1 (#a y #b), fc-2, fc-3, cloze c1 y c2, rápida 1, rápida doble (#a y #b) = 9
    assert_eq!(tarjetas.len(), 9, "tarjetas: {tarjetas:#?}");

    assert_eq!(tarjetas[0].id, "wiki/algebra.md//fc-1#a");
    assert_eq!(tarjetas[0].id_local(), "fc-1#a");
    assert_eq!(tarjetas[0].tipo, TipoTarjeta::Invertida);
    assert_eq!(
        tarjetas[0].pista.as_deref(),
        Some("Pensá en el menor natural")
    );
    assert_eq!(tarjetas[0].mazo_explicito.as_deref(), Some("Algebra"));
    assert_eq!(tarjetas[1].id, "wiki/algebra.md//fc-1#b");
    assert_eq!(tarjetas[1].grupo_hermanas, "wiki/algebra.md//fc-1");

    assert_eq!(tarjetas[2].tipo, TipoTarjeta::Escribir);
    assert_eq!(tarjetas[3].tipo, TipoTarjeta::Feynman);
    assert_eq!(tarjetas[3].puntos_clave.len(), 3);

    // Cloze c1 muestra pista, oculta c1 y deja visible c2.
    let c1 = tarjetas.iter().find(|t| t.id.ends_with("#c1")).unwrap();
    assert!(c1.anverso.contains("[… ciudad porteña …]"));
    assert!(c1.anverso.contains("peso"));
    assert!(c1.reverso.contains("**Buenos Aires**"));

    // Campos `autor:: Euler` NO generaron tarjeta.
    assert!(!tarjetas.iter().any(|t| t.anverso.contains("autor")));
}

#[test]
fn diff_escritura_y_feynman_checklist() {
    let exact = comparar_respuesta_escrita("git status", "Git Status");
    assert!(exact.exacta);
    assert!((exact.similitud - 1.0).abs() < 0.001);

    let casi = comparar_respuesta_escrita("git stats", "git status");
    assert!(!casi.exacta);
    assert!(casi.similitud > 0.8);
    assert!(
        casi.segmentos
            .iter()
            .any(|s| matches!(s, SegmentoDiff::Falta(_)))
    );

    assert_eq!(recomendar_calificacion_feynman(1, 3), Calificacion::OtraVez);
    assert_eq!(recomendar_calificacion_feynman(2, 3), Calificacion::Dificil);
    assert_eq!(recomendar_calificacion_feynman(3, 3), Calificacion::Facil);
}

#[test]
fn topo_srs_planificador_examen_y_estadisticas() {
    let t_base = extraer_tarjetas_nota("wiki/base.md", ":::flashcard id=b1\nBase\n---\nResp\n:::");
    let t_av = extraer_tarjetas_nota(
        "wiki/avanzado.md",
        ":::flashcard id=a1\nAvanzado\n---\nResp\n:::",
    );
    let mut todas = Vec::new();
    todas.extend(t_av);
    todas.extend(t_base);

    let prereqs = vec![PrerrequisitoNota {
        nota_avanzada: "wiki/avanzado.md".into(),
        nota_prerrequisito: "wiki/base.md".into(),
    }];

    let mut almacen = AlmacenSrs::default();
    let hoy = 20_500;
    let cfg = ConfigSrs::default();

    // Topo-SRS pone la tarjeta de `base.md` antes que `avanzado.md`.
    let cola = construir_cola_estudio(&todas, &almacen, "todas", hoy, &cfg, &prereqs, false);
    assert_eq!(cola[0].id_local(), "b1");
    assert_eq!(cola[1].id_local(), "a1");

    // Refuerzo reactivo cuando falla `avanzado.md`.
    let refuerzo = tarjetas_prerrequisito_refuerzo(
        "wiki/avanzado.md",
        &todas,
        &almacen,
        &prereqs,
        &HashSet::new(),
        hoy,
        2,
    );
    assert_eq!(refuerzo.len(), 1);
    assert_eq!(refuerzo[0].id, "wiki/base.md//b1");

    // Planificador de examen: limitar intervalo antes del día del examen.
    let examen = ObjetivoExamen {
        id: "ex-1".into(),
        nombre: "Parcial".into(),
        filtro_mazo: "todas".into(),
        fecha_examen_dia: hoy + 5,
        retencion_objetivo: 0.92,
    };
    let (p_lim, reg) = calificar(
        &ProgramacionTarjeta::default(),
        Calificacion::Facil,
        hoy,
        &cfg,
        1200,
        "b1",
        Some(examen.fecha_examen_dia),
    );
    assert!(p_lim.vence_dia <= examen.fecha_examen_dia);
    almacen.tarjetas.insert("wiki/base.md//b1".into(), p_lim);
    almacen.historial.push(reg);
    almacen.examenes.push(examen.clone());

    let est_ex = evaluar_examen(&examen, &todas, &almacen, hoy);
    assert_eq!(est_ex.dias_restantes, 5);
    assert_eq!(est_ex.nuevas_pendientes, 1);
    assert!(est_ex.preparacion_pct > 0);

    // Persistencia round-trip YAML.
    let txt = almacen.a_texto();
    let recargado = AlmacenSrs::desde_texto(&txt);
    assert_eq!(recargado.tarjetas.len(), 1);
    assert_eq!(recargado.examenes.len(), 1);
    assert_eq!(recargado.historial.len(), 1);

    // Mazos y estadísticas.
    let mazos = construir_mazos(&todas, &recargado, hoy, AgrupacionMazo::Nota);
    assert_eq!(mazos.len(), 2);
    let stats = calcular_estadisticas(&todas, &recargado, hoy, 30);
    assert_eq!(stats.repasos_hoy, 1);
    assert_eq!(stats.racha_actual, 1);
    assert_eq!(stats.mapa_calor.len(), 30);
    assert_eq!(stats.pronostico_30d.len(), 30);
}

#[test]
fn rendimiento_1000_tarjetas() {
    let mut md = String::with_capacity(60_000);
    for i in 0..1000 {
        md.push_str(&format!(
            ":::flashcard id=fc-{i}\n¿Pregunta número {i}?\n---\nRespuesta número {i}.\n:::\n\n"
        ));
    }
    let t0 = Instant::now();
    let tarjetas = extraer_tarjetas_nota("wiki/grande.md", &md);
    let ms = t0.elapsed().as_secs_f64() * 1000.0;
    assert_eq!(tarjetas.len(), 1000);
    eprintln!("orbital-flashcards: 1000 tarjetas parseadas en {ms:.2} ms");
}

#[test]
fn oclusion_de_imagen_parseo_y_serializacion() {
    use crate::{CajaOclusion, serializar_bloque_oclusion};
    let cajas = vec![
        CajaOclusion {
            id_caja: 1,
            x: 0.10,
            y: 0.20,
            w: 0.30,
            h: 0.15,
            etiqueta: "Aurícula derecha".into(),
        },
        CajaOclusion {
            id_caja: 2,
            x: 0.50,
            y: 0.55,
            w: 0.25,
            h: 0.12,
            etiqueta: "Ventrículo izquierdo".into(),
        },
    ];
    let md = serializar_bloque_oclusion("oc-01", "adjuntos/corazon.png", &cajas);
    let tarjetas = extraer_tarjetas_nota("wiki/anatomia.md", &md);
    assert_eq!(tarjetas.len(), 2);
    assert_eq!(tarjetas[0].tipo, TipoTarjeta::Oclusion);
    assert_eq!(tarjetas[0].id, "wiki/anatomia.md//oc-01#o1");
    assert_eq!(tarjetas[1].id, "wiki/anatomia.md//oc-01#o2");
    assert_eq!(tarjetas[0].grupo_hermanas, "wiki/anatomia.md//oc-01");
    let oc = tarjetas[0].oclusion.as_ref().unwrap();
    assert_eq!(oc.imagen, "adjuntos/corazon.png");
    assert_eq!(oc.caja_activa, 0);
    assert_eq!(oc.cajas[1].etiqueta, "Ventrículo izquierdo");
}

#[test]
fn generador_offline_detecta_definiciones_callouts_resaltados_y_tablas() {
    use crate::{OrigenPropuesta, proponer_desde_nota};
    let md = "\
# Física

- **Entropía**: Medida del desorden o número de microestados accesibles de un sistema.
- Inercia | Tendencia de un cuerpo a mantener su estado de reposo o movimiento.

> [!theorem] Teorema de Pitágoras
> En todo triángulo rectángulo, el cuadrado de la hipotenusa es igual a la suma de los cuadrados de los catetos.

La velocidad de la luz en el vacío es ==299.792 km/s== aproximadamente.

| Magnitud | Unidad SI |
| --- | --- |
| Fuerza | Newton (N) |
| Energía | Joule (J) |
";
    let props = proponer_desde_nota("wiki/fisica.md", md);
    assert!(
        props
            .iter()
            .any(|p| p.origen == OrigenPropuesta::Definicion && p.anverso.contains("Entropía"))
    );
    assert!(
        props
            .iter()
            .any(|p| p.origen == OrigenPropuesta::Definicion && p.anverso.contains("Inercia"))
    );
    assert!(
        props
            .iter()
            .any(|p| p.origen == OrigenPropuesta::Callout && p.anverso.contains("Pitágoras"))
    );
    assert!(props.iter().any(|p| {
        p.origen == OrigenPropuesta::ResaltadoCloze && p.anverso.contains("{{c1::299.792 km/s}}")
    }));
    assert!(
        props
            .iter()
            .any(|p| p.origen == OrigenPropuesta::Tabla && p.anverso == "Fuerza")
    );
}

#[test]
fn intercambio_tsv_csv_y_apkg_sqlite_puro() {
    use crate::{
        exportar_tsv_anki, formatear_resumen_diario, importar_apkg_bytes, importar_csv_tsv,
        tarjetas_importadas_a_markdown,
    };
    use std::io::Write;

    let tarjetas = extraer_tarjetas_nota(
        "wiki/idiomas.md",
        ":::flashcard id=i1 tags=ingles\nHouse\n---\nCasa\n:::",
    );
    let tsv = exportar_tsv_anki(&tarjetas);
    assert!(tsv.contains("#separator:tab"));
    let imp = importar_csv_tsv(&tsv);
    assert_eq!(imp.len(), 1);
    assert_eq!(imp[0].anverso, "House");
    assert_eq!(imp[0].reverso, "Casa");
    assert_eq!(imp[0].etiquetas, vec!["ingles"]);

    let md_imp = tarjetas_importadas_a_markdown("Inglés", &imp);
    assert!(md_imp.contains(":::flashcard id=imp-0001"));

    // Construir una base SQLite3 binaria mínima de 2 páginas (página 1 = sqlite_master,
    // página 2 = tabla `notes`) y empaquetarla en un ZIP `.apkg` real en memoria.
    fn enc_record(vals: &[(&str, bool, i64)]) -> Vec<u8> {
        // (text, is_text, int_val)
        let mut hdr = Vec::new();
        let mut body = Vec::new();
        for &(txt, is_text, iv) in vals {
            if is_text {
                let st = 13 + 2 * txt.len();
                hdr.push(st as u8);
                body.extend_from_slice(txt.as_bytes());
            } else {
                hdr.push(1u8); // int8
                body.push(iv as u8);
            }
        }
        let mut rec = Vec::new();
        rec.push((hdr.len() + 1) as u8);
        rec.extend_from_slice(&hdr);
        rec.extend_from_slice(&body);
        rec
    }

    let page_size = 4096usize;
    let mut db = vec![0u8; page_size * 2];
    db[..16].copy_from_slice(b"SQLite format 3\0");
    db[16..18].copy_from_slice(&(page_size as u16).to_be_bytes());
    db[18] = 1;
    db[19] = 1;

    // Página 1: hoja B-tree (0x0d) en offset 100 con 1 celda de sqlite_master apuntando a página 2.
    let m_rec = enc_record(&[
        ("table", true, 0),
        ("notes", true, 0),
        ("notes", true, 0),
        ("", false, 2),
        ("CREATE TABLE notes(id,guid,mid,mod,usn,tags,flds)", true, 0),
    ]);
    let mut m_cell = vec![m_rec.len() as u8, 1u8];
    m_cell.extend_from_slice(&m_rec);
    let m_off = page_size - m_cell.len();
    db[m_off..page_size].copy_from_slice(&m_cell);
    db[100] = 0x0d;
    db[103..105].copy_from_slice(&1u16.to_be_bytes());
    db[105..107].copy_from_slice(&(m_off as u16).to_be_bytes());
    db[108..110].copy_from_slice(&(m_off as u16).to_be_bytes());

    // Página 2: hoja B-tree (0x0d) en offset 0 con 1 nota Anki (`flds` separado por `\x1f`).
    let n_rec = enc_record(&[
        ("", false, 1),
        ("g1", true, 0),
        ("", false, 1),
        ("", false, 1),
        ("", false, 0),
        (" historia roma ", true, 0),
        ("<b>Año</b> de caída de Roma\x1f476 d.C.", true, 0),
    ]);
    let mut n_cell = vec![n_rec.len() as u8, 1u8];
    n_cell.extend_from_slice(&n_rec);
    let n_off = page_size - n_cell.len();
    let p2 = page_size;
    db[p2 + n_off..p2 + page_size].copy_from_slice(&n_cell);
    db[p2] = 0x0d;
    db[p2 + 3..p2 + 5].copy_from_slice(&1u16.to_be_bytes());
    db[p2 + 5..p2 + 7].copy_from_slice(&(n_off as u16).to_be_bytes());
    db[p2 + 8..p2 + 10].copy_from_slice(&(n_off as u16).to_be_bytes());

    let mut zip_buf = Vec::new();
    {
        let mut zw = zip::ZipWriter::new(std::io::Cursor::new(&mut zip_buf));
        let opts = zip::write::SimpleFileOptions::default();
        zw.start_file("collection.anki2", opts).unwrap();
        zw.write_all(&db).unwrap();
        zw.finish().unwrap();
    }

    let importadas = importar_apkg_bytes(&zip_buf).expect("debería leer el .apkg sintético");
    assert_eq!(importadas.len(), 1);
    assert_eq!(importadas[0].anverso, "**Año** de caída de Roma");
    assert_eq!(importadas[0].reverso, "476 d.C.");
    assert_eq!(importadas[0].etiquetas, vec!["historia", "roma"]);

    // Resumen diario.
    let stats = calcular_estadisticas(&tarjetas, &AlmacenSrs::default(), 20_500, 14);
    let diario = formatear_resumen_diario(&stats, &["fc-dificil".into()]);
    assert!(diario.contains("[!summary] Repaso de Flashcards"));
    assert!(diario.contains("fc-dificil"));
}

// ── Claves por nota (arreglo: las `fc-001` de distintas notas compartían avance) ──

/// Carpeta temporal propia de cada prueba (nunca la bóveda de la usuaria).
fn carpeta_temporal(nombre: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "orbital-flashcards-{nombre}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join(".orbital")).unwrap();
    dir
}

#[test]
fn mismo_id_en_dos_notas_tiene_avance_independiente() {
    let md = ":::flashcard id=fc-001 tipo=doble\nA\n---\nB\n:::\n\n{{c1::x}} y {{c2::y}}\n\nUna pregunta larga :: respuesta";
    let mut todas = extraer_tarjetas_nota("cap1/notas.md", md);
    todas.extend(extraer_tarjetas_nota("cap2/notas.md", md));
    // Ninguna clave se repite, ni de tarjeta ni de grupo de hermanas entre notas.
    let ids: HashSet<&str> = todas.iter().map(|t| t.id.as_str()).collect();
    assert_eq!(ids.len(), todas.len(), "claves repetidas: {todas:#?}");
    let grupos_1: HashSet<&str> = todas
        .iter()
        .filter(|t| t.ruta_nota == "cap1/notas.md")
        .map(|t| t.grupo_hermanas.as_str())
        .collect();
    assert!(
        todas
            .iter()
            .filter(|t| t.ruta_nota == "cap2/notas.md")
            .all(|t| !grupos_1.contains(t.grupo_hermanas.as_str()))
    );
    // La misma nota leída dos veces da las mismas claves.
    let otra_vez = extraer_tarjetas_nota("cap1/notas.md", md);
    assert!(otra_vez.iter().all(|t| ids.contains(t.id.as_str())));

    // Calificar la `fc-001` del capítulo 1 no toca la del capítulo 2.
    let cfg = ConfigSrs::default();
    let hoy = 20_500;
    let t1 = todas
        .iter()
        .find(|t| t.ruta_nota == "cap1/notas.md" && t.id_local() == "fc-001#a")
        .unwrap();
    let t2 = todas
        .iter()
        .find(|t| t.ruta_nota == "cap2/notas.md" && t.id_local() == "fc-001#a")
        .unwrap();
    let mut almacen = AlmacenSrs::default();
    let (sig, reg) = calificar(
        &almacen.programacion(&t1.id),
        Calificacion::Facil,
        hoy,
        &cfg,
        0,
        &t1.id,
        None,
    );
    almacen.tarjetas.insert(t1.id.clone(), sig);
    almacen.historial.push(reg);
    let recargado = AlmacenSrs::desde_texto(&almacen.a_texto());
    assert_ne!(recargado.programacion(&t1.id).estado, EstadoTarjeta::Nueva);
    assert_eq!(recargado.programacion(&t2.id).estado, EstadoTarjeta::Nueva);
}

#[test]
fn clave_con_numeral_y_barra_en_el_id() {
    // `#` en el nombre del archivo y `/` en el id no confunden la clave.
    let t = extraer_tarjetas_nota("a#b.md", ":::flashcard id=x/y\nP\n---\nR\n:::");
    assert_eq!(t[0].id, "a#b.md//x/y");
    assert_eq!(t[0].id_local(), "x/y");
}

#[test]
fn renombrar_nota_y_carpeta_conserva_el_avance() {
    let md = ":::flashcard id=fc-001\nP\n---\nR\n:::\n\nAlgo {{c1::oculto}} acá";
    let antes = extraer_tarjetas_nota("wiki/cap1.md", md);
    let vecina = extraer_tarjetas_nota("wiki/cap1.mdx", md);
    let mut almacen = AlmacenSrs::default();
    let cfg = ConfigSrs::default();
    for t in antes.iter().chain(&vecina) {
        let (sig, reg) = calificar(
            &ProgramacionTarjeta::default(),
            Calificacion::Bien,
            20_500,
            &cfg,
            0,
            &t.id,
            None,
        );
        almacen.tarjetas.insert(t.id.clone(), sig);
        almacen.historial.push(reg);
    }

    // Nota: `wiki/cap1.md` → `wiki/teoria/cap1.md`; `cap1.mdx` no es suya.
    assert!(almacen.renombrar_ruta("wiki/cap1.md", "wiki/teoria/cap1.md"));
    let despues = extraer_tarjetas_nota("wiki/teoria/cap1.md", md);
    for (a, d) in antes.iter().zip(&despues) {
        assert!(!almacen.tarjetas.contains_key(&a.id));
        assert_ne!(almacen.programacion(&d.id).estado, EstadoTarjeta::Nueva);
    }
    for v in &vecina {
        assert!(almacen.tarjetas.contains_key(&v.id), "{} se movió", v.id);
    }
    assert_eq!(
        almacen
            .historial
            .iter()
            .filter(|h| h.id_tarjeta.starts_with("wiki/teoria/cap1.md//"))
            .count(),
        antes.len()
    );

    // Carpeta: `wiki/teoria` → `apuntes`.
    assert!(almacen.renombrar_ruta("wiki/teoria", "apuntes"));
    let movida = extraer_tarjetas_nota("apuntes/cap1.md", md);
    for d in &movida {
        assert_ne!(almacen.programacion(&d.id).estado, EstadoTarjeta::Nueva);
    }
    // Sin nada adentro, no cambia nada.
    assert!(!almacen.renombrar_ruta("otra", "cosa"));

    // La tarjeta cargada en memoria también sigue a la ruta.
    let mut t = antes[0].clone();
    assert!(t.renombrar_ruta("wiki", "w2"));
    assert_eq!(t.ruta_nota, "w2/cap1.md");
    assert_eq!(t.carpeta, "w2");
    assert_eq!(t.id, "w2/cap1.md//fc-001");
    assert_eq!(t.grupo_hermanas, "w2/cap1.md//fc-001");
    assert!(!t.renombrar_ruta("wiki", "w3"));
}

#[test]
fn migracion_del_formato_1_descarta_avance_y_guarda_copia() {
    use crate::almacen::VERSION_FORMATO;

    let dir = carpeta_temporal("migracion");
    let ruta = AlmacenSrs::ruta_boveda(&dir);
    // Un almacén del formato 1 como lo escribía la versión anterior.
    let v1 = "# Orbital Flashcards SRS (024)\nversion: 1\nconfig:\n  algoritmo: sm2\n  retencion: 0.9000\n  intervalo_max: 365\n  nuevas_dia: 7\n  repasos_dia: 200\n  sanguijuela: 8\n  enterrar_hermanas: true\n  topo_srs: true\n  intercalar: false\nexamenes:\n  - ex-1|Parcial|todas|20600|0.920\ntarjetas:\n  - fc-001|repaso|3.0000|5.0000|2.5000|2|0|3|20503|20500|0|0|0|0|0\n  - fc-001#b|repaso|3.0000|5.0000|2.5000|2|0|3|20503|20500|0|0|0|0|0\nhistorial:\n  - fc-001|20500|3|1500|3\n  - fc-001#b|20500|4|900|3\n";
    std::fs::write(&ruta, v1).unwrap();

    let hoy = 20_807; // 2026-12-20
    let (alm, m) = AlmacenSrs::migrar_archivo(&ruta, hoy).unwrap();
    let m = m.expect("tenía que migrar");
    assert_eq!(m.descartadas, 2);
    assert_eq!(
        m.copia,
        dir.join(".orbital/flashcards.anterior-2026-12-20.yaml")
    );
    // La copia es el archivo viejo, byte por byte.
    assert_eq!(std::fs::read_to_string(&m.copia).unwrap(), v1);
    // El avance viejo no se copia a ninguna tarjeta; lo demás se conserva tal cual.
    assert!(alm.tarjetas.is_empty());
    assert_eq!(alm.config.algoritmo, AlgoritmoSrs::Sm2);
    assert_eq!(alm.config.nuevas_por_dia, 7);
    assert_eq!(alm.examenes.len(), 1);
    assert_eq!(alm.historial.len(), 2);
    assert_eq!(alm.historial[0].id_tarjeta, "fc-001");
    let t = extraer_tarjetas_nota("cap1.md", ":::flashcard id=fc-001\nP\n---\nR\n:::");
    assert_eq!(alm.programacion(&t[0].id).estado, EstadoTarjeta::Nueva);
    // En disco quedó el formato 2.
    let escrito = std::fs::read_to_string(&ruta).unwrap();
    assert!(escrito.contains(&format!("version: {VERSION_FORMATO}\n")));
    assert_eq!(AlmacenSrs::desde_texto(&escrito).historial.len(), 2);

    // Idempotente: otra carga no migra ni hace otra copia.
    let (otra, m2) = AlmacenSrs::migrar_archivo(&ruta, hoy + 1).unwrap();
    assert!(m2.is_none());
    assert_eq!(otra.historial.len(), 2);
    let copias = std::fs::read_dir(dir.join(".orbital"))
        .unwrap()
        .filter(|e| {
            e.as_ref()
                .unwrap()
                .file_name()
                .to_string_lossy()
                .contains("anterior")
        })
        .count();
    assert_eq!(copias, 1);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn migracion_cortada_se_repite_sin_perder_nada() {
    let dir = carpeta_temporal("corte");
    let ruta = AlmacenSrs::ruta_boveda(&dir);
    let v1 = "version: 1\ntarjetas:\n  - fc-001|repaso|3.0000|5.0000|2.5000|2|0|3|20503|20500|0|0|0|0|0\nhistorial:\n  - fc-001|20500|3|1500|3\n";
    std::fs::write(&ruta, v1).unwrap();
    let hoy = 20_807;
    // Corte después de la copia y antes de reemplazar: la copia existe, el archivo sigue viejo.
    let copia = dir.join(".orbital/flashcards.anterior-2026-12-20.yaml");
    std::fs::write(&copia, v1).unwrap();
    // Y otra copia distinta del mismo día (de otra migración) no se pisa.
    let ruta_otra = dir.join(".orbital/flashcards.anterior-2026-12-20-2.yaml");
    let (_, m) = AlmacenSrs::migrar_archivo(&ruta, hoy).unwrap();
    assert_eq!(m.unwrap().copia, copia, "reusa la copia idéntica");
    assert!(!ruta_otra.exists());

    // Si la copia del día es distinta, va a `-2` sin tocar la primera.
    std::fs::write(&ruta, v1.replace("1500", "1600")).unwrap();
    let (_, m) = AlmacenSrs::migrar_archivo(&ruta, hoy).unwrap();
    assert_eq!(m.unwrap().copia, ruta_otra);
    assert_eq!(std::fs::read_to_string(&copia).unwrap(), v1);
    assert!(
        std::fs::read_to_string(&ruta_otra)
            .unwrap()
            .contains("1600")
    );
    // Sin archivo: almacén vacío, sin migración ni copia.
    let vacio = carpeta_temporal("vacio");
    let (a, m) = AlmacenSrs::migrar_archivo(&AlmacenSrs::ruta_boveda(&vacio), hoy).unwrap();
    assert!(m.is_none() && a.tarjetas.is_empty());
    assert!(!AlmacenSrs::ruta_boveda(&vacio).exists());
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&vacio);
}

/// Medición: buscar la programación de 5000 tarjetas con la clave larga (`ruta//id`).
/// `cargo test --release -p orbital-flashcards medir_busqueda_programacion -- --ignored --nocapture`
#[test]
#[ignore]
fn medir_busqueda_programacion() {
    let mut todas = Vec::new();
    for cap in 0..250 {
        let mut md = String::new();
        for k in 1..=20 {
            md.push_str(&format!(":::flashcard id=fc-{k:03}\nP{k}\n---\nR\n:::\n\n"));
        }
        todas.extend(extraer_tarjetas_nota(
            &format!("UdelaR/Materia/Capítulo {cap:03} - Tema largo.md"),
            &md,
        ));
    }
    assert_eq!(todas.len(), 5000);
    let mut almacen = AlmacenSrs::default();
    for t in todas.iter().step_by(2) {
        almacen
            .tarjetas
            .insert(t.id.clone(), ProgramacionTarjeta::default());
    }
    let mut mejor = std::time::Duration::MAX;
    for _ in 0..200 {
        let ini = Instant::now();
        let mut vencidas = 0usize;
        for t in &todas {
            vencidas += usize::from(almacen.programacion(&t.id).vence_dia <= 20_500);
        }
        std::hint::black_box(vencidas);
        mejor = mejor.min(ini.elapsed());
    }
    // Referencia: como antes del arreglo, claves cortas (`fc-00001`) en un `HashMap` estándar.
    // Las mismas tarjetas, con el id corto adentro (la consulta sale de cada `Tarjeta`, como en la
    // cola real).
    let cortas: Vec<String> = todas
        .iter()
        .enumerate()
        .map(|(k, t)| {
            let mut t = t.clone();
            t.id = format!("fc-{k:05}");
            t
        })
        .map(|t| t.id)
        .collect();
    let mut viejo: std::collections::HashMap<String, ProgramacionTarjeta> =
        std::collections::HashMap::new();
    for k in cortas.iter().step_by(2) {
        viejo.insert(k.clone(), ProgramacionTarjeta::default());
    }
    let mut mejor_corta = std::time::Duration::MAX;
    for _ in 0..200 {
        let ini = Instant::now();
        let mut vencidas = 0usize;
        for k in &cortas {
            let p = viejo.get(k).cloned().unwrap_or_default();
            vencidas += usize::from(p.vence_dia <= 20_500);
        }
        std::hint::black_box(vencidas);
        mejor_corta = mejor_corta.min(ini.elapsed());
    }
    println!(
        "programación de 5000 tarjetas: {mejor:?} con `ruta//id`, {mejor_corta:?} con claves cortas (mejor de 200)"
    );
}
