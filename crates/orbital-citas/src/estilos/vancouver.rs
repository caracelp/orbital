//! Vancouver (*Citing Medicine*, NLM, 2.ª ed.), con términos en español.

use super::{Resuelto, apellidos_cita, con_punto, edicion, localizador};
use crate::fecha::Fecha;
use crate::fuente::{Fuente, TipoFuente};
use crate::paginas::{self, Abreviar};
use crate::persona::Persona;
use crate::texto::Texto;

pub(super) fn cita(items: &[Resuelto], narrativa: bool) -> Texto {
    let mut t = Texto::new();
    if narrativa && let [r] = items {
        let (resp, _) = r.fuente.responsables();
        if resp.is_empty() {
            super::titulo_cita(&mut t, r.fuente);
        } else {
            t.texto(&apellidos_cita(resp, 3));
        }
        t.texto(" [");
        item(&mut t, r);
        t.texto("]");
        return t;
    }
    let simples = items.iter().all(|r| {
        r.item.prefijo.is_empty() && r.item.localizador.is_none() && r.item.sufijo.is_empty()
    });
    t.texto("[");
    if simples {
        t.texto(&comprimir(items.iter().map(|r| r.numero)));
    } else {
        for (i, r) in items.iter().enumerate() {
            if i > 0 {
                t.texto("; ");
            }
            if !r.item.prefijo.is_empty() {
                t.texto(&r.item.prefijo);
                t.texto(" ");
            }
            item(&mut t, r);
        }
    }
    t.texto("]");
    t
}

fn item(t: &mut Texto, r: &Resuelto) {
    t.texto(&r.numero.to_string());
    if let Some((loc, valor)) = &r.item.localizador {
        t.texto(", ");
        t.texto(&localizador(*loc, valor, false));
    }
    let s = &r.item.sufijo;
    if !s.is_empty() {
        if !s.starts_with([',', ';', '.']) {
            t.texto(", ");
        }
        t.texto(s);
    }
}

/// `1,2,3,5` → `1-3,5`.
fn comprimir(numeros: impl Iterator<Item = usize>) -> String {
    let mut v: Vec<usize> = numeros.collect();
    v.sort_unstable();
    v.dedup();
    let mut partes = Vec::new();
    let mut i = 0;
    while i < v.len() {
        let mut j = i;
        while j + 1 < v.len() && v[j + 1] == v[j] + 1 {
            j += 1;
        }
        if j >= i + 2 {
            partes.push(format!("{}-{}", v[i], v[j]));
        } else {
            for n in &v[i..=j] {
                partes.push(n.to_string());
            }
        }
        i = j + 1;
    }
    partes.join(",")
}

/// «Borges JL»; institucional, tal cual.
fn persona(p: &Persona) -> String {
    let ini = p.iniciales(false);
    if ini.is_empty() {
        p.apellido_completo()
    } else {
        format!("{} {ini}", p.apellido_completo())
    }
}

/// Hasta seis; con más, los seis primeros y «et al.».
fn personas(ps: &[Persona]) -> String {
    let mut s = ps
        .iter()
        .take(6)
        .map(persona)
        .collect::<Vec<_>>()
        .join(", ");
    if ps.len() > 6 {
        s.push_str(", et al");
    }
    s
}

fn anio(f: &Fuente) -> Option<String> {
    f.fecha.as_ref().map(|d| match d {
        Fecha::Partes { anio, .. } => anio.to_string(),
        Fecha::Literal(t) => t.clone(),
    })
}

pub(super) fn entrada(f: &Fuente) -> Texto {
    let mut s = String::new();
    let (resp, son_editores) = f.responsables();
    if !resp.is_empty() {
        s.push_str(&personas(resp));
        if son_editores {
            s.push_str(if resp.len() == 1 {
                ", editor"
            } else {
                ", editores"
            });
        }
        s = con_punto(&s);
        s.push(' ');
    }
    let titulo = f.titulo.as_deref().unwrap_or("Sin título");
    s.push_str(titulo);
    match f.tipo {
        TipoFuente::Tesis => {
            let g = f.genero.as_deref().unwrap_or("tesis").to_lowercase();
            s.push_str(&format!(" [{g}]"));
        }
        TipoFuente::Manuscrito => {
            if let Some(g) = &f.genero {
                s.push_str(&format!(" [{}]", g.to_lowercase()));
            }
        }
        TipoFuente::PaginaWeb => s.push_str(" [Internet]"),
        _ => {}
    }
    s = con_punto(&s);

    let mut enlace: Option<String> = None;
    match f.tipo {
        TipoFuente::Libro | TipoFuente::Informe | TipoFuente::Tesis | TipoFuente::Manuscrito => {
            if !f.traductores.is_empty() {
                let rol = if f.traductores.len() == 1 {
                    "traductor"
                } else {
                    "traductores"
                };
                s.push_str(&format!(" {}, {rol}.", personas(&f.traductores)));
            }
            if let Some(e) = &f.edicion {
                s.push_str(&format!(" {}", con_punto(&edicion(e))));
            }
            publicacion(&mut s, f, resp);
        }
        TipoFuente::Capitulo | TipoFuente::Ponencia => {
            s.push_str(" En:");
            if !f.editores.is_empty() && !f.autores.is_empty() {
                let rol = if f.editores.len() == 1 {
                    "editor"
                } else {
                    "editores"
                };
                s.push_str(&format!(" {}, {rol}.", personas(&f.editores)));
            }
            if let Some(c) = &f.contenedor {
                s.push_str(&format!(" {}", con_punto(c)));
            }
            if let Some(e) = &f.edicion {
                s.push_str(&format!(" {}", con_punto(&edicion(e))));
            }
            publicacion(&mut s, f, resp);
            if let Some(p) = &f.paginas {
                s.push_str(&format!(
                    " p. {}.",
                    paginas::formatear(p, false, Abreviar::Nlm)
                ));
            }
        }
        TipoFuente::ArticuloRevista | TipoFuente::ArticuloMagazine => {
            if let Some(c) = &f.contenedor {
                s.push_str(&format!(" {}", con_punto(c)));
            }
            let mut detalle = anio(f).unwrap_or_default();
            if let Some(v) = &f.volumen {
                detalle.push_str(&format!(";{v}"));
            }
            if let Some(n) = &f.numero {
                detalle.push_str(&format!("({n})"));
            }
            if let Some(p) = &f.paginas {
                detalle.push_str(&format!(":{}", paginas::formatear(p, false, Abreviar::Nlm)));
            }
            if !detalle.is_empty() {
                s.push_str(&format!(" {detalle}."));
            }
            if let Some(d) = &f.doi {
                s.push_str(&format!(" doi:{d}"));
            } else {
                enlace = f.url.clone();
            }
        }
        TipoFuente::ArticuloDiario => {
            if let Some(c) = &f.contenedor {
                s.push_str(&format!(" {}", con_punto(c)));
            }
            if let Some(d) = &f.fecha {
                s.push_str(&format!(" {}.", d.larga()));
            }
            enlace = f.url.clone();
        }
        TipoFuente::PaginaWeb => {
            if let Some(c) = &f.contenedor {
                s.push_str(&format!(" {}", con_punto(c)));
            }
            let mut fecha = anio(f).unwrap_or_default();
            if let Some(a) = &f.accedido {
                if !fecha.is_empty() {
                    fecha.push(' ');
                }
                fecha.push_str(&format!("[citado {}]", a.larga()));
            }
            if !fecha.is_empty() {
                s.push_str(&format!(" {fecha}."));
            }
            enlace = f.url.clone();
        }
    }
    let mut t = Texto::new();
    t.texto(&s);
    if let Some(u) = enlace {
        t.texto(" Disponible en: ");
        t.enlace(&u, &u);
    }
    t
}

/// « Lugar: Editorial; año.», « Editorial; año.» o « año.».
fn publicacion(s: &mut String, f: &Fuente, resp: &[Persona]) {
    let editorial = f
        .editorial
        .as_deref()
        .filter(|e| !matches!(resp, [Persona::Institucional(n)] if n == e));
    let anio = anio(f);
    let pub_ = match (&f.lugar, editorial) {
        (Some(l), Some(e)) => Some(format!("{l}: {e}")),
        (None, Some(e)) => Some(e.to_owned()),
        _ => None,
    };
    match (pub_, anio) {
        (Some(p), Some(a)) => s.push_str(&format!(" {p}; {a}.")),
        (Some(p), None) => s.push_str(&format!(" {}", con_punto(&p))),
        (None, Some(a)) => s.push_str(&format!(" {a}.")),
        (None, None) => {}
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn comprimir() {
        assert_eq!(super::comprimir([1, 2, 3, 5].into_iter()), "1-3,5");
        assert_eq!(super::comprimir([2, 1].into_iter()), "1,2");
    }
}
