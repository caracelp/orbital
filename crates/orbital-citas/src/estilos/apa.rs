//! APA 7 (*Publication Manual*, 7.ª ed.), con los términos de la adaptación al español.

use super::{
    Resuelto, anio_cita, apellidos_cita, cerrar, con_punto, doi_o_url, edicion, localizador,
    titulo_cita, titulo_en_cursiva, unir,
};
use crate::fecha::Fecha;
use crate::fuente::{Fuente, TipoFuente};
use crate::paginas::{self, Abreviar};
use crate::persona::Persona;
use crate::texto::Texto;

pub(super) fn cita(items: &[Resuelto], narrativa: bool) -> Texto {
    let mut t = Texto::new();
    if narrativa && let [r] = items {
        nombres_cita(&mut t, r.fuente);
        t.texto(" (");
        t.texto(&anio_cita(r.fuente.fecha.as_ref(), r.letra));
        detalle(&mut t, r);
        t.texto(")");
        return t;
    }
    t.texto("(");
    for (i, r) in items.iter().enumerate() {
        if i > 0 {
            t.texto("; ");
        }
        if !r.item.prefijo.is_empty() {
            t.texto(&r.item.prefijo);
            t.texto(" ");
        }
        if !r.item.sin_autor {
            nombres_cita(&mut t, r.fuente);
            t.texto(", ");
        }
        t.texto(&anio_cita(r.fuente.fecha.as_ref(), r.letra));
        detalle(&mut t, r);
    }
    t.texto(")");
    t
}

/// El localizador y el sufijo de un ítem: «, p. 23, con énfasis».
fn detalle(t: &mut Texto, r: &Resuelto) {
    if let Some((loc, valor)) = &r.item.localizador {
        t.texto(", ");
        t.texto(&localizador(*loc, valor, true));
    }
    sufijo(t, &r.item.sufijo);
}

fn sufijo(t: &mut Texto, s: &str) {
    if s.is_empty() {
        return;
    }
    if !s.starts_with([',', ';', '.']) {
        t.texto(", ");
    }
    t.texto(s);
}

fn nombres_cita(t: &mut Texto, f: &Fuente) {
    let (resp, _) = f.responsables();
    if resp.is_empty() {
        titulo_cita(t, f);
    } else {
        t.texto(&apellidos_cita(resp, 3));
    }
}

/// «Pérez, A., Gómez, L. y Ruiz, M.»; con 21 o más, los primeros 19, «. . .» y el último.
fn autores(personas: &[Persona]) -> String {
    let nombres: Vec<String> = personas.iter().map(invertido).collect();
    if nombres.len() > 20 {
        format!(
            "{}, . . . {}",
            nombres[..19].join(", "),
            nombres.last().expect("hay más de 20")
        )
    } else {
        unir(&nombres, "y")
    }
}

/// «Borges, J. L.»; institucional, tal cual.
fn invertido(p: &Persona) -> String {
    let ini = p.iniciales(true);
    if ini.is_empty() {
        p.apellido_completo()
    } else {
        format!("{}, {ini}", p.apellido_completo())
    }
}

/// «J. L. Borges», para editores y traductores.
fn directo(p: &Persona) -> String {
    let ini = p.iniciales(true);
    if ini.is_empty() {
        p.apellido_completo()
    } else {
        format!("{ini} {}", p.apellido_completo())
    }
}

fn directos(personas: &[Persona]) -> String {
    unir(&personas.iter().map(directo).collect::<Vec<_>>(), "y")
}

/// «(1985)», «(2023, 5 de marzo)», «(s. f.)», «(2020a)».
fn fecha(f: &Fuente, letra: Option<char>) -> String {
    let completa = matches!(
        f.tipo,
        TipoFuente::ArticuloDiario | TipoFuente::ArticuloMagazine | TipoFuente::PaginaWeb
    );
    match (&f.fecha, completa) {
        (Some(d @ Fecha::Partes { anio, .. }), true) => {
            let larga = d.apa();
            match letra {
                Some(l) => format!(
                    "({})",
                    larga.replacen(&anio.to_string(), &format!("{anio}{l}"), 1)
                ),
                None => format!("({larga})"),
            }
        }
        (d, _) => format!("({})", anio_cita(d.as_ref(), letra)),
    }
}

pub(super) fn entrada(f: &Fuente, letra: Option<char>) -> Texto {
    let mut t = Texto::new();
    let (resp, son_editores) = f.responsables();
    if resp.is_empty() {
        // Sin autor: el título va primero.
        titulo(&mut t, f);
        t.texto(" ");
        t.texto(&fecha(f, letra));
        t.texto(".");
    } else {
        let mut nombres = autores(resp);
        if son_editores {
            nombres.push_str(if resp.len() == 1 { " (Ed.)" } else { " (Eds.)" });
        }
        t.texto(&con_punto(&nombres));
        t.texto(" ");
        t.texto(&fecha(f, letra));
        t.texto(". ");
        titulo(&mut t, f);
    }
    resto(&mut t, f, resp);
    t
}

/// El título con lo que lo acompaña dentro de su oración: paréntesis de traductor y edición,
/// corchetes de tesis o manuscrito, y el punto final.
fn titulo(t: &mut Texto, f: &Fuente) {
    let titulo = f.titulo.as_deref().unwrap_or("Sin título");
    if titulo_en_cursiva(f.tipo) {
        t.cursiva(titulo);
    } else {
        t.texto(titulo);
    }
    match f.tipo {
        TipoFuente::Libro | TipoFuente::Informe => {
            let mut partes = Vec::new();
            if !f.traductores.is_empty() {
                let rol = if f.traductores.len() == 1 {
                    "Trad."
                } else {
                    "Trads."
                };
                partes.push(format!("{}, {rol}", directos(&f.traductores)));
            }
            if let Some(e) = &f.edicion {
                partes.push(edicion(e));
            }
            if let Some(v) = &f.volumen {
                partes.push(format!("Vol. {v}"));
            }
            if f.tipo == TipoFuente::Informe
                && let Some(n) = &f.numero_informe
            {
                partes.push(format!("Informe n.º {n}"));
            }
            if !partes.is_empty() {
                t.texto(&format!(" ({})", partes.join("; ")));
            }
            t.texto(".");
        }
        TipoFuente::Tesis => {
            let genero = f.genero.as_deref().unwrap_or("Tesis");
            match &f.editorial {
                Some(e) => t.texto(&format!(" [{genero}, {e}].")),
                None => t.texto(&format!(" [{genero}].")),
            };
        }
        TipoFuente::Manuscrito => {
            if let Some(g) = &f.genero {
                t.texto(&format!(" [{g}]"));
            }
            t.texto(".");
        }
        _ => cerrar(t),
    }
}

/// Lo que sigue al título: contenedor, editorial y DOI o URL.
fn resto(t: &mut Texto, f: &Fuente, resp: &[Persona]) {
    match f.tipo {
        TipoFuente::Capitulo | TipoFuente::Ponencia => {
            t.texto(" En ");
            if !f.editores.is_empty() && !f.autores.is_empty() {
                let rol = if f.editores.len() == 1 { "Ed." } else { "Eds." };
                t.texto(&format!("{} ({rol}), ", directos(&f.editores)));
            }
            if let Some(c) = &f.contenedor {
                t.cursiva(c);
            }
            let mut partes = Vec::new();
            if let Some(e) = &f.edicion {
                partes.push(edicion(e));
            }
            if let Some(v) = &f.volumen {
                partes.push(format!("Vol. {v}"));
            }
            if let Some(p) = &f.paginas {
                let pp = if paginas::es_rango(p) { "pp." } else { "p." };
                partes.push(format!(
                    "{pp} {}",
                    paginas::formatear(p, true, Abreviar::No)
                ));
            }
            if !partes.is_empty() {
                t.texto(&format!(" ({})", partes.join(", ")));
            }
            t.texto(".");
            editorial(t, f, resp);
        }
        TipoFuente::ArticuloRevista | TipoFuente::ArticuloDiario | TipoFuente::ArticuloMagazine => {
            if let Some(c) = &f.contenedor {
                t.texto(" ");
                t.cursiva(c);
                if let Some(v) = &f.volumen {
                    t.texto(", ");
                    t.cursiva(v);
                    if let Some(n) = &f.numero {
                        t.texto(&format!("({n})"));
                    }
                } else if let Some(n) = &f.numero {
                    t.texto(&format!(", ({n})"));
                }
                if let Some(p) = &f.paginas {
                    t.texto(", ");
                    t.texto(&paginas::formatear(p, true, Abreviar::No));
                }
                t.texto(".");
            }
        }
        TipoFuente::Libro | TipoFuente::Informe => editorial(t, f, resp),
        TipoFuente::PaginaWeb => {
            if let Some(c) = &f.contenedor
                && !igual_al_autor(c, resp)
            {
                t.texto(" ");
                t.texto(&con_punto(c));
            }
        }
        TipoFuente::Tesis | TipoFuente::Manuscrito => {}
    }
    let mut enlace = Texto::new();
    if doi_o_url(&mut enlace, f) {
        t.texto(" ");
        t.agregar(&enlace);
    }
}

/// « Losada.», salvo que la editorial sea el mismo autor institucional.
fn editorial(t: &mut Texto, f: &Fuente, resp: &[Persona]) {
    if let Some(e) = &f.editorial
        && !igual_al_autor(e, resp)
    {
        t.texto(" ");
        t.texto(&con_punto(e));
    }
}

fn igual_al_autor(nombre: &str, resp: &[Persona]) -> bool {
    matches!(resp, [Persona::Institucional(n)] if n == nombre)
}
