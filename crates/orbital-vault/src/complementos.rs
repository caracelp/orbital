//! Autocompletado inteligente: palabras de la nota actual, vocabulario de la bóveda,
//! diccionarios personalizados en `.orbital/diccionarios/` y claves/valores de frontmatter (069).

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;

use crate::fold::fold;

/// Carpeta de diccionarios personalizados dentro de `.orbital/`.
pub const CARPETA_DICCIONARIOS: &str = ".orbital/diccionarios";

/// Una entrada de diccionario personalizado.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EntradaDiccionario {
    /// Texto que se inserta al aceptar la sugerencia.
    pub valor: String,
    /// Descripción breve opcional (se muestra en el popover).
    pub descripcion: String,
    /// Claves normalizadas (término + alias) para coincidir al escribir.
    pub claves: Vec<String>,
}

/// Origen de una sugerencia de autocompletado de palabras.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OrigenComplemento {
    Diccionario,
    NotaActual,
    EnlaceNota,
    Boveda,
}

impl OrigenComplemento {
    pub fn etiqueta(self) -> &'static str {
        match self {
            Self::Diccionario => "Diccionario",
            Self::NotaActual => "En esta nota",
            Self::EnlaceNota => "Enlace a nota",
            Self::Boveda => "En la bóveda",
        }
    }
}

/// Sugerencia lista para mostrar en el popover del editor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SugerenciaComplemento {
    pub etiqueta: String,
    pub detalle: String,
    /// Texto exacto que reemplaza la palabra en curso (p. ej. `término` o `[[Nota]]`).
    pub insercion: String,
    pub origen: OrigenComplemento,
}

/// Parsea un archivo de diccionario (`.txt`, `.tsv`, `.csv`, `.md`, `.yaml`).
///
/// Formatos soportados por línea (se ignoran líneas vacías y comentarios `#`):
/// - `termino`
/// - `termino\tdescripcion` o `termino\tdescripcion\talias1,alias2`
/// - `termino,descripcion` (cuando `es_csv == true`)
/// - `- termino: descripcion` o `termino: descripcion`
pub fn parse_diccionario(texto: &str, es_csv: bool) -> Vec<EntradaDiccionario> {
    let mut out = Vec::new();
    for raw in texto.lines() {
        let mut l = raw.trim();
        if l.is_empty() || l.starts_with('#') || l == "---" {
            continue;
        }
        if let Some(rest) = l.strip_prefix("- ") {
            l = rest.trim();
        }
        let (valor, descripcion, alias_raw) = if l.contains('\t') {
            let mut it = l.split('\t');
            let v = it.next().unwrap_or("").trim();
            let d = it.next().unwrap_or("").trim();
            let a = it.next().unwrap_or("").trim();
            (v, d, a)
        } else if es_csv && let Some((v, d)) = l.split_once(',') {
            (v.trim().trim_matches('"'), d.trim().trim_matches('"'), "")
        } else if let Some((v, d)) = l.split_once(':') {
            (v.trim().trim_matches('"'), d.trim().trim_matches('"'), "")
        } else {
            (l, "", "")
        };
        if valor.is_empty() {
            continue;
        }
        let mut claves = vec![fold(valor)];
        for a in alias_raw.split(',') {
            let af = fold(a.trim());
            if !af.is_empty() && !claves.contains(&af) {
                claves.push(af);
            }
        }
        out.push(EntradaDiccionario {
            valor: valor.to_owned(),
            descripcion: descripcion.to_owned(),
            claves,
        });
    }
    out
}

/// Carga todos los diccionarios de `.orbital/diccionarios/` (en segundo plano).
pub fn cargar_diccionarios(raiz: &Path) -> Vec<EntradaDiccionario> {
    let dir = raiz.join(CARPETA_DICCIONARIOS);
    let Ok(rd) = fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut archivos: Vec<_> = rd
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.is_file())
        .collect();
    archivos.sort();
    let mut out = Vec::new();
    for ruta in archivos {
        let ext = ruta
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase)
            .unwrap_or_default();
        if !matches!(ext.as_str(), "txt" | "tsv" | "csv" | "md" | "yaml" | "yml") {
            continue;
        }
        if let Ok(texto) = fs::read_to_string(&ruta) {
            out.extend(parse_diccionario(&texto, ext == "csv"));
        }
    }
    out
}

/// Extrae palabras únicas de al menos `min_chars` letras del texto de la nota actual.
pub fn extraer_palabras_texto(texto: &str, min_chars: usize) -> Vec<String> {
    let mut vistas: HashSet<String> = HashSet::new();
    let mut out = Vec::new();
    let mut inicio: Option<usize> = None;
    for (idx, ch) in texto.char_indices() {
        let es_palabra = ch.is_alphabetic() || ch == '_' || (inicio.is_some() && ch == '-');
        if es_palabra {
            if inicio.is_none() {
                inicio = Some(idx);
            }
        } else if let Some(a) = inicio.take() {
            let w = texto[a..idx].trim_end_matches('-');
            if w.chars().count() >= min_chars {
                let k = fold(w);
                if vistas.insert(k) {
                    out.push(w.to_owned());
                }
            }
        }
    }
    if let Some(a) = inicio {
        let w = texto[a..].trim_end_matches('-');
        if w.chars().count() >= min_chars {
            let k = fold(w);
            if vistas.insert(k) {
                out.push(w.to_owned());
            }
        }
    }
    out
}

/// Combina y ordena sugerencias de diccionarios, nota actual, enlaces a notas y vocabulario de la
/// bóveda para el prefijo `query` (insensible a mayúsculas y tildes).
pub fn buscar_complementos(
    query: &str,
    diccionario: &[EntradaDiccionario],
    palabras_nota: &[String],
    notas: &[(String, String)],
    vocabulario_boveda: &[String],
    limite: usize,
) -> Vec<SugerenciaComplemento> {
    let q = fold(query.trim());
    if q.chars().count() < 2 {
        return Vec::new();
    }
    let mut vistos: HashSet<String> = HashSet::new();
    let mut prefijos = Vec::new();
    let mut contienen = Vec::new();

    // 1. Diccionarios personalizados
    for e in diccionario {
        // Si ya escribiste exactamente el valor final, no hace falta sugerirlo;
        // si coincidió con un alias (p. ej. `termo` → `termodinámica`), sí sugerirlo.
        if fold(&e.valor) == q {
            continue;
        }
        let es_pref = e.claves.iter().any(|k| k.starts_with(&q));
        let es_cont = !es_pref && e.claves.iter().any(|k| k.contains(&q));
        if (es_pref || es_cont) && vistos.insert(fold(&e.valor)) {
            let sug = SugerenciaComplemento {
                etiqueta: e.valor.clone(),
                detalle: if e.descripcion.is_empty() {
                    OrigenComplemento::Diccionario.etiqueta().to_owned()
                } else {
                    format!("{} · Diccionario", e.descripcion)
                },
                insercion: e.valor.clone(),
                origen: OrigenComplemento::Diccionario,
            };
            if es_pref {
                prefijos.push(sug);
            } else {
                contienen.push(sug);
            }
        }
    }

    // 2. Palabras de la nota actual
    for w in palabras_nota {
        let wf = fold(w);
        if wf == q {
            continue;
        }
        if wf.starts_with(&q) && vistos.insert(wf) {
            prefijos.push(SugerenciaComplemento {
                etiqueta: w.clone(),
                detalle: OrigenComplemento::NotaActual.etiqueta().to_owned(),
                insercion: w.clone(),
                origen: OrigenComplemento::NotaActual,
            });
        }
    }

    // 3. Enlaces internos sugeridos al vuelo (`[[Nota]]`)
    for (etiqueta, destino) in notas {
        let ef = fold(etiqueta);
        let df = fold(destino);
        let es_pref = ef.starts_with(&q) || df.starts_with(&q);
        if es_pref && vistos.insert(format!("[[{df}]]")) {
            prefijos.push(SugerenciaComplemento {
                etiqueta: format!("[[{etiqueta}]]"),
                detalle: OrigenComplemento::EnlaceNota.etiqueta().to_owned(),
                insercion: format!("[[{destino}]]"),
                origen: OrigenComplemento::EnlaceNota,
            });
        }
    }

    // 4. Vocabulario de la bóveda
    for w in vocabulario_boveda {
        let wf = fold(w);
        if wf == q {
            continue;
        }
        if wf.starts_with(&q) && vistos.insert(wf) {
            prefijos.push(SugerenciaComplemento {
                etiqueta: w.clone(),
                detalle: OrigenComplemento::Boveda.etiqueta().to_owned(),
                insercion: w.clone(),
                origen: OrigenComplemento::Boveda,
            });
        }
    }

    prefijos.into_iter().chain(contienen).take(limite).collect()
}

/// Filtra claves o valores de frontmatter YAML desde el mapa `(clave -> valores frecuentes)`.
pub fn filtrar_frontmatter(
    mapa: &HashMap<String, Vec<String>>,
    clave_actual: Option<&str>,
    prefijo: &str,
    limite: usize,
) -> Vec<(String, String)> {
    let q = fold(prefijo.trim());
    let mut out = Vec::new();
    match clave_actual {
        None => {
            let mut claves: Vec<&String> = mapa.keys().collect();
            claves.sort();
            for k in claves {
                let kf = fold(k);
                if q.is_empty() || kf.starts_with(&q) || kf.contains(&q) {
                    out.push((k.clone(), "Propiedad de la bóveda".into()));
                }
            }
        }
        Some(c) => {
            let cf = fold(c);
            if let Some((_, vals)) = mapa.iter().find(|(k, _)| fold(k) == cf) {
                for v in vals {
                    let vf = fold(v);
                    if q.is_empty() || vf.starts_with(&q) || vf.contains(&q) {
                        out.push((v.clone(), format!("Valor de «{c}»")));
                    }
                }
            }
        }
    }
    out.truncate(limite);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diccionario_palabras_y_enlaces_al_vuelo() {
        let dic = parse_diccionario(
            "# glosario\ntermodinámica\tRama de la física\ttermo,td\n- entropía: Medida del desorden\n",
            false,
        );
        assert_eq!(dic.len(), 2);
        let nota = extraer_palabras_texto("La termoquímica estudia el calor en reacciones.", 4);
        let notas = vec![(
            "Termodinámica clásica".into(),
            "Termodinámica clásica".into(),
        )];
        let boveda = vec!["termostato".into()];

        let res = buscar_complementos("termo", &dic, &nota, &notas, &boveda, 8);
        assert!(
            res.iter()
                .any(|s| s.insercion == "termodinámica"
                    && s.origen == OrigenComplemento::Diccionario)
        );
        assert!(res.iter().any(|s| s.insercion == "termoquímica" && s.origen == OrigenComplemento::NotaActual));
        assert!(
            res.iter()
                .any(|s| s.insercion == "[[Termodinámica clásica]]"
                    && s.origen == OrigenComplemento::EnlaceNota)
        );
        assert!(
            res.iter()
                .any(|s| s.insercion == "termostato" && s.origen == OrigenComplemento::Boveda)
        );
    }

    #[test]
    fn frontmatter_sugiere_claves_y_valores() {
        let mut mapa = HashMap::new();
        mapa.insert(
            "estado".into(),
            vec!["borrador".into(), "publicado".into(), "en curso".into()],
        );
        mapa.insert("autor".into(), vec!["Ana".into()]);
        let claves = filtrar_frontmatter(&mapa, None, "est", 8);
        assert_eq!(claves.len(), 1);
        assert_eq!(claves[0].0, "estado");
        let vals = filtrar_frontmatter(&mapa, Some("estado"), "pub", 8);
        assert_eq!(vals.len(), 1);
        assert_eq!(vals[0].0, "publicado");
    }
}
