//! Catálogo completo de falacias inspirado en la taxonomía de 3 ejes de MAFALDA
//! (`Logica`, `Credibilidad`, `Emocion`) y criterios lingüísticos de FallacyES.

use crate::markdown::normalizar_texto;

/// Eje principal de clasificación (taxonomía unificada MAFALDA).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EjeFalacia {
    /// Fallos en la inferencia, causalidad, estructura deductiva o alcance lógico.
    Logica,
    /// Desvíos hacia la persona, autoridad indebida, mayoría, tradición o carga de prueba.
    Credibilidad,
    /// Presión emocional, miedo, lástima o apelaciones retóricas sin sustento fáctico.
    Emocion,
}

impl EjeFalacia {
    pub fn etiqueta(self) -> &'static str {
        match self {
            Self::Logica => "Lógica y causalidad",
            Self::Credibilidad => "Credibilidad y ataques",
            Self::Emocion => "Emoción y retórica",
        }
    }

    pub fn clave(self) -> &'static str {
        match self {
            Self::Logica => "logica",
            Self::Credibilidad => "credibilidad",
            Self::Emocion => "emocion",
        }
    }
}

/// Ficha de referencia de una falacia (usada en hallazgos y en la Guía rápida offline).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InfoFalacia {
    pub id: &'static str,
    pub nombre: &'static str,
    pub nombre_latino: &'static str,
    pub eje: EjeFalacia,
    pub formal: bool,
    pub explicacion: &'static str,
    pub pregunta_critica: &'static str,
    pub como_mejorar: &'static str,
    pub ejemplo: &'static str,
}

pub const CATALOGO: &[InfoFalacia] = &[
    // ── Eje 1: Lógica y causalidad (11) ─────────────────────────────────────────
    InfoFalacia {
        id: "afirmacion-consecuente",
        nombre: "Afirmación del consecuente",
        nombre_latino: "Falacia formal (P→Q, Q ⊢ P)",
        eje: EjeFalacia::Logica,
        formal: true,
        explicacion: "Asume que si P implica Q y ocurre Q, entonces necesariamente ocurrió P, ignorando otras causas posibles de Q.",
        pregunta_critica: "¿Podría ocurrir el resultado Q por una causa distinta de P?",
        como_mejorar: "Demostrá que P es la única condición suficiente (bicondicional «si y solo si») o presentá evidencia independiente de P.",
        ejemplo: "Si llueve, la calle se moja. La calle está mojada; por lo tanto, llovió.",
    },
    InfoFalacia {
        id: "negacion-antecedente",
        nombre: "Negación del antecedente",
        nombre_latino: "Falacia formal (P→Q, ¬P ⊢ ¬Q)",
        eje: EjeFalacia::Logica,
        formal: true,
        explicacion: "Concluye que si P implica Q y no ocurre P, entonces tampoco puede ocurrir Q.",
        pregunta_critica: "¿Es P una condición estrictamente necesaria para Q, o Q puede darse sin P?",
        como_mejorar: "Aclarar si la relación es «solo si» (condición necesaria) y justificar por qué no hay otras vías hacia Q.",
        ejemplo: "Si nieva, hace frío. No nevó; por lo tanto, no hace frío.",
    },
    InfoFalacia {
        id: "contradiccion",
        nombre: "Contradicción interna",
        nombre_latino: "Contradictio (A ∧ ¬A)",
        eje: EjeFalacia::Logica,
        formal: true,
        explicacion: "El mismo argumento afirma y niega simultáneamente la misma proposición sin delimitar contextos distintos.",
        pregunta_critica: "¿En qué condiciones específicas vale la primera afirmación y en cuáles la segunda?",
        como_mejorar: "Precisá el alcance temporal, geográfico o condicional de cada enunciado para resolver el choque.",
        ejemplo: "La medida reduce los costos. Sin embargo, la medida no reduce los costos.",
    },
    InfoFalacia {
        id: "petitio-principii",
        nombre: "Petición de principio (circular)",
        nombre_latino: "Petitio principii",
        eje: EjeFalacia::Logica,
        formal: false,
        explicacion: "Usa la propia conclusión (o una paráfrasis casi idéntica) como premisa para justificarse a sí misma.",
        pregunta_critica: "¿Qué evidencia independiente de la tesis sostiene esta afirmación?",
        como_mejorar: "Reemplazá la repetición por datos, hechos observables o principios aceptados fuera de la conclusión.",
        ejemplo: "Esta teoría es verdadera porque todo lo que afirma es verdadero.",
    },
    InfoFalacia {
        id: "falso-dilema",
        nombre: "Falso dilema",
        nombre_latino: "Bifurcatio / Falsa dicotomía",
        eje: EjeFalacia::Logica,
        formal: false,
        explicacion: "Presenta solo dos opciones extremas como si fueran las únicas posibles, ocultando matices o terceras vías.",
        pregunta_critica: "¿Qué alternativas intermedias o combinaciones posibles se están dejando fuera?",
        como_mejorar: "Mostrá que las alternativas son realmente exhaustivas o compará un abanico realista de opciones.",
        ejemplo: "O aprobás esta ley sin cambios o estás a favor del caos total.",
    },
    InfoFalacia {
        id: "pendiente-resbaladiza",
        nombre: "Pendiente resbaladiza",
        nombre_latino: "Slippery slope",
        eje: EjeFalacia::Logica,
        formal: false,
        explicacion: "Sostiene que un primer paso moderado desatará inevitablemente una cadena de consecuencias catastróficas sin probar cada eslabón.",
        pregunta_critica: "¿Qué evidencia respalda cada eslabón de la cadena causal y qué frenos existen?",
        como_mejorar: "Justificá probabilísticamente cada paso causal concreto en vez de dar por inevitable el desenlace extremo.",
        ejemplo: "Si permitimos retrasar esta entrega un día, mañana nadie trabajará y la empresa quebrará.",
    },
    InfoFalacia {
        id: "post-hoc",
        nombre: "Falsa causa",
        nombre_latino: "Post hoc ergo propter hoc",
        eje: EjeFalacia::Logica,
        formal: false,
        explicacion: "Concluye que un evento causó a otro solo porque ocurrió antes o coincidió en el tiempo.",
        pregunta_critica: "¿Existe un mecanismo causal demostrado o podría tratarse de coincidencia o una tercera variable?",
        como_mejorar: "Aportá mecanismo causal, control de variables o estudios que descarten correlación espuria.",
        ejemplo: "Desde que pintamos la oficina de azul subieron las ventas, así que el color azul causó el aumento.",
    },
    InfoFalacia {
        id: "generalizacion-apresurada",
        nombre: "Generalización apresurada",
        nombre_latino: "Secundum quid",
        eje: EjeFalacia::Logica,
        formal: false,
        explicacion: "Afirma una regla universal o absoluta («todos», «siempre», «nunca») a partir de casos insuficientes o sin evidencia estadística.",
        pregunta_critica: "¿Qué muestra respalda esta afirmación universal y existen contraejemplos claros?",
        como_mejorar: "Matizá el cuantificador («en muchos casos», «según los datos…») y citá una muestra representativa.",
        ejemplo: "Todos los políticos siempre mienten y nunca cumplen nada.",
    },
    InfoFalacia {
        id: "hombre-de-paja",
        nombre: "Hombre de paja",
        nombre_latino: "Straw man",
        eje: EjeFalacia::Logica,
        formal: false,
        explicacion: "Distorsiona, caricaturiza o exagera la postura ajena para que resulte más fácil de refutar.",
        pregunta_critica: "¿La otra parte realmente sostiene esa versión extrema de su postura?",
        como_mejorar: "Reconstruí el argumento rival en su versión más fiel y sólida (principio de caridad) antes de refutarlo.",
        ejemplo: "Decís que conviene regular la IA, así que básicamente querés prohibir toda la tecnología moderna.",
    },
    InfoFalacia {
        id: "arenque-rojo",
        nombre: "Pista falsa (cortina de humo)",
        nombre_latino: "Ignoratio elenchi / Red herring",
        eje: EjeFalacia::Logica,
        formal: false,
        explicacion: "Desvía la atención hacia un tema secundario o irrelevante para eludir la cuestión central.",
        pregunta_critica: "¿De qué manera concreta responde este punto a la tesis original?",
        como_mejorar: "Abordá primero la pregunta principal y, si el otro tema importa, explicá su vínculo explícito.",
        ejemplo: "No importa si el presupuesto cerró con déficit; lo verdaderamente grave es el clima de esta semana.",
    },
    InfoFalacia {
        id: "composicion-division",
        nombre: "Composición o división",
        nombre_latino: "Fallacia compositionis / divisionis",
        eje: EjeFalacia::Logica,
        formal: false,
        explicacion: "Transfiere automáticamente una propiedad de las partes al todo (o del todo a cada parte) sin verificar si se conserva.",
        pregunta_critica: "¿La propiedad realmente se mantiene al pasar de las partes al conjunto (o viceversa)?",
        como_mejorar: "Verificá si la propiedad es aditiva o emergente antes de extrapolar entre individuo y sistema.",
        ejemplo: "Cada componente de la máquina es liviano, por lo tanto la máquina entera debe ser liviana.",
    },
    // ── Eje 2: Credibilidad y ataques (8) ───────────────────────────────────────
    InfoFalacia {
        id: "ad-hominem",
        nombre: "Ataque personal",
        nombre_latino: "Argumentum ad hominem",
        eje: EjeFalacia::Credibilidad,
        formal: false,
        explicacion: "Descalifica un argumento atacando el carácter, inteligencia, origen o motivaciones de quien lo expresa.",
        pregunta_critica: "¿Qué falla tiene el razonamiento en sí, más allá de quién lo pronuncie?",
        como_mejorar: "Concentrate en refutar las premisas o la evidencia del argumento, no a su autor.",
        ejemplo: "No podés tomar en serio su propuesta económica porque es un ignorante resentido.",
    },
    InfoFalacia {
        id: "tu-quoque",
        nombre: "Tú también (hipocresía)",
        nombre_latino: "Tu quoque",
        eje: EjeFalacia::Credibilidad,
        formal: false,
        explicacion: "Rechaza una crítica o argumento señalando incoherencia personal del interlocutor en lugar de responder al fondo.",
        pregunta_critica: "Aunque el interlocutor sea incoherente, ¿sigue siendo verdadero o falso lo que señala?",
        como_mejorar: "Separar la coherencia personal del mérito objetivo del argumento y responder directamente a la premisa.",
        ejemplo: "No me vengas a hablar de cuidar el ambiente si vos también viajás en avión.",
    },
    InfoFalacia {
        id: "ad-verecundiam",
        nombre: "Falsa autoridad",
        nombre_latino: "Argumentum ad verecundiam",
        eje: EjeFalacia::Credibilidad,
        formal: false,
        explicacion: "Apela a una figura famosa, vaga («los expertos») o ajena a la disciplina como prueba definitiva sin mostrar evidencia.",
        pregunta_critica: "¿Es una fuente verificable y especialista en este campo concreto, y qué evidencia ofrece?",
        como_mejorar: "Citá estudios concretos, autores identificables y los datos que sustentan el consenso.",
        ejemplo: "Los expertos dicen que este suplemento cura todo, así que es indiscutible.",
    },
    InfoFalacia {
        id: "ad-populum",
        nombre: "Apelación a la mayoría",
        nombre_latino: "Argumentum ad populum",
        eje: EjeFalacia::Credibilidad,
        formal: false,
        explicacion: "Asume que una idea es verdadera o correcta simplemente porque la mayoría de la gente la cree o la practica.",
        pregunta_critica: "¿La popularidad de una creencia garantiza su verdad o validez?",
        como_mejorar: "Justificá la afirmación con razones o evidencia independientes de cuánta gente coincida.",
        ejemplo: "Todo el mundo sabe que esta dieta funciona; millones de personas no pueden equivocarse.",
    },
    InfoFalacia {
        id: "ad-antiquitatem",
        nombre: "Apelación a la tradición",
        nombre_latino: "Argumentum ad antiquitatem",
        eje: EjeFalacia::Credibilidad,
        formal: false,
        explicacion: "Defiende una práctica o idea únicamente porque siempre se ha hecho así o lleva mucho tiempo vigente.",
        pregunta_critica: "¿Sigue siendo eficaz o justa esta práctica hoy, más allá de su antigüedad?",
        como_mejorar: "Explicá qué beneficios concretos y actuales produce conservar esa práctica.",
        ejemplo: "Siempre se hizo así durante siglos, por lo tanto no deberíamos cambiarlo.",
    },
    InfoFalacia {
        id: "ad-novitatem",
        nombre: "Apelación a la novedad",
        nombre_latino: "Argumentum ad novitatem",
        eje: EjeFalacia::Credibilidad,
        formal: false,
        explicacion: "Asume que algo es superior o verdadero solo por ser más reciente o moderno.",
        pregunta_critica: "¿Qué mejora verificable aporta esta novedad frente a las alternativas anteriores?",
        como_mejorar: "Compará resultados medibles entre la opción nueva y la existente en vez de apelar a su fecha.",
        ejemplo: "Este marco es el más nuevo del mercado, así que obviamente es mejor que todos los anteriores.",
    },
    InfoFalacia {
        id: "ad-ignorantiam",
        nombre: "Apelación a la ignorancia",
        nombre_latino: "Argumentum ad ignorantiam",
        eje: EjeFalacia::Credibilidad,
        formal: false,
        explicacion: "Afirma que algo es verdadero porque nadie demostró que sea falso, o falso porque aún no se probó que sea verdadero.",
        pregunta_critica: "¿La ausencia de prueba en contra constituye una prueba positiva?",
        como_mejorar: "Reconocé la incertidumbre cuando faltan datos o presentá evidencia directa a favor de tu hipótesis.",
        ejemplo: "Nadie ha demostrado que el amuleto no funcione, por lo tanto funciona.",
    },
    InfoFalacia {
        id: "carga-prueba",
        nombre: "Inversión de la carga de la prueba",
        nombre_latino: "Onus probandi",
        eje: EjeFalacia::Credibilidad,
        formal: false,
        explicacion: "Exige al escéptico demostrar que una afirmación es falsa en lugar de aportar pruebas quien hace la afirmación.",
        pregunta_critica: "¿Quién realiza la afirmación extraordinaria y qué pruebas positivas presenta?",
        como_mejorar: "Asumí la carga de respaldar tus propias afirmaciones con datos verificables.",
        ejemplo: "Si no podés demostrar que estoy equivocado, entonces tengo razón.",
    },
    // ── Eje 3: Emoción y retórica (4) ───────────────────────────────────────────
    InfoFalacia {
        id: "ad-baculum",
        nombre: "Apelación al miedo o amenaza",
        nombre_latino: "Argumentum ad baculum",
        eje: EjeFalacia::Emocion,
        formal: false,
        explicacion: "Busca forzar la aceptación de una conclusión mediante miedo, intimidación o consecuencias amenazantes en lugar de razones.",
        pregunta_critica: "¿La advertencia demuestra la verdad de la tesis o solo intenta presionar por miedo?",
        como_mejorar: "Exponé riesgos reales con evidencia objetiva y separalos de la verdad lógica de la tesis.",
        ejemplo: "Aceptá esta condición ahora o te vas a arrepentir y perderás todo lo que tenés.",
    },
    InfoFalacia {
        id: "ad-misericordiam",
        nombre: "Apelación a la lástima",
        nombre_latino: "Argumentum ad misericordiam",
        eje: EjeFalacia::Emocion,
        formal: false,
        explicacion: "Sustituye los argumentos pertinentes por una invocación a la compasión o culpa emocional.",
        pregunta_critica: "¿La compasión cambia los hechos o criterios relevantes para esta decisión?",
        como_mejorar: "Distinguí las consideraciones humanitarias de la validez fáctica o normativa del caso.",
        ejemplo: "Deberías aprobar mi examen aunque esté en blanco porque tuve una semana terrible y me esforcé mucho.",
    },
    InfoFalacia {
        id: "ad-naturam",
        nombre: "Apelación a la naturaleza",
        nombre_latino: "Argumentum ad naturam",
        eje: EjeFalacia::Emocion,
        formal: false,
        explicacion: "Supone que algo es bueno, sano o moral solo porque es «natural», o malo solo porque es «artificial».",
        pregunta_critica: "¿Ser natural garantiza seguridad o valor moral? (Muchos venenos son naturales).",
        como_mejorar: "Evaluá efectos medibles (seguridad, eficacia, impacto) en vez de la etiqueta natural/artificial.",
        ejemplo: "Esta planta es 100 % natural, así que necesariamente es segura y mejor que cualquier medicamento.",
    },
    InfoFalacia {
        id: "equivalencia-falsa",
        nombre: "Falsa equivalencia o analogía",
        nombre_latino: "Falsa analogía",
        eje: EjeFalacia::Emocion,
        formal: false,
        explicacion: "Equipara dos situaciones superficialmente parecidas pero con diferencias esenciales que invalidan la comparación.",
        pregunta_critica: "¿Las similitudes entre ambos casos son realmente relevantes para la conclusión, o pesan más las diferencias?",
        como_mejorar: "Explicitá en qué aspecto puntual se comparan los casos y reconocé los límites de la analogía.",
        ejemplo: "Manejar la economía de un país es exactamente lo mismo que administrar la tarjeta de una familia.",
    },
];

/// Busca la ficha de una falacia por su identificador estable.
pub fn info_por_id(id: &str) -> Option<&'static InfoFalacia> {
    CATALOGO.iter().find(|f| f.id == id)
}

/// Filtra el catálogo para la Guía rápida offline por consulta de texto y eje opcional.
pub fn buscar_catalogo(consulta: &str, eje: Option<EjeFalacia>) -> Vec<&'static InfoFalacia> {
    let q = normalizar_texto(consulta);
    let q = q.trim();
    CATALOGO
        .iter()
        .filter(|f| eje.is_none_or(|e| f.eje == e))
        .filter(|f| {
            if q.is_empty() {
                return true;
            }
            let campos = [
                f.id,
                f.nombre,
                f.nombre_latino,
                f.explicacion,
                f.pregunta_critica,
                f.ejemplo,
            ];
            campos.iter().any(|c| normalizar_texto(c).contains(q))
        })
        .collect()
}
