//! MLA 9 (*MLA Handbook*, 9.ª ed.), con términos en español.

use orbital_vault::citas::Localizador;

use super::{Resuelto, apellidos_cita, con_punto, edicion, localizador, titulo_cita, unir};
use crate::fecha::Fecha;
use crate::fuente::{Fuente, TipoFuente};
use crate::paginas::{self, Abreviar};
use crate::persona::Persona;
use crate::texto::Texto;

pub(super) fn cita(items: &[Resuelto], narrativa: bool) -> Texto {
    let mut t = Texto::new();
    if narrativa && let [r] = items {
        nombres_cita(&mut t, r.fuente);
        let mut d = Texto::new();
        detalle(&mut d, r);
        if !d.is_empty() {
            t.texto(" (");
            t.agregar(&d);
            t.texto(")");
        }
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
        let mut d = Texto::new();
        detalle(&mut d, r);
        if !r.item.sin_autor || d.is_empty() {
            nombres_cita(&mut t, r.fuente);
            if !d.is_empty() {
                t.texto(" ");
            }
        }
        t.agregar(&d);
    }
    t.texto(")");
    t
}

/// «23», «cap. 2» y el sufijo (MLA no lleva año en la cita).
fn detalle(t: &mut Texto, r: &Resuelto) {
    if let Some((loc, valor)) = &r.item.localizador {
        if *loc == Localizador::Pagina {
            t.texto(&valor.replace('-', "–"));
        } else {
            t.texto(&localizador(*loc, valor, true));
        }
    }
    let s = &r.item.sufijo;
    if !s.is_empty() {
        if !t.is_empty() && !s.starts_with([',', ';', '.']) {
            t.texto(", ");
        }
        t.texto(if t.is_empty() {
            s.trim_start_matches([',', ' '])
        } else {
            s
        });
    }
}

fn nombres_cita(t: &mut Texto, f: &Fuente) {
    let (resp, _) = f.responsables();
    if resp.is_empty() {
        titulo_cita(t, f);
    } else {
        t.texto(&apellidos_cita(resp, 3));
    }
}

/// «Kafka, Franz»; dos: «Sosa, Jorge, y Laura Méndez»; tres o más: «Pérez, Ana, et al.».
fn autores(personas: &[Persona]) -> String {
    let primero = match &personas[0] {
        p @ Persona::Individual { nombre, .. } if !nombre.is_empty() => {
            format!("{}, {nombre}", p.apellido_completo())
        }
        p => p.apellido_completo(),
    };
    match personas.len() {
        1 => primero,
        2 => format!("{primero}, y {}", personas[1].directo()),
        _ => format!("{primero}, et al."),
    }
}

fn en_cursiva(tipo: TipoFuente) -> bool {
    matches!(
        tipo,
        TipoFuente::Libro | TipoFuente::Informe | TipoFuente::Tesis
    )
}

pub(super) fn entrada(f: &Fuente, _letra: Option<char>) -> Texto {
    let mut t = Texto::new();
    let (resp, son_editores) = f.responsables();
    if !resp.is_empty() {
        let mut nombres = autores(resp);
        if son_editores {
            nombres.push_str(if resp.len() == 1 {
                ", editor"
            } else {
                ", editores"
            });
        }
        t.texto(&con_punto(&nombres));
        t.texto(" ");
    }
    let titulo = f.titulo.as_deref().unwrap_or("Sin título");
    if en_cursiva(f.tipo) {
        t.cursiva(titulo);
        t.texto(".");
    } else {
        t.texto(&format!("«{titulo}»."));
    }

    // Los elementos del contenedor, separados por comas y con un punto al final.
    let mut contenedor: Option<&str> = None;
    let mut elementos: Vec<String> = Vec::new();
    let mut fecha_aparte = false;
    let anio = || f.fecha.as_ref().map(fecha_mla);
    let editorial = f
        .editorial
        .clone()
        .filter(|e| !matches!(resp, [Persona::Institucional(n)] if n == e));
    match f.tipo {
        TipoFuente::Libro | TipoFuente::Informe => {
            if !f.traductores.is_empty() {
                elementos.push(format!("Traducido por {}", directos(&f.traductores)));
            }
            if let Some(e) = &f.edicion {
                elementos.push(edicion(e));
            }
            if let Some(v) = &f.volumen {
                elementos.push(format!("vol. {v}"));
            }
            elementos.extend(editorial);
            elementos.extend(anio());
        }
        TipoFuente::Capitulo | TipoFuente::Ponencia => {
            contenedor = f.contenedor.as_deref();
            if !f.editores.is_empty() && !f.autores.is_empty() {
                elementos.push(format!("editado por {}", directos(&f.editores)));
            }
            if let Some(e) = &f.edicion {
                elementos.push(edicion(e));
            }
            elementos.extend(editorial);
            elementos.extend(anio());
            elementos.extend(paginas_mla(f));
        }
        TipoFuente::ArticuloRevista | TipoFuente::ArticuloMagazine | TipoFuente::ArticuloDiario => {
            contenedor = f.contenedor.as_deref();
            if let Some(v) = &f.volumen {
                elementos.push(format!("vol. {v}"));
            }
            if let Some(n) = &f.numero {
                elementos.push(format!("n.º {n}"));
            }
            elementos.extend(anio());
            elementos.extend(paginas_mla(f));
        }
        TipoFuente::Tesis => {
            fecha_aparte = true;
            let genero = f
                .genero
                .as_deref()
                .map(minuscula_inicial)
                .unwrap_or_else(|| "tesis".into());
            match editorial {
                Some(e) => elementos.push(format!("{e}, {genero}")),
                None => elementos.push(genero),
            }
        }
        TipoFuente::PaginaWeb => {
            contenedor = f.contenedor.as_deref();
            elementos.extend(anio());
        }
        TipoFuente::Manuscrito => {
            elementos.extend(f.genero.clone());
            elementos.extend(anio());
        }
    }
    if let Some(enlace) = enlace_mla(f) {
        elementos.push(enlace);
    }

    if fecha_aparte && let Some(a) = anio() {
        t.texto(&format!(" {a}."));
    }
    if contenedor.is_some() || !elementos.is_empty() {
        t.texto(" ");
        if let Some(c) = contenedor {
            t.cursiva(c);
            if !elementos.is_empty() {
                t.texto(", ");
            }
        }
        // El enlace (el último elemento, si lo hay) va como enlace.
        let url = enlace_url(f);
        let n = elementos.len();
        for (i, e) in elementos.iter().enumerate() {
            if i > 0 {
                t.texto(", ");
            }
            match (&url, i + 1 == n) {
                (Some(u), true) => t.enlace(e, u),
                _ => t.texto(e),
            };
        }
        super::cerrar(&mut t);
    }
    if f.tipo == TipoFuente::PaginaWeb
        && f.fecha.is_none()
        && let Some(a) = &f.accedido
    {
        t.texto(&format!(" Consultado el {}.", a.larga()));
    }
    t
}

fn directos(personas: &[Persona]) -> String {
    unir(
        &personas.iter().map(Persona::directo).collect::<Vec<_>>(),
        "y",
    )
}

fn fecha_mla(d: &Fecha) -> String {
    d.larga()
}

fn paginas_mla(f: &Fuente) -> Option<String> {
    let p = f.paginas.as_deref()?;
    let pp = if paginas::es_rango(p) { "pp." } else { "p." };
    Some(format!(
        "{pp} {}",
        paginas::formatear(p, true, Abreviar::Mla)
    ))
}

/// El DOI como `https://doi.org/…`; la URL sin `https://`.
fn enlace_mla(f: &Fuente) -> Option<String> {
    if let Some(d) = &f.doi {
        Some(format!("https://doi.org/{d}"))
    } else {
        f.url.as_ref().map(|u| {
            u.trim_start_matches("https://")
                .trim_start_matches("http://")
                .to_owned()
        })
    }
}

fn enlace_url(f: &Fuente) -> Option<String> {
    if let Some(d) = &f.doi {
        Some(format!("https://doi.org/{d}"))
    } else {
        f.url.clone()
    }
}

fn minuscula_inicial(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(p) => p.to_lowercase().chain(c).collect(),
        None => String::new(),
    }
}
