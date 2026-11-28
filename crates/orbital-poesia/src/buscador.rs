//! Buscador de rimas 100 % offline (consonantes, asonantes y multisilábicas, 020a).
//!
//! Combina un léxico español poético y urbano embebido (para funcionar sin instalar nada),
//! palabras de la bóveda abierta y, si existen en el disco, lemas de diccionarios Hunspell
//! `es_*.dic` (leídos de forma perezosa una sola vez).

use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;
use std::sync::OnceLock;

use crate::rimas::clave_rima_palabra;
use crate::silabas::{analizar_verso, silabear_palabra};

/// Resultado del buscador de rimas para una consulta (palabra o frase corta).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ResultadosRima {
    pub consulta: String,
    pub patron_vocalico: String,
    pub terminacion_fonetica: String,
    pub consonantes: Vec<String>,
    pub asonantes: Vec<String>,
    pub multisilabicas: Vec<String>,
}

/// Léxico español variado embebido (poesía + rap + uso cotidiano, ~600 palabras clave de
/// múltiples terminaciones tónicas y patrones vocálicos).
const LEXICO_BASE: &str = "\
agua alma alba arma arte aura aura arena brisa calma cama llama rama trama fama dama \
amor dolor color calor valor honor sabor temblor rumor sudor clamor motor tambor rigor \
noche coche broche derroche reproche bosque toque choque bloque enfoque golpe molde borde \
viento siento cuento lento ciento intento momento cemento lamento aliento asiento acento \
cielo suelo vuelo duelo abuelo consuelo desvelo anhelo hielo pelo velo celo recelo modelo \
fuego juego luego ruego ciego riego griego pliego ego apego sosiego borrego \
luna cuna duna una fortuna laguna columna espuma pluma bruma suma ruma alguna ninguna \
sol gol rol farol alcohol crisol girasol caracol control español árbol mármol \
mar par dar bar azar altar cantar soñar volar mirar llorar pasar callar brillar temblar \
luz cruz voz dos nos tos dios adiós veloz feroz atroz arroz reloj \
vida herida salida caída medida perdida querida dormida encendida seguida partida guarida \
muerte suerte fuerte inerte verte inerte puente fuente frente mente gente diente siente \
corazón razón canción pasión ilusión visión misión versión tensión canción presión \
tiempo templo ejemplo silencio precio necio tercio verso universo inverso disperso \
calle valle falle detalle talle baile aire fraile nadie baile sangre hambre enjambre alambre \
barrio salario diario rosario escenario contrario calendario armario vestuario solitario \
camino destino divino vino pino fino sino molino vecino asesino peregrino remolino \
sombra alfombra escombro asombro hombro nombre hombre cobre sobre pobre doble roble noble \
lluvia rubia furia curia nube sube cubre descubre octubre lumbre cumbre costumbre lumbre \
estrella huella bella aquella centella botella doncella querella destella atropella \
sueño dueño empeño pequeño risueño diseño leño ceño despeño halagueño \
mano grano plano vano sano llano hermano verano humano lejano cercano temprano tirano \
ciudad verdad maldad bondad soledad claridad oscuridad eternidad realidad libertad edad \
paso caso vaso lazo brazo plazo trazo abrazo fracaso ocaso escaso repaso pedazo \
camisa brisa risa prisa ceniza hechiza desliza analiza realiza improvisa precisa \
espada mirada llegada jugada sagrada dorada callada nevada madrugada alborada \
palabras cabras abras labras macabras guitarra garra barra jarra amarra desgarra \
rima cima lima prima estima encima tarima esgrima lágrima ánima última íntima \
flujo lujo brujo dibujo empuje cruje ruge empuja aguja burbuja \
ritmo abismo sismo mismo bautismo lirismo realismo optimismo cinismo organismo \
verso esfuerzo almuerzo refuerzo comienzo tropiezo bostezo desprecio aprecio \
frente presente ausente paciente valiente corriente ardiente creciente pendiente inocente \
silencio incendio convenio ingenio milenio sueño empeño veneno terreno sereno trueno bueno \
puerta muerta despierta cierta abierta cubierta desierta oferta alerta experta \
tierra sierra guerra perra cierra encierra destierra aterra \
piedra hiedra quiebra cebra fiebre liebre siempre diciembre noviembre septiembre \
oro loro coro tesoro sonoro decoro devoro imploro adoro exploro meteoro \
plata lata mata nata gata pata bata trata grata pirata fogata serenata \
hierro perro cerro encierro destierro entierro cencerro \
sangre manglar lugar hogar pulgar vulgar altar radar collar palmar azar \
cuerpo puerto huerto muerto tuerto concierto desierto despierto acierto incierto \
ojos rojos flojos despojos antojos enojos cerrojos rastrojos \
boca roca loca toca foca poca broca evoca provoca invoca equivoca \
piel miel fiel hiel riel nivel papel cartel pincel laurel clavel cuartel \
gris país raíz maíz feliz desliz nariz tapiz matiz cicatriz aprendiz \
azul baúl gandul raúl abedul tul sur tambor vapor clamor \
mundo profundo segundo fecundo vagabundo rotundo iracundo oriundo \
música única rústica lúdica pública república súplica cúpula brújula fórmula \
pájaro cálido pálido rápido látigo mágico trágico clásico plástico tráfico \
árbol mármol fósforo pólvora bóveda órbita lógica crónica tónica música \
sílaba lágrima máquina página ráfaga lámpara cámara máscara cáscara \
latido perdido sentido olvido sonido rugido suspiro respiro retiro deliro \
historia memoria victoria euforia escoria gloria noria trayectoria \
camina ilumina termina domina camina vecina rutina neblina espina ruina esquina \
escritura locura ternura cintura pintura aventura amargura dulzura postura fractura \
destino molino felino cristalino argentino clandestino matutino repentino \
verano temprano lejano profano cotidiano soberano veterano artesano \
tormenta violenta despierta contenta inventa intenta alimenta comenta argumenta \
infinito bendito maldito escrito grito rito mito delito palito poquito \
estrecho despecho provecho derecho hecho pecho techo trecho lecho acecho \
espejo reflejo consejo lejos viejo pellejo cortejo cangrejo parejo \
latir sentir vivir morir partir abrir cubrir seguir fingir rugir surgir \
andar mirar soñar cantar volar luchar crear pensar rimar brillar girar \
correr vencer volver romper arder crecer nacer saber tener poder querer \
salir venir dormir reír fluir construir destruir intuir incluir concluir \
latente potente urgente prudente inocente diferente indiferente transparente \
cristal metal señal final real ideal total fatal brutal vital mortal \
estación canción emoción devoción noción moción porción traición bendición \
libertad claridad eternidad oscuridad tempestad soledad humanidad comunidad \
despertar respirar caminar recordar olvidar suspirar conspirar inspirar \
relámpago cántaro páramo bárbaro sábado pálido cálido sólido válido \
misterio imperio criterio hemisferio cementerio cautiverio refrigerio \
cadencia paciencia conciencia ausencia presencia esencia violencia clemencia \
horizonte monte puente frente fuente diente siente miente \
universo reverso perverso disperso inmerso converso \
melodía poesía armonía fantasía alegría lejanía cercanía valentía rebeldía \
frenesí carmesí colibrí jabalí maniquí bisturí porvenir devenir \
rap trap beat flow boom clave nave grave suave llave sabe cabe \
micro ciclo ritmo pico chico rico único cínico clínico lírico típico \
base frase clase pase enlace envase desenlace compás detrás jamás quizás \
verso terso esfuerzo refuerzo pulso impulso convulso insulso \
barra garra amarra desgarra guitarra pizarra chicharra cigarra \
escena arena vena pena llena buena suena truena cadena condena \
tinta pinta cinta quinta finta instinta distinta extinta \
pluma bruma espuma suma consuma asuma presuma abruma \
hoja roja moja floja afloja antoja arroja despoja paradoja \
sello bello cuello destello camello cabello atropello plebeyo \
grito mito rito escrito maldito bendito infinito circuito \
calor sudor tambor clamor temblor fulgor rencor traidor gladiador \
mente gente puente fuente frente ausente presente corriente valiente \
norte corte porte suerte muerte fuerte inerte desierte \
sur luz cruz bruz azul baúl aún común según betún atún \
este oeste celeste agreste silvestre cipreste terrestre \
cero fiero cuero suero acero sendero primero sincero guerrero viajero \
dinero primero febrero enero tablero sombrero tintero lucero velero \
";

static LEXICO_HUNSPELL: OnceLock<Vec<String>> = OnceLock::new();

/// Lee una sola vez lemas limpios desde los diccionarios Hunspell de español instalados (si hay).
fn palabras_hunspell_es() -> &'static [String] {
    LEXICO_HUNSPELL.get_or_init(|| {
        let mut rutas = Vec::new();
        if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME")
            && !xdg.is_empty()
        {
            rutas.push(PathBuf::from(xdg).join("orbital/diccionarios"));
        } else if let Some(home) = std::env::var_os("HOME") {
            rutas.push(PathBuf::from(&home).join(".config/orbital/diccionarios"));
            rutas.push(PathBuf::from(&home).join(".local/share/hunspell"));
        }
        rutas.push(PathBuf::from("/usr/share/hunspell"));
        rutas.push(PathBuf::from("/usr/share/myspell/dicts"));
        rutas.push(PathBuf::from("/usr/share/myspell"));

        let mut dic_encontrado = None;
        'buscar: for dir in rutas {
            let Ok(rd) = fs::read_dir(&dir) else {
                continue;
            };
            let mut candidatas: Vec<PathBuf> = rd
                .filter_map(Result::ok)
                .map(|e| e.path())
                .filter(|p| {
                    p.extension().is_some_and(|e| e.eq_ignore_ascii_case("dic"))
                        && p.file_stem().and_then(|s| s.to_str()).is_some_and(|s| {
                            let lo = s.to_ascii_lowercase();
                            lo == "es" || lo.starts_with("es_") || lo.starts_with("es-")
                        })
                })
                .collect();
            candidatas.sort();
            if let Some(p) = candidatas.into_iter().next() {
                dic_encontrado = Some(p);
                break 'buscar;
            }
        }
        let Some(dic_path) = dic_encontrado else {
            return Vec::new();
        };
        let Ok(bytes) = fs::read(&dic_path) else {
            return Vec::new();
        };
        let texto = match String::from_utf8(bytes) {
            Ok(s) => s,
            Err(e) => e.into_bytes().into_iter().map(char::from).collect(),
        };
        let mut out = Vec::new();
        let mut vistas = HashSet::new();
        for linea in texto.lines().skip(1) {
            let lema = linea.split('/').next().unwrap_or("").trim();
            if lema.len() >= 2
                && lema.len() <= 24
                && lema.chars().all(char::is_alphabetic)
                && !lema.chars().next().is_some_and(char::is_uppercase)
                && vistas.insert(lema.to_owned())
            {
                out.push(lema.to_owned());
                if out.len() >= 25_000 {
                    break;
                }
            }
        }
        out
    })
}

/// Busca rimas consonantes, asonantes y multisilábicas sin conexión para una palabra o frase corta.
pub fn buscar_rimas(
    consulta: &str,
    extras_boveda: &[String],
    seseo_yeismo: bool,
    max_por_categoria: usize,
) -> ResultadosRima {
    let limpia = consulta.trim();
    if limpia.is_empty() {
        return ResultadosRima::default();
    }

    let metrica_q = analizar_verso(limpia);
    let Some(ultima_q) = metrica_q.palabras.last() else {
        return ResultadosRima::default();
    };
    let clave_q = clave_rima_palabra(ultima_q, seseo_yeismo);
    let patron_q: String = metrica_q
        .silabas
        .iter()
        .map(|s| s.nucleo.to_string())
        .collect::<Vec<_>>()
        .join("-");
    let q_lower = limpia.to_lowercase();
    let ultima_lower = ultima_q.texto.to_lowercase();
    let num_sil_q = metrica_q.silabas.len();

    let mut candidatas: Vec<&str> = Vec::with_capacity(2048);
    let mut vistas: HashSet<String> = HashSet::new();
    for w in LEXICO_BASE.split_whitespace() {
        let lo = w.to_lowercase();
        if lo != q_lower && lo != ultima_lower && vistas.insert(lo) {
            candidatas.push(w);
        }
    }
    for w in extras_boveda {
        let trimmed = w.trim();
        if trimmed.len() >= 2
            && trimmed.chars().all(char::is_alphabetic)
            && !trimmed.eq_ignore_ascii_case(&q_lower)
            && !trimmed.eq_ignore_ascii_case(&ultima_lower)
            && vistas.insert(trimmed.to_lowercase())
        {
            candidatas.push(trimmed);
        }
    }
    for w in palabras_hunspell_es() {
        if w != &q_lower && w != &ultima_lower && vistas.insert(w.clone()) {
            candidatas.push(w.as_str());
        }
    }

    let mut consonantes = Vec::new();
    let mut asonantes = Vec::new();
    let mut multisilabicas = Vec::new();

    // Si la consulta tiene ≥2 sílabas, buscar palabras con el mismo patrón vocálico final
    // (o pares de palabras del léxico base si la consulta es una frase multisilábica!).
    let buscar_multi = num_sil_q >= 2;
    let sufix_patron_2 = if metrica_q.silabas.len() >= 2 {
        let s = &metrica_q.silabas[metrica_q.silabas.len() - 2..];
        format!("{}-{}", s[0].nucleo, s[1].nucleo)
    } else {
        String::new()
    };

    for cand in &candidatas {
        let sil = silabear_palabra(cand, 0, 0);
        let clave = clave_rima_palabra(&sil, seseo_yeismo);

        if clave.consonante == clave_q.consonante && consonantes.len() < max_por_categoria {
            consonantes.push((*cand).to_owned());
        } else if clave.asonante == clave_q.asonante && asonantes.len() < max_por_categoria {
            asonantes.push((*cand).to_owned());
        }

        if buscar_multi
            && multisilabicas.len() < max_por_categoria
            && sil.silabas.len() >= num_sil_q
        {
            let pat_cand: String = sil.silabas[sil.silabas.len() - num_sil_q..]
                .iter()
                .map(|s| s.nucleo.to_string())
                .collect::<Vec<_>>()
                .join("-");
            if pat_cand == patron_q
                && !consonantes.iter().any(|x| x == cand)
                && !multisilabicas.iter().any(|x| x == cand)
            {
                multisilabicas.push((*cand).to_owned());
            }
        }
    }

    // Para consultas de 3–4 sílabas (p. ej. «fuego lento»), armar también pares multisilábicos
    // combinando palabras del léxico base que encajen exactamente con el patrón vocálico.
    if (3..=5).contains(&num_sil_q) && multisilabicas.len() < max_por_categoria {
        let nucs_q: Vec<char> = metrica_q.silabas.iter().map(|s| s.nucleo).collect();
        let split = nucs_q.len() / 2;
        let pref_nucs = &nucs_q[..split];
        let suf_nucs = &nucs_q[split..];
        let mut izq = Vec::new();
        let mut der = Vec::new();
        for w in LEXICO_BASE.split_whitespace() {
            let sil = silabear_palabra(w, 0, 0);
            let wn: Vec<char> = sil.silabas.iter().map(|s| s.nucleo).collect();
            if wn == pref_nucs && izq.len() < 12 && !q_lower.contains(&w.to_lowercase()) {
                izq.push(w);
            }
            if wn == suf_nucs && der.len() < 12 && !q_lower.contains(&w.to_lowercase()) {
                der.push(w);
            }
        }
        'pares: for a in &izq {
            for b in &der {
                if a == b {
                    continue;
                }
                let combo = format!("{a} {b}");
                if !multisilabicas.contains(&combo) {
                    multisilabicas.push(combo);
                    if multisilabicas.len() >= max_por_categoria {
                        break 'pares;
                    }
                }
            }
        }
    } else if buscar_multi
        && multisilabicas.is_empty()
        && !sufix_patron_2.is_empty()
        && !asonantes.is_empty()
    {
        for a in asonantes.iter().take(max_por_categoria) {
            multisilabicas.push(a.clone());
        }
    }

    ResultadosRima {
        consulta: limpia.to_owned(),
        patron_vocalico: patron_q,
        terminacion_fonetica: clave_q.consonante,
        consonantes,
        asonantes,
        multisilabicas,
    }
}
