//! Etiquetas de texto de la vista formateada (estilos de encabezados, enlaces, código, citas…).

use super::*;

impl Reader {
    pub(super) fn create_tags(&self) {
        let b = self.buffer();
        let t = b.tag_table();
        let add = |tag: gtk::TextTag| {
            t.add(&tag);
        };
        let scales = super::formulas::ESCALAS_TITULO;
        for (n, s) in scales.iter().enumerate() {
            add(gtk::TextTag::builder()
                .name(format!("h{}", n + 1))
                .scale(*s)
                .weight(700)
                .pixels_above_lines(if n < 2 { 18 } else { 12 })
                .pixels_below_lines(6)
                .build());
        }
        // GTK multiplica las escalas de las etiquetas: la flechita de un encabezado lleva la
        // inversa, así queda del tamaño del texto común (y su ancho, el que mide `center`).
        for (n, s) in scales.iter().enumerate() {
            add(gtk::TextTag::builder()
                .name(format!("flecha-h{}", n + 1))
                .scale(1.0 / s)
                .weight(400)
                .build());
        }
        add(gtk::TextTag::builder().name("strong").weight(700).build());
        add(gtk::TextTag::builder()
            .name("emph")
            .style(pango::Style::Italic)
            .build());
        add(gtk::TextTag::builder()
            .name("strike")
            .strikethrough(true)
            .build());
        add(gtk::TextTag::builder()
            .name("code")
            .family("monospace")
            .background("rgba(255,255,255,0.08)")
            .build());
        // Partes especiales de la nota (041). Van antes de los enlaces: un enlace dentro de las
        // Fuentes sigue rosa.
        add(gtk::TextTag::builder()
            .name("seccion-sintesis")
            .scale(1.1)
            .build());
        add(gtk::TextTag::builder()
            .name("seccion-fuentes")
            .scale(0.9)
            .foreground("rgba(255,255,255,0.62)")
            .build());
        add(gtk::TextTag::builder()
            .name("seccion-cab")
            .scale(0.85)
            .foreground(crate::style::MUTED_FG.hex())
            .build());
        add(gtk::TextTag::builder()
            .name("seccion-cab-acento")
            .scale(0.85)
            .foreground(crate::style::ACCENT_TEXT.hex())
            .build());
        add(gtk::TextTag::builder()
            .name("seccion-rotulo")
            .scale(0.9)
            .foreground(crate::style::MUTED_FG.hex())
            .build());
        // Renglones de píldoras: aire entre filas para el fondo que dibuja `capas`.
        add(gtk::TextTag::builder()
            .name("seccion-chips")
            .pixels_above_lines(4)
            .pixels_below_lines(6)
            .pixels_inside_wrap(10)
            .build());
        add(gtk::TextTag::builder()
            .name("link")
            .foreground(crate::style::LINK_FG.hex())
            .underline(pango::Underline::Single)
            .build());
        // Una cita formateada (081): del color de los enlaces, sin subrayado.
        add(gtk::TextTag::builder()
            .name("cita")
            .foreground(crate::style::LINK_FG.hex())
            .build());
        add(gtk::TextTag::builder()
            .name("cita-falta")
            .foreground(crate::style::LINK_MISSING_FG.hex())
            .build());
        add(gtk::TextTag::builder()
            .name("link-missing")
            .foreground(crate::style::LINK_MISSING_FG.hex())
            .underline(pango::Underline::Single)
            .build());
        // Texto de una píldora de las Conexiones: sin subrayado (el fondo lo dibuja `capas`). Va
        // después de los enlaces y antes del foco, que la sigue resaltando.
        add(gtk::TextTag::builder()
            .name("chip")
            .foreground(crate::style::CHIP_FG.hex())
            .underline(pango::Underline::None)
            .build());
        add(gtk::TextTag::builder()
            .name("link-focused")
            .background(crate::style::ACCENT_BG.hex())
            .foreground(crate::style::ACCENT_FG.hex())
            .build());
        // Resaltado de los bloques de código (055), con los colores de Código. Antes que las de
        // la búsqueda, así una coincidencia se sigue viendo con sus colores.
        for rol in crate::resaltado::ROLES {
            for (negrita, cursiva) in [(false, false), (true, false), (false, true), (true, true)] {
                let mut tag = gtk::TextTag::builder().name(nombre_sintaxis(rol, negrita, cursiva));
                if rol != crate::resaltado::Rol::Texto {
                    tag = tag.foreground(rol.color().hex());
                }
                if negrita {
                    tag = tag.weight(700);
                }
                if cursiva {
                    tag = tag.style(pango::Style::Italic);
                }
                add(tag.build());
            }
        }
        add(gtk::TextTag::builder()
            .name("find-highlight")
            .background(crate::style::SEARCH_MATCH_BG.hex())
            .foreground(crate::style::SEARCH_MATCH_FG.hex())
            .build());
        add(gtk::TextTag::builder()
            .name("find-current")
            .background(crate::style::SEARCH_CURRENT_BG.hex())
            .foreground(crate::style::SEARCH_CURRENT_FG.hex())
            .build());
        add(gtk::TextTag::builder()
            .name("dim")
            .foreground("rgba(255,255,255,0.70)")
            .build());
        add(gtk::TextTag::builder()
            .name("codeblock")
            .family("monospace")
            .paragraph_background("#1e1e22")
            .wrap_mode(gtk::WrapMode::Char)
            .build());
        add(gtk::TextTag::builder()
            .name("table")
            .paragraph_background("#1e1e22")
            .wrap_mode(gtk::WrapMode::None)
            .build());
        add(gtk::TextTag::builder()
            .name("table-head")
            .weight(700)
            .build());
        // Separador: una línea casi vacía, muy baja, con fondo.
        add(gtk::TextTag::builder()
            .name("rule")
            .paragraph_background("rgba(255,255,255,0.22)")
            .scale(0.12)
            .pixels_below_lines(0)
            .build());
        add(gtk::TextTag::builder()
            .name("rule-space")
            .pixels_above_lines(10)
            .pixels_below_lines(10)
            .build());
        // Callouts (el fondo y el ícono los dibuja `capas`): relleno arriba del título, un renglón
        // bajo al final y el margen derecho (se ajusta con la columna en `center`).
        add(gtk::TextTag::builder()
            .name("callout-cab")
            .pixels_above_lines(super::capas::CALLOUT_SEPARACION + super::capas::CALLOUT_RELLENO)
            .pixels_below_lines(6)
            .build());
        add(gtk::TextTag::builder()
            .name("callout-pie")
            .scale(0.5)
            .pixels_above_lines(0)
            .pixels_below_lines(super::capas::CALLOUT_SEPARACION)
            .build());
        add(gtk::TextTag::builder().name("callout-der").build());
        // Margen derecho de lo incrustado, por nivel de transclusión: van después de
        // `callout-der` (y cada nivel después del anterior), así el más profundo gana.
        for n in 1..=super::capas::NIVELES_DER {
            add(gtk::TextTag::builder().name(format!("der-{n}")).build());
        }
        // Transclusiones: el encabezado (nombre de la nota) y el ancla, tenue.
        add(gtk::TextTag::builder()
            .name("embed-cab")
            .pixels_above_lines(super::capas::CALLOUT_SEPARACION + 7)
            .pixels_below_lines(9)
            .build());
        add(gtk::TextTag::builder()
            .name("embed-solo")
            .pixels_below_lines(super::capas::CALLOUT_SEPARACION + 7)
            .build());
        // Un medio incrustado solo en su renglón (057): aire arriba y abajo.
        add(gtk::TextTag::builder()
            .name("medio")
            .pixels_above_lines(6)
            .pixels_below_lines(6)
            .build());
        // Tarjetas de estudio (024).
        add(gtk::TextTag::builder()
            .name("tarjeta-rotulo")
            .scale(0.85)
            .foreground(crate::style::MUTED_FG.hex())
            .build());
        add(gtk::TextTag::builder()
            .name("tarjeta-pregunta")
            .weight(700)
            .scale(1.05)
            .build());
        add(gtk::TextTag::builder()
            .name("tarjeta-boton")
            .pixels_above_lines(14)
            .pixels_below_lines(8)
            .build());
        // El color del texto del botón es el de las píldoras (`chip`, antes del foco).
        add(gtk::TextTag::builder()
            .name("tarjeta-boton-texto")
            .scale(0.9)
            .weight(700)
            .build());
        add(gtk::TextTag::builder()
            .name("callout-title")
            .weight(700)
            .build());
        // Viñeta de lista: un punto tenue.
        add(gtk::TextTag::builder()
            .name("vineta")
            .foreground("rgba(255,255,255,0.45)")
            .build());
        // Plegado (028): compartidas por todos los bloques (nunca con `new_tag`, que las borraría
        // de la tabla con su bloque).
        // El glifo es casi transparente (con alfa 0 Pango lo dibuja opaco) y del tamaño del texto
        // común, también en un encabezado: así su ancho es fijo y la sangría `colgar` lo deja justo
        // en el margen. La flechita visible la dibuja `capas`.
        add(gtk::TextTag::builder()
            .name("flecha")
            .foreground_rgba(&gtk::gdk::RGBA::new(0.0, 0.0, 0.0, 0.001))
            .weight(400)
            .build());
        add(gtk::TextTag::builder()
            .name("flecha-sep")
            .weight(400)
            .build());
        // Fórmulas (050): la de bloque centrada en su renglón; el LaTeX que acompaña a cada una,
        // diminuto y casi transparente (con alfa 0 Pango lo dibuja opaco); el fuente de una
        // fórmula con error, en monoespaciada con subrayado de error.
        add(gtk::TextTag::builder()
            .name("formula-bloque")
            .justification(gtk::Justification::Center)
            .pixels_above_lines(6)
            .pixels_below_lines(10)
            .build());
        add(gtk::TextTag::builder()
            .name("formula-fuente")
            .scale(super::formulas::ESCALA_FUENTE)
            .foreground_rgba(&gtk::gdk::RGBA::new(0.0, 0.0, 0.0, 0.001))
            .build());
        add(gtk::TextTag::builder()
            .name("formula-error")
            .family("monospace")
            .underline(pango::Underline::Error)
            .underline_rgba(&crate::style::ACCENT_TEXT.rgba(1.0))
            .build());
        add(gtk::TextTag::builder()
            .name("grafico-aviso")
            .foreground_rgba(&crate::style::ACCENT_TEXT.rgba(1.0))
            .pixels_below_lines(10)
            .build());
        add(gtk::TextTag::builder()
            .name("fuera-de-enfoque")
            .invisible(true)
            .build());
        // Subrayados de ortografía y sintaxis en Lectura (018, apagados por defecto).
        add(gtk::TextTag::builder()
            .name("ortografia-error")
            .underline(pango::Underline::Error)
            .underline_rgba(&crate::style::SPELL_ERROR.rgba(1.0))
            .build());
        add(gtk::TextTag::builder()
            .name("sintaxis-aviso")
            .underline(pango::Underline::Error)
            .underline_rgba(&crate::style::SYNTAX_WARN.rgba(1.0))
            .build());
        add(gtk::TextTag::builder()
            .name("estilo-aviso")
            .underline(pango::Underline::Single)
            .underline_rgba(&crate::style::STYLE_HINT.rgba(0.9))
            .build());
        // Bloques ` ```poema ` y ` ```letra ` en Lectura (020a): 8 colores WCAG AA de familias de rima.
        for (idx, color) in crate::style::RIMA_COLORES.iter().enumerate() {
            add(gtk::TextTag::builder()
                .name(format!("rima-{idx}"))
                .background_rgba(&color.rgba(0.18))
                .foreground(color.hex())
                .build());
        }
        add(gtk::TextTag::builder()
            .name("lirica-cab")
            .weight(700)
            .scale(0.88)
            .foreground(crate::style::ACCENT_TEXT.hex())
            .paragraph_background("#1c1920")
            .pixels_above_lines(10)
            .pixels_below_lines(4)
            .build());
        add(gtk::TextTag::builder()
            .name("lirica-cuerpo")
            .paragraph_background("#1c1920")
            .pixels_below_lines(2)
            .build());
        add(gtk::TextTag::builder()
            .name("lirica-seccion")
            .weight(700)
            .foreground(crate::style::ACCENT_TEXT.hex())
            .paragraph_background("#1c1920")
            .pixels_above_lines(6)
            .build());
        add(gtk::TextTag::builder()
            .name("lirica-meta")
            .scale(0.84)
            .foreground(crate::style::MUTED_FG.hex())
            .build());
        add(gtk::TextTag::builder()
            .name("lirica-aviso")
            .scale(0.84)
            .foreground(crate::style::SYNTAX_WARN.hex())
            .build());
        // Bloques ` ```argumento ` / ` ```logica ` / ` ```debate ` en Lectura (022).
        add(gtk::TextTag::builder()
            .name("arg-cab")
            .weight(700)
            .scale(0.88)
            .foreground(crate::style::ACCENT_TEXT.hex())
            .paragraph_background("#1a1c22")
            .pixels_above_lines(10)
            .pixels_below_lines(4)
            .build());
        add(gtk::TextTag::builder()
            .name("arg-cuerpo")
            .paragraph_background("#1a1c22")
            .pixels_below_lines(2)
            .build());
        add(gtk::TextTag::builder()
            .name("arg-rol-tesis")
            .weight(700)
            .scale(0.82)
            .foreground(crate::style::ACCENT_TEXT.hex())
            .build());
        add(gtk::TextTag::builder()
            .name("arg-rol-premisa")
            .weight(700)
            .scale(0.82)
            .foreground(crate::style::FALACIA_POSIBLE.hex())
            .build());
        add(gtk::TextTag::builder()
            .name("arg-rol-evidencia")
            .weight(700)
            .scale(0.82)
            .foreground(crate::style::LOGICA_VALIDA.hex())
            .build());
        add(gtk::TextTag::builder()
            .name("arg-rol-objecion")
            .weight(700)
            .scale(0.82)
            .foreground(crate::style::FALACIA_MEDIA.hex())
            .build());
        add(gtk::TextTag::builder()
            .name("arg-rol-conclusion")
            .weight(700)
            .scale(0.82)
            .foreground(crate::style::CHIP_FG.hex())
            .build());
        add(gtk::TextTag::builder()
            .name("arg-valido")
            .scale(0.88)
            .foreground(crate::style::LOGICA_VALIDA.hex())
            .build());
        add(gtk::TextTag::builder()
            .name("arg-falacia-alta")
            .background_rgba(&crate::style::FALACIA_ALTA.rgba(0.14))
            .underline(pango::Underline::Error)
            .underline_rgba(&crate::style::FALACIA_ALTA.rgba(1.0))
            .build());
        add(gtk::TextTag::builder()
            .name("arg-falacia-media")
            .background_rgba(&crate::style::FALACIA_MEDIA.rgba(0.13))
            .underline(pango::Underline::Error)
            .underline_rgba(&crate::style::FALACIA_MEDIA.rgba(1.0))
            .build());
        add(gtk::TextTag::builder()
            .name("arg-falacia-posible")
            .background_rgba(&crate::style::FALACIA_POSIBLE.rgba(0.11))
            .underline(pango::Underline::Single)
            .underline_rgba(&crate::style::FALACIA_POSIBLE.rgba(0.9))
            .build());
        add(gtk::TextTag::builder()
            .name("arg-aviso-alta")
            .scale(0.86)
            .weight(700)
            .foreground(crate::style::FALACIA_ALTA.hex())
            .build());
        add(gtk::TextTag::builder()
            .name("arg-aviso-media")
            .scale(0.86)
            .weight(700)
            .foreground(crate::style::FALACIA_MEDIA.hex())
            .build());
        add(gtk::TextTag::builder()
            .name("arg-aviso-posible")
            .scale(0.86)
            .foreground(crate::style::FALACIA_POSIBLE.hex())
            .build());
        add(gtk::TextTag::builder()
            .name("arg-meta")
            .scale(0.84)
            .foreground(crate::style::MUTED_FG.hex())
            .build());
    }

    /// Etiqueta de sangría: se recalcula con el margen de la columna.
    pub(super) fn indent_tag(&self, extra: i32) -> gtk::TextTag {
        let name = format!("indent-{extra}");
        let table = self.buffer().tag_table();
        if let Some(t) = table.lookup(&name) {
            return t;
        }
        let tag = gtk::TextTag::builder()
            .name(&name)
            .left_margin(self.0.side.get() + extra)
            .build();
        table.add(&tag);
        self.0.indents.borrow_mut().push((tag.clone(), extra));
        tag
    }

    /// Sangría francesa de una entrada de bibliografía (081): el margen sigue a la columna, como
    /// [`Self::indent_tag`]. Con sangría negativa, Pango deja el primer renglón en el margen y
    /// corre los siguientes 36 px.
    pub(super) fn colgada_tag(&self) -> gtk::TextTag {
        let table = self.buffer().tag_table();
        if let Some(t) = table.lookup("bibliografia-entrada") {
            // Encima de las etiquetas de renglón creadas después (que fijan su propia sangría).
            t.set_priority(table.size() - 1);
            return t;
        }
        let tag = gtk::TextTag::builder()
            .name("bibliografia-entrada")
            .left_margin(self.0.side.get())
            .indent(-36)
            .pixels_below_lines(6)
            .build();
        table.add(&tag);
        self.0.indents.borrow_mut().push((tag.clone(), 0));
        tag
    }

    /// Centra la columna con márgenes (la vista no se envuelve en otro widget).
    pub(super) fn center(&self) {
        let weak = Rc::downgrade(&self.0);
        let apply = move |width: f64| {
            let Some(i) = weak.upgrade() else { return };
            let side = ((width as i32 - COLUMN) / 2).max(16);
            let text = (width as i32 - 2 * side).clamp(120, COLUMN);
            if i.side.get() == side && i.view.left_margin() == side && i.width.get() == text {
                return;
            }
            i.side.set(side);
            i.width.set(text);
            i.wide.borrow_mut().retain(|w| match w.upgrade() {
                Some(w) => {
                    w.set_size_request(text, -1);
                    true
                }
                None => false,
            });
            i.diagramas
                .borrow_mut()
                .retain(|(w, ancho, alto)| match w.upgrade() {
                    Some(w) => {
                        let (a, h) = crate::diagramas::medida(*ancho, *alto, text);
                        w.set_size_request(a, h);
                        true
                    }
                    None => false,
                });
            i.view.set_left_margin(side);
            i.view.set_right_margin(side);
            let table = i.view.buffer().tag_table();
            if let Some(t) = table.lookup("callout-der") {
                t.set_right_margin(side + 16);
            }
            for n in 1..=super::capas::NIVELES_DER {
                if let Some(t) = table.lookup(&format!("der-{n}")) {
                    t.set_right_margin(side + 16 + n * super::capas::INCRUSTADO_DER);
                }
            }
            // La flechita y su espacio cuelgan a la izquierda del renglón. Sin ancho todavía (al
            // armar la ventana) no se mide (060): medirla carga la letra de la Lectura en el hilo
            // de GTK antes del primer cuadro; vale la estimada hasta la primera disposición.
            if width > 0.0 {
                let flecha = i.view.create_pango_layout(Some("\u{25be} ")).pixel_size().0;
                i.ancho_flecha.set(flecha);
            }
            let flecha = i.ancho_flecha.get();
            for (tag, extra) in i.colgados.borrow().iter() {
                tag.set_left_margin(side + extra - flecha);
                tag.set_indent(-flecha);
            }
            for (tag, extra) in i.indents.borrow().iter() {
                tag.set_left_margin(side + extra);
            }
        };
        let h = self.0.scroller.hadjustment();
        apply(h.page_size());
        // El ancho cambia durante la disposición: cambiar márgenes y etiquetas ahí mismo invalida
        // renglones que GTK está validando (aborta con `onscreen_validated`). Se aplica después.
        let apply = Rc::new(apply);
        h.connect_page_size_notify(move |a| {
            let (apply, w) = (apply.clone(), a.page_size());
            glib::idle_add_local_once(move || apply(w));
        });
    }

    /// Etiqueta de un renglón con la flechita del plegado colgada en el margen: el margen
    /// izquierdo retrocede su ancho y la sangría negativa de Pango devuelve los renglones
    /// siguientes (si el texto se parte) a `extra`. Se crea después de `indent_tag(extra)`, así
    /// gana su margen.
    pub(super) fn colgar_tag(&self, extra: i32) -> gtk::TextTag {
        let name = format!("colgar-{extra}");
        let table = self.buffer().tag_table();
        if let Some(t) = table.lookup(&name) {
            return t;
        }
        let w = self.0.ancho_flecha.get();
        let tag = gtk::TextTag::builder()
            .name(&name)
            .left_margin(self.0.side.get() + extra - w)
            .indent(-w)
            .build();
        table.add(&tag);
        self.0.colgados.borrow_mut().push((tag.clone(), extra));
        tag
    }

    pub(super) fn new_tag(&self, s: &RenderState, tag: gtk::TextTag) -> gtk::TextTag {
        s.buffer.tag_table().add(&tag);
        s.tags.borrow_mut().push(tag.clone());
        tag
    }
}

/// Nombre de la etiqueta de resaltado de un tramo (055).
pub(super) fn nombre_sintaxis(rol: crate::resaltado::Rol, negrita: bool, cursiva: bool) -> String {
    format!(
        "sintaxis-{}{}{}",
        rol.clase(),
        if negrita { "-b" } else { "" },
        if cursiva { "-i" } else { "" }
    )
}
