//! Motor de lógica argumentativa:
//! 1. Clasificación de oraciones según el modelo de **Toulmin** (Tesis, Premisa, Evidencia,
//!    Garantía, Objeción, Matiz, Conclusión).
//! 2. Verificador de **lógica proposicional formal**:
//!    - Válidos: *Modus Ponens*, *Modus Tollens*, *Silogismo hipotético*, *Silogismo disyuntivo*.
//!    - Inválidos: *Afirmación del consecuente*, *Negación del antecedente*, *Contradicción directa*.
//! 3. Puntaje de **solidez argumentativa (0–100)** con desglose transparente y sugerencias.

use crate::markdown::{Oracion, extraer_lemas_contenido, similitud_jaccard};

/// Rol argumentativo de una oración según el modelo de Toulmin.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RolArgumentativo {
    Tesis,
    Premisa,
    Evidencia,
    Garantia,
    Objecion,
    Matiz,
    Conclusion,
    Afirmacion,
}

impl RolArgumentativo {
    pub fn etiqueta(self) -> &'static str {
        match self {
            Self::Tesis => "Tesis",
            Self::Premisa => "Premisa",
            Self::Evidencia => "Evidencia",
            Self::Garantia => "Garantía",
            Self::Objecion => "Objeción",
            Self::Matiz => "Matiz",
            Self::Conclusion => "Conclusión",
            Self::Afirmacion => "Afirmación",
        }
    }

    pub fn insignia(self) -> &'static str {
        match self {
            Self::Tesis => "TESIS",
            Self::Premisa => "PREMISA",
            Self::Evidencia => "EVIDENCIA",
            Self::Garantia => "GARANTÍA",
            Self::Objecion => "OBJECIÓN",
            Self::Matiz => "MATIZ",
            Self::Conclusion => "CONCLUSIÓN",
            Self::Afirmacion => "AFIRM.",
        }
    }
}

/// Oración ya anotada con su rol en el argumento.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OracionAnalizada {
    pub oracion: Oracion,
    pub rol: RolArgumentativo,
}

/// Esquema de lógica proposicional reconocido (válido o inválido).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TipoEsquema {
    ModusPonens,
    ModusTollens,
    SilogismoHipotetico,
    SilogismoDisyuntivo,
    AfirmacionConsecuente,
    NegacionAntecedente,
    Contradiccion,
}

impl TipoEsquema {
    pub fn nombre(self) -> &'static str {
        match self {
            Self::ModusPonens => "Modus Ponens (P→Q, P ⊢ Q)",
            Self::ModusTollens => "Modus Tollens (P→Q, ¬Q ⊢ ¬P)",
            Self::SilogismoHipotetico => "Silogismo hipotético (P→Q, Q→R ⊢ P→R)",
            Self::SilogismoDisyuntivo => "Silogismo disyuntivo (P∨Q, ¬P ⊢ Q)",
            Self::AfirmacionConsecuente => "Afirmación del consecuente (P→Q, Q ⊢ P)",
            Self::NegacionAntecedente => "Negación del antecedente (P→Q, ¬P ⊢ ¬Q)",
            Self::Contradiccion => "Contradicción directa (A ∧ ¬A)",
        }
    }

    pub fn es_valido(self) -> bool {
        matches!(
            self,
            Self::ModusPonens
                | Self::ModusTollens
                | Self::SilogismoHipotetico
                | Self::SilogismoDisyuntivo
        )
    }

    pub fn id_falacia(self) -> Option<&'static str> {
        match self {
            Self::AfirmacionConsecuente => Some("afirmacion-consecuente"),
            Self::NegacionAntecedente => Some("negacion-antecedente"),
            Self::Contradiccion => Some("contradiccion"),
            _ => None,
        }
    }
}

/// Resultado de un esquema lógico detectado entre dos o más oraciones.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EsquemaLogico {
    pub tipo: TipoEsquema,
    pub linea: usize,
    pub inicio_byte: usize,
    pub fin_byte: usize,
    pub detalle: String,
}

/// Conteo agregado del modelo de Toulmin para el documento o bloque.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ResumenToulmin {
    pub tesis: usize,
    pub premisas: usize,
    pub evidencias: usize,
    pub garantias: usize,
    pub objeciones: usize,
    pub matices: usize,
    pub conclusiones: usize,
    pub afirmaciones: usize,
}

/// Puntuación de solidez argumentativa (`0..=100`) y su desglose.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PuntajeSolidez {
    pub total: u8,
    /// Estructura básica: tesis/afirmación + premisas + conclusión (`0..=30`).
    pub estructura: u8,
    /// Respaldo empírico, cifras, citas o fuentes (`0..=25`).
    pub evidencia: u8,
    /// Consideración de objeciones y matices (`0..=20`).
    pub balance: u8,
    /// Ausencia de falacias y contradicciones + esquemas válidos (`0..=25`).
    pub limpieza: u8,
    pub etiqueta: &'static str,
    pub sugerencias: Vec<String>,
}

/// Clasifica el rol argumentativo (Toulmin) de una oración.
pub fn clasificar_rol(oracion: &Oracion, indice: usize, total: usize) -> RolArgumentativo {
    if let Some(etq) = &oracion.etiqueta_explicita {
        return match etq.as_str() {
            "tesis" | "postura" | "claim" => RolArgumentativo::Tesis,
            "premisa" | "premisa 1" | "premisa 2" | "premisa 3" | "p1" | "p2" | "p3" | "razon"
            | "premise" => RolArgumentativo::Premisa,
            "evidencia" | "dato" | "datos" | "fuente" | "respaldo" | "evidence" => {
                RolArgumentativo::Evidencia
            }
            "garantia" | "regla" | "warrant" => RolArgumentativo::Garantia,
            "objecion" | "contraargumento" | "refutacion" | "rebuttal" => {
                RolArgumentativo::Objecion
            }
            "matiz" | "reserva" | "limite" => RolArgumentativo::Matiz,
            "conclusion" | "cierre" => RolArgumentativo::Conclusion,
            _ => RolArgumentativo::Afirmacion,
        };
    }

    let n = oracion.normalizado.trim();

    // 1. Conclusión.
    if tiene_alguno(
        n,
        &[
            "por lo tanto",
            "por consiguiente",
            "en consecuencia",
            "en conclusion",
            "concluimos que",
            "se concluye que",
            "de ahi que",
            "asi que ",
            "por ende",
            "therefore",
            "consequently",
            "in conclusion",
        ],
    ) {
        return RolArgumentativo::Conclusion;
    }

    // 2. Objeción / contraargumento.
    if tiene_alguno(
        n,
        &[
            "sin embargo",
            "no obstante",
            "por el contrario",
            "a pesar de",
            "aunque ",
            "pese a ",
            "una objecion",
            "podria objetarse",
            "criticos senalan",
            "en cambio,",
            "however",
            "nevertheless",
            "on the other hand",
        ],
    ) {
        return RolArgumentativo::Objecion;
    }

    // 3. Evidencia / respaldo verificable.
    if tiene_alguno(
        n,
        &[
            "segun ",
            "estudio",
            "estudios",
            "investigacion",
            "encuesta",
            "estadistica",
            "datos de",
            "los datos ",
            "evidencia ",
            "informe ",
            "experimento",
            "muestra que",
            "demostro que",
            "por ciento",
            "%",
            "fuente:",
            "according to",
            "research shows",
        ],
    ) || contiene_cifra_relevante(n)
    {
        return RolArgumentativo::Evidencia;
    }

    // 4. Garantía (regla general / condicional explícita).
    if n.starts_with("si ") && (n.contains(" entonces ") || n.contains(", "))
        || tiene_alguno(
            n,
            &[
                "siempre que ",
                "por principio",
                "la regla general",
                "implica que ",
                "toda vez que ",
            ],
        )
    {
        return RolArgumentativo::Garantia;
    }

    // 5. Premisa.
    if tiene_alguno(
        n,
        &[
            "porque ",
            "ya que ",
            "dado que ",
            "puesto que ",
            "debido a que",
            "debido a ",
            "en primer lugar",
            "en segundo lugar",
            "ademas,",
            "partiendo de que",
            "considerando que",
            "because ",
            "since ",
            "given that",
        ],
    ) {
        return RolArgumentativo::Premisa;
    }

    // 6. Matiz / cualificador.
    if tiene_alguno(
        n,
        &[
            "en general",
            "probablemente",
            "posiblemente",
            "suele ",
            "suelen ",
            "salvo que",
            "a menos que",
            "excepto cuando",
            "en la mayoria",
            "en ciertos casos",
        ],
    ) {
        return RolArgumentativo::Matiz;
    }

    // 7. Tesis (marcadores de postura o primera oración declarativa larga de un argumento).
    if tiene_alguno(
        n,
        &[
            "sostengo que",
            "propongo que",
            "defiendo que",
            "deberiamos ",
            "deberia ",
            "conviene ",
            "es necesario ",
            "es fundamental ",
            "mi postura",
            "la tesis ",
        ],
    ) || (indice == 0 && total >= 2 && n.len() >= 20 && !oracion.texto.trim_end().ends_with('?'))
    {
        return RolArgumentativo::Tesis;
    }

    RolArgumentativo::Afirmacion
}

fn contiene_cifra_relevante(n: &str) -> bool {
    let mut run = 0usize;
    for ch in n.chars() {
        if ch.is_ascii_digit() {
            run += 1;
            if run >= 2 {
                return true;
            }
        } else {
            run = 0;
        }
    }
    false
}

fn tiene_alguno(texto: &str, patrones: &[&str]) -> bool {
    patrones.iter().any(|p| texto.contains(p))
}

/// Representación interna de una proposición atómica normalizada.
#[derive(Clone, Debug)]
struct Proposicion {
    lemas: Vec<String>,
    negada: bool,
    texto_corto: String,
}

impl Proposicion {
    fn desde_clausula(raw: &str) -> Option<Self> {
        let mut s = raw.trim().trim_matches([',', ';', '.', ' ']).to_owned();
        if s.is_empty() {
            return None;
        }
        // Quitar conectores introductorios para quedarnos con el núcleo proposicional.
        for pref in [
            "por lo tanto",
            "por consiguiente",
            "en consecuencia",
            "en conclusion",
            "por ende",
            "asi que",
            "entonces",
            "ademas",
            "pero",
            "sin embargo",
            "no obstante",
            "sabemos que",
            "ocurre que",
            "resulta que",
            "vemos que",
            "efectivamente",
            "en efecto",
            "hoy",
            "ahora",
            "therefore",
            "then",
        ] {
            if let Some(rest) = s.strip_prefix(pref)
                && (rest.is_empty()
                    || rest.starts_with(' ')
                    || rest.starts_with(',')
                    || rest.starts_with(':'))
            {
                s = rest.trim_start_matches([' ', ',', ':']).to_owned();
            }
        }

        let mut negada = false;
        for neg in [
            "no es cierto que ",
            "no es verdad que ",
            "es falso que ",
            "no ocurre que ",
            "no sucede que ",
            "no ",
            "nunca ",
            "jamas ",
            "tampoco ",
            "ningun ",
            "ninguna ",
            "ni ",
        ] {
            if let Some(rest) = s.strip_prefix(neg) {
                negada = !negada;
                s = rest.trim().to_owned();
                break;
            }
        }
        // Negación interna directa (`la calle no se moja`, `el sistema no funciona`).
        if !negada
            && (s.contains(" no ")
                || s.contains(" nunca ")
                || s.contains(" jamas ")
                || s.contains(" tampoco "))
        {
            negada = true;
            s = s
                .replace(" no ", " ")
                .replace(" nunca ", " ")
                .replace(" jamas ", " ")
                .replace(" tampoco ", " ");
        }

        let lemas = extraer_lemas_contenido(&s);
        if lemas.is_empty() {
            return None;
        }
        let texto_corto = if s.chars().count() > 48 {
            let cut: String = s.chars().take(45).collect();
            format!("{cut}…")
        } else {
            s
        };
        Some(Self {
            lemas,
            negada,
            texto_corto,
        })
    }

    fn mismo_nucleo(&self, otra: &Self) -> bool {
        let sim = similitud_jaccard(&self.lemas, &otra.lemas);
        if self.lemas.len() == 1 && otra.lemas.len() == 1 {
            self.lemas[0] == otra.lemas[0]
        } else {
            sim >= 0.55
        }
    }

    fn coincide_positiva(&self, otra: &Self) -> bool {
        self.negada == otra.negada && self.mismo_nucleo(otra)
    }

    fn coincide_negada(&self, otra: &Self) -> bool {
        self.negada != otra.negada && self.mismo_nucleo(otra)
    }
}

#[derive(Clone, Debug)]
struct Condicional {
    ant: Proposicion,
    cons: Proposicion,
    indice_oracion: usize,
    linea: usize,
    inicio_byte: usize,
    fin_byte: usize,
}

#[derive(Clone, Debug)]
struct Disyuncion {
    izq: Proposicion,
    der: Proposicion,
    indice_oracion: usize,
}

#[derive(Clone, Debug)]
struct Hecho {
    prop: Proposicion,
    indice_oracion: usize,
    es_conclusion: bool,
    es_objecion: bool,
    linea: usize,
    inicio_byte: usize,
    fin_byte: usize,
}

/// Extrae una regla condicional `P → Q` de una oración normalizada, si existe.
fn extraer_condicional(n: &str) -> Option<(Proposicion, Proposicion)> {
    // Forma 1: `si P, entonces Q` / `si P entonces Q` / `si P, Q`.
    if let Some(resto) = n
        .strip_prefix("si ")
        .or_else(|| n.strip_prefix("cuando "))
        .or_else(|| n.strip_prefix("siempre que "))
        && let Some((a, b)) = resto
            .split_once(", entonces ")
            .or_else(|| resto.split_once(" entonces "))
            .or_else(|| resto.split_once(", "))
    {
        let ant = Proposicion::desde_clausula(a)?;
        let cons = Proposicion::desde_clausula(b)?;
        if !ant.mismo_nucleo(&cons) {
            return Some((ant, cons));
        }
    }
    // Forma 2: `P implica Q` / `P -> Q`.
    if let Some((a, b)) = n
        .split_once(" implica que ")
        .or_else(|| n.split_once(" implica "))
        .or_else(|| n.split_once(" -> "))
        .or_else(|| n.split_once(" => "))
    {
        let ant = Proposicion::desde_clausula(a)?;
        let cons = Proposicion::desde_clausula(b)?;
        if !ant.mismo_nucleo(&cons) {
            return Some((ant, cons));
        }
    }
    None
}

/// Extrae una disyunción `o P o Q` (o `P o bien Q`).
fn extraer_disyuncion(n: &str) -> Option<(Proposicion, Proposicion)> {
    if let Some(resto) = n.strip_prefix("o ")
        && let Some((a, b)) = resto
            .split_once(" o bien ")
            .or_else(|| resto.split_once(", o "))
            .or_else(|| resto.split_once(" o "))
    {
        let izq = Proposicion::desde_clausula(a)?;
        let der = Proposicion::desde_clausula(b)?;
        if !izq.mismo_nucleo(&der) {
            return Some((izq, der));
        }
    }
    if let Some((a, b)) = n.split_once(" o bien ") {
        let izq = Proposicion::desde_clausula(a)?;
        let der = Proposicion::desde_clausula(b)?;
        if !izq.mismo_nucleo(&der) {
            return Some((izq, der));
        }
    }
    None
}

/// Evalúa la lógica proposicional sobre una ventana de oraciones analizadas.
pub fn analizar_esquemas_logicos(oraciones: &[OracionAnalizada]) -> Vec<EsquemaLogico> {
    let mut condicionales: Vec<Condicional> = Vec::new();
    let mut disyunciones: Vec<Disyuncion> = Vec::new();
    let mut hechos: Vec<Hecho> = Vec::new();

    for (idx, oa) in oraciones.iter().enumerate() {
        let n = oa.oracion.normalizado.trim();
        // Omitir preguntas de lógica proposicional.
        if oa.oracion.texto.trim_end().ends_with('?') {
            continue;
        }
        if let Some((ant, cons)) = extraer_condicional(n) {
            condicionales.push(Condicional {
                ant,
                cons,
                indice_oracion: idx,
                linea: oa.oracion.linea,
                inicio_byte: oa.oracion.inicio_byte,
                fin_byte: oa.oracion.fin_byte,
            });
            continue;
        }
        if let Some((izq, der)) = extraer_disyuncion(n) {
            disyunciones.push(Disyuncion {
                izq,
                der,
                indice_oracion: idx,
            });
            continue;
        }
        // También soportar hechos compuestos en una misma oración con `;` (p. ej. "La calle está mojada; por lo tanto, llovió.")
        let partes: Vec<&str> = n.split(';').collect();
        for (p_i, parte) in partes.iter().enumerate() {
            let es_concl = oa.rol == RolArgumentativo::Conclusion
                || (p_i > 0
                    && tiene_alguno(
                        parte,
                        &[
                            "por lo tanto",
                            "por consiguiente",
                            "en consecuencia",
                            "asi que",
                            "entonces",
                            "por ende",
                        ],
                    ));
            if let Some(prop) = Proposicion::desde_clausula(parte) {
                hechos.push(Hecho {
                    prop,
                    indice_oracion: idx,
                    es_conclusion: es_concl,
                    es_objecion: oa.rol == RolArgumentativo::Objecion,
                    linea: oa.oracion.linea,
                    inicio_byte: oa.oracion.inicio_byte,
                    fin_byte: oa.oracion.fin_byte,
                });
            }
        }
    }

    let mut esquemas: Vec<EsquemaLogico> = Vec::new();
    let ventana = 6usize;

    // 1. Evaluar condicionales contra hechos cercanos.
    for c in &condicionales {
        let cercanos: Vec<&Hecho> = hechos
            .iter()
            .filter(|h| h.indice_oracion.abs_diff(c.indice_oracion) <= ventana)
            .collect();

        let p_pos = cercanos.iter().find(|h| h.prop.coincide_positiva(&c.ant));
        let p_neg = cercanos.iter().find(|h| h.prop.coincide_negada(&c.ant));
        let q_pos = cercanos.iter().find(|h| h.prop.coincide_positiva(&c.cons));
        let q_neg = cercanos.iter().find(|h| h.prop.coincide_negada(&c.cons));

        // Modus Ponens: P → Q, P, ∴ Q (con Q como conclusión o posterior a P).
        if let (Some(hp), Some(hq)) = (p_pos, q_pos) {
            if hq.es_conclusion || hq.indice_oracion > hp.indice_oracion {
                esquemas.push(EsquemaLogico {
                    tipo: TipoEsquema::ModusPonens,
                    linea: hq.linea,
                    inicio_byte: hq.inicio_byte,
                    fin_byte: hq.fin_byte,
                    detalle: format!(
                        "Inferencia válida: de «{} → {}» y «{}» se deduce «{}».",
                        c.ant.texto_corto,
                        c.cons.texto_corto,
                        hp.prop.texto_corto,
                        hq.prop.texto_corto
                    ),
                });
            } else if hp.es_conclusion || hp.indice_oracion > hq.indice_oracion {
                // Afirmación del consecuente: P → Q, Q, ∴ P.
                esquemas.push(EsquemaLogico {
                    tipo: TipoEsquema::AfirmacionConsecuente,
                    linea: hp.linea,
                    inicio_byte: hp.inicio_byte,
                    fin_byte: hp.fin_byte,
                    detalle: format!(
                        "Falacia formal: de «{} → {}» y «{}» no se sigue necesariamente «{}».",
                        c.ant.texto_corto,
                        c.cons.texto_corto,
                        hq.prop.texto_corto,
                        hp.prop.texto_corto
                    ),
                });
            }
        }

        // Modus Tollens vs Negación del antecedente.
        if let (Some(hnp), Some(hnq)) = (p_neg, q_neg) {
            if hnp.es_conclusion || hnp.indice_oracion > hnq.indice_oracion {
                esquemas.push(EsquemaLogico {
                    tipo: TipoEsquema::ModusTollens,
                    linea: hnp.linea,
                    inicio_byte: hnp.inicio_byte,
                    fin_byte: hnp.fin_byte,
                    detalle: format!(
                        "Inferencia válida: al negarse «{}» en «{} → {}», se deduce «no {}».",
                        c.cons.texto_corto,
                        c.ant.texto_corto,
                        c.cons.texto_corto,
                        c.ant.texto_corto
                    ),
                });
            } else if hnq.es_conclusion || hnq.indice_oracion > hnp.indice_oracion {
                esquemas.push(EsquemaLogico {
                    tipo: TipoEsquema::NegacionAntecedente,
                    linea: hnq.linea,
                    inicio_byte: hnq.inicio_byte,
                    fin_byte: hnq.fin_byte,
                    detalle: format!(
                        "Falacia formal: negar «{}» en «{} → {}» no permite concluir «no {}».",
                        c.ant.texto_corto,
                        c.ant.texto_corto,
                        c.cons.texto_corto,
                        c.cons.texto_corto
                    ),
                });
            }
        }
    }

    // 2. Silogismo hipotético: (P → Q) y (Q → R).
    for i in 0..condicionales.len() {
        for j in (i + 1)..condicionales.len() {
            let (a, b) = (&condicionales[i], &condicionales[j]);
            if b.indice_oracion.abs_diff(a.indice_oracion) > ventana {
                continue;
            }
            if a.cons.coincide_positiva(&b.ant) && !a.ant.mismo_nucleo(&b.cons) {
                esquemas.push(EsquemaLogico {
                    tipo: TipoEsquema::SilogismoHipotetico,
                    linea: b.linea,
                    inicio_byte: b.inicio_byte,
                    fin_byte: b.fin_byte,
                    detalle: format!(
                        "Cadena deductiva válida: «{}» → «{}» → «{}».",
                        a.ant.texto_corto, a.cons.texto_corto, b.cons.texto_corto
                    ),
                });
            }
        }
    }

    // 3. Silogismo disyuntivo: (P ∨ Q), ¬P ⊢ Q (o ¬Q ⊢ P).
    for d in &disyunciones {
        let cercanos: Vec<&Hecho> = hechos
            .iter()
            .filter(|h| h.indice_oracion.abs_diff(d.indice_oracion) <= ventana)
            .collect();
        let neg_izq = cercanos.iter().find(|h| h.prop.coincide_negada(&d.izq));
        let pos_der = cercanos.iter().find(|h| h.prop.coincide_positiva(&d.der));
        if let (Some(_), Some(hd)) = (neg_izq, pos_der) {
            esquemas.push(EsquemaLogico {
                tipo: TipoEsquema::SilogismoDisyuntivo,
                linea: hd.linea,
                inicio_byte: hd.inicio_byte,
                fin_byte: hd.fin_byte,
                detalle: format!(
                    "Inferencia válida: descartada «{}» de la disyunción, se deduce «{}».",
                    d.izq.texto_corto, d.der.texto_corto
                ),
            });
            continue;
        }
        let neg_der = cercanos.iter().find(|h| h.prop.coincide_negada(&d.der));
        let pos_izq = cercanos.iter().find(|h| h.prop.coincide_positiva(&d.izq));
        if let (Some(_), Some(hi)) = (neg_der, pos_izq) {
            esquemas.push(EsquemaLogico {
                tipo: TipoEsquema::SilogismoDisyuntivo,
                linea: hi.linea,
                inicio_byte: hi.inicio_byte,
                fin_byte: hi.fin_byte,
                detalle: format!(
                    "Inferencia válida: descartada «{}» de la disyunción, se deduce «{}».",
                    d.der.texto_corto, d.izq.texto_corto
                ),
            });
        }
    }

    // 4. Contradicciones directas (A y ¬A dentro del mismo bloque/párrafo cercano,
    // ignorando objeciones explícitas y hechos ya explicados por Modus Tollens).
    for i in 0..hechos.len() {
        for j in (i + 1)..hechos.len() {
            let (a, b) = (&hechos[i], &hechos[j]);
            if b.indice_oracion.abs_diff(a.indice_oracion) > 5 {
                continue;
            }
            if a.es_objecion || b.es_objecion {
                continue;
            }
            if a.prop.lemas.len() >= 2 && b.prop.lemas.len() >= 2 && a.prop.coincide_negada(&b.prop)
            {
                let sim = similitud_jaccard(&a.prop.lemas, &b.prop.lemas);
                if sim >= 0.70 {
                    esquemas.push(EsquemaLogico {
                        tipo: TipoEsquema::Contradiccion,
                        linea: b.linea,
                        inicio_byte: b.inicio_byte,
                        fin_byte: b.fin_byte,
                        detalle: format!(
                            "Posible contradicción con la línea {}: «{}» frente a su negación.",
                            a.linea, a.prop.texto_corto
                        ),
                    });
                    break;
                }
            }
        }
    }

    esquemas
}

/// Construye el resumen de Toulmin y calcula el puntaje de solidez argumentativa (`0..=100`).
pub fn calcular_toulmin_y_solidez(
    oraciones: &[OracionAnalizada],
    esquemas: &[EsquemaLogico],
    falacias_altas: usize,
    falacias_medias: usize,
) -> (ResumenToulmin, PuntajeSolidez) {
    let mut r = ResumenToulmin::default();
    for oa in oraciones {
        match oa.rol {
            RolArgumentativo::Tesis => r.tesis += 1,
            RolArgumentativo::Premisa => r.premisas += 1,
            RolArgumentativo::Evidencia => r.evidencias += 1,
            RolArgumentativo::Garantia => r.garantias += 1,
            RolArgumentativo::Objecion => r.objeciones += 1,
            RolArgumentativo::Matiz => r.matices += 1,
            RolArgumentativo::Conclusion => r.conclusiones += 1,
            RolArgumentativo::Afirmacion => r.afirmaciones += 1,
        }
    }

    if oraciones.is_empty() {
        return (
            r,
            PuntajeSolidez {
                total: 0,
                estructura: 0,
                evidencia: 0,
                balance: 0,
                limpieza: 0,
                etiqueta: "Sin texto argumentativo",
                sugerencias: vec!["Escribí una tesis y al menos una premisa o evidencia.".into()],
            },
        );
    }

    let mut sugerencias = Vec::new();

    // 1. Estructura (0..=30)
    let mut estructura: u8 = 0;
    if r.tesis > 0 || r.afirmaciones > 0 {
        estructura += 10;
    } else {
        sugerencias.push("Definí una tesis central clara.".into());
    }
    if r.premisas + r.garantias >= 2 {
        estructura += 12;
    } else if r.premisas + r.garantias == 1 || r.evidencias >= 1 {
        estructura += 7;
        sugerencias
            .push("Sumá una segunda premisa o garantía que conecte los datos con la tesis.".into());
    } else {
        sugerencias.push(
            "Agregá premisas explícitas («porque…», «dado que…») para sostener la tesis.".into(),
        );
    }
    if r.conclusiones > 0 {
        estructura += 8;
    } else if oraciones.len() >= 3 {
        sugerencias.push(
            "Cerrá con una conclusión explícita («por lo tanto…», «en consecuencia…»).".into(),
        );
    }

    // 2. Evidencia (0..=25)
    let evidencia: u8 = match r.evidencias {
        0 => {
            sugerencias
                .push("Incorporá datos, cifras, fuentes o ejemplos concretos («según…»).".into());
            4
        }
        1 => 16,
        _ => 25,
    };

    // 3. Balance crítico (0..=20)
    let balance: u8 = match (r.objeciones > 0, r.matices > 0) {
        (true, true) => 20,
        (true, false) => 15,
        (false, true) => 12,
        (false, false) => {
            sugerencias.push("Considerá anticipar una objeción o matizar el alcance («sin embargo…», «en general…»).".into());
            5
        }
    };

    // 4. Limpieza lógica (0..=25)
    let validos = esquemas.iter().filter(|e| e.tipo.es_valido()).count();
    let bonus = (validos.min(2) * 3) as i32;
    let penal = (falacias_altas * 7 + falacias_medias * 4) as i32;
    let limpieza = (22 + bonus - penal).clamp(0, 25) as u8;
    if falacias_altas > 0 {
        sugerencias
            .push("Revisá las falacias de confianza alta antes de cerrar el argumento.".into());
    }

    let total = (estructura + evidencia + balance + limpieza).min(100);
    let etiqueta = match total {
        80..=100 => "Argumentación sólida",
        60..=79 => "Buena base (mejorable)",
        40..=59 => "Argumentación frágil",
        _ => "Necesita sustento lógico",
    };

    (
        r,
        PuntajeSolidez {
            total,
            estructura,
            evidencia,
            balance,
            limpieza,
            etiqueta,
            sugerencias,
        },
    )
}
