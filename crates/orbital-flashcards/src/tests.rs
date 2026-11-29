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

    assert_eq!(tarjetas[0].id, "fc-1#a");
    assert_eq!(tarjetas[0].tipo, TipoTarjeta::Invertida);
    assert_eq!(
        tarjetas[0].pista.as_deref(),
        Some("Pensá en el menor natural")
    );
    assert_eq!(tarjetas[0].mazo_explicito.as_deref(), Some("Algebra"));
    assert_eq!(tarjetas[1].id, "fc-1#b");
    assert_eq!(tarjetas[1].grupo_hermanas, "fc-1");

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
    assert_eq!(cola[0].id, "b1");
    assert_eq!(cola[1].id, "a1");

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
    assert_eq!(refuerzo[0].id, "b1");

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
    almacen.tarjetas.insert("b1".into(), p_lim);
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
