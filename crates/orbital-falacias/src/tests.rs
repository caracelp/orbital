use std::collections::HashSet;
use std::time::Instant;

use crate::{
    CATALOGO, Confianza, EjeFalacia, RolArgumentativo, TipoEsquema, analizar_bloque_argumento,
    analizar_documento, buscar_catalogo, extraer_bloques_argumento,
};

#[test]
fn catalogo_completo_y_buscable() {
    assert!(CATALOGO.len() >= 22);
    assert!(CATALOGO.iter().any(|f| f.eje == EjeFalacia::Logica));
    assert!(CATALOGO.iter().any(|f| f.eje == EjeFalacia::Credibilidad));
    assert!(CATALOGO.iter().any(|f| f.eje == EjeFalacia::Emocion));

    let res = buscar_catalogo("hominem", None);
    assert_eq!(res.len(), 1);
    assert_eq!(res[0].id, "ad-hominem");

    let emo = buscar_catalogo("", Some(EjeFalacia::Emocion));
    assert!(emo.len() >= 4);
}

#[test]
fn detecta_modus_ponens_y_modus_tollens_validos() {
    let mp = "\
Si llueve hoy, entonces la calle se moja.
Llueve hoy.
Por lo tanto, la calle se moja.";
    let a = analizar_bloque_argumento(mp, &HashSet::new());
    assert!(
        a.esquemas
            .iter()
            .any(|e| e.tipo == TipoEsquema::ModusPonens),
        "debería detectar Modus Ponens: {:?}",
        a.esquemas
    );
    assert!(a.hallazgos.is_empty(), "sin falacias: {:?}", a.hallazgos);

    let mt = "\
Si el servidor falla, entonces la página no responde.
La página responde.
Por lo tanto, el servidor no falla.";
    let b = analizar_bloque_argumento(mt, &HashSet::new());
    assert!(
        b.esquemas
            .iter()
            .any(|e| e.tipo == TipoEsquema::ModusTollens),
        "debería detectar Modus Tollens: {:?}",
        b.esquemas
    );
}

#[test]
fn detecta_falacias_formales_y_contradiccion() {
    let af_cons = "\
Si llueve, la calle se moja.
La calle se moja.
Por lo tanto, llueve.";
    let a = analizar_bloque_argumento(af_cons, &HashSet::new());
    assert!(
        a.hallazgos
            .iter()
            .any(|h| h.id_falacia == "afirmacion-consecuente" && h.confianza == Confianza::Alta),
        "hallazgos: {:?}",
        a.hallazgos
    );

    let neg_ant = "\
Si nieva fuerte, hace mucho frío.
No nieva fuerte.
Por lo tanto, no hace mucho frío.";
    let b = analizar_bloque_argumento(neg_ant, &HashSet::new());
    assert!(
        b.hallazgos
            .iter()
            .any(|h| h.id_falacia == "negacion-antecedente" && h.confianza == Confianza::Alta),
        "hallazgos: {:?}",
        b.hallazgos
    );

    let contra = "\
La reforma fiscal reduce el gasto público.
La reforma fiscal no reduce el gasto público.";
    let c = analizar_bloque_argumento(contra, &HashSet::new());
    assert!(
        c.hallazgos.iter().any(|h| h.id_falacia == "contradiccion"),
        "hallazgos: {:?}",
        c.hallazgos
    );
}

#[test]
fn detecta_silogismos_hipotetico_y_disyuntivo() {
    let texto = "\
Si entrenás a diario, mejorás tu resistencia.
Si mejorás tu resistencia, corrés más rápido.
O tomamos el tren o tomamos el colectivo.
No tomamos el tren.
Por lo tanto, tomamos el colectivo.";
    let a = analizar_bloque_argumento(texto, &HashSet::new());
    assert!(
        a.esquemas
            .iter()
            .any(|e| e.tipo == TipoEsquema::SilogismoHipotetico),
        "{:?}",
        a.esquemas
    );
    assert!(
        a.esquemas
            .iter()
            .any(|e| e.tipo == TipoEsquema::SilogismoDisyuntivo),
        "{:?}",
        a.esquemas
    );
}

#[test]
fn detecta_circularidad_lexica_real() {
    let texto =
        "El software libre garantiza privacidad porque el software libre garantiza privacidad.";
    let a = analizar_bloque_argumento(texto, &HashSet::new());
    assert!(
        a.hallazgos
            .iter()
            .any(|h| h.id_falacia == "petitio-principii"),
        "hallazgos: {:?}",
        a.hallazgos
    );
}

#[test]
fn detecta_falacias_informales_clave() {
    let casos = [
        (
            "No podés tomar en serio su informe económico porque es un ignorante resentido.",
            "ad-hominem",
        ),
        (
            "No me vengas a hablar de puntualidad si vos también llegás tarde siempre.",
            "tu-quoque",
        ),
        (
            "O aprobás la reforma completa o estás a favor del caos total; no hay punto medio.",
            "falso-dilema",
        ),
        (
            "Si permitimos retrasar una entrega, mañana nadie trabajará y la empresa quebrará.",
            "pendiente-resbaladiza",
        ),
        (
            "Desde que cambiamos el logo subieron las ventas, así que el logo causó el aumento.",
            "post-hoc",
        ),
        (
            "Todos los funcionarios siempre mienten y nunca cumplen sus promesas.",
            "generalizacion-apresurada",
        ),
        (
            "Pedís regular los algoritmos, así que básicamente querés prohibir internet.",
            "hombre-de-paja",
        ),
        (
            "Todo el mundo sabe que esto funciona; millones de personas no pueden equivocarse.",
            "ad-populum",
        ),
        (
            "Siempre se hizo así durante siglos, por lo tanto no debemos cambiar nada.",
            "ad-antiquitatem",
        ),
        (
            "Nadie ha demostrado que no funcione, por lo tanto el método es efectivo.",
            "ad-ignorantiam",
        ),
        (
            "Si no podés demostrar que estoy equivocado, entonces tengo razón.",
            "carga-prueba",
        ),
        (
            "Aceptá estas condiciones o te vas a arrepentir y perderás todo.",
            "ad-baculum",
        ),
        (
            "Deberías aprobar mi examen aunque esté vacío porque tuve una semana terrible y sufrí mucho.",
            "ad-misericordiam",
        ),
        (
            "Esta infusión es 100 % natural, por lo tanto es segura y mejor que cualquier remedio.",
            "ad-naturam",
        ),
    ];

    for (frase, esperado) in casos {
        let a = analizar_bloque_argumento(frase, &HashSet::new());
        assert!(
            a.hallazgos.iter().any(|h| h.id_falacia == esperado),
            "No detectó «{esperado}» en: {frase}\nObtenidos: {:?}",
            a.hallazgos
        );
    }
}

#[test]
fn prosa_matizada_no_dispara_falsos_positivos() {
    let prosa = "\
Tesis: La lectura diaria mejora el vocabulario en la mayoría de los estudiantes.
Evidencia: Según un estudio de 2023 con 1.200 alumnos, quienes leen 20 minutos al día amplían su léxico en un 18 %.
Matiz: En general, el efecto suele depender del tipo de texto y del acompañamiento docente.
Objeción: Sin embargo, algunos investigadores señalan que el hábito lector también se asocia al entorno familiar.
Conclusión: Por lo tanto, promover espacios de lectura escolar es probablemente una inversión eficaz.";
    let a = analizar_bloque_argumento(prosa, &HashSet::new());
    assert!(
        a.hallazgos.is_empty(),
        "Texto sólido no debería reportar falacias: {:?}",
        a.hallazgos
    );
    assert!(
        a.solidez.total >= 80,
        "Texto bien estructurado debería superar 80/100, obtuvo {}: {:?}",
        a.solidez.total,
        a.solidez
    );
    assert_eq!(a.oraciones[0].rol, RolArgumentativo::Tesis);
    assert_eq!(a.oraciones[1].rol, RolArgumentativo::Evidencia);
    assert_eq!(a.oraciones[2].rol, RolArgumentativo::Matiz);
    assert_eq!(a.oraciones[3].rol, RolArgumentativo::Objecion);
    assert_eq!(a.oraciones[4].rol, RolArgumentativo::Conclusion);
}

#[test]
fn respeta_citas_markdown_descartes_y_bloques_argumento() {
    let doc = "\
---
title: Debate
---

```rust
// Todos los políticos siempre mienten (esto es código, debe ignorarse).
```

> Todo el mundo sabe que esta postura es verdad; millones de personas no pueden equivocarse.

```argumento
Tesis: Conviene invertir en transporte público.
Evidencia: Según datos de 2024, reduce un 35 % la congestión urbana.
Conclusión: Por lo tanto, mejora la calidad de vida.
```
";
    let bloques = extraer_bloques_argumento(doc);
    assert_eq!(bloques.len(), 1);
    assert_eq!(bloques[0].lenguaje, "argumento");

    let a = analizar_documento(doc, &HashSet::new());
    // Código Rust ignorado: no debe aparecer generalización apresurada.
    assert!(
        !a.hallazgos
            .iter()
            .any(|h| h.id_falacia == "generalizacion-apresurada")
    );
    // La cita sí se marca con `en_cita: true`.
    let cita = a
        .hallazgos
        .iter()
        .find(|h| h.id_falacia == "ad-populum")
        .expect("ad-populum en cita");
    assert!(cita.en_cita);

    // Descartar por firma elimina ese hallazgo.
    let mut desc = HashSet::new();
    desc.insert(cita.firma_descarte.clone());
    let a2 = analizar_documento(doc, &desc);
    assert!(!a2.hallazgos.iter().any(|h| h.id_falacia == "ad-populum"));
}

#[test]
fn rendimiento_50kb_bajo_umbral() {
    let parrafo = "\
Tesis: El pensamiento crítico fortalece las decisiones colectivas.
Premisa: Dado que permite revisar supuestos ocultos antes de actuar, evita errores costosos.
Evidencia: Según estudios recientes de 2024, los equipos que revisan objeciones reducen un 25 % los fallos.
Objeción: Sin embargo, algunos sostienen que analizar demasiado retrasa los plazos.
Conclusión: Por lo tanto, conviene combinar revisiones breves con criterios claros.\n\n";
    let mut grande = String::with_capacity(55_000);
    while grande.len() < 50_000 {
        grande.push_str(parrafo);
    }
    let t0 = Instant::now();
    let res = analizar_documento(&grande, &HashSet::new());
    let ms = t0.elapsed().as_secs_f64() * 1000.0;
    assert!(res.oraciones.len() > 200);
    // En debug puede tardar más; en release verificamos con margen holgado y mostramos tiempo.
    eprintln!(
        "orbital-falacias: 50 KB ({} oraciones) analizados en {:.2} ms",
        res.oraciones.len(),
        ms
    );
    #[cfg(not(debug_assertions))]
    assert!(ms < 40.0, "demasiado lento en release: {ms:.2} ms");
}
