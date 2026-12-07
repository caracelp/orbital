//! Chicago autor-fecha (*Chicago Manual of Style*, 17.ª ed., cap. 15), con términos en español.

use orbital_vault::citas::Localizador;

use super::{
    Resuelto, anio_cita, apellidos_cita, con_punto, doi_o_url, edicion, localizador, titulo_cita,
    unir,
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
            t.texto(" ");
        }
        t.texto(&anio_cita(r.fuente.fecha.as_ref(), r.letra));
        detalle(&mut t, r);
    }
    t.texto(")");
    t
}

/// «, 23» (las páginas van sin término), «, cap. 2», y el sufijo.
fn detalle(t: &mut Texto, r: &Resuelto) {
    if let Some((loc, valor)) = &r.item.localizador {
        t.texto(", ");
        if *loc == Localizador::Pagina {
            t.texto(&valor.replace('-', "–"));
        } else {
            t.texto(&localizador(*loc, valor, true));
        }
    }
    let s = &r.item.sufijo;
    if !s.is_empty() {
        if !s.starts_with([',', ';', '.']) {
            t.texto(", ");
        }
        t.texto(s);
    }
}

fn nombres_cita(t: &mut Texto, f: &Fuente) {
    let (resp, _) = f.responsables();
    if resp.is_empty() {
        titulo_cita(t, f);
    } else {
        t.texto(&apellidos_cita(resp, 4));
    }
}

/// «Pérez, Ana, Luis Gómez y María Ruiz»; con dos, «Sosa, Jorge, y Laura Méndez». Con más de
/// diez, los siete primeros y «et al.».
fn autores(personas: &[Persona]) -> String {
    let lista = if personas.len() > 10 {
        &personas[..7]
    } else {
        personas
    };
    let primero = invertido(&lista[0]);
    let resto: Vec<String> = lista[1..].iter().map(Persona::directo).collect();
    let mut s = match resto.len() {
        0 => primero,
        1 => format!("{primero}, y {}", resto[0]),
        _ => format!("{primero}, {}", unir(&resto, "y")),
    };
    if personas.len() > 10 {
        s.push_str(" et al.");
    }
    s
}

fn invertido(p: &Persona) -> String {
    match p {
        Persona::Individual { nombre, .. } if !nombre.is_empty() => {
            format!("{}, {nombre}", p.apellido_completo())
        }
        _ => p.apellido_completo(),
    }
}

fn directos(personas: &[Persona]) -> String {
    unir(
        &personas.iter().map(Persona::directo).collect::<Vec<_>>(),
        "y",
    )
}

fn en_cursiva(tipo: TipoFuente) -> bool {
    matches!(tipo, TipoFuente::Libro | TipoFuente::Informe)
}

pub(super) fn entrada(f: &Fuente, letra: Option<char>) -> Texto {
    let mut t = Texto::new();
    let (resp, son_editores) = f.responsables();
    let anio = con_punto(&anio_cita(f.fecha.as_ref(), letra));
    if resp.is_empty() {
        titulo(&mut t, f);
        t.texto(" ");
        t.texto(&anio);
    } else {
        let mut nombres = autores(resp);
        if son_editores {
            nombres.push_str(if resp.len() == 1 { ", ed." } else { ", eds." });
        }
        t.texto(&con_punto(&nombres));
        t.texto(" ");
        t.texto(&anio);
        t.texto(" ");
        titulo(&mut t, f);
    }
    resto(&mut t, f, resp);
    let mut enlace = Texto::new();
    if doi_o_url(&mut enlace, f) {
        t.texto(" ");
        t.agregar(&enlace);
        t.texto(".");
    }
    t
}

/// «*Título*.» o ««Título».».
fn titulo(t: &mut Texto, f: &Fuente) {
    let titulo = f.titulo.as_deref().unwrap_or("Sin título");
    if en_cursiva(f.tipo) {
        t.cursiva(titulo);
        t.texto(".");
    } else {
        t.texto(&format!("«{titulo}»."));
    }
}

fn resto(t: &mut Texto, f: &Fuente, resp: &[Persona]) {
    match f.tipo {
        TipoFuente::Libro | TipoFuente::Informe => {
            if !f.traductores.is_empty() {
                t.texto(&format!(" Traducido por {}.", directos(&f.traductores)));
            }
            if let Some(e) = &f.edicion {
                t.texto(&format!(" {}", con_punto(&edicion(e))));
            }
            if let Some(v) = &f.volumen {
                t.texto(&format!(" Vol. {v}."));
            }
            if f.tipo == TipoFuente::Informe
                && let Some(n) = &f.numero_informe
            {
                t.texto(&format!(" Informe n.º {n}."));
            }
            lugar_editorial(t, f, resp);
        }
        TipoFuente::Capitulo | TipoFuente::Ponencia => {
            t.texto(" En ");
            if let Some(c) = &f.contenedor {
                t.cursiva(c);
            }
            if !f.editores.is_empty() && !f.autores.is_empty() {
                t.texto(&format!(", editado por {}", directos(&f.editores)));
            }
            if let Some(p) = &f.paginas {
                t.texto(", ");
                t.texto(&paginas::formatear(p, true, Abreviar::Chicago));
            }
            t.texto(".");
            lugar_editorial(t, f, resp);
        }
        TipoFuente::ArticuloRevista | TipoFuente::ArticuloMagazine => {
            if let Some(c) = &f.contenedor {
                t.texto(" ");
                t.cursiva(c);
                if let Some(v) = &f.volumen {
                    t.texto(&format!(" {v}"));
                }
                if let Some(n) = &f.numero {
                    t.texto(&format!(" ({n})"));
                }
                if let Some(p) = &f.paginas {
                    t.texto(": ");
                    t.texto(&paginas::formatear(p, true, Abreviar::Chicago));
                }
                t.texto(".");
            }
        }
        TipoFuente::ArticuloDiario => {
            if let Some(c) = &f.contenedor {
                t.texto(" ");
                t.cursiva(c);
                if let Some(d) = f.fecha.as_ref().filter(|d| tiene_mes(d)) {
                    t.texto(&format!(", {}", d.larga()));
                }
                t.texto(".");
            }
        }
        TipoFuente::Tesis => {
            let genero = f.genero.as_deref().unwrap_or("Tesis");
            match &f.editorial {
                Some(e) => t.texto(&format!(" {genero}, {}", con_punto(e))),
                None => t.texto(&format!(" {}", con_punto(genero))),
            };
        }
        TipoFuente::PaginaWeb => {
            if let Some(c) = &f.contenedor {
                t.texto(&format!(" {}", con_punto(c)));
            }
            if let Some(d) = f.fecha.as_ref().filter(|d| tiene_mes(d)) {
                t.texto(&format!(" {}.", d.larga()));
            } else if let Some(a) = &f.accedido {
                t.texto(&format!(" Consultado el {}.", a.larga()));
            }
        }
        TipoFuente::Manuscrito => {
            if let Some(g) = &f.genero {
                t.texto(&format!(" {}", con_punto(g)));
            }
        }
    }
}

fn tiene_mes(d: &Fecha) -> bool {
    matches!(d, Fecha::Partes { mes: Some(_), .. })
}

/// « Buenos Aires: Losada.», salvo que la editorial sea el autor institucional.
fn lugar_editorial(t: &mut Texto, f: &Fuente, resp: &[Persona]) {
    let editorial = f
        .editorial
        .as_deref()
        .filter(|e| !matches!(resp, [Persona::Institucional(n)] if n == e));
    match (&f.lugar, editorial) {
        (Some(l), Some(e)) => t.texto(&format!(" {l}: {}", con_punto(e))),
        (None, Some(e)) => t.texto(&format!(" {}", con_punto(e))),
        _ => t,
    };
}
