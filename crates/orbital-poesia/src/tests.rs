use std::time::Instant;

use super::*;
use crate::buscador::buscar_rimas;
use crate::estructuras::BalanceFlow;
use crate::recursos::TipoRecurso;
use crate::rimas::TipoRima;
use crate::silabas::{Acento, analizar_verso, silabear_palabra};

#[test]
fn silabeo_diptongos_hiatos_y_acentos() {
    let p = silabear_palabra("poesía", 0, 0);
    let sils: Vec<&str> = p.silabas.iter().map(|s| s.texto.as_str()).collect();
    assert_eq!(sils, vec!["po", "e", "sí", "a"]);
    assert_eq!(p.acento, Acento::Grave);
    assert_eq!(p.tonica_idx, 2);

    let p2 = silabear_palabra("canción", 0, 0);
    let sils2: Vec<&str> = p2.silabas.iter().map(|s| s.texto.as_str()).collect();
    assert_eq!(sils2, vec!["can", "ción"]);
    assert_eq!(p2.acento, Acento::Aguda);

    let p3 = silabear_palabra("música", 0, 0);
    let sils3: Vec<&str> = p3.silabas.iter().map(|s| s.texto.as_str()).collect();
    assert_eq!(sils3, vec!["mú", "si", "ca"]);
    assert_eq!(p3.acento, Acento::Esdrujula);

    let p4 = silabear_palabra("guerra", 0, 0);
    let sils4: Vec<&str> = p4.silabas.iter().map(|s| s.texto.as_str()).collect();
    assert_eq!(sils4, vec!["gue", "rra"]);
    assert_eq!(p4.silabas[0].nucleo, 'e');
}

#[test]
fn sinalefa_y_ley_acento_final() {
    // Endecasílabo clásico con sinalefa: «En tanto que de rosa y azucena» = 11 sílabas.
    let v = analizar_verso("En tanto que de rosa y azucena");
    assert_eq!(v.silabas_metricas, 11, "{v:?}");
    assert!(v.sinalefas >= 1);
    assert!(v.texto_escandido.contains('‿'));

    // Final agudo suma +1: «un sueño de amor» (un-sue-ño-de‿a-mor = 5 + 1 = 6).
    let v_ag = analizar_verso("un sueño de amor");
    assert_eq!(v_ag.ajuste_final, 1);

    // Final esdrújulo resta -1: «canta la música» (can-ta-la-mú-si-ca = 6 - 1 = 5).
    let v_esd = analizar_verso("canta la música");
    assert_eq!(v_esd.ajuste_final, -1);
    assert_eq!(v_esd.silabas_metricas, 5);
}

#[test]
fn detecta_haiku_y_soneto() {
    let haiku = "Noche serena\nla luna sobre el agua\nbrilla en silencio\n";
    let a = analizar_bloque(haiku, ModoLirico::Poema, ConfigLirica::default());
    assert!(a.forma_general.contains("Haiku"), "{}", a.forma_general);

    let soneto = "\
En tanto que de rosa y azucena
se muestra la color en vuestro gesto
y que vuestro mirar ardiente honesto
enciende al corazón y lo refrena

y en tanto que el cabello que en la vena
del oro se escogió con vuelo presto
por el hermoso cuello blanco enhiesto
el viento mueve esparce y desordena

coged de vuestra alegre primavera
el dulce fruto antes que el tiempo airado
cubra de nieve la hermosa cumbre

marchitará la rosa el viento helado
todo lo mudará la edad ligera
por no hacer mudanza en su costumbre
";
    let res = analizar_bloque(soneto, ModoLirico::Poema, ConfigLirica::default());
    assert_eq!(res.total_versos, 14);
    assert!(
        res.forma_general.contains("Soneto"),
        "esperaba Soneto, dio: {}",
        res.forma_general
    );
    assert_eq!(res.tipo_rima_predominante, TipoRima::Consonante);
    assert!(
        res.esquema_completo.starts_with("ABBA ABBA"),
        "{}",
        res.esquema_completo
    );
}

#[test]
fn rap_rimas_multisilabicas_seseo_y_balance_flow() {
    let rap = "\
[Verso 1]
En el barrio camino lento
el salario casi no siento
siempre abrazo cada momento
cuando cazo luz en el viento
y esta barra larguísima se extiende demasiado lejos hasta romper completamente el compás entero
";
    let res = analizar_bloque(rap, ModoLirico::Letra, ConfigLirica { seseo_yeismo: true });
    assert_eq!(res.rap.total_barras, 5);
    assert!(
        res.rap.multi_mas_larga >= 3,
        "debe detectar multisilábica ≥3 (camino lento / casi no siento): {}",
        res.rap.multi_mas_larga
    );
    assert!(res.rap.densidad_rima_pct > 25.0);
    assert_eq!(res.estrofas[0].titulo, "Verso 1");

    // La quinta barra debe marcarse como larga respecto al flow.
    let ultima = res
        .lineas
        .iter()
        .rev()
        .find(|l| l.numero_verso.is_some())
        .unwrap();
    assert_eq!(ultima.balance_flow, BalanceFlow::Larga);
}

#[test]
fn recursos_literarios_clave() {
    let poema = "\
Porque la luz y la sombra combaten,
porque el silencio ruido se hace fuego hielo,
como un río que corre y canta y sueña y vuela,
¿quién guarda el eco de
nuestra voz?
";
    let res = analizar_bloque(poema, ModoLirico::Poema, ConfigLirica::default());
    let tipos: Vec<TipoRecurso> = res.recursos.iter().map(|r| r.tipo).collect();
    assert!(tipos.contains(&TipoRecurso::Anafora), "{tipos:?}");
    assert!(tipos.contains(&TipoRecurso::Antitesis), "{tipos:?}");
    assert!(tipos.contains(&TipoRecurso::Oximoron), "{tipos:?}");
    assert!(tipos.contains(&TipoRecurso::Simil), "{tipos:?}");
    assert!(tipos.contains(&TipoRecurso::Polisindeton), "{tipos:?}");
    assert!(tipos.contains(&TipoRecurso::PreguntaRetorica), "{tipos:?}");
    assert!(tipos.contains(&TipoRecurso::Encabalgamiento), "{tipos:?}");
}

#[test]
fn extrae_bloques_poema_y_letra_con_offsets_exactos() {
    let md = "\
# Mi nota

Texto normal.

```poema
Noche serena
```

```rust
fn main() {}
```

```letra
[Verso 1]
Camino lento
```
";
    let bloques = extraer_bloques_markdown(md);
    assert_eq!(bloques.len(), 2);
    assert_eq!(bloques[0].modo, ModoLirico::Poema);
    assert_eq!(&md[bloques[0].rango_cuerpo.clone()], "Noche serena\n");
    assert_eq!(bloques[1].modo, ModoLirico::Letra);
    assert_eq!(
        &md[bloques[1].rango_cuerpo.clone()],
        "[Verso 1]\nCamino lento\n"
    );
}

#[test]
fn buscador_rimas_offline_consonante_asonante_y_multi() {
    let r = buscar_rimas("corazón", &[], true, 12);
    assert!(!r.consonantes.is_empty(), "{r:?}");
    assert!(r.consonantes.iter().any(|w| w == "razón" || w == "canción"));

    let r_multi = buscar_rimas("fuego lento", &[], true, 12);
    assert!(!r_multi.multisilabicas.is_empty(), "{r_multi:?}");
}

#[test]
fn rendimiento_64_barras_rap() {
    let patron = "En el barrio camino lento\nel salario casi no siento\ncon el pulso firme y despierto\nbusco fuego vivo en el viento\n";
    let mut letra = String::from("[Verso 1]\n");
    for _ in 0..16 {
        letra.push_str(patron);
    }
    let t0 = Instant::now();
    let res = analizar_bloque(&letra, ModoLirico::Letra, ConfigLirica::default());
    let dt = t0.elapsed();
    println!(
        "Análisis 64 barras rap: {:.2} ms (densidad {:.1} %, multi máx. {})",
        dt.as_secs_f64() * 1000.0,
        res.rap.densidad_rima_pct,
        res.rap.multi_mas_larga
    );
    assert_eq!(res.rap.total_barras, 64);
    assert!(dt.as_millis() < 250, "demasiado lento en debug: {dt:?}");
}
