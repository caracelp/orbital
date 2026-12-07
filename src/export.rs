//! Exportación de notas (007): HTML autónomo del render de Lectura.
//!
//! Tema claro (papel blanco) para imprimir y compartir; sin recursos externos. Sin red: todo es
//! render local.

use pulldown_cmark::{CodeBlockKind, CowStr, Event, Options, Parser, Tag, TagEnd, html::push_html};
use std::ops::Range;

mod citas;

/// CSS de la página exportada: papel blanco, tipografía limpia, ancho de lectura.
const ESTILOS: &str = "body{font-family:sans-serif;line-height:1.5;color:#1a1a1c;background:#ffffff;\
max-width:860px;margin:2em auto;padding:0 1.5em}\
h1,h2,h3,h4,h5,h6{line-height:1.25}code{background:#f2f2f4;border-radius:3px;padding:0.05em 0.3em;\
font-family:monospace}pre{background:#f2f2f4;border-radius:6px;padding:0.75em 1em;overflow-x:auto}\
pre code{background:none;padding:0}blockquote{border-left:4px solid #ff8cc6;margin:0.75em 0;\
padding:0.25em 1em;color:#55555c;background:#fff7fb}table{border-collapse:collapse}\
th,td{border:1px solid #d0d0d4;padding:0.35em 0.6em;text-align:left}\
img{max-width:100%}input[type=checkbox]{margin-right:0.4em}\
.formula-bloque{display:block;text-align:center;margin:0.6em 0;overflow-x:auto}\
.formula-error{text-decoration:underline wavy #c2185b}\
figure.grafico{margin:1em 0}figure.grafico svg{max-width:100%;height:auto}\
.grafico-aviso{color:#c2185b}\
figure.diagrama{margin:1em 0}figure.diagrama svg{max-width:100%;height:auto}\
figure.medio{margin:1em 0}figure.medio video{max-width:100%}figure.medio audio{width:100%}\
figure.medio figcaption,p.medio{color:#55555c;font-size:0.9em}\
p.medio{border:1px solid #d0d0d4;border-radius:6px;padding:0.5em 0.8em}\
nav.orbital-indice,nav.orbital-toc{margin:0.75em 0}\
aside.orbital-ficha{float:right;width:280px;max-width:100%;margin:0 0 1em 1.25em;border:1px solid var(--ficha-borde,#d0d0d4);\
border-radius:10px;background:var(--ficha-fondo,#f8f8fa);color:var(--ficha-texto,#1a1a1c);overflow:hidden;font-size:0.9em}\
.orbital-ficha-cabecera{padding:0.7em 0.85em;text-align:center;border-bottom:1px solid var(--ficha-borde,#d0d0d4)}\
.orbital-ficha-sobretitulo{font-size:0.8em;font-style:italic;opacity:0.75}\
.orbital-ficha-titulo{font-size:1.1em;font-weight:700}\
.orbital-ficha-subtitulo{font-size:0.85em;font-style:italic;opacity:0.85}\
.orbital-ficha-imagen{margin:0;text-align:center;border-bottom:1px solid var(--ficha-borde,#d0d0d4)}\
.orbital-ficha-imagen img{display:block;width:100%;height:auto}\
.orbital-ficha-imagen figcaption{padding:0.35em 0.6em;font-size:0.82em;font-style:italic;opacity:0.8}\
.orbital-ficha-tabla{width:100%;border-collapse:collapse;margin:0}\
.orbital-ficha-tabla th,.orbital-ficha-tabla td{border:none;border-bottom:1px solid rgba(0,0,0,0.08);padding:0.35em 0.6em;vertical-align:top}\
.orbital-ficha-tabla th{width:38%;font-weight:600;opacity:0.85}\
.orbital-ficha-seccion th{background:var(--ficha-seccion,#ececf2);color:var(--ficha-texto-seccion,#1a1a1c);text-align:center;font-size:0.85em;text-transform:uppercase;letter-spacing:0.04em}\
.orbital-ficha-lista{margin:0;padding-left:1.1em}\
.orbital-ficha-subgrupo{font-weight:600;margin-top:0.25em;font-size:0.9em}\
.orbital-ficha-badge{display:inline-block;padding:0.1em 0.55em;border-radius:999px;background:#ff8cc6;color:#111114;font-size:0.84em;font-weight:600;margin:0.1em 0.15em 0.1em 0}\
.orbital-ficha-swatch{display:inline-block;width:0.9em;height:0.9em;border-radius:3px;border:1px solid rgba(0,0,0,0.25);vertical-align:middle}\
.orbital-ficha-tags{padding:0.5em 0.7em;display:flex;flex-wrap:wrap;gap:0.3em}\
.orbital-ficha-tag{font-size:0.8em;padding:0.1em 0.45em;border-radius:999px;background:rgba(0,0,0,0.07)}\
@media(max-width:680px){aside.orbital-ficha{float:none;width:100%;margin:0 0 1em 0}}\
.orbital-blur{filter:blur(var(--orbital-blur-filter,5px));transition:filter 0.15s ease}\
.orbital-blur:hover{filter:blur(0)}\
.orbital-brick{background:var(--orbital-blur-brick-color,#1a1a1c);color:var(--orbital-blur-brick-color,#1a1a1c);border-radius:2px;padding:0 0.15em;user-select:none}\
.orbital-bone{background:var(--orbital-blur-bone-color,#1a1a1c);color:transparent;border-radius:1.2em;padding:0 0.35em;transition:background 0.15s,color 0.15s}\
.orbital-bone:hover{background:transparent;color:inherit}\
.orbital-ofuscado-bloque{margin:0.75em 0;white-space:pre-wrap;padding:0.5em 0.75em;border-radius:6px}\
table.orbital-sheet{border-collapse:collapse;margin:0.85em 0;width:100%}\
table.orbital-sheet th{background:#f2edf4;font-weight:700}\
.orbital-columnas{margin:0.85em 0;display:flex;flex-direction:column;gap:0.75em}\
.orbital-columnas-fila{display:flex;flex-wrap:wrap;gap:0.75em;align-items:stretch}\
.orbital-columna{min-width:0;box-sizing:border-box;border:1px solid #e2e2e8;border-radius:8px;padding:0.65em 0.85em}\
.orbital-callout{margin:0.85em 0;border-left:4px solid var(--callout-color,#4d9bff);border-radius:6px;\
background:color-mix(in srgb,var(--callout-color,#4d9bff) 10%,#ffffff);padding:0.55em 0.9em}\
.orbital-callout-title{font-weight:700;color:var(--callout-color,#2563eb);margin-bottom:0.35em;cursor:pointer}\
.orbital-callout-body>:first-child{margin-top:0}.orbital-callout-body>:last-child{margin-bottom:0}\
.orbital-task-badge{display:inline-block;min-width:1.25em;text-align:center;font-weight:700;\
border-radius:4px;padding:0 0.25em;margin-right:0.35em;font-size:0.88em;vertical-align:middle}\
.orbital-task-strike{text-decoration:line-through;opacity:0.65}\
.orbital-task-bold{font-weight:700}.orbital-task-italic{font-style:italic}.orbital-task-dim{opacity:0.65}\
.orbital-lirica{margin:1em 0;border-left:4px solid #ff8cc6;border-radius:6px;background:#faf7fb;padding:0.7em 1em}\
.orbital-lirica-cab{font-weight:700;font-size:0.86em;color:#b8467c;margin-bottom:0.45em}\
.orbital-lirica-sec{font-weight:700;color:#b8467c;margin:0.55em 0 0.2em}\
.orbital-lirica-verso{margin:0.12em 0;line-height:1.55}\
.orbital-lirica-meta{color:#6a6672;font-size:0.82em;margin-left:0.65em}\
.orbital-lirica-pie{margin-top:0.55em;font-size:0.82em;color:#6a6672}\
.orbital-rima-0{background:#ffd6ea;border-radius:3px;padding:0 2px}\
.orbital-rima-1{background:#d4ecff;border-radius:3px;padding:0 2px}\
.orbital-rima-2{background:#d3f7da;border-radius:3px;padding:0 2px}\
.orbital-rima-3{background:#fff0b3;border-radius:3px;padding:0 2px}\
.orbital-rima-4{background:#ffe0bf;border-radius:3px;padding:0 2px}\
.orbital-rima-5{background:#e5dbff;border-radius:3px;padding:0 2px}\
.orbital-rima-6{background:#cff7f6;border-radius:3px;padding:0 2px}\
.orbital-rima-7{background:#ffd6df;border-radius:3px;padding:0 2px}\
.orbital-arg{margin:1em 0;border-left:4px solid #b8467c;border-radius:6px;background:#f8f7fb;padding:0.75em 1em}\
.orbital-arg-cab{font-weight:700;font-size:0.88em;color:#b8467c;margin-bottom:0.5em}\
.orbital-arg-fila{margin:0.22em 0;line-height:1.5}\
.orbital-arg-rol{display:inline-block;font-size:0.74em;font-weight:700;padding:0.05em 0.4em;border-radius:4px;background:#ece6f2;color:#4a2540;margin-right:0.4em}\
.orbital-arg-valido{margin-top:0.45em;font-size:0.86em;color:#1b6e35;font-weight:600}\
.orbital-arg-alerta{margin-top:0.45em;font-size:0.86em;color:#a82040;font-weight:600}\
.orbital-arg-pregunta{margin:0.15em 0 0.35em 1.1em;font-size:0.83em;color:#55555c}";

/// Título de la página: el título de la nota (frontmatter) o el nombre del archivo.
fn titulo(texto: &str, defecto: &str) -> String {
    orbital_vault::props::markdown::locate(texto)
        .and_then(|r| orbital_vault::props::yaml::parse_block(&texto[r]).ok())
        .and_then(|entries| {
            orbital_vault::props::find(&entries, "titulo")
                .or_else(|| orbital_vault::props::find(&entries, "title"))
                .and_then(|e| e.value.as_text().map(str::to_owned))
        })
        .unwrap_or_else(|| defecto.to_owned())
}

/// HTML autónomo de una nota `.md`: cuerpo renderizado sin frontmatter (FR-3), con las mismas
/// extensiones que Lectura (tablas, tachado, casillas).
#[cfg(test)]
pub fn html_md(texto: &str, nombre_archivo: &str) -> String {
    html_md_con(texto, nombre_archivo, &Medios::default())
}

/// Resuelve lo escrito en `![[…]]` a la ruta del archivo.
pub type Resolver<'a> = dyn Fn(&str) -> Option<std::path::PathBuf> + 'a;

/// Cómo exportar los medios incrustados (057).
#[derive(Default)]
pub struct Medios<'a> {
    /// Carpeta de la nota, para `![](clip.mp4)`.
    pub carpeta: Option<std::path::PathBuf>,
    /// Resuelve `![[clip.mp3]]` a la ruta del archivo (la misma resolución que la Lectura).
    pub adjunto: Option<&'a Resolver<'a>>,
    /// HTML: `<audio>`/`<video>` con controles; PDF (`false`): el nombre y la ruta, estáticos.
    pub reproducibles: bool,
    /// Resuelve los medios de un carrusel (032) contra la bóveda.
    pub carrusel: Option<&'a dyn Fn(&mut orbital_vault::carrusel::Carrusel)>,
    /// Arma la lista de una galería (033) con la bóveda.
    pub galeria: Option<&'a dyn Fn(&mut orbital_vault::galeria::Galeria)>,
    /// Los bloques generados (036): por lenguaje (`indice`, `toc`) y cuerpo, su HTML estático;
    /// `None` deja el bloque como código.
    pub generado: Option<&'a Generador<'a>>,
    /// Índice de fuentes para citas y bibliografía; compartido por HTML y PDF.
    pub indice: Option<&'a orbital_vault::SearchIndex>,
}

/// Arma el HTML estático de un bloque generado: lenguaje y cuerpo (036).
pub type Generador<'a> = dyn Fn(&str, &str) -> Option<String> + 'a;

/// Lenguajes de los bloques generados que se exportan estáticos (036).
fn es_generado(lang: &str) -> bool {
    matches!(
        lang,
        "indice" | "toc" | "table-of-contents" | "tabla-de-contenidos"
    )
}

/// Exporta un bloque ` ```poema ` o ` ```letra ` como HTML estático con rimas y métricas (020a).
fn lirica_html(modo: orbital_poesia::ModoLirico, cuerpo: &str) -> String {
    use orbital_formulas::html::escapar_atributo as esc;
    let a = orbital_poesia::analizar_bloque(cuerpo, modo, crate::editor::poesia::config_actual());
    let mut out = String::from("<section class=\"orbital-lirica\">\n");
    let cab = match modo {
        orbital_poesia::ModoLirico::Poema => {
            let mut h = format!("{} · {}", modo.etiqueta(), a.forma_general);
            if !a.esquema_completo.is_empty() {
                h.push_str(&format!(" · {}", a.esquema_completo));
            }
            h
        }
        orbital_poesia::ModoLirico::Letra => format!(
            "{} · {} · Densidad de rima {:.0} % · Multi máx. {} síl.",
            modo.etiqueta(),
            a.forma_general,
            a.rap.densidad_rima_pct,
            a.rap.multi_mas_larga
        ),
    };
    out.push_str(&format!(
        "<div class=\"orbital-lirica-cab\">{}</div>\n",
        esc(&cab)
    ));
    for l in &a.lineas {
        if let Some(sec) = &l.seccion {
            out.push_str(&format!(
                "<div class=\"orbital-lirica-sec\">[{}]</div>\n",
                esc(sec)
            ));
            continue;
        }
        if l.texto.trim().is_empty() {
            out.push_str("<br>\n");
            continue;
        }
        out.push_str("<div class=\"orbital-lirica-verso\">");
        let mut cursor = 0usize;
        for t in &l.tramos_rima {
            let ini = t.rango.start.min(l.texto.len());
            let fin = t.rango.end.min(l.texto.len());
            if ini > cursor && l.texto.is_char_boundary(cursor) && l.texto.is_char_boundary(ini) {
                out.push_str(&esc(&l.texto[cursor..ini]));
            }
            if ini < fin && l.texto.is_char_boundary(ini) && l.texto.is_char_boundary(fin) {
                out.push_str(&format!(
                    "<mark class=\"orbital-rima-{}\">{}</mark>",
                    t.familia % 8,
                    esc(&l.texto[ini..fin])
                ));
                cursor = fin;
            }
        }
        if cursor < l.texto.len() && l.texto.is_char_boundary(cursor) {
            out.push_str(&esc(&l.texto[cursor..]));
        }
        if let Some(m) = &l.metrica {
            let mut badge = format!("· {}", m.silabas_metricas);
            if modo == orbital_poesia::ModoLirico::Poema
                && !l.letra_rima.is_empty()
                && l.letra_rima != "-"
            {
                badge.push(' ');
                badge.push_str(&l.letra_rima);
            }
            out.push_str(&format!(
                "<span class=\"orbital-lirica-meta\">{}</span>",
                esc(&badge)
            ));
        }
        out.push_str("</div>\n");
    }
    if !a.recursos.is_empty() {
        let mut nombres: Vec<&'static str> = Vec::new();
        for r in &a.recursos {
            if !nombres.contains(&r.tipo.nombre()) {
                nombres.push(r.tipo.nombre());
            }
        }
        out.push_str(&format!(
            "<div class=\"orbital-lirica-pie\">Recursos: {}</div>\n",
            esc(&nombres.join(" · "))
        ));
    }
    out.push_str("</section>\n");
    out
}

/// Exporta un bloque ```` ```argumento ```` / ```` ```logica ```` / ```` ```debate ```` como HTML estático (022).
fn argumento_html(lang: &str, cuerpo: &str) -> String {
    use orbital_formulas::html::escapar_atributo as esc;
    use std::collections::HashSet;
    let a = orbital_falacias::analizar_bloque_argumento(cuerpo, &HashSet::new());
    let titulo = match lang.trim().to_ascii_lowercase().as_str() {
        "logica" | "lógica" => "Lógica",
        "debate" => "Debate",
        _ => "Argumento",
    };
    let mut out = String::from("<section class=\"orbital-arg\">\n");
    out.push_str(&format!(
        "<div class=\"orbital-arg-cab\">{} · Solidez {}/100 ({})</div>\n",
        esc(titulo),
        a.solidez.total,
        esc(a.solidez.etiqueta)
    ));
    for oa in &a.oraciones {
        out.push_str(&format!(
            "<div class=\"orbital-arg-fila\"><span class=\"orbital-arg-rol\">{}</span>{}</div>\n",
            esc(oa.rol.insignia()),
            esc(&oa.oracion.texto)
        ));
    }
    for e in a.esquemas.iter().filter(|e| e.tipo.es_valido()) {
        out.push_str(&format!(
            "<div class=\"orbital-arg-valido\">✓ {} — {}</div>\n",
            esc(e.tipo.nombre()),
            esc(&e.detalle)
        ));
    }
    for h in &a.hallazgos {
        let info = h.info();
        out.push_str(&format!(
            "<div class=\"orbital-arg-alerta\">⚠ {} ({} · {}) — {}</div>\n<div class=\"orbital-arg-pregunta\">Pregunta crítica: {}</div>\n",
            esc(info.nombre),
            esc(h.confianza.etiqueta()),
            esc(h.eje.etiqueta()),
            esc(&h.motivo),
            esc(info.pregunta_critica)
        ));
    }
    out.push_str("</section>\n");
    out
}

/// Exporta un bloque de cita `> [!tipo]` / `> [!tipo|meta]` como callout HTML estilizado (078).
fn exportar_callout_md(src: &str, medios: &Medios) -> Option<String> {
    let doc = orbital_vault::render::render_markdown(src);
    let [b] = doc.blocks.as_slice() else {
        return None;
    };
    let orbital_vault::render::BlockKind::Callout {
        kind,
        title,
        folded,
        extra,
        ..
    } = &b.kind
    else {
        return None;
    };
    let ex = extra.as_deref();
    let tipo = ex.map_or(kind.clave(), |e| e.raw_kind.as_str());
    let raw_body = ex.map_or("", |e| e.raw_body.as_str());
    let cuerpo_html = fragmento_html(raw_body, medios);
    let color = ex
        .and_then(|e| e.color.as_deref())
        .unwrap_or_else(|| orbital_vault::callouts::color_defecto_html(kind));
    Some(orbital_vault::callouts::callout_a_html(
        tipo,
        title,
        ex.is_some_and(|e| e.sin_titulo),
        *folded,
        color,
        ex.and_then(|e| e.metadata.as_deref()),
        &cuerpo_html,
    ))
}

fn ofuscado_html(
    modo: orbital_vault::spoilers::ModoOfuscado,
    contenido: &str,
    bloque: bool,
) -> String {
    use orbital_formulas::html::escapar_atributo as esc;
    use orbital_vault::spoilers::{ModoOfuscado, redactar_bloques_solidos};
    let (clase, texto) = match modo {
        ModoOfuscado::Blur => ("orbital-blur", esc(contenido)),
        ModoOfuscado::Brick => ("orbital-brick", esc(&redactar_bloques_solidos(contenido))),
        ModoOfuscado::Bone => ("orbital-bone", esc(contenido)),
    };
    if bloque {
        format!("<div class=\"orbital-ofuscado-bloque {clase}\">{texto}</div>")
    } else {
        format!("<span class=\"{clase}\">{texto}</span>")
    }
}

impl Medios<'_> {
    /// La ruta de un medio escrito como imagen (`![](…)`), relativa a la nota.
    fn de_imagen(&self, url: &str) -> Option<std::path::PathBuf> {
        let ruta = orbital_vault::links::percent_decode(url.split('#').next().unwrap_or(url));
        self.carpeta
            .as_ref()
            .map(|d| d.join(ruta))
            .filter(|p| p.is_file())
    }
}

/// Un medio exportado (057). Existe: con controles (HTML) o estático (PDF), con el nombre y un
/// enlace al archivo como respaldo si el lector no lo reproduce. No existe: el aviso.
fn medio_html(
    escrito: &str,
    ruta: Option<&std::path::Path>,
    tipo: orbital_vault::medios::Tipo,
    fragmento: Option<&str>,
    reproducible: bool,
) -> String {
    use orbital_formulas::html::escapar_atributo as esc;
    use orbital_vault::medios::Tipo;
    let nombre = escrito.rsplit('/').next().unwrap_or(escrito);
    let Some(ruta) = ruta else {
        return format!(
            "<p class=\"medio medio-falta\">Archivo inexistente: «{}»</p>",
            esc(nombre)
        );
    };
    use gtk::gio::prelude::FileExt;
    let uri = gtk::gio::File::for_path(ruta).uri().to_string();
    if tipo == Tipo::Imagen {
        return format!("<img src=\"{}\" alt=\"{}\">", esc(&uri), esc(nombre));
    }
    let inicio = fragmento.and_then(orbital_vault::medios::inicio);
    let (clase, etiqueta) = match tipo {
        Tipo::Video => ("Video", "video"),
        _ => ("Audio", "audio"),
    };
    let desde = inicio
        .filter(|t| *t > 0.0)
        .map(|t| format!(" (desde {})", crate::medios::tiempo(t)))
        .unwrap_or_default();
    let enlace = format!(
        "{clase}: <a href=\"{}\">{}</a>{desde}",
        esc(&uri),
        esc(nombre)
    );
    if !reproducible {
        return format!("<p class=\"medio\">{enlace}</p>");
    }
    let src = match inicio {
        Some(t) if t > 0.0 => format!("{uri}#t={t}"),
        _ => uri,
    };
    format!(
        "<figure class=\"medio\"><{etiqueta} controls preload=\"none\" src=\"{}\" aria-label=\"{clase}: {}\">{enlace}</{etiqueta}><figcaption>{enlace}</figcaption></figure>",
        esc(&src),
        esc(nombre)
    )
}

/// Como [`html_md`], con los medios incrustados (057) según `medios`.
pub fn html_md_con(texto: &str, nombre_archivo: &str, medios: &Medios) -> String {
    let props = orbital_vault::props::markdown::locate(texto)
        .and_then(|r| orbital_vault::props::yaml::parse_block(&texto[r]).ok())
        .unwrap_or_default();
    let cfg_fichas = orbital_vault::fichas::ConfigFichas::default();
    let ficha = orbital_vault::fichas::extraer_ficha(texto, &props, &cfg_fichas);
    // Si la ficha proviene de un bloque en el cuerpo, se quita del Markdown para no duplicarla.
    let texto_sin_bloque_ficha = match ficha.as_ref().map(|f| &f.origen) {
        Some(o @ orbital_vault::fichas::OrigenFicha::BloqueCuerpo { .. }) => {
            Some(orbital_vault::fichas::quitar_ficha_de_texto(texto, o))
        }
        _ => None,
    };
    let fuente = texto_sin_bloque_ficha.as_deref().unwrap_or(texto);
    // Los ids de bloque (`^id`, 026) no se exportan.
    let cuerpo = orbital_vault::bloques::sin_ids(cuerpo_sin_frontmatter(fuente));
    let mut html_cuerpo = String::new();
    if let Some(f) = &ficha {
        let esq = f.esquema.as_deref().and_then(|id| cfg_fichas.esquema(id));
        let resolver_img = |ruta: &str| -> Option<String> {
            use gtk::gio::prelude::FileExt;
            if ruta.starts_with("http://") || ruta.starts_with("https://") {
                return Some(ruta.to_owned());
            }
            let p = medios
                .adjunto
                .and_then(|r| r(ruta))
                .or_else(|| medios.de_imagen(ruta))?;
            Some(gtk::gio::File::for_path(p).uri().to_string())
        };
        html_cuerpo.push_str(&orbital_vault::fichas::ficha_a_html(f, esq, &resolver_img));
        html_cuerpo.push('\n');
    }
    let con_citas = citas::markdown(cuerpo.as_ref(), medios.indice, &props);
    html_cuerpo.push_str(&fragmento_html(&con_citas, medios));
    pagina(&html_cuerpo, &titulo(texto, nombre_archivo))
}

/// Markdown a HTML con los medios (057), las fórmulas (050), los gráficos y el código resaltado.
fn fragmento_html(cuerpo: &str, medios: &Medios) -> String {
    let mut opts = Options::empty();
    opts.insert(Options::ENABLE_TABLES);
    opts.insert(Options::ENABLE_STRIKETHROUGH);
    opts.insert(Options::ENABLE_TASKLISTS);
    opts.insert(Options::ENABLE_MATH);
    let mut body = String::with_capacity(cuerpo.len() * 2);
    push_html(
        &mut body,
        con_formulas(
            cuerpo,
            con_medios(
                cuerpo,
                Parser::new_ext(cuerpo, opts).into_offset_iter(),
                medios,
            ),
        ),
    );
    aplicar_casillas_personalizadas_html(body)
}

/// Convierte ítems de lista `<li>[<c>] texto</li>` con estados de 1 carácter (079) en insignias
/// HTML estilizadas usando los presets de casillas.
fn aplicar_casillas_personalizadas_html(html: String) -> String {
    let presets = orbital_vault::casillas_carpetas::presets_casillas();
    let mut out = String::with_capacity(html.len());
    let mut rest = html.as_str();
    while let Some(pos) = rest.find("<li>[") {
        out.push_str(&rest[..pos]);
        let after = &rest[pos + 5..];
        let mut chars = after.chars();
        if let Some(ch) = chars.next()
            && !ch.is_control()
            && !matches!(ch, '[' | ']' | ' ' | 'x' | 'X')
            && let Some(tail) = chars.as_str().strip_prefix("] ")
            && let Some(est) = presets.iter().find(|c| c.marca == ch)
        {
            let mut li_cls = Vec::new();
            if est.tachado {
                li_cls.push("orbital-task-strike");
            }
            if est.negrita {
                li_cls.push("orbital-task-bold");
            }
            if est.cursiva {
                li_cls.push("orbital-task-italic");
            }
            if est.atenuar {
                li_cls.push("orbital-task-dim");
            }
            let bg = est.fondo.as_deref().unwrap_or("#eef2f7");
            let glifo = orbital_formulas::html::escapar_atributo(&est.glifo);
            let ch_esc = orbital_formulas::html::escapar_atributo(&ch.to_string());
            if li_cls.is_empty() {
                out.push_str("<li>");
            } else {
                out.push_str(&format!("<li class=\"{}\">", li_cls.join(" ")));
            }
            out.push_str(&format!(
                "<span class=\"orbital-task-badge\" data-task=\"{ch_esc}\" style=\"color:{};background:{bg}\">{glifo}</span>",
                est.color
            ));
            rest = tail;
            continue;
        }
        out.push_str("<li>[");
        rest = after;
    }
    out.push_str(rest);
    out
}

/// Los medios (057): un párrafo que es solo `![[clip.mp3]]` y las imágenes `![](clip.mp4)` que
/// son audio o video.
fn con_medios<'a>(
    cuerpo: &'a str,
    eventos: impl Iterator<Item = (Event<'a>, Range<usize>)> + 'a,
    medios: &'a Medios<'a>,
) -> impl Iterator<Item = (Event<'a>, Range<usize>)> + 'a {
    // Lo que se saltea hasta el cierre: un párrafo o una imagen ya reemplazados.
    let mut saltar: Option<TagEnd> = None;
    // El cuerpo de un carrusel (032) que se está leyendo.
    let mut carrusel: Option<String> = None;
    // El cuerpo de una galería (033) que se está leyendo.
    let mut galeria: Option<String> = None;
    // Un bloque generado (036): lenguaje y cuerpo.
    let mut generado: Option<(String, String)> = None;
    // Un bloque ofuscado (074): modo y cuerpo.
    let mut ofuscado: Option<(orbital_vault::spoilers::ModoOfuscado, String)> = None;
    // Un bloque `sheet` de tabla extendida (076).
    let mut sheet: Option<String> = None;
    // Un bloque `col` de columnas (077).
    let mut col_block: Option<String> = None;
    // Un bloque `ad-<tipo>` de callout/admonition (078).
    let mut ad_block: Option<(String, String)> = None;
    // Un bloque `poema` / `letra` (020a).
    let mut lirica_block: Option<(orbital_poesia::ModoLirico, String)> = None;
    // Un bloque `argumento` / `logica` / `debate` (022).
    let mut arg_block: Option<(String, String)> = None;
    eventos.filter_map(move |(ev, rango)| {
        if let Some((_, texto)) = &mut arg_block {
            return match ev {
                Event::Text(t) => {
                    texto.push_str(&t);
                    None
                }
                Event::End(TagEnd::CodeBlock) => {
                    let (lang, texto) = arg_block.take()?;
                    Some((Event::Html(argumento_html(&lang, &texto).into()), rango))
                }
                _ => None,
            };
        }
        if let Some((_, texto)) = &mut lirica_block {
            return match ev {
                Event::Text(t) => {
                    texto.push_str(&t);
                    None
                }
                Event::End(TagEnd::CodeBlock) => {
                    let (modo, texto) = lirica_block.take()?;
                    Some((Event::Html(lirica_html(modo, &texto).into()), rango))
                }
                _ => None,
            };
        }
        if let Some((_, texto)) = &mut ad_block {
            return match ev {
                Event::Text(t) => {
                    texto.push_str(&t);
                    None
                }
                Event::End(TagEnd::CodeBlock) => {
                    let (tipo, texto) = ad_block.take()?;
                    let ad = orbital_vault::callouts::parsear_admonition(&tipo, &texto);
                    let cuerpo_html = fragmento_html(&ad.extra.raw_body, medios);
                    let color =
                        ad.extra.color.as_deref().unwrap_or_else(|| {
                            orbital_vault::callouts::color_defecto_html(&ad.kind)
                        });
                    let html = orbital_vault::callouts::callout_a_html(
                        &ad.extra.raw_kind,
                        &ad.title,
                        ad.extra.sin_titulo,
                        ad.folded,
                        color,
                        ad.extra.metadata.as_deref(),
                        &cuerpo_html,
                    );
                    Some((Event::Html((html + "\n").into()), rango))
                }
                _ => None,
            };
        }
        if let Some(texto) = &mut col_block {
            return match ev {
                Event::Text(t) => {
                    texto.push_str(&t);
                    None
                }
                Event::End(TagEnd::CodeBlock) => {
                    let texto = col_block.take()?;
                    let html = orbital_vault::columnas::desde_codeblock(&texto)
                        .map(|g| orbital_vault::columnas::columnas_a_html(&g))
                        .unwrap_or_else(|| {
                            format!(
                                "<pre><code class=\"language-col\">{}</code></pre>",
                                orbital_formulas::html::escapar_atributo(&texto)
                            )
                        });
                    Some((Event::Html((html + "\n").into()), rango))
                }
                _ => None,
            };
        }
        if let Some(texto) = &mut sheet {
            return match ev {
                Event::Text(t) => {
                    texto.push_str(&t);
                    None
                }
                Event::End(TagEnd::CodeBlock) => {
                    let texto = sheet.take()?;
                    let html = orbital_vault::hojas::parsear_bloque_sheet(&texto)
                        .map(|t| orbital_vault::hojas::tabla_extendida_a_html(&t))
                        .unwrap_or_else(|| {
                            format!(
                                "<pre><code class=\"language-sheet\">{}</code></pre>",
                                orbital_formulas::html::escapar_atributo(&texto)
                            )
                        });
                    Some((Event::Html((html + "\n").into()), rango))
                }
                _ => None,
            };
        }
        if let Some((_, texto)) = &mut ofuscado {
            return match ev {
                Event::Text(t) => {
                    texto.push_str(&t);
                    None
                }
                Event::End(TagEnd::CodeBlock) => {
                    let (modo, texto) = ofuscado.take()?;
                    let html = ofuscado_html(modo, texto.trim_end_matches('\n'), true);
                    Some((Event::Html((html + "\n").into()), rango))
                }
                _ => None,
            };
        }
        if let Some((_, texto)) = &mut generado {
            return match ev {
                Event::Text(t) => {
                    texto.push_str(&t);
                    None
                }
                Event::End(TagEnd::CodeBlock) => {
                    let (lang, texto) = generado.take()?;
                    let html = medios
                        .generado
                        .and_then(|f| f(&lang, &texto))
                        .unwrap_or_else(|| {
                            format!(
                                "<pre><code class=\"language-{lang}\">{}</code></pre>",
                                orbital_formulas::html::escapar_atributo(&texto)
                            )
                        });
                    Some((Event::Html((html + "\n").into()), rango))
                }
                _ => None,
            };
        }
        if let Some(texto) = &mut galeria {
            return match ev {
                Event::Text(t) => {
                    texto.push_str(&t);
                    None
                }
                Event::End(TagEnd::CodeBlock) => {
                    let texto = galeria.take()?;
                    Some((Event::Html(galeria_html(&texto, medios).into()), rango))
                }
                _ => None,
            };
        }
        if let Some(texto) = &mut carrusel {
            return match ev {
                Event::Text(t) => {
                    texto.push_str(&t);
                    None
                }
                Event::End(TagEnd::CodeBlock) => {
                    let texto = carrusel.take()?;
                    Some((Event::Html(carrusel_html(&texto, medios).into()), rango))
                }
                _ => None,
            };
        }
        if let Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(info))) = &ev
            && orbital_vault::galeria::es_lenguaje(info.split_whitespace().next().unwrap_or(""))
        {
            galeria = Some(String::new());
            return None;
        }
        if let Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(info))) = &ev
            && medios.generado.is_some()
            && es_generado(info.split_whitespace().next().unwrap_or(""))
        {
            let lang = info.split_whitespace().next().unwrap_or("").to_owned();
            generado = Some((lang, String::new()));
            return None;
        }
        if let Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(info))) = &ev
            && orbital_vault::carrusel::es_lenguaje(info.split_whitespace().next().unwrap_or(""))
        {
            carrusel = Some(String::new());
            return None;
        }
        if let Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(info))) = &ev {
            let lang = info.split_whitespace().next().unwrap_or("");
            if let Some(modo) = orbital_poesia::ModoLirico::desde_lenguaje(lang) {
                lirica_block = Some((modo, String::new()));
                return None;
            }
            if orbital_falacias::es_lenguaje_argumento(lang) {
                arg_block = Some((lang.to_owned(), String::new()));
                return None;
            }
            if let Some(ad_tipo) = orbital_vault::callouts::tipo_admonition(lang) {
                ad_block = Some((ad_tipo.to_owned(), String::new()));
                return None;
            }
            if lang.eq_ignore_ascii_case("col") {
                col_block = Some(String::new());
                return None;
            }
            if lang.eq_ignore_ascii_case("sheet") {
                sheet = Some(String::new());
                return None;
            }
            if let Some(modo) = match lang.to_ascii_lowercase().as_str() {
                "blur" => Some(orbital_vault::spoilers::ModoOfuscado::Blur),
                "blur-brick" => Some(orbital_vault::spoilers::ModoOfuscado::Brick),
                "blur-bone" => Some(orbital_vault::spoilers::ModoOfuscado::Bone),
                _ => None,
            } {
                ofuscado = Some((modo, String::new()));
                return None;
            }
        }
        if let Event::Code(c) = &ev
            && let Some((modo, contenido)) = orbital_vault::spoilers::parsear_inline_ofuscado(c)
        {
            return Some((
                Event::InlineHtml(ofuscado_html(modo, contenido, false).into()),
                rango,
            ));
        }
        if let Some(fin) = &saltar {
            if matches!(&ev, Event::End(t) if t == fin) {
                saltar = None;
            }
            return None;
        }
        let (html, fin) = match &ev {
            Event::Start(Tag::Paragraph) => (
                medio_de_parrafo(&cuerpo[rango.clone()], medios)
                    .or_else(|| parrafo_con_medios(&cuerpo[rango.clone()], medios)),
                TagEnd::Paragraph,
            ),
            Event::Start(Tag::BlockQuote(_)) => (
                orbital_vault::columnas::exportar_callout_col_si_aplica(&cuerpo[rango.clone()])
                    .or_else(|| exportar_callout_md(&cuerpo[rango.clone()], medios)),
                TagEnd::BlockQuote(None),
            ),
            Event::Start(Tag::Table(_)) => (
                orbital_vault::hojas::exportar_tabla_md_si_extendida(&cuerpo[rango.clone()]),
                TagEnd::Table,
            ),
            Event::Start(Tag::Image { dest_url, .. }) => {
                (medio_de_imagen(dest_url, medios), TagEnd::Image)
            }
            _ => (None, TagEnd::Paragraph),
        };
        match html {
            Some(h) => {
                saltar = Some(fin);
                let ev = if fin == TagEnd::Image {
                    Event::InlineHtml(h.into())
                } else {
                    Event::Html((h + "\n").into())
                };
                Some((ev, rango))
            }
            None => Some((ev, rango)),
        }
    })
}

/// Un carrusel (032) para papel o para el navegador: la grilla estática con cada medio y su
/// leyenda (las imágenes como `file://`, como las demás).
fn carrusel_html(cuerpo: &str, medios: &Medios) -> String {
    use gtk::gio::prelude::FileExt;
    let mut c = orbital_vault::carrusel::parse(cuerpo);
    match medios.carrusel {
        Some(resolver) => resolver(&mut c),
        None => {
            // Sin bóveda: lo escrito, relativo a la carpeta de la nota.
            for d in &mut c.diapositivas {
                let abs = medios.carpeta.as_ref().map(|dir| dir.join(&d.escrito));
                if let (Some(abs), Ok(path)) = (abs, orbital_vault::RelPath::new(&d.escrito))
                    && abs.is_file()
                {
                    d.estado = orbital_vault::carrusel::Estado::Encontrado { path, abs };
                }
            }
        }
    }
    let src = |d: &orbital_vault::carrusel::Diapositiva| {
        d.abs()
            .map(|p| gtk::gio::File::for_path(p).uri().to_string())
    };
    let mut html = orbital_vault::carrusel::html(&c, &src, medios.reproducibles);
    html.push('\n');
    html
}

/// Una galería (033) para papel o para el navegador: la grilla estática de su carpeta, con la
/// misma disposición (CSS, sin JavaScript) y las imágenes como `file://`. Sin bóveda (exportar
/// un archivo suelto) no hay índice para listar la carpeta: queda el motivo.
fn galeria_html(cuerpo: &str, medios: &Medios) -> String {
    use gtk::gio::prelude::FileExt;
    let mut g = orbital_vault::galeria::parse(cuerpo);
    match medios.galeria {
        Some(resolver) => resolver(&mut g),
        None if g.vacia.is_none() => {
            g.vacia = Some("La galería se muestra con la bóveda abierta".into());
        }
        None => {}
    }
    let src = |e: &orbital_vault::galeria::Elemento| {
        Some(gtk::gio::File::for_path(&e.abs).uri().to_string())
    };
    let mut html = orbital_vault::galeria::html(&g, &src, medios.reproducibles);
    html.push('\n');
    html
}

/// `![[clip.mp3]]` solo en su párrafo.
fn medio_de_parrafo(fuente: &str, medios: &Medios) -> Option<String> {
    let adjunto = medios.adjunto?;
    let (escrito, ancla) = orbital_vault::medios::incrustacion(fuente)?;
    let tipo = orbital_vault::medios::tipo_de(&escrito)?;
    let ruta = adjunto(&escrito);
    Some(medio_html(
        &escrito,
        ruta.as_deref(),
        tipo,
        ancla.as_deref(),
        medios.reproducibles,
    ))
}

/// Un párrafo con algún `![[medio]]` entre otras cosas (varios en un renglón, o con texto):
/// cada medio en su lugar y lo de alrededor como Markdown, igual que en la Lectura. Antes
/// quedaban como texto («![[a.png]] ![[b.png]]»). `None` si no tiene ninguno.
fn parrafo_con_medios(fuente: &str, medios: &Medios) -> Option<String> {
    let adjunto = medios.adjunto?;
    if !fuente.contains("![[") {
        return None;
    }
    let mut out = String::new();
    let (mut desde, mut buscar, mut alguno) = (0, 0, false);
    while let Some(r) = fuente[buscar..].find("![[") {
        let ini = buscar + r;
        let Some(fin_rel) = fuente[ini + 3..].find("]]") else {
            break;
        };
        let fin = ini + 3 + fin_rel + 2;
        let inner = &fuente[ini + 3..fin - 2];
        let t = orbital_vault::links::parse_link_target(inner);
        // Escapado o dentro de un `código`: queda como texto.
        let literal = (ini > 0 && fuente.as_bytes()[ini - 1] == b'\\')
            || fuente[desde..ini].matches('`').count() % 2 == 1
            || inner.contains('\n')
            || inner.contains("[[");
        let tipo = (!literal)
            .then(|| orbital_vault::medios::tipo_de(&t.path))
            .flatten();
        let Some(tipo) = tipo else {
            buscar = ini + 3;
            continue;
        };
        if !fuente[desde..ini].trim().is_empty() {
            out.push_str(&fragmento_html(&fuente[desde..ini], medios));
        }
        out.push_str(&medio_html(
            &t.path,
            adjunto(&t.path).as_deref(),
            tipo,
            t.anchor.as_deref().filter(|a| !a.is_empty()),
            medios.reproducibles,
        ));
        out.push('\n');
        alguno = true;
        desde = fin;
        buscar = fin;
    }
    if !alguno {
        return None;
    }
    if !fuente[desde..].trim().is_empty() {
        out.push_str(&fragmento_html(&fuente[desde..], medios));
    }
    Some(out)
}

/// `![](clip.mp4#t=30)`: audio o video local escrito como imagen.
fn medio_de_imagen(url: &str, medios: &Medios) -> Option<String> {
    if url.contains("://") || !orbital_vault::medios::es_reproducible(url) {
        return None;
    }
    let tipo = orbital_vault::medios::tipo_de(url)?;
    let (ruta, fragmento) = url
        .split_once('#')
        .map_or((url, None), |(r, f)| (r, Some(f)));
    let escrito = orbital_vault::links::percent_decode(ruta);
    Some(medio_html(
        &escrito,
        medios.de_imagen(url).as_deref(),
        tipo,
        fragmento,
        medios.reproducibles,
    ))
}

/// Las fórmulas (050) como SVG del mismo motor que la Lectura: `$…$`, `$$…$$` y ` ```math `. Un
/// `$` de cierre seguido de un dígito no cierra (dinero), igual que en Lectura. Los gráficos
/// (052, ` ```grafico `), como SVG estático para papel. Los bloques de código con lenguaje
/// conocido, resaltados con los colores de Código pasados a papel (055).
fn con_formulas<'a>(
    cuerpo: &'a str,
    eventos: impl Iterator<Item = (Event<'a>, Range<usize>)> + 'a,
) -> impl Iterator<Item = Event<'a>> + 'a {
    let mut en_bloque: Option<(String, Cercado)> = None;
    eventos.filter_map(move |(ev, rango)| {
        if let Some((texto, _)) = &mut en_bloque {
            return match ev {
                Event::Text(t) => {
                    texto.push_str(&t);
                    None
                }
                Event::End(TagEnd::CodeBlock) => {
                    let (texto, cercado) = en_bloque.take()?;
                    Some(Event::Html(
                        match cercado {
                            Cercado::Grafico => grafico_html(&texto),
                            Cercado::Diagrama => diagrama_html(&texto),
                            Cercado::Formula => formula_html(&texto, true, true),
                            Cercado::Codigo(lang) => codigo_html(&lang, &texto),
                        }
                        .into(),
                    ))
                }
                _ => None,
            };
        }
        match ev {
            Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(ref lang)))
                if matches!(
                    lang.split_whitespace().next(),
                    Some("math" | "grafico" | "mermaid")
                ) =>
            {
                en_bloque = Some((
                    String::new(),
                    match lang.split_whitespace().next() {
                        Some("grafico") => Cercado::Grafico,
                        Some("mermaid") => Cercado::Diagrama,
                        _ => Cercado::Formula,
                    },
                ));
                None
            }
            Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(ref info)))
                if crate::resaltado::puede(info.split_whitespace().next().unwrap_or("")) =>
            {
                let lang = info.split_whitespace().next().unwrap_or("").to_owned();
                en_bloque = Some((String::new(), Cercado::Codigo(lang)));
                None
            }
            Event::InlineMath(t) => {
                if cuerpo
                    .as_bytes()
                    .get(rango.end)
                    .is_some_and(u8::is_ascii_digit)
                {
                    Some(Event::Text(CowStr::from(cuerpo[rango].to_owned())))
                } else {
                    Some(Event::InlineHtml(formula_html(&t, false, false).into()))
                }
            }
            Event::DisplayMath(t) => Some(Event::InlineHtml(formula_html(&t, true, false).into())),
            ev => Some(ev),
        }
    })
}

/// Una fórmula como SVG accesible; con error, su fuente subrayada y el motivo como título.
fn formula_html(tex: &str, bloque: bool, sola: bool) -> String {
    let modo = if bloque {
        orbital_formulas::Modo::Bloque
    } else {
        orbital_formulas::Modo::EnLinea
    };
    let (etiqueta, clase) = if sola {
        ("div", "formula formula-bloque")
    } else if bloque {
        ("span", "formula formula-bloque")
    } else {
        ("span", "formula")
    };
    match orbital_formulas::svg(tex, modo) {
        Ok(svg) => format!("<{etiqueta} class=\"{clase}\">{}</{etiqueta}>", svg.marcado),
        Err(e) => {
            let d = if bloque { "$$" } else { "$" };
            format!(
                "<code class=\"formula-error\" title=\"{}\">{}</code>",
                orbital_formulas::html::escapar_atributo(&e.mensaje),
                orbital_formulas::html::escapar_atributo(&format!("{d}{tex}{d}"))
            )
        }
    }
}

/// Qué se junta de un bloque cercado para dibujarlo aparte.
enum Cercado {
    Formula,
    Grafico,
    /// Un diagrama Mermaid (058).
    Diagrama,
    /// Código para resaltar (055), con su lenguaje.
    Codigo(String),
}

/// Un bloque de código resaltado (055); con un lenguaje que GtkSourceView no conoce, como lo
/// escribe `pulldown-cmark`.
fn codigo_html(lang: &str, texto: &str) -> String {
    let clase = orbital_formulas::html::escapar_atributo(lang);
    // Sin tramos, el texto escapado igual que `pulldown-cmark` (`&`, `<` y `>`).
    let cuerpo = crate::resaltado::html(lang, texto)
        .unwrap_or_else(|| crate::resaltado::html_de(texto, &[]));
    format!("<pre><code class=\"language-{clase}\">{cuerpo}</code></pre>\n")
}

/// Ancho de los gráficos exportados, en píxeles (el SVG se achica si la página es más angosta).
const ANCHO_GRAFICO: u32 = 760;

/// Un gráfico (052) como SVG accesible; con error, su fuente y el motivo.
fn grafico_html(fuente: &str) -> String {
    let fuente = fuente.strip_suffix('\n').unwrap_or(fuente);
    match crate::graficos::svg(fuente, ANCHO_GRAFICO) {
        Ok(svg) => format!("<figure class=\"grafico\">{svg}</figure>\n"),
        Err(e) => {
            let e = orbital_formulas::html::escapar_atributo(&e.to_string());
            format!(
                "<pre class=\"grafico-error\" title=\"{e}\"><code>{}</code></pre>\n<p class=\"grafico-aviso\">⚠ {e}</p>\n",
                orbital_formulas::html::escapar_atributo(fuente)
            )
        }
    }
}

/// Un diagrama Mermaid (058) como SVG con los colores de papel; con error, su fuente y el motivo.
fn diagrama_html(fuente: &str) -> String {
    let fuente = fuente.strip_suffix('\n').unwrap_or(fuente);
    match crate::diagramas::svg(fuente, crate::diagramas::Tema::Claro) {
        Ok(d) => format!("<figure class=\"diagrama\">{}</figure>\n", d.marcado),
        Err(e) => {
            let e = orbital_formulas::html::escapar_atributo(&e.to_string());
            format!(
                "<pre class=\"grafico-error\" title=\"{e}\"><code class=\"language-mermaid\">{}</code></pre>\n<p class=\"grafico-aviso\">⚠ {e}</p>\n",
                orbital_formulas::html::escapar_atributo(fuente)
            )
        }
    }
}

/// Formato de exportación.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Formato {
    Html,
    Pdf,
}

/// El cuerpo de la nota: después del frontmatter si lo hay (igual que el render).
fn cuerpo_sin_frontmatter(texto: &str) -> &str {
    let base = match orbital_vault::props::markdown::locate(texto) {
        Some(region) => {
            let rest = &texto[region.end..];
            region.end + rest.find('\n').map_or(rest.len(), |i| i + 1)
        }
        None => orbital_vault::props::markdown::bom_len(texto),
    };
    &texto[base..]
}

/// Las transclusiones de medios `![[clip.mp3]]` del cuerpo de una nota `.html`, reemplazadas
/// por el medio (057). `None` si no hay ninguna.
fn medios_en_html(texto: &str, medios: &Medios) -> Option<String> {
    medios.adjunto?;
    let cuerpo = orbital_vault::html_edit::body_range(texto)?;
    let mut cambios: Vec<(Range<usize>, String)> = Vec::new();
    for occ in orbital_vault::links::extract_links(&texto[cuerpo.clone()], true) {
        if occ.kind != orbital_vault::links::LinkKind::Transclusion {
            continue;
        }
        let Some(tipo) = orbital_vault::medios::tipo_de(&occ.target.path) else {
            continue;
        };
        let ruta = medios.adjunto.and_then(|f| f(&occ.target.path));
        let html = medio_html(
            &occ.target.path,
            ruta.as_deref(),
            tipo,
            occ.target.anchor.as_deref(),
            medios.reproducibles,
        );
        let r = occ.byte_range;
        cambios.push((cuerpo.start + r.start..cuerpo.start + r.end, html));
    }
    if cambios.is_empty() {
        return None;
    }
    let mut out = texto.to_owned();
    for (r, h) in cambios.into_iter().rev() {
        out.replace_range(r, &h);
    }
    Some(out)
}

/// Página completa con los estilos embebidos (FR-2).
pub fn pagina(body: &str, titulo: &str) -> String {
    format!(
        "<!doctype html>\n<html lang=\"es\">\n<head>\n<meta charset=\"utf-8\">\n\
<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
<title>{titulo}</title>\n<style>{ESTILOS}{sintaxis}{citas_css}</style>\n</head>\n<body>\n{body}\n</body>\n</html>\n",
        citas_css = citas::CSS,
        // Los colores del código (055), solo si hay código resaltado.
        sintaxis = if body.contains("<span class=\"sx-") {
            crate::resaltado::CSS_PAPEL
        } else {
            ""
        }
    )
}

/// HTML de una nota `.html`: el contenido tal cual (FR-3), con las fórmulas (050) dibujadas como
/// SVG en el texto visible. También resuelve las citas cuando se dispone del índice.
#[cfg(test)]
pub fn html_passthrough(texto: &str) -> String {
    html_passthrough_con(texto, &Medios::default())
}

/// Como [`html_passthrough`], con cada `![[clip.mp3]]` del cuerpo como el medio (057).
pub fn html_passthrough_con(texto: &str, medios: &Medios) -> String {
    let con_medios = medios_en_html(texto, medios);
    let texto = con_medios.as_deref().unwrap_or(texto);
    let con_formulas = orbital_formulas::html::reemplazar(texto, |tex, modo| {
        formula_html(tex, modo == orbital_formulas::Modo::Bloque, false)
    });
    // Los gráficos (052): `<pre><code class="language-grafico">`.
    let con_graficos = orbital_graficos::html::reemplazar(&con_formulas, grafico_html);
    // Los diagramas Mermaid (058): `<pre><code class="language-mermaid">`.
    let con_diagramas =
        orbital_graficos::html::reemplazar_bloques(&con_graficos, "mermaid", diagrama_html);
    // Los carruseles (032), como la grilla estática.
    let mut out = con_diagramas;
    for lang in ["carrusel", "media-slider"] {
        if out.contains(&format!("language-{lang}")) {
            out = orbital_graficos::html::reemplazar_bloques(&out, lang, |f| {
                carrusel_html(f, medios)
            });
        }
    }
    // Las galerías (033), también.
    for lang in ["galeria", "galería", "gallery"] {
        if out.contains(&format!("language-{lang}")) {
            out =
                orbital_graficos::html::reemplazar_bloques(&out, lang, |f| galeria_html(f, medios));
        }
    }
    // El contenido generado queda estático al exportar HTML.
    if let Some(f) = medios.generado {
        for lang in [
            "indice",
            "toc",
            "table-of-contents",
            "tabla-de-contenidos",
            "consulta",
        ] {
            out = orbital_graficos::html::reemplazar_bloques(&out, lang, |cuerpo| {
                f(lang, cuerpo).unwrap_or_default()
            });
        }
    }
    citas::html(&out, medios.indice)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Los bloques generados (036) se exportan con lo que arma `generado`; sin él, como código.
    #[test]
    fn exporta_indice_y_toc_estaticos() {
        let nota = "# A\n\n```toc\n```\n\n```indice\netiqueta: x\n```\n\n```rust\nfn a() {}\n```\n";
        let f = |lang: &str, cuerpo: &str| {
            Some(format!("<nav data-lang=\"{lang}\">{}</nav>", cuerpo.trim()))
        };
        let m = Medios {
            indice: None,
            generado: Some(&f),
            ..Medios::default()
        };
        let out = html_md_con(nota, "n.md", &m);
        assert!(out.contains("<nav data-lang=\"toc\"></nav>"), "{out}");
        assert!(
            out.contains("<nav data-lang=\"indice\">etiqueta: x</nav>"),
            "{out}"
        );
        assert!(!out.contains("language-indice"), "{out}");
        assert!(out.contains("language-rust"), "{out}");
        // Sin `generado`, el bloque queda como código.
        let out = html_md(nota, "n.md");
        assert!(out.contains("language-indice"), "{out}");
        // En una nota `.html`, el `indice`.
        let html = "<!doctype html><html><body><pre><code class=\"language-indice\">etiqueta: y\n</code></pre></body></html>";
        let out = html_passthrough_con(html, &m);
        assert!(
            out.contains("<nav data-lang=\"indice\">etiqueta: y</nav>"),
            "{out}"
        );
    }

    #[test]
    fn exporta_cuerpo_sin_frontmatter_con_tabla() {
        let nota = "---\ntitulo: Mi nota\ntype: nota\n---\n\n# Encabezado\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\n- [ ] tarea\n";
        let out = html_md(nota, "mi-nota.md");
        assert!(out.contains("<h1>Encabezado</h1>"), "{out}");
        assert!(out.contains("<table>"), "{out}");
        assert!(out.contains("checkbox"), "{out}");
        assert!(out.contains("<title>Mi nota</title>"), "{out}");
        // El frontmatter no aparece (FR-3).
        assert!(!out.contains("type: nota"), "{out}");
        // Autónomo: estilos embebidos, sin recursos externos (FR-2).
        assert!(out.contains("<style>"), "{out}");
        assert!(!out.contains("http://"), "{out}");
        assert!(!out.contains("https://"), "{out}");
    }

    #[test]
    fn exporta_sin_ids_de_bloque() {
        let nota = "Un párrafo ^abc123\n\n| a |\n|---|\n| 1 |\n^tab001\n\n- ítem ^def456\n";
        let out = html_md(nota, "n.md");
        assert!(!out.contains('^'), "{out}");
        assert!(out.contains("<p>Un párrafo</p>"), "{out}");
        assert!(!out.contains("tab001"), "{out}");
    }

    #[test]
    fn exporta_formulas_como_svg() {
        let nota = "Sea $x^2$ y cuesta $5 o $10.\n\n$$\n\\frac{a}{b}\n$$\n\n```math\n\\sqrt{2}\n```\n\nMal: $x^^2$ y `$code$`\n";
        let out = html_md(nota, "n.md");
        assert_eq!(out.matches("<svg").count(), 3, "{out}");
        assert!(out.contains("aria-label=\"Fórmula: x^2\""), "{out}");
        assert!(out.contains("cuesta $5 o $10"), "{out}");
        assert!(
            out.contains("<div class=\"formula formula-bloque\">"),
            "{out}"
        );
        assert!(out.contains("class=\"formula-error\""), "{out}");
        assert!(out.contains("<code>$code$</code>"), "{out}");
        assert!(!out.contains("http://"), "{out}");
        let html = "<html><body><p>Sea $x$ y <code>$y$</code></p></body></html>";
        let out = html_passthrough(html);
        assert_eq!(out.matches("<svg").count(), 1, "{out}");
        assert!(out.contains("<code>$y$</code>"), "{out}");
    }

    #[test]
    fn exporta_graficos_como_svg() {
        let nota = "# G\n\n```grafico\ntítulo: Ondas\ny = sin(x)\nr = 2\n```\n\n```grafico\ny = (x\n```\n\n```rust\nlet y = 1;\n```\n";
        let out = html_md(nota, "n.md");
        assert_eq!(
            out.matches("<figure class=\"grafico\"><svg").count(),
            1,
            "{out}"
        );
        assert!(
            out.contains("aria-label=\"Gráfico: Ondas. y = sin(x); r = 2."),
            "{out}"
        );
        assert!(out.contains("class=\"grafico-error\""), "{out}");
        assert!(out.contains("Error en el gráfico (renglón 1)"), "{out}");
        assert!(out.contains("<code class=\"language-rust\">"), "{out}");
        assert!(!out.contains("http"), "{out}");
        let html = "<html><body><pre><code class=\"language-grafico\">y = x^2</code></pre><p>$x$</p></body></html>";
        let out = html_passthrough(html);
        assert_eq!(out.matches("<svg").count(), 2, "{out}");
        assert!(!out.contains("language-grafico"), "{out}");
    }

    #[test]
    fn exporta_diagramas_como_svg() {
        let nota = "# D\n\n```mermaid\ngraph TD\n  A[Año] --> B\n```\n\n```mermaid\ngraph TD\n  A -->> B[\n```\n";
        let out = html_md(nota, "d.md");
        assert_eq!(
            out.matches("<figure class=\"diagrama\"><svg").count(),
            1,
            "{out}"
        );
        assert!(
            out.contains("aria-label=\"Diagrama Mermaid: de flujo\""),
            "{out}"
        );
        assert!(out.contains("Año"), "{out}");
        assert!(out.contains("Error en el diagrama (renglón 2)"), "{out}");
        assert!(!out.contains("currentColor"), "papel: colores fijos");
        let html = "<html><body><pre><code class=\"language-mermaid\">pie\n  &quot;A&quot; : 1</code></pre></body></html>";
        let out = html_passthrough(html);
        assert!(out.contains("<figure class=\"diagrama\"><svg"), "{out}");
        assert!(!out.contains("language-mermaid"), "{out}");
    }

    #[test]
    fn nota_html_pasa_tal_cual() {
        let nota = "<!doctype html><html><body><p>hola</p></body></html>";
        assert_eq!(html_passthrough(nota), nota);
    }

    #[test]
    fn exporta_galeria_estatica() {
        let root =
            std::env::temp_dir().join(format!("orbital-033-exportar-ñ-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("fotos ñ")).unwrap();
        for n in ["b.png", "a.jpg", "clip.mp4", "notas.txt"] {
            std::fs::write(root.join("fotos ñ").join(n), b"x").unwrap();
        }
        std::fs::write(root.join("n.md"), "").unwrap();
        let vault = orbital_vault::open(&root).unwrap();
        let rel = orbital_vault::RelPath::new("n.md").unwrap();
        let resolver = |g: &mut orbital_vault::galeria::Galeria| vault.resolver_galeria(&rel, g);
        let nota = "# G\n\n```galeria\ncarpeta: fotos ñ\nlayout: masonry\n```\n";
        for reproducibles in [true, false] {
            let m = Medios {
                indice: None,
                reproducibles,
                galeria: Some(&resolver),
                ..Medios::default()
            };
            let out = html_md_con(nota, "n.md", &m);
            assert!(out.contains("orbital-galeria-masonry"), "{out}");
            assert_eq!(out.matches("<img ").count(), 2, "{out}");
            assert!(out.find("a.jpg") < out.find("b.png"), "orden alfabético");
            assert!(out.contains("column-width"), "{out}");
            assert!(!out.contains("language-galeria"), "{out}");
            assert_eq!(out.contains("<video controls"), reproducibles, "{out}");
        }
        // Sin bóveda: el motivo, no un hueco.
        let out = html_md(nota, "n.md");
        assert!(out.contains("con la bóveda abierta"), "{out}");
        // En una nota `.html`.
        let h = "<html><body><pre><code class=\"language-galeria\">carpeta: fotos ñ</code></pre></body></html>";
        let m = Medios {
            indice: None,
            galeria: Some(&resolver),
            ..Medios::default()
        };
        let out = html_passthrough_con(h, &m);
        assert_eq!(out.matches("<img ").count(), 2, "{out}");
        assert!(!out.contains("language-galeria"), "{out}");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn exporta_carrusel_estatico() {
        let dir =
            std::env::temp_dir().join(format!("orbital-032-exportar ñ-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.png"), b"x").unwrap();
        std::fs::write(dir.join("b.mp3"), b"x").unwrap();
        let nota = "# C\n\n```media-slider\nautoplay: true\n![[a.png|Uno]]\n![[b.mp3]]\n![[falta.png]]\n```\n";
        let html = |reproducibles| {
            let m = Medios {
                indice: None,
                carpeta: Some(dir.clone()),
                adjunto: None,
                reproducibles,
                carrusel: None,
                galeria: None,
                generado: None,
            };
            html_md_con(nota, "c.md", &m)
        };
        let out = html(true);
        assert!(out.contains("aria-label=\"Carrusel: 3 medios\""), "{out}");
        assert!(out.contains("<img src=\"file://"), "{out}");
        assert!(out.contains("<figcaption"), "{out}");
        assert!(out.contains("<audio controls"), "{out}");
        assert!(out.contains("Archivo inexistente: «falta.png»"), "{out}");
        assert!(!out.contains("media-slider"), "{out}");
        let papel = html(false);
        assert!(papel.contains("Audio: <a href=\"file://"), "{papel}");
        // Una nota `.html` con el bloque.
        let h = "<html><body><pre><code class=\"language-carrusel\">![[a.png]]</code></pre></body></html>";
        let m = Medios {
            indice: None,
            carpeta: Some(dir.clone()),
            adjunto: None,
            reproducibles: true,
            carrusel: None,
            galeria: None,
            generado: None,
        };
        let out = html_passthrough_con(h, &m);
        assert!(out.contains("orbital-carrusel"), "{out}");
        assert!(!out.contains("language-carrusel"), "{out}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn exporta_medios() {
        let dir = std::env::temp_dir().join(format!("orbital-057-exp-ñ-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("clip ñ.mp4"), b"x").unwrap();
        std::fs::write(dir.join("voz.mp3"), b"x").unwrap();
        let adjunto = |e: &str| (e == "voz.mp3").then(|| dir.join("voz.mp3"));
        let nota = "# M\n\n![[voz.mp3#t=1:30]]\n\nTexto ![video](clip%20ñ.mp4#t=5) fin.\n\n![[falta.ogg]]\n\n![](no.webm)\n\n```\n![[voz.mp3]]\n```\n";
        let html = |reproducibles| {
            let m = Medios {
                indice: None,
                carpeta: Some(dir.clone()),
                adjunto: Some(&adjunto),
                reproducibles,
                carrusel: None,
                galeria: None,
                generado: None,
            };
            html_md_con(nota, "m.md", &m)
        };
        let out = html(true);
        assert!(
            out.contains("<audio controls preload=\"none\" src=\"file://"),
            "{out}"
        );
        assert!(out.contains("voz.mp3#t=90\""), "{out}");
        assert!(out.contains("Audio: <a href=\"file://"), "{out}");
        assert!(out.contains("(desde 1:30)"), "{out}");
        assert!(out.contains("<video controls"), "{out}");
        assert!(out.contains("aria-label=\"Video: clip ñ.mp4\""), "{out}");
        assert!(out.contains("Archivo inexistente: «falta.ogg»"), "{out}");
        assert!(out.contains("Archivo inexistente: «no.webm»"), "{out}");
        // En un bloque de código queda como texto.
        assert!(out.contains("<code>![[voz.mp3]]"), "{out}");
        assert!(!out.contains("<img"), "{out}");
        let foto = |e: &str| (e == "foto.png").then(|| dir.join("foto.png"));
        let m = Medios {
            indice: None,
            carpeta: None,
            adjunto: Some(&foto),
            reproducibles: true,
            carrusel: None,
            galeria: None,
            generado: None,
        };
        let out = html_md_con("![[foto.png]]\n", "f.md", &m);
        assert!(out.contains("<img src=\"file://"), "{out}");
        // PDF: nada que reproducir, el nombre y la ruta.
        let pdf = html(false);
        assert!(!pdf.contains("<audio") && !pdf.contains("<video"), "{pdf}");
        assert!(
            pdf.contains("<p class=\"medio\">Audio: <a href=\"file://"),
            "{pdf}"
        );
        // Varios en un renglón, y uno entre texto (antes quedaban como texto).
        let m = Medios {
            indice: None,
            carpeta: Some(dir.clone()),
            adjunto: Some(&adjunto),
            reproducibles: true,
            carrusel: None,
            galeria: None,
            generado: None,
        };
        let out = html_md_con(
            "![[voz.mp3]] ![[falta.png]]\n![[voz.mp3]]\n\nOí ![[voz.mp3]] y `![[voz.mp3]]` fin.\n",
            "r.md",
            &m,
        );
        assert_eq!(out.matches("<audio").count(), 3, "{out}");
        assert!(out.contains("Archivo inexistente: «falta.png»"), "{out}");
        assert!(out.contains("<p>Oí</p>"), "{out}");
        assert!(out.contains("<code>![[voz.mp3]]</code> fin.</p>"), "{out}");
        // Sin medios, lo de siempre.
        assert_eq!(
            html_md("# A\n", "a.md"),
            html_md_con("# A\n", "a.md", &Medios::default())
        );
        // Una nota `.html` con `![[voz.mp3]]` en el cuerpo.
        let h = "<html><head></head><body><p>Oí:</p><p>![[voz.mp3]]</p></body></html>";
        let m = Medios {
            indice: None,
            carpeta: Some(dir.clone()),
            adjunto: Some(&adjunto),
            reproducibles: true,
            carrusel: None,
            galeria: None,
            generado: None,
        };
        let out = html_passthrough_con(h, &m);
        assert!(out.contains("<p><figure class=\"medio\"><audio"), "{out}");
        assert_eq!(html_passthrough(h), h);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn sin_titulo_usa_el_nombre_de_archivo() {
        let out = html_md("# Solo encabezado\n", "apunte.md");
        assert!(out.contains("<title>apunte.md</title>"), "{out}");
    }

    #[test]
    fn exporta_callouts_avanzados_y_admonition() {
        let md = "> [!tip|destacado]- Truco\n> Cuerpo del truco\n\n```ad-lore\ntitle: Crónica\ncollapse: open\ncolor: 255, 140, 198\nmetadata: rpg\n\nTexto **interno**\n```\n";
        let out = html_md(md, "callouts.md");
        assert!(out.contains("data-callout=\"tip\""), "{out}");
        assert!(out.contains("data-callout-metadata=\"destacado\""), "{out}");
        assert!(out.contains("<details class=\"orbital-callout\""), "{out}");
        assert!(out.contains("data-callout=\"lore\""), "{out}");
        assert!(out.contains("--callout-color:#ff8cc6"), "{out}");
        assert!(out.contains("data-callout-metadata=\"rpg\""), "{out}");
        assert!(out.contains("<strong>interno</strong>"), "{out}");
    }

    #[test]
    fn exporta_casillas_personalizadas() {
        let md = "- [/] En progreso\n- [-] Cancelada\n- [!] Urgente\n";
        let out = html_md(md, "tareas.md");
        assert!(out.contains("data-task=\"/\""), "{out}");
        assert!(out.contains("data-task=\"-\""), "{out}");
        assert!(out.contains("orbital-task-strike"), "{out}");
        assert!(out.contains("data-task=\"!\""), "{out}");
        assert!(out.contains("orbital-task-bold"), "{out}");
    }
}
