//! Arrastre y menú rápido de bloques estilo Notion en Código (073).
//!
//! - Un `GutterRendererText` liviano en posición `0` (entre números de línea `-30` y flechitas de
//!   plegado `10`) dibuja la manija (`⠿`, `●`, `☰` o `■`) sin agregar widgets por línea.
//! - Arrastrar desde la manija mueve el bloque completo (párrafo, encabezado, ítem de lista con
//!   sus subítems, cita, callout, tabla, código o `$$`) o la selección multilínea actual, con una
//!   línea indicadora brillante dibujada en `capa_cursor`.
//! - Mover horizontalmente durante el arrastre ajusta la sangría de listas y citas.
//! - Clic derecho (o clic sin arrastrar) en la manija abre el menú de bloque para convertir tipo,
//!   subir, bajar, duplicar o eliminar (todo reversible con `Ctrl+Z`).

use std::cell::{Cell, RefCell};
use std::ops::RangeInclusive;
use std::rc::Rc;
use std::sync::atomic::{AtomicU8, Ordering};

use gtk::prelude::*;
use sourceview5::prelude::*;

use super::{Editor, posicion};

/// Posición de la manija en el canal izquierdo (entre números `-30` y plegado `10`).
const POSICION: i32 = 0;
/// Ancho fijo del canal de manijas (evita recalcular el ancho del canal al dibujar).
pub const ANCHO_MANIJA: i32 = 18;
/// Píxeles horizontales por nivel de sangría durante el arrastre.
const PX_POR_NIVEL: f64 = 28.0;

static VISIBILIDAD: AtomicU8 = AtomicU8::new(0);
static ESTILO: AtomicU8 = AtomicU8::new(0);

/// Cuándo se muestra la manija en el margen izquierdo.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum VisibilidadManija {
    #[default]
    AlPasar = 0,
    Siempre = 1,
    Oculta = 2,
}

impl VisibilidadManija {
    pub fn clave(self) -> &'static str {
        match self {
            Self::AlPasar => "hover",
            Self::Siempre => "siempre",
            Self::Oculta => "oculta",
        }
    }
    pub fn desde_clave(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "siempre" | "always" => Self::Siempre,
            "oculta" | "hidden" => Self::Oculta,
            _ => Self::AlPasar,
        }
    }
    pub fn desde_indice(i: u32) -> Self {
        match i {
            1 => Self::Siempre,
            2 => Self::Oculta,
            _ => Self::AlPasar,
        }
    }
    pub fn indice(self) -> u32 {
        self as u32
    }
}

/// Forma visual de la manija en el margen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EstiloManija {
    #[default]
    Puntos = 0,
    Punto = 1,
    Lineas = 2,
    Cuadrado = 3,
}

impl EstiloManija {
    pub fn glifo(self) -> &'static str {
        match self {
            Self::Puntos => "⠿",
            Self::Punto => "●",
            Self::Lineas => "☰",
            Self::Cuadrado => "■",
        }
    }
    pub fn clave(self) -> &'static str {
        match self {
            Self::Puntos => "puntos",
            Self::Punto => "punto",
            Self::Lineas => "lineas",
            Self::Cuadrado => "cuadrado",
        }
    }
    pub fn desde_clave(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "punto" | "dot" => Self::Punto,
            "lineas" | "grip-lines" => Self::Lineas,
            "cuadrado" | "square" => Self::Cuadrado,
            _ => Self::Puntos,
        }
    }
    pub fn desde_indice(i: u32) -> Self {
        match i {
            1 => Self::Punto,
            2 => Self::Lineas,
            3 => Self::Cuadrado,
            _ => Self::Puntos,
        }
    }
    pub fn indice(self) -> u32 {
        self as u32
    }
}

pub fn visibilidad() -> VisibilidadManija {
    VisibilidadManija::desde_indice(u32::from(VISIBILIDAD.load(Ordering::Relaxed)))
}

pub fn set_visibilidad(v: VisibilidadManija) {
    VISIBILIDAD.store(v as u8, Ordering::Relaxed);
}

pub fn estilo() -> EstiloManija {
    EstiloManija::desde_indice(u32::from(ESTILO.load(Ordering::Relaxed)))
}

pub fn set_estilo(e: EstiloManija) {
    ESTILO.store(e as u8, Ordering::Relaxed);
}

/// Tipo de bloque Markdown detectado.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TipoBloque {
    Encabezado,
    Lista,
    Tarea,
    Cita,
    Codigo,
    Matematica,
    Tabla,
    Regla,
    Parrafo,
}

/// Rango inclusivo de líneas (desde 0) que forman un bloque arrastrable.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RangoBloque {
    pub inicio: usize,
    pub fin: usize,
    pub tipo: TipoBloque,
    pub indent: usize,
}

/// Destino de conversión desde el menú rápido de bloque.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConversionBloque {
    Parrafo,
    H1,
    H2,
    H3,
    Lista,
    Numerada,
    Tarea,
    Cita,
    Callout,
    Codigo,
}

/// Calcula el fin del frontmatter YAML (índice de línea inclusivo), si el texto empieza con `---`.
fn fin_frontmatter_linea(lineas: &[&str]) -> Option<usize> {
    if lineas.first().map(|l| l.trim()) != Some("---") {
        return None;
    }
    for (idx, l) in lineas.iter().enumerate().skip(1) {
        let t = l.trim();
        if t == "---" || t == "..." {
            return Some(idx);
        }
    }
    None
}

fn es_item_lista(linea: &str) -> Option<(usize, bool)> {
    let trim = linea.trim_start();
    let indent = linea.len() - trim.len();
    if trim.starts_with("- [ ] ") || trim.starts_with("- [x] ") || trim.starts_with("- [X] ") {
        return Some((indent, true));
    }
    if trim.starts_with("- ") || trim.starts_with("* ") || trim.starts_with("+ ") {
        return Some((indent, false));
    }
    let dig = trim.bytes().take_while(|b| b.is_ascii_digit()).count();
    if dig > 0
        && dig < trim.len()
        && matches!(trim.as_bytes()[dig], b'.' | b')')
        && trim[dig + 1..].starts_with(' ')
    {
        return Some((indent, false));
    }
    None
}

fn es_cerca_codigo(linea: &str) -> Option<(u8, usize)> {
    let t = linea.trim_start();
    let b = *t.as_bytes().first()?;
    if b != b'`' && b != b'~' {
        return None;
    }
    let n = t.bytes().take_while(|&c| c == b).count();
    (n >= 3).then_some((b, n))
}

fn es_fila_tabla(linea: &str) -> bool {
    let t = linea.trim();
    t.starts_with('|') && t.len() > 1 && t.contains('|')
}

fn es_regla(linea: &str) -> bool {
    let t = linea.trim();
    if t.len() < 3 {
        return false;
    }
    let sin_esp: String = t.chars().filter(|c| !c.is_whitespace()).collect();
    sin_esp.len() >= 3
        && (sin_esp.chars().all(|c| c == '-')
            || sin_esp.chars().all(|c| c == '*')
            || sin_esp.chars().all(|c| c == '_'))
}

/// Detecta el bloque Markdown que contiene `linea` (índice desde 0). Devuelve `None` si la línea
/// está vacía o dentro del frontmatter YAML.
pub fn bloque_en_linea(lineas: &[&str], linea: usize) -> Option<RangoBloque> {
    if linea >= lineas.len() {
        return None;
    }
    if let Some(fm_fin) = fin_frontmatter_linea(lineas)
        && linea <= fm_fin
    {
        return None;
    }

    // 1. Verificar si `linea` cae dentro de un bloque cercado de código o `$$` escaneando desde arriba.
    let inicio_escaneo = fin_frontmatter_linea(lineas).map_or(0, |f| f + 1);
    let mut i = inicio_escaneo;
    while i < lineas.len() {
        if let Some((ch, n)) = es_cerca_codigo(lineas[i]) {
            let start = i;
            i += 1;
            while i < lineas.len() {
                let t = lineas[i].trim();
                let count = t.bytes().take_while(|&b| b == ch).count();
                if count >= n && t[count..].trim().is_empty() {
                    break;
                }
                i += 1;
            }
            let end = i.min(lineas.len() - 1);
            if linea >= start && linea <= end {
                return Some(RangoBloque {
                    inicio: start,
                    fin: end,
                    tipo: TipoBloque::Codigo,
                    indent: 0,
                });
            }
            i = end + 1;
            continue;
        }
        if lineas[i].trim() == "$$" {
            let start = i;
            i += 1;
            while i < lineas.len() && lineas[i].trim() != "$$" {
                i += 1;
            }
            let end = i.min(lineas.len() - 1);
            if linea >= start && linea <= end {
                return Some(RangoBloque {
                    inicio: start,
                    fin: end,
                    tipo: TipoBloque::Matematica,
                    indent: 0,
                });
            }
            i = end + 1;
            continue;
        }
        i += 1;
    }

    let l = lineas[linea];
    let trim = l.trim();
    if trim.is_empty() {
        return None;
    }
    if trim.starts_with('#') {
        let h = trim.bytes().take_while(|&b| b == b'#').count();
        if (1..=6).contains(&h) && trim[h..].starts_with(' ') {
            return Some(RangoBloque {
                inicio: linea,
                fin: linea,
                tipo: TipoBloque::Encabezado,
                indent: 0,
            });
        }
    }
    if es_regla(l) {
        return Some(RangoBloque {
            inicio: linea,
            fin: linea,
            tipo: TipoBloque::Regla,
            indent: 0,
        });
    }
    // Lista / tarea: incluye sus subítems indentados.
    if let Some((indent, es_tarea)) = es_item_lista(l) {
        let mut fin = linea;
        let mut n = linea + 1;
        while n < lineas.len() {
            let t = lineas[n];
            if t.trim().is_empty() {
                break;
            }
            if let Some((sub_ind, _)) = es_item_lista(t) {
                if sub_ind > indent {
                    fin = n;
                    n += 1;
                    continue;
                }
                break;
            }
            let ind = t.len() - t.trim_start().len();
            if ind > indent {
                fin = n;
                n += 1;
            } else {
                break;
            }
        }
        return Some(RangoBloque {
            inicio: linea,
            fin,
            tipo: if es_tarea {
                TipoBloque::Tarea
            } else {
                TipoBloque::Lista
            },
            indent,
        });
    }
    // Cita / callout: bloque contiguo de líneas `>`.
    if trim.starts_with('>') {
        let mut inicio = linea;
        while inicio > inicio_escaneo && lineas[inicio - 1].trim_start().starts_with('>') {
            inicio -= 1;
        }
        let mut fin = linea;
        while fin + 1 < lineas.len() && lineas[fin + 1].trim_start().starts_with('>') {
            fin += 1;
        }
        return Some(RangoBloque {
            inicio,
            fin,
            tipo: TipoBloque::Cita,
            indent: 0,
        });
    }
    // Tabla Markdown contigua.
    if es_fila_tabla(l) {
        let mut inicio = linea;
        while inicio > inicio_escaneo && es_fila_tabla(lineas[inicio - 1]) {
            inicio -= 1;
        }
        let mut fin = linea;
        while fin + 1 < lineas.len() && es_fila_tabla(lineas[fin + 1]) {
            fin += 1;
        }
        return Some(RangoBloque {
            inicio,
            fin,
            tipo: TipoBloque::Tabla,
            indent: 0,
        });
    }

    // Párrafo contiguo hasta línea vacía u otro tipo de bloque.
    let es_linea_parrafo = |s: &str| {
        let tr = s.trim();
        !tr.is_empty()
            && !tr.starts_with('#')
            && !tr.starts_with('>')
            && es_item_lista(s).is_none()
            && es_cerca_codigo(s).is_none()
            && tr != "$$"
            && !es_fila_tabla(s)
            && !es_regla(s)
    };
    let mut inicio = linea;
    while inicio > inicio_escaneo && es_linea_parrafo(lineas[inicio - 1]) {
        inicio -= 1;
    }
    let mut fin = linea;
    while fin + 1 < lineas.len() && es_linea_parrafo(lineas[fin + 1]) {
        fin += 1;
    }
    Some(RangoBloque {
        inicio,
        fin,
        tipo: TipoBloque::Parrafo,
        indent: 0,
    })
}

/// Mueve las líneas `origen` (`inicio..=fin`, 0-based) a la posición `destino` (índice de línea
/// antes de la cual se insertarán en el documento original), aplicando opcionalmente un cambio de
/// sangría `delta_niveles` (2 espacios por nivel en listas, o niveles `>` en citas).
pub fn mover_bloque(
    texto: &str,
    origen: RangeInclusive<usize>,
    destino: usize,
    delta_niveles: isize,
) -> Option<String> {
    let tiene_salto_final = texto.ends_with('\n');
    let mut lineas: Vec<String> = texto.lines().map(str::to_owned).collect();
    if lineas.is_empty() {
        return None;
    }
    let ini = *origen.start();
    let fin = (*origen.end()).min(lineas.len() - 1);
    if ini > fin {
        return None;
    }
    // No permitir mover dentro del frontmatter YAML.
    let refs: Vec<&str> = lineas.iter().map(String::as_str).collect();
    let min_dest = fin_frontmatter_linea(&refs).map_or(0, |f| f + 1);
    let dest = destino.clamp(min_dest, lineas.len());

    // Si cae exactamente sobre su mismo rango y sin cambio de sangría, no hay cambio.
    if dest >= ini && dest <= fin + 1 && delta_niveles == 0 {
        return None;
    }

    let mut bloque: Vec<String> = lineas.drain(ini..=fin).collect();
    if delta_niveles != 0 {
        ajustar_sangria(&mut bloque, delta_niveles);
    }
    let insertar_en = if dest > fin {
        dest - (fin - ini + 1)
    } else {
        dest
    }
    .min(lineas.len());

    for (k, l) in bloque.into_iter().enumerate() {
        lineas.insert(insertar_en + k, l);
    }

    let mut out = lineas.join("\n");
    if tiene_salto_final {
        out.push('\n');
    }
    Some(out)
}

fn ajustar_sangria(bloque: &mut [String], delta_niveles: isize) {
    let es_cita = bloque
        .first()
        .is_some_and(|l| l.trim_start().starts_with('>'));
    if es_cita {
        for l in bloque.iter_mut() {
            if delta_niveles > 0 {
                for _ in 0..delta_niveles {
                    l.insert_str(0, "> ");
                }
            } else {
                for _ in 0..(-delta_niveles) {
                    if let Some(r) = l.strip_prefix("> ") {
                        *l = r.to_owned();
                    } else if let Some(r) = l.strip_prefix('>') {
                        *l = r.to_owned();
                    }
                }
            }
        }
        return;
    }
    let espacios = (delta_niveles.unsigned_abs()) * 2;
    for l in bloque.iter_mut() {
        if l.trim().is_empty() {
            continue;
        }
        if delta_niveles > 0 {
            let mut pref = " ".repeat(espacios);
            pref.push_str(l);
            *l = pref;
        } else {
            let quitar = l.bytes().take(espacios).take_while(|&b| b == b' ').count();
            l.drain(..quitar);
        }
    }
}

/// Quita el prefijo estructural de una línea para convertirla a otro tipo de bloque.
fn limpiar_prefijo_bloque(linea: &str) -> &str {
    let t = linea.trim_start();
    if let Some(r) = t
        .strip_prefix("- [ ] ")
        .or_else(|| t.strip_prefix("- [x] "))
        .or_else(|| t.strip_prefix("- [X] "))
        .or_else(|| t.strip_prefix("- "))
        .or_else(|| t.strip_prefix("* "))
        .or_else(|| t.strip_prefix("+ "))
        .or_else(|| t.strip_prefix("> "))
        .or_else(|| t.strip_prefix('>'))
    {
        return r.trim_start();
    }
    if t.starts_with('#') {
        let h = t.bytes().take_while(|&b| b == b'#').count();
        if (1..=6).contains(&h) && t[h..].starts_with(' ') {
            return t[h + 1..].trim_start();
        }
    }
    let dig = t.bytes().take_while(|b| b.is_ascii_digit()).count();
    if dig > 0
        && dig < t.len()
        && matches!(t.as_bytes()[dig], b'.' | b')')
        && t[dig + 1..].starts_with(' ')
    {
        return t[dig + 2..].trim_start();
    }
    t
}

/// Convierte el bloque en `rango` a `destino`.
pub fn convertir_bloque(
    texto: &str,
    rango: RangeInclusive<usize>,
    destino: ConversionBloque,
) -> String {
    let tiene_salto_final = texto.ends_with('\n');
    let mut lineas: Vec<String> = texto.lines().map(str::to_owned).collect();
    if lineas.is_empty() {
        return texto.to_owned();
    }
    let ini = *rango.start();
    let fin = (*rango.end()).min(lineas.len() - 1);
    if ini > fin {
        return texto.to_owned();
    }

    let orig: Vec<String> = lineas.drain(ini..=fin).collect();
    let limpias: Vec<String> = orig
        .iter()
        .filter(|l| !l.trim().starts_with("```"))
        .map(|l| limpiar_prefijo_bloque(l).to_owned())
        .collect();

    let nuevas: Vec<String> = match destino {
        ConversionBloque::Parrafo => limpias,
        ConversionBloque::H1 => limpias
            .into_iter()
            .enumerate()
            .map(|(i, l)| if i == 0 { format!("# {l}") } else { l })
            .collect(),
        ConversionBloque::H2 => limpias
            .into_iter()
            .enumerate()
            .map(|(i, l)| if i == 0 { format!("## {l}") } else { l })
            .collect(),
        ConversionBloque::H3 => limpias
            .into_iter()
            .enumerate()
            .map(|(i, l)| if i == 0 { format!("### {l}") } else { l })
            .collect(),
        ConversionBloque::Lista => limpias.into_iter().map(|l| format!("- {l}")).collect(),
        ConversionBloque::Numerada => limpias
            .into_iter()
            .enumerate()
            .map(|(i, l)| format!("{}. {l}", i + 1))
            .collect(),
        ConversionBloque::Tarea => limpias.into_iter().map(|l| format!("- [ ] {l}")).collect(),
        ConversionBloque::Cita => limpias.into_iter().map(|l| format!("> {l}")).collect(),
        ConversionBloque::Callout => {
            let mut v = vec!["> [!note]".to_owned()];
            v.extend(limpias.into_iter().map(|l| format!("> {l}")));
            v
        }
        ConversionBloque::Codigo => {
            let mut v = vec!["```".to_owned()];
            v.extend(limpias);
            v.push("```".to_owned());
            v
        }
    };

    for (k, l) in nuevas.into_iter().enumerate() {
        lineas.insert(ini + k, l);
    }
    let mut out = lineas.join("\n");
    if tiene_salto_final {
        out.push('\n');
    }
    out
}

/// Duplica el bloque `rango` justo debajo de sí mismo.
pub fn duplicar_bloque(texto: &str, rango: RangeInclusive<usize>) -> String {
    let tiene_salto_final = texto.ends_with('\n');
    let mut lineas: Vec<String> = texto.lines().map(str::to_owned).collect();
    if lineas.is_empty() {
        return texto.to_owned();
    }
    let ini = *rango.start();
    let fin = (*rango.end()).min(lineas.len() - 1);
    if ini > fin {
        return texto.to_owned();
    }
    let copia: Vec<String> = lineas[ini..=fin].to_vec();
    let mut pos = fin + 1;
    lineas.insert(pos, String::new());
    pos += 1;
    for l in copia {
        lineas.insert(pos, l);
        pos += 1;
    }
    let mut out = lineas.join("\n");
    if tiene_salto_final {
        out.push('\n');
    }
    out
}

/// Elimina el bloque `rango` (y una línea vacía adyacente sobrante si queda doble espacio).
pub fn eliminar_bloque(texto: &str, rango: RangeInclusive<usize>) -> String {
    let tiene_salto_final = texto.ends_with('\n');
    let mut lineas: Vec<String> = texto.lines().map(str::to_owned).collect();
    if lineas.is_empty() {
        return texto.to_owned();
    }
    let ini = *rango.start();
    let fin = (*rango.end()).min(lineas.len() - 1);
    if ini > fin {
        return texto.to_owned();
    }
    lineas.drain(ini..=fin);
    if ini < lineas.len()
        && lineas[ini].trim().is_empty()
        && (ini == 0 || lineas[ini - 1].trim().is_empty())
    {
        lineas.remove(ini);
    }
    let mut out = lineas.join("\n");
    if tiene_salto_final && !out.is_empty() {
        out.push('\n');
    }
    out
}

/// Sube o baja el bloque un paso (saltando sobre el bloque vecino anterior o siguiente).
pub fn mover_bloque_paso(
    texto: &str,
    rango: RangeInclusive<usize>,
    arriba: bool,
) -> Option<String> {
    let lineas: Vec<&str> = texto.lines().collect();
    let ini = *rango.start();
    let fin = (*rango.end()).min(lineas.len().saturating_sub(1));
    if arriba {
        let mut cursor = ini.checked_sub(1)?;
        while cursor > 0 && lineas[cursor].trim().is_empty() {
            cursor -= 1;
        }
        let vecino = bloque_en_linea(&lineas, cursor)?;
        mover_bloque(texto, ini..=fin, vecino.inicio, 0)
    } else {
        let mut cursor = fin + 1;
        while cursor < lineas.len() && lineas[cursor].trim().is_empty() {
            cursor += 1;
        }
        if cursor >= lineas.len() {
            return None;
        }
        let vecino = bloque_en_linea(&lineas, cursor)?;
        mover_bloque(texto, ini..=fin, vecino.fin + 1, 0)
    }
}

// ---------------------------------------------------------------------------
// Interfaz GTK4: GutterRendererText + Overlay indicador + Gestos + Menú
// ---------------------------------------------------------------------------

/// Estado visual de un arrastre en curso para dibujar la línea indicadora en `capa_cursor`.
#[derive(Clone, Debug, Default)]
struct EstadoArrastre {
    activo: bool,
    origen_ini: usize,
    origen_fin: usize,
    destino_linea: usize,
    delta_niveles: isize,
    y_indicador: f64,
    x_inicio_linea: f64,
}

/// Renderer del margen para las manijas de bloque (aún sin insertar en el canal).
pub(super) fn nuevo_renderer() -> sourceview5::GutterRendererText {
    let r = sourceview5::GutterRendererText::new();
    r.set_xalign(0.5);
    r.set_xpad(1);
    r.set_alignment_mode(sourceview5::GutterRendererAlignmentMode::First);
    r.set_size_request(ANCHO_MANIJA, -1);
    r.set_opacity(0.6);
    r
}

/// Capa transparente encima del editor que dibuja la línea brillante de destino al arrastrar.
pub(super) fn nuevo_indicador() -> gtk::DrawingArea {
    let d = gtk::DrawingArea::new();
    d.set_can_target(false);
    d.set_hexpand(true);
    d.set_vexpand(true);
    d
}

impl Editor {
    pub(super) fn setup_arrastrar(&self) {
        let i = &self.0;
        let renderer = &i.manijas;
        let indicador = &i.indicador_arrastre;
        sourceview5::prelude::ViewExt::gutter(&i.view, gtk::TextWindowType::Left)
            .insert(renderer, POSICION);

        let hover_linea: Rc<Cell<Option<u32>>> = Rc::new(Cell::new(None));
        let drag_state: Rc<RefCell<EstadoArrastre>> =
            Rc::new(RefCell::new(EstadoArrastre::default()));

        // Dibujo de la línea indicadora brillante en `capa_cursor`.
        {
            let st = drag_state.clone();
            indicador.set_draw_func(move |_, cr, width, _height| {
                let s = st.borrow();
                if !s.activo {
                    return;
                }
                let x0 = (s.x_inicio_linea + (s.delta_niveles as f64 * 16.0))
                    .clamp(16.0, (width as f64 - 40.0).max(16.0));
                let x1 = (width as f64 - 24.0).max(x0 + 20.0);
                let y = s.y_indicador;
                let acc = crate::style::ACCENT_TEXT;
                let r = f64::from(acc.0) / 255.0;
                let g = f64::from(acc.1) / 255.0;
                let b = f64::from(acc.2) / 255.0;
                cr.set_source_rgba(r, g, b, 0.92);
                cr.set_line_width(2.5);
                cr.move_to(x0, y);
                cr.line_to(x1, y);
                let _ = cr.stroke();
                // Bolita de ancla a la izquierda de la línea.
                cr.arc(x0, y, 4.0, 0.0, std::f64::consts::TAU);
                let _ = cr.fill();
            });
        }

        // Seguimiento de hover para mostrar la manija en el bloque actual.
        {
            let motion = gtk::EventControllerMotion::new();
            let weak = Rc::downgrade(&self.0);
            let hl = hover_linea.clone();
            motion.connect_motion(move |_, x, y| {
                let Some(inner) = weak.upgrade() else { return };
                if inner.format.get() != orbital_vault::Format::Md
                    || visibilidad() == VisibilidadManija::Oculta
                {
                    if hl.replace(None).is_some() {
                        inner.manijas.queue_draw();
                    }
                    return;
                }
                let (_, by) = posicion::al_buffer(inner.view.upcast_ref(), x, y);
                let (it, _) = inner.view.line_at_y(by);
                let linea = it.line() as u32;
                if hl.replace(Some(linea)) != Some(linea) {
                    inner.manijas.queue_draw();
                }
                let sobre_manija = inner.manijas.compute_bounds(&inner.view).is_some_and(|b| {
                    let (xf, yf) = (x as f32, y as f32);
                    xf >= b.x() && xf < b.x() + b.width() && yf >= b.y() && yf < b.y() + b.height()
                });
                inner
                    .manijas
                    .set_cursor_from_name(sobre_manija.then_some("grab"));
            });
            let weak_l = Rc::downgrade(&self.0);
            let hl_l = hover_linea.clone();
            motion.connect_leave(move |_| {
                if hl_l.take().is_some()
                    && let Some(inner) = weak_l.upgrade()
                {
                    inner.manijas.queue_draw();
                }
            });
            i.view.add_controller(motion);
        }

        // Render de la manija por línea visible.
        {
            let weak = Rc::downgrade(&self.0);
            let hl = hover_linea.clone();
            renderer.connect_query_data(move |r, _lineas, linea| {
                let Some(inner) = weak.upgrade() else { return };
                let vis = visibilidad();
                if inner.format.get() != orbital_vault::Format::Md
                    || vis == VisibilidadManija::Oculta
                {
                    r.set_text("");
                    return;
                }
                let mostrar = match vis {
                    VisibilidadManija::Oculta => false,
                    VisibilidadManija::AlPasar => hl.get() == Some(linea),
                    VisibilidadManija::Siempre => true,
                };
                if !mostrar {
                    r.set_text("");
                    return;
                }
                // Mostrar solo si la línea tiene contenido (no vacía ni delimitador `---`).
                let tiene_texto = inner
                    .buffer
                    .iter_at_line(linea as i32)
                    .is_some_and(|mut it| {
                        let mut fin = it;
                        if !fin.ends_line() {
                            fin.forward_to_line_end();
                        }
                        let txt = inner.buffer.text(&it, &fin, true);
                        let tr = txt.trim();
                        let _ = &mut it;
                        !tr.is_empty() && tr != "---"
                    });
                if tiene_texto {
                    r.set_text(estilo().glifo());
                } else {
                    r.set_text("");
                }
            });
        }

        // Gesto de arrastre desde el canal de manijas.
        {
            let drag = gtk::GestureDrag::new();
            drag.set_button(gtk::gdk::BUTTON_PRIMARY);
            let weak = Rc::downgrade(&self.0);
            let st = drag_state.clone();
            let start_pos: Rc<Cell<(f64, f64)>> = Rc::new(Cell::new((0.0, 0.0)));
            let movio: Rc<Cell<bool>> = Rc::new(Cell::new(false));
            let sp = start_pos.clone();
            let mv = movio.clone();
            drag.connect_drag_begin(move |g, x, y| {
                let Some(inner) = weak.upgrade() else { return };
                if inner.format.get() != orbital_vault::Format::Md
                    || visibilidad() == VisibilidadManija::Oculta
                {
                    return;
                }
                sp.set((x, y));
                mv.set(false);
                // Convertir `y` de la manija a coordenadas del buffer.
                let (_, by) = posicion::al_buffer(inner.view.upcast_ref(), 0.0, y);
                let (it, _) = inner.view.line_at_y(by);
                let linea = it.line() as usize;
                let ed = Editor(inner.clone());
                let Some(rango) = ed.rango_bloque_o_seleccion(linea) else {
                    return;
                };
                let (yr, _) = inner.view.line_yrange(&it);
                let (_, wy) =
                    inner
                        .view
                        .buffer_to_window_coords(gtk::TextWindowType::Widget, 0, yr);
                let x_ini = inner
                    .manijas
                    .compute_bounds(&inner.view)
                    .map_or(24.0, |b| f64::from(b.x() + b.width() + 8.0));
                *st.borrow_mut() = EstadoArrastre {
                    activo: true,
                    origen_ini: *rango.start(),
                    origen_fin: *rango.end(),
                    destino_linea: *rango.start(),
                    delta_niveles: 0,
                    y_indicador: f64::from(wy),
                    x_inicio_linea: x_ini,
                };
                inner.manijas.set_cursor_from_name(Some("grabbing"));
                inner.indicador_arrastre.queue_draw();
                g.set_state(gtk::EventSequenceState::Claimed);
            });

            let weak_u = Rc::downgrade(&self.0);
            let st_u = drag_state.clone();
            let sp_u = start_pos.clone();
            let mv_u = movio.clone();
            drag.connect_drag_update(move |_, dx, dy| {
                let Some(inner) = weak_u.upgrade() else {
                    return;
                };
                if !st_u.borrow().activo {
                    return;
                }
                if dx.abs() > 4.0 || dy.abs() > 4.0 {
                    mv_u.set(true);
                }
                let (_, sy) = sp_u.get();
                let cy = sy + dy;
                let (_, by) = posicion::al_buffer(inner.view.upcast_ref(), 0.0, cy);
                let (it, _) = inner.view.line_at_y(by);
                let (yr, h) = inner.view.line_yrange(&it);
                let debajo = by > yr + h / 2;
                let dest_linea = if debajo {
                    (it.line() as usize) + 1
                } else {
                    it.line() as usize
                };
                let y_buf = if debajo { yr + h } else { yr };
                let (_, wy) =
                    inner
                        .view
                        .buffer_to_window_coords(gtk::TextWindowType::Widget, 0, y_buf);
                let delta = (dx / PX_POR_NIVEL).round().clamp(-3.0, 3.0) as isize;
                {
                    let mut s = st_u.borrow_mut();
                    s.destino_linea = dest_linea;
                    s.delta_niveles = delta;
                    s.y_indicador = f64::from(wy);
                }
                inner.indicador_arrastre.queue_draw();
            });

            let weak_e = Rc::downgrade(&self.0);
            let st_e = drag_state.clone();
            let sp_e = start_pos.clone();
            let mv_e = movio.clone();
            drag.connect_drag_end(move |_, _, _| {
                let Some(inner) = weak_e.upgrade() else {
                    return;
                };
                let snapshot = {
                    let mut s = st_e.borrow_mut();
                    let snap = s.clone();
                    s.activo = false;
                    snap
                };
                inner.manijas.set_cursor_from_name(Some("grab"));
                inner.indicador_arrastre.queue_draw();
                if !snapshot.activo {
                    return;
                }
                let ed = Editor(inner);
                if mv_e.get() {
                    let texto = ed.text();
                    if let Some(nuevo) = mover_bloque(
                        &texto,
                        snapshot.origen_ini..=snapshot.origen_fin,
                        snapshot.destino_linea,
                        snapshot.delta_niveles,
                    ) {
                        ed.replace_text(&nuevo);
                    }
                } else {
                    // Clic limpio sin arrastrar: abre el menú rápido del bloque.
                    let (sx, sy) = sp_e.get();
                    ed.mostrar_menu_bloque(snapshot.origen_ini..=snapshot.origen_fin, sx, sy);
                }
            });
            renderer.add_controller(drag);
        }

        // Clic derecho en la manija: abre menú rápido de bloque.
        {
            let click = gtk::GestureClick::new();
            click.set_button(gtk::gdk::BUTTON_SECONDARY);
            let weak = Rc::downgrade(&self.0);
            click.connect_pressed(move |g, _, x, y| {
                let Some(inner) = weak.upgrade() else { return };
                if inner.format.get() != orbital_vault::Format::Md {
                    return;
                }
                let (_, by) = posicion::al_buffer(inner.view.upcast_ref(), 0.0, y);
                let (it, _) = inner.view.line_at_y(by);
                let ed = Editor(inner);
                if let Some(rango) = ed.rango_bloque_o_seleccion(it.line() as usize) {
                    ed.mostrar_menu_bloque(rango, x, y);
                    g.set_state(gtk::EventSequenceState::Claimed);
                }
            });
            renderer.add_controller(click);
        }
    }

    fn rango_bloque_o_seleccion(&self, linea: usize) -> Option<RangeInclusive<usize>> {
        let texto = self.text();
        let lineas: Vec<&str> = texto.lines().collect();
        if let Some((a, z)) = self.0.buffer.selection_bounds() {
            let la = a.line() as usize;
            let lz = z.line() as usize;
            if la != lz && linea >= la && linea <= lz {
                let b_ini = bloque_en_linea(&lineas, la).map_or(la, |b| b.inicio);
                let b_fin = bloque_en_linea(&lineas, lz).map_or(lz, |b| b.fin);
                return Some(b_ini..=b_fin);
            }
        }
        bloque_en_linea(&lineas, linea).map(|b| b.inicio..=b.fin)
    }

    fn rango_bloque_actual(&self) -> Option<RangeInclusive<usize>> {
        let cursor = self.0.buffer.iter_at_mark(&self.0.buffer.get_insert());
        self.rango_bloque_o_seleccion(cursor.line() as usize)
    }

    /// Abre el menú rápido de conversión y acciones para el bloque bajo el cursor.
    pub fn abrir_menu_bloque_actual(&self) {
        if self.0.format.get() != orbital_vault::Format::Md {
            return;
        }
        let cursor = self.0.buffer.iter_at_mark(&self.0.buffer.get_insert());
        let Some(rango) = self.rango_bloque_o_seleccion(cursor.line() as usize) else {
            return;
        };
        let rect = self.0.view.iter_location(&cursor);
        let (wx, wy) = self.0.view.buffer_to_window_coords(
            gtk::TextWindowType::Widget,
            rect.x(),
            rect.y() + rect.height(),
        );
        self.mostrar_menu_bloque(rango, f64::from(wx), f64::from(wy));
    }

    /// Sube o baja el bloque bajo el cursor (comando / teclado).
    pub fn mover_bloque_actual(&self, arriba: bool) -> bool {
        if self.0.format.get() != orbital_vault::Format::Md {
            return false;
        }
        let Some(rango) = self.rango_bloque_actual() else {
            return false;
        };
        let texto = self.text();
        let Some(nuevo) = mover_bloque_paso(&texto, rango, arriba) else {
            return false;
        };
        self.replace_text(&nuevo);
        true
    }

    /// Duplica el bloque bajo el cursor.
    pub fn duplicar_bloque_actual(&self) -> bool {
        if self.0.format.get() != orbital_vault::Format::Md {
            return false;
        }
        let Some(rango) = self.rango_bloque_actual() else {
            return false;
        };
        let nuevo = duplicar_bloque(&self.text(), rango);
        self.replace_text(&nuevo);
        true
    }

    /// Elimina el bloque bajo el cursor.
    pub fn eliminar_bloque_actual(&self) -> bool {
        if self.0.format.get() != orbital_vault::Format::Md {
            return false;
        }
        let Some(rango) = self.rango_bloque_actual() else {
            return false;
        };
        let nuevo = eliminar_bloque(&self.text(), rango);
        self.replace_text(&nuevo);
        true
    }

    /// Fuerza redibujar el canal de manijas (cuando cambian las preferencias).
    pub fn refrescar_manijas(&self) {
        self.0.manijas.queue_draw();
    }

    fn mostrar_menu_bloque(&self, rango: RangeInclusive<usize>, x: f64, y: f64) {
        let pop = gtk::Popover::builder()
            .has_arrow(true)
            .autohide(true)
            .build();
        pop.set_parent(&self.0.view);
        pop.set_pointing_to(Some(&gtk::gdk::Rectangle::new(x as i32, y as i32, 1, 1)));

        let vbox = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(2)
            .margin_top(6)
            .margin_bottom(6)
            .margin_start(6)
            .margin_end(6)
            .build();

        let tit_conv = gtk::Label::builder()
            .label("Convertir bloque en")
            .xalign(0.0)
            .css_classes(["dim-label", "caption"])
            .margin_start(6)
            .margin_bottom(2)
            .build();
        vbox.append(&tit_conv);

        for (etiqueta, conv) in [
            ("Párrafo", ConversionBloque::Parrafo),
            ("Encabezado 1", ConversionBloque::H1),
            ("Encabezado 2", ConversionBloque::H2),
            ("Encabezado 3", ConversionBloque::H3),
            ("Lista con viñetas", ConversionBloque::Lista),
            ("Lista numerada", ConversionBloque::Numerada),
            ("Tarea", ConversionBloque::Tarea),
            ("Cita", ConversionBloque::Cita),
            ("Callout", ConversionBloque::Callout),
            ("Bloque de código", ConversionBloque::Codigo),
        ] {
            let btn = gtk::Button::builder()
                .label(etiqueta)
                .halign(gtk::Align::Fill)
                .css_classes(["flat"])
                .build();
            if let Some(c) = btn.child().and_downcast::<gtk::Label>() {
                c.set_xalign(0.0);
            }
            let ed = self.clone();
            let r = rango.clone();
            let p = pop.clone();
            btn.connect_clicked(move |_| {
                let nuevo = convertir_bloque(&ed.text(), r.clone(), conv);
                ed.replace_text(&nuevo);
                p.popdown();
            });
            vbox.append(&btn);
        }

        vbox.append(&gtk::Separator::new(gtk::Orientation::Horizontal));

        for (etiqueta, accion) in [
            ("Subir bloque", 0u8),
            ("Bajar bloque", 1),
            ("Duplicar bloque", 2),
            ("Eliminar bloque", 3),
        ] {
            let btn = gtk::Button::builder()
                .label(etiqueta)
                .halign(gtk::Align::Fill)
                .css_classes(if accion == 3 {
                    vec!["flat", "destructive-action"]
                } else {
                    vec!["flat"]
                })
                .build();
            if let Some(c) = btn.child().and_downcast::<gtk::Label>() {
                c.set_xalign(0.0);
            }
            let ed = self.clone();
            let r = rango.clone();
            let p = pop.clone();
            btn.connect_clicked(move |_| {
                let texto = ed.text();
                let nuevo = match accion {
                    0 => mover_bloque_paso(&texto, r.clone(), true),
                    1 => mover_bloque_paso(&texto, r.clone(), false),
                    2 => Some(duplicar_bloque(&texto, r.clone())),
                    _ => Some(eliminar_bloque(&texto, r.clone())),
                };
                if let Some(n) = nuevo {
                    ed.replace_text(&n);
                }
                p.popdown();
            });
            vbox.append(&btn);
        }

        pop.set_child(Some(&vbox));
        pop.connect_closed(|p| p.unparent());
        pop.popup();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detecta_y_mueve_bloques_con_subitems_y_sangria() {
        let doc =
            "---\ntitle: Demo\n---\n\n# Titulo\n\n- Uno\n  - Sub uno\n- Dos\n\nParrafo final\n";
        let lineas: Vec<&str> = doc.lines().collect();
        // Frontmatter no es arrastrable.
        assert!(bloque_en_linea(&lineas, 1).is_none());
        // Ítem `- Uno` incluye su subítem `  - Sub uno`.
        let b = bloque_en_linea(&lineas, 6).expect("bloque lista");
        assert_eq!((b.inicio, b.fin), (6, 7));

        // Mover `- Uno` + subítem debajo de `Parrafo final` con +1 nivel de sangría.
        let movido = mover_bloque(doc, 6..=7, 11, 1).expect("movido");
        assert!(movido.contains("Parrafo final\n  - Uno\n    - Sub uno\n"));
    }

    #[test]
    fn convierte_duplica_y_elimina_bloques() {
        let doc = "Hola mundo\n\nSegundo bloque\n";
        let h2 = convertir_bloque(doc, 0..=0, ConversionBloque::H2);
        assert!(h2.starts_with("## Hola mundo\n"));

        let tarea = convertir_bloque(&h2, 0..=0, ConversionBloque::Tarea);
        assert!(tarea.starts_with("- [ ] Hola mundo\n"));

        let dup = duplicar_bloque(doc, 0..=0);
        assert_eq!(dup, "Hola mundo\n\nHola mundo\n\nSegundo bloque\n");

        let del = eliminar_bloque(&dup, 0..=0);
        assert_eq!(del, "Hola mundo\n\nSegundo bloque\n");
    }
}
