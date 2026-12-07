//! Intercambio de registros CSL-JSON.
use crate::{
    fecha::Fecha,
    persona::Persona,
    registro::{Lectura, ProblemaLectura, Registro, Valor},
};
use serde_json::{Value, json};

pub fn leer(texto: &str) -> Lectura {
    let mut out = Lectura::default();
    let values: Vec<Value> = match serde_json::from_str(texto) {
        Ok(v) => v,
        Err(e) => {
            out.problemas.push(ProblemaLectura {
                linea: e.line(),
                clave: None,
                mensaje: e.to_string(),
            });
            return out;
        }
    };
    let lines = entry_lines(texto);
    for (index, value) in values.into_iter().enumerate() {
        match record(&value) {
            Ok(r) => out.registros.push(r),
            Err(e) => out.problemas.push(ProblemaLectura {
                linea: lines.get(index).copied().unwrap_or(1),
                clave: value["id"].as_str().map(str::to_owned),
                mensaje: e,
            }),
        }
    }
    out
}
fn record(v: &Value) -> Result<Registro, String> {
    let clave = v["id"]
        .as_str()
        .map(str::to_owned)
        .or_else(|| v["id"].as_i64().map(|n| n.to_string()))
        .ok_or("Falta id")?;
    let tipo = v["type"].as_str().ok_or("Falta type")?.to_owned();
    let mut campos = Vec::new();
    for (name, value) in v.as_object().ok_or("Se esperaba un objeto")? {
        if matches!(name.as_str(), "id" | "type") {
            continue;
        }
        let field = match name.as_str() {
            "author" | "editor" | "translator" => {
                let mut persons = Vec::new();
                for p in value.as_array().ok_or("Personas: se esperaba una lista")? {
                    persons.push(if let Some(l) = p["literal"].as_str() {
                        Persona::Institucional(l.to_owned())
                    } else {
                        Persona::Individual {
                            apellido: p["family"].as_str().ok_or("Persona sin family")?.to_owned(),
                            nombre: p["given"].as_str().unwrap_or("").into(),
                            particula: p["non-dropping-particle"].as_str().unwrap_or("").into(),
                        }
                    });
                }
                Valor::Personas(persons)
            }
            "issued" | "accessed" => {
                let d = if let Some(t) = value["raw"].as_str().or(value["literal"].as_str()) {
                    Fecha::Literal(t.into())
                } else {
                    let parts = value["date-parts"][0]
                        .as_array()
                        .ok_or("Fecha sin date-parts ni literal")?;
                    let year = parts
                        .first()
                        .and_then(Value::as_i64)
                        .and_then(|n| i32::try_from(n).ok())
                        .ok_or("Año inválido")?;
                    let part = |i: usize, max: u64| -> Result<Option<u8>, String> {
                        parts
                            .get(i)
                            .map(|v| {
                                v.as_u64()
                                    .filter(|n| (1..=max).contains(n))
                                    .map(|n| n as u8)
                                    .ok_or_else(|| "Fecha inválida".into())
                            })
                            .transpose()
                    };
                    Fecha::Partes {
                        anio: year,
                        mes: part(1, 12)?,
                        dia: part(2, 31)?,
                    }
                };
                Valor::Fecha(d)
            }
            _ => {
                let text = match value {
                    Value::String(t) => t.clone(),
                    Value::Number(n) => n.to_string(),
                    _ => return Err(format!("Campo {name}: se esperaba texto o número")),
                };
                Valor::Texto(if name == "DOI" {
                    text.trim_start_matches("https://doi.org/").to_owned()
                } else {
                    text
                })
            }
        };
        campos.push((name.clone(), field));
    }
    Ok(Registro {
        clave,
        tipo,
        campos,
    })
}
pub fn escribir(registros: &[Registro]) -> String {
    let values: Vec<_> = registros
        .iter()
        .map(|r| {
            let mut m = serde_json::Map::new();
            m.insert("id".into(), json!(r.clave));
            m.insert("type".into(), json!(r.tipo));
            for (name, value) in &r.campos {
                m.insert(
                    name.clone(),
                    match value {
                        Valor::Texto(t) => json!(t),
                        Valor::Personas(ps) => Value::Array(
                            ps.iter()
                                .map(|p| match p {
                                    Persona::Institucional(t) => json!({"literal":t}),
                                    Persona::Individual {
                                        apellido,
                                        nombre,
                                        particula,
                                    } => {
                                        let mut p = json!({"family":apellido,"given":nombre});
                                        if !particula.is_empty() {
                                            p["non-dropping-particle"] = json!(particula)
                                        }
                                        p
                                    }
                                })
                                .collect(),
                        ),
                        Valor::Fecha(Fecha::Literal(t)) => json!({"literal":t}),
                        Valor::Fecha(Fecha::Partes { anio, mes, dia }) => {
                            let mut p = vec![i64::from(*anio)];
                            if let Some(m) = mes {
                                p.push(i64::from(*m));
                                if let Some(d) = dia {
                                    p.push(i64::from(*d));
                                }
                            }
                            json!({"date-parts":[p]})
                        }
                    },
                );
            }
            Value::Object(m)
        })
        .collect();
    serde_json::to_string_pretty(&values).expect("Los registros contienen valores JSON válidos")
}

// Posiciones de los objetos del arreglo raíz, respetando cadenas y escapes.
fn entry_lines(text: &str) -> Vec<usize> {
    let mut result = Vec::new();
    let (mut depth, mut line, mut quoted, mut escaped) = (0, 1, false, false);
    for c in text.chars() {
        if c == '\n' {
            line += 1;
        }
        if escaped {
            escaped = false;
            continue;
        }
        if quoted && c == '\\' {
            escaped = true;
            continue;
        }
        if c == '"' {
            quoted = !quoted;
            continue;
        }
        if quoted {
            continue;
        }
        match c {
            '{' | '[' => {
                if c == '{' && depth == 1 {
                    result.push(line);
                }
                depth += 1;
            }
            '}' | ']' => depth -= 1,
            _ => {}
        }
    }
    result
}
