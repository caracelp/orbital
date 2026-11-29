//! Detector híbrido de falacias (2 señales + atenuadores + circularidad léxica + lógica formal).
//!
//! Principio de alta precisión / pocos falsos positivos:
//! - Cada regla suma un puntaje base por el patrón retórico principal.
//! - Suma refuerzo si la oración tiene estructura argumentativa (conectores de premisa/conclusión
//!   o rol argumentativo explícito).
//! - Resta puntos si hay atenuadores / matices («en general», «según», «algunos», «suele»,
//!   «probablemente», citas o cifras).
//! - Solo se reporta si supera el umbral mínimo (`>= 40`), clasificado en:
//!   - `Alta` (`>= 75`)
//!   - `Media` (`55..75`)
//!   - `Posible` (`40..55`)

use std::collections::HashSet;

use crate::catalogo::{EjeFalacia, InfoFalacia, info_por_id};
use crate::logica::{EsquemaLogico, OracionAnalizada, RolArgumentativo};
use crate::markdown::{extraer_lemas_contenido, similitud_jaccard};

/// Nivel de confianza del hallazgo.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Confianza {
    Posible,
    Media,
    Alta,
}

impl Confianza {
    pub fn etiqueta(self) -> &'static str {
        match self {
            Self::Alta => "Alta",
            Self::Media => "Media",
            Self::Posible => "Posible",
        }
    }

    pub fn desde_puntaje(p: i32) -> Option<Self> {
        if p >= 75 {
            Some(Self::Alta)
        } else if p >= 55 {
            Some(Self::Media)
        } else if p >= 40 {
            Some(Self::Posible)
        } else {
            None
        }
    }
}

/// Hallazgo individual de una falacia formal o informal en el texto.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HallazgoFalacia {
    pub id_falacia: &'static str,
    pub eje: EjeFalacia,
    pub confianza: Confianza,
    pub puntaje: u8,
    pub linea: usize,
    pub inicio_byte: usize,
    pub fin_byte: usize,
    pub fragmento: String,
    pub motivo: String,
    pub en_cita: bool,
    /// Firma estable (`id|linea|fragmento_corto`) para permitir descartar falsos positivos por nota.
    pub firma_descarte: String,
}

impl HallazgoFalacia {
    pub fn info(&self) -> &'static InfoFalacia {
        info_por_id(self.id_falacia).expect("id de falacia registrado en CATALOGO")
    }
}

fn contiene(texto: &str, patrones: &[&str]) -> bool {
    patrones.iter().any(|p| texto.contains(p))
}

/// Indica si hay palabra completa (delimitada por caracteres no alfanuméricos).
fn contiene_palabra(texto: &str, palabra: &str) -> bool {
    let bytes = texto.as_bytes();
    let pb = palabra.as_bytes();
    if pb.is_empty() || pb.len() > bytes.len() {
        return false;
    }
    let mut start = 0;
    while let Some(rel) = texto[start..].find(palabra) {
        let pos = start + rel;
        let fin = pos + pb.len();
        let izq_ok = pos == 0 || !bytes[pos - 1].is_ascii_alphanumeric();
        let der_ok = fin == bytes.len() || !bytes[fin].is_ascii_alphanumeric();
        if izq_ok && der_ok {
            return true;
        }
        start = pos + 1;
    }
    false
}

/// Señal de estructura argumentativa (2.ª señal): conectores de premisa/conclusión o postura.
fn refuerzo_argumentativo(n: &str, rol: RolArgumentativo) -> i32 {
    let mut bonus = 0;
    if matches!(
        rol,
        RolArgumentativo::Conclusion | RolArgumentativo::Premisa | RolArgumentativo::Tesis
    ) {
        bonus += 10;
    }
    if contiene(
        n,
        &[
            "por lo tanto",
            "por consiguiente",
            "asi que ",
            "porque ",
            "ya que ",
            "dado que ",
            "entonces ",
            "en consecuencia",
            "demuestra que",
            "prueba que",
            "deberia",
            "therefore",
            "because ",
        ],
    ) {
        bonus += 12;
    }
    bonus
}

/// Atenuadores/matices que reducen falsos positivos en prosa académica o cautelosa.
fn penalizacion_atenuadores(n: &str, rol: RolArgumentativo) -> i32 {
    let mut pen = 0;
    if rol == RolArgumentativo::Evidencia || rol == RolArgumentativo::Matiz {
        pen += 14;
    }
    if contiene(
        n,
        &[
            "en general",
            "suele ",
            "suelen ",
            "a menudo",
            "en muchos casos",
            "probablemente",
            "posiblemente",
            "quizas",
            "quiza ",
            "parece que",
            "tiende a",
            "algunos ",
            "algunas ",
            "segun ",
            "estudio",
            "estudios",
            "datos ",
            "evidencia ",
            "por ejemplo",
            "en mi opinion",
        ],
    ) {
        pen += 22;
    }
    pen
}

fn recortar_fragmento(s: &str) -> String {
    let t = s.trim();
    if t.chars().count() <= 110 {
        t.to_owned()
    } else {
        let mut out: String = t.chars().take(107).collect();
        out.push('…');
        out
    }
}

fn crear_firma(id: &str, linea: usize, fragmento: &str) -> String {
    let clave: String = fragmento.chars().take(28).collect();
    format!("{id}|{linea}|{clave}")
}

fn emitir(
    out: &mut Vec<HallazgoFalacia>,
    oa: &OracionAnalizada,
    id: &'static str,
    puntaje: i32,
    motivo: String,
    descartados: &HashSet<String>,
) {
    let Some(conf) = Confianza::desde_puntaje(puntaje) else {
        return;
    };
    let Some(info) = info_por_id(id) else {
        return;
    };
    let fragmento = recortar_fragmento(&oa.oracion.texto);
    let firma = crear_firma(id, oa.oracion.linea, &fragmento);
    if descartados.contains(&firma) {
        return;
    }
    out.push(HallazgoFalacia {
        id_falacia: id,
        eje: info.eje,
        confianza: conf,
        puntaje: puntaje.clamp(0, 100) as u8,
        linea: oa.oracion.linea,
        inicio_byte: oa.oracion.inicio_byte,
        fin_byte: oa.oracion.fin_byte,
        fragmento,
        motivo,
        en_cita: oa.oracion.en_cita,
        firma_descarte: firma,
    });
}

/// Detector léxico real de petición de principio (`petitio-principii`): compara raíces de
/// contenido antes y después de `porque` / `ya que` / `dado que` / `puesto que`.
fn detectar_circularidad(n: &str) -> Option<(i32, String)> {
    // Frases cliché de circularidad directa.
    if contiene(
        n,
        &[
            "es verdad porque lo dice",
            "es cierto porque es cierto",
            "es verdad porque es verdad",
            "porque si",
            "es asi porque es asi",
            "es verdadero porque todo lo que afirma es verdadero",
        ],
    ) {
        return Some((
            84,
            "La justificación repite directamente la propia conclusión sin prueba externa.".into(),
        ));
    }

    for sep in [
        " porque ",
        " ya que ",
        " dado que ",
        " puesto que ",
        " debido a que ",
        " because ",
    ] {
        if let Some((izq, der)) = n.split_once(sep) {
            let l_izq = extraer_lemas_contenido(izq);
            let l_der = extraer_lemas_contenido(der);
            if l_izq.len() >= 2 && l_der.len() >= 2 {
                let sim = similitud_jaccard(&l_izq, &l_der);
                if sim >= 0.60 {
                    let pct = (sim * 100.0).round() as u32;
                    return Some((
                        if sim >= 0.75 { 82 } else { 66 },
                        format!(
                            "Alta circularidad léxica ({pct} % de coincidencia entre tesis y premisa tras «{}»).",
                            sep.trim()
                        ),
                    ));
                }
            }
        }
    }
    None
}

/// Ejecuta el detector completo sobre las oraciones analizadas y los esquemas formales.
pub fn detectar_falacias(
    oraciones: &[OracionAnalizada],
    esquemas: &[EsquemaLogico],
    descartados: &HashSet<String>,
) -> Vec<HallazgoFalacia> {
    let mut hallazgos = Vec::new();

    // 1. Incorporar falacias formales y contradicciones desde el motor de lógica proposicional.
    for e in esquemas {
        if let Some(id) = e.tipo.id_falacia()
            && let Some(info) = info_por_id(id)
        {
            let oa = oraciones
                .iter()
                .find(|o| o.oracion.linea == e.linea && o.oracion.inicio_byte == e.inicio_byte);
            let frag = oa
                .map(|o| recortar_fragmento(&o.oracion.texto))
                .unwrap_or_else(|| e.tipo.nombre().to_owned());
            let en_cita = oa.is_some_and(|o| o.oracion.en_cita);
            let firma = crear_firma(id, e.linea, &frag);
            if !descartados.contains(&firma) {
                hallazgos.push(HallazgoFalacia {
                    id_falacia: id,
                    eje: info.eje,
                    confianza: Confianza::Alta,
                    puntaje: 88,
                    linea: e.linea,
                    inicio_byte: e.inicio_byte,
                    fin_byte: e.fin_byte,
                    fragmento: frag,
                    motivo: e.detalle.clone(),
                    en_cita,
                    firma_descarte: firma,
                });
            }
        }
    }

    // 2. Reglas de 2 señales para falacias informales.
    for oa in oraciones {
        let n = oa.oracion.normalizado.trim();
        if n.len() < 12 {
            continue;
        }
        let refuerzo = refuerzo_argumentativo(n, oa.rol);
        let atenuador = penalizacion_atenuadores(n, oa.rol);

        // ── Circularidad (Petitio principii) ──
        if let Some((base, motivo)) = detectar_circularidad(n) {
            emitir(
                &mut hallazgos,
                oa,
                "petitio-principii",
                base - (atenuador / 2),
                motivo,
                descartados,
            );
        }

        // ── Falso dilema ──
        let tiene_dilema = contiene(
            n,
            &[
                "solo hay dos opciones",
                "solo existen dos opciones",
                "unicamente dos opciones",
                "o estas con nosotros o",
                "o estas conmigo o",
                "o aceptas ",
                "no hay punto medio",
                "no existe punto medio",
                "blanco o negro",
                "either you ",
            ],
        ) || (n.starts_with("o ")
            && (n.contains(" o estas ")
                || n.contains(" o sos ")
                || n.contains(" o seras ")
                || n.contains(" o terminaremos ")
                || n.contains(" o destruimos ")
                || n.contains(" o fracasamos ")
                || n.contains(" o nos rendimos ")
                || n.contains(" o aceptamos ")));
        if tiene_dilema {
            emitir(
                &mut hallazgos,
                oa,
                "falso-dilema",
                66 + refuerzo - atenuador,
                "Reduce el problema a dos extremos excluyentes sin demostrar que no existan alternativas intermedias.".into(),
                descartados,
            );
        }

        // ── Pendiente resbaladiza ──
        let paso_inicial = n.starts_with("si permitimos")
            || n.starts_with("si aceptamos")
            || n.starts_with("si dejamos")
            || n.starts_with("si aprobamos")
            || n.starts_with("si empezamos")
            || contiene(n, &["si hoy permitimos", "si abrimos la puerta"]);
        let desenlace_extremo = contiene(
            n,
            &[
                "terminara en",
                "terminaremos en",
                "pronto nadie",
                "manana nadie",
                "inevitablemente",
                "colapso total",
                "caos total",
                "desastre total",
                "destruira",
                "quebrara",
                "acabara con",
                "el fin de",
                "luego todos",
            ],
        );
        if paso_inicial && desenlace_extremo {
            emitir(
                &mut hallazgos,
                oa,
                "pendiente-resbaladiza",
                72 + refuerzo - atenuador,
                "Encadena un paso inicial moderado con una consecuencia extrema sin justificar los eslabones intermedios.".into(),
                descartados,
            );
        }

        // ── Post hoc / Falsa causa ──
        let secuencia_temporal = contiene(
            n,
            &[
                "desde que ",
                "despues de que ",
                "justo despues de ",
                "luego de que ",
                "a raiz de que ocurrio",
                "cada vez que ",
            ],
        );
        let salto_causal = contiene(
            n,
            &[
                "asi que ",
                "por lo tanto",
                "eso causo",
                "causo el ",
                "causo la ",
                "provoco que",
                "es la causa de",
                "demuestra que causo",
                "fue culpa de",
            ],
        );
        if secuencia_temporal && salto_causal {
            emitir(
                &mut hallazgos,
                oa,
                "post-hoc",
                68 + refuerzo - atenuador,
                "Infiere causalidad directa a partir de una sucesión temporal sin demostrar mecanismo causal.".into(),
                descartados,
            );
        }

        // ── Generalización apresurada ──
        let absoluto_sujeto = contiene(
            n,
            &[
                "todos los ",
                "todas las ",
                "ningun ",
                "ninguna ",
                "nadie nunca",
                "siempre son ",
                "nunca cumplen",
                "nunca sirven",
                "son todos ",
                "son todas ",
            ],
        );
        let refuerzo_absoluto = contiene(
            n,
            &[
                "siempre",
                "nunca",
                "jamas",
                "sin excepcion",
                "absolutamente todos",
                "cien por ciento",
                "100%",
                "todos iguales",
                "mienten",
                "fracasan",
            ],
        );
        if absoluto_sujeto && refuerzo_absoluto {
            emitir(
                &mut hallazgos,
                oa,
                "generalizacion-apresurada",
                62 + refuerzo - atenuador,
                "Combina cuantificadores universales absolutos («todos/siempre/nunca») sin acotar alcance ni evidencia estadística.".into(),
                descartados,
            );
        }

        // ── Hombre de paja ──
        let atribucion = contiene(
            n,
            &[
                "asi que basicamente",
                "o sea que queres",
                "o sea que quieres",
                "lo que realmente queres decir",
                "lo que en realidad dices",
                "en el fondo defiende",
                "eso significa que odias",
                "eso significa que queres prohibir",
                "eso significa que quieres destruir",
                "entonces segun vos deberiamos",
                "entonces segun tu deberiamos",
            ],
        );
        if atribucion {
            emitir(
                &mut hallazgos,
                oa,
                "hombre-de-paja",
                70 + refuerzo - (atenuador / 2),
                "Reformula la postura ajena en términos extremos o caricaturescos para refutarla más fácilmente.".into(),
                descartados,
            );
        }

        // ── Pista falsa / Arenque rojo ──
        if contiene(
            n,
            &[
                "no importa si ",
                "eso no importa, lo que importa es",
                "dejemos de hablar de eso, lo verdadero",
                "lo verdaderamente grave es",
                "en lugar de hablar de esto, hablemos de",
                "por que no hablan mejor de",
            ],
        ) {
            emitir(
                &mut hallazgos,
                oa,
                "arenque-rojo",
                60 + refuerzo - atenuador,
                "Desplaza la discusión hacia otro asunto sin responder la cuestión planteada."
                    .into(),
                descartados,
            );
        }

        // ── Composición o división ──
        if (contiene(
            n,
            &[
                "cada parte",
                "cada componente",
                "cada miembro",
                "cada elemento",
            ],
        ) && contiene(
            n,
            &[
                "por lo tanto el todo",
                "por lo tanto el conjunto",
                "por lo tanto la maquina",
                "por lo tanto el equipo",
                "asi que todo el",
                "asi que el conjunto",
                "debe ser igual",
            ],
        )) || (contiene(n, &["como el grupo es", "como el conjunto es"])
            && contiene(n, &["cada miembro debe", "cada parte debe"]))
        {
            emitir(
                &mut hallazgos,
                oa,
                "composicion-division",
                66 + refuerzo - atenuador,
                "Extrapolación directa de una propiedad entre las partes y el conjunto sin verificar si se conserva.".into(),
                descartados,
            );
        }

        // ── Ad hominem ──
        let insulto = [
            "idiota",
            "estupido",
            "estupida",
            "imbecil",
            "ignorante",
            "ridiculo",
            "ridicula",
            "patetico",
            "patetica",
            "incompetente",
            "resentido",
            "resentida",
            "corrupto",
            "corrupta",
            "payaso",
            "mediocre",
            "fanatico",
            "fanatica",
            "mentiroso",
            "mentirosa",
        ]
        .iter()
        .any(|p| contiene_palabra(n, p));
        let descarte_persona = contiene(
            n,
            &[
                "no podes tomar en serio",
                "no puedes tomar en serio",
                "no se puede escuchar a",
                "que se puede esperar de",
                "viene de alguien que",
                "por ser un ",
                "por ser una ",
                "porque es un ",
                "porque es una ",
                "no tiene autoridad moral",
                "su opinion no cuenta",
            ],
        );
        if insulto && (descarte_persona || refuerzo > 0) {
            emitir(
                &mut hallazgos,
                oa,
                "ad-hominem",
                76 + (refuerzo / 2) - (atenuador / 2),
                "Descalifica el argumento atacando personalmente a quien lo sostiene en vez de sus premisas.".into(),
                descartados,
            );
        } else if descarte_persona && refuerzo > 0 {
            emitir(
                &mut hallazgos,
                oa,
                "ad-hominem",
                58 + refuerzo - atenuador,
                "Descarta una postura por atributos personales del emisor en lugar de evaluar el razonamiento.".into(),
                descartados,
            );
        }

        // ── Tu quoque ──
        if contiene(
            n,
            &[
                "vos tambien",
                "tu tambien",
                "usted tambien",
                "con que cara",
                "no me vengas a hablar de",
                "no me digas nada si vos",
                "no tienes derecho a criticar porque tu",
                "sos un hipocrita",
                "eres un hipocrita",
                "hacen exactamente lo mismo",
            ],
        ) {
            emitir(
                &mut hallazgos,
                oa,
                "tu-quoque",
                70 + (refuerzo / 2) - (atenuador / 2),
                "Responde a una crítica señalando incoherencia del interlocutor en vez de refutar el punto.".into(),
                descartados,
            );
        }

        // ── Ad verecundiam (falsa autoridad vaga o indiscutible) ──
        let autoridad_vaga = contiene(
            n,
            &[
                "los expertos dicen",
                "dicen los expertos",
                "los cientificos dicen",
                "un famoso dijo",
                "una celebridad dijo",
                "esta cientificamente comprobado",
                "porque lo dijo ",
                "como dijo el maestro",
            ],
        );
        let cierre_dogmatico = contiene(
            n,
            &[
                "indiscutible",
                "no se discute",
                "punto final",
                "tiene que ser cierto",
                "asi que es verdad",
                "por lo tanto es cierto",
                "cura todo",
            ],
        );
        if autoridad_vaga && (cierre_dogmatico || refuerzo > 0) {
            emitir(
                &mut hallazgos,
                oa,
                "ad-verecundiam",
                64 + if cierre_dogmatico { 14 } else { 0 } + (refuerzo / 2) - atenuador,
                "Apela a una autoridad genérica o sin fuente verificable como cierre del argumento.".into(),
                descartados,
            );
        }

        // ── Ad populum ──
        if contiene(
            n,
            &[
                "todo el mundo sabe",
                "todos saben que",
                "millones de personas no pueden equivocarse",
                "la mayoria piensa que",
                "la mayoria opina que",
                "si tanta gente lo usa",
                "si todos lo hacen",
                "es lo mas popular, asi que",
                "nadie discute que",
            ],
        ) {
            emitir(
                &mut hallazgos,
                oa,
                "ad-populum",
                66 + refuerzo - atenuador,
                "Usa la popularidad o consenso informal de la mayoría como prueba de verdad."
                    .into(),
                descartados,
            );
        }

        // ── Ad antiquitatem ──
        if contiene(
            n,
            &[
                "siempre se hizo asi",
                "siempre se ha hecho asi",
                "asi se hizo toda la vida",
                "durante siglos se hizo",
                "es tradicion, por lo tanto",
                "por tradicion no debemos cambiar",
                "nuestros ancestros siempre",
            ],
        ) {
            emitir(
                &mut hallazgos,
                oa,
                "ad-antiquitatem",
                70 + (refuerzo / 2) - atenuador,
                "Justifica una idea o práctica apelando solo a su antigüedad o tradición.".into(),
                descartados,
            );
        }

        // ── Ad novitatem ──
        if contiene(
            n,
            &[
                "es lo mas nuevo",
                "es el mas nuevo",
                "es la mas nueva",
                "por ser mas moderno",
                "por ser mas reciente",
                "lo antiguo ya no sirve",
                "al ser de ultima generacion",
            ],
        ) && contiene(
            n,
            &[
                "es mejor",
                "obviamente es",
                "supera a todos",
                "asi que conviene",
                "por lo tanto",
                "hay que adoptarlo",
            ],
        ) {
            emitir(
                &mut hallazgos,
                oa,
                "ad-novitatem",
                68 + (refuerzo / 2) - atenuador,
                "Asume superioridad únicamente por tratarse de una opción más reciente.".into(),
                descartados,
            );
        }

        // ── Ad ignorantiam ──
        if contiene(
            n,
            &[
                "nadie ha demostrado que no",
                "nadie demostro que no",
                "nadie pudo probar que sea falso",
                "no hay pruebas de que sea falso",
                "no se ha probado que no exista",
                "como nadie demostro lo contrario",
                "hasta que no prueben lo contrario es cierto",
            ],
        ) {
            emitir(
                &mut hallazgos,
                oa,
                "ad-ignorantiam",
                78 + (refuerzo / 2) - (atenuador / 2),
                "Toma la falta de refutación como prueba positiva de verdad (o viceversa).".into(),
                descartados,
            );
        }

        // ── Inversión de la carga de la prueba ──
        if contiene(
            n,
            &[
                "demostra que estoy equivocado",
                "demuestra que estoy equivocado",
                "si no podes demostrar que estoy equivocado",
                "si no puedes demostrar que estoy equivocado",
                "te toca a vos probar que no",
                "te toca a ti probar que no",
                "proba que es falso",
                "prueba que es falso",
            ],
        ) {
            emitir(
                &mut hallazgos,
                oa,
                "carga-prueba",
                76 + (refuerzo / 2) - (atenuador / 2),
                "Traslada la obligación de probar una afirmación a quien la cuestiona.".into(),
                descartados,
            );
        }

        // ── Ad baculum (amenaza / miedo) ──
        if contiene(
            n,
            &[
                "te vas a arrepentir",
                "se van a arrepentir",
                "atene las consecuencias",
                "atente a las consecuencias",
                "si no aceptas esto perderas",
                "si no haces esto perderas",
                "vas a perder tu trabajo",
                "o lo aceptas o sufriras",
                "deberias tener miedo de",
            ],
        ) {
            emitir(
                &mut hallazgos,
                oa,
                "ad-baculum",
                72 + (refuerzo / 2) - (atenuador / 2),
                "Recurre a la intimidación o amenaza de consecuencias en lugar de aportar razones."
                    .into(),
                descartados,
            );
        }

        // ── Ad misericordiam (lástima) ──
        if contiene(
            n,
            &[
                "tuve una semana terrible",
                "me esforce muchisimo, asi que deberias",
                "pensa en cuanto sufri",
                "piensa en cuanto sufri",
                "tene lastima",
                "ten compasion y aproba",
                "pobre de mi",
                "no seas cruel y acepta",
                "deberias aprobar",
            ],
        ) && contiene(
            n,
            &[
                "sufri",
                "terrible",
                "esforce",
                "lastima",
                "compasion",
                "cruel",
                "pobre",
                "llorando",
                "familia",
            ],
        ) {
            emitir(
                &mut hallazgos,
                oa,
                "ad-misericordiam",
                72 + (refuerzo / 2) - (atenuador / 2),
                "Busca inclinar la conclusión apelando a la lástima o compasión en lugar de los criterios del caso.".into(),
                descartados,
            );
        }

        // ── Ad naturam ──
        if contiene(
            n,
            &[
                "es 100% natural",
                "es 100 % natural",
                "es completamente natural",
                "es totalmente natural",
                "por ser natural",
                "como es natural",
                "es antinatural",
            ],
        ) && contiene(
            n,
            &[
                "es seguro",
                "es segura",
                "es sano",
                "es bueno",
                "es mejor",
                "no hace dano",
                "es malo",
                "esta mal",
                "inmoral",
            ],
        ) {
            emitir(
                &mut hallazgos,
                oa,
                "ad-naturam",
                74 + (refuerzo / 2) - atenuador,
                "Identifica automáticamente «natural» con bueno/seguro o «artificial» con malo sin evidencia empírica.".into(),
                descartados,
            );
        }

        // ── Falsa equivalencia / analogía ──
        if contiene(
            n,
            &[
                "es exactamente lo mismo que",
                "es igualito a",
                "no hay ninguna diferencia entre",
                "es practicamente igual que",
                "equivale exactamente a",
            ],
        ) && refuerzo >= 0
        {
            emitir(
                &mut hallazgos,
                oa,
                "equivalencia-falsa",
                58 + refuerzo - atenuador,
                "Iguala de forma absoluta dos fenómenos que pueden diferir en aspectos relevantes."
                    .into(),
                descartados,
            );
        }
    }

    // Deduplicar mismo `(id_falacia, linea)` conservando el mayor puntaje.
    hallazgos.sort_by(|a, b| {
        a.linea
            .cmp(&b.linea)
            .then_with(|| a.inicio_byte.cmp(&b.inicio_byte))
            .then_with(|| b.puntaje.cmp(&a.puntaje))
    });
    let mut limpios: Vec<HallazgoFalacia> = Vec::with_capacity(hallazgos.len());
    for h in hallazgos {
        if let Some(prev) = limpios
            .iter_mut()
            .find(|p| p.id_falacia == h.id_falacia && p.linea == h.linea)
        {
            if h.puntaje > prev.puntaje {
                *prev = h;
            }
        } else {
            limpios.push(h);
        }
    }
    limpios
}
