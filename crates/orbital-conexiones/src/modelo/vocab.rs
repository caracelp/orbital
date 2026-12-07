//! Vocabulario compacto del modelo (080, R2): `tokenizer.json` (11,6 MB de JSON) se convierte una
//! vez, al descargar, en `vocab.bin`, que se carga sin JSON:
//!
//! ```text
//! "ORBVOC01" | unk (u32 LE) | cantidad (u32 LE)
//! registros: id (u32 LE) | clase (u8: 0 inicio, 1 continuación, 2 agregado) | largo (u16 LE) | bytes
//! ```

use std::io;

use super::wordpiece::{Clase, Tokenizador};

const MAGIA: &[u8; 8] = b"ORBVOC01";

fn invalido(msg: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg.into())
}

/// Convierte el `tokenizer.json` del modelo en `vocab.bin`. Rechaza un tokenizador que no sea el
/// WordPiece con normalizador BERT (en minúsculas y sin quitar tildes) y trozos de 100 que se
/// reimplementa.
pub fn convertir(tokenizer_json: &[u8]) -> io::Result<Vec<u8>> {
    let j: serde_json::Value =
        serde_json::from_slice(tokenizer_json).map_err(|e| invalido(e.to_string()))?;
    let n = &j["normalizer"];
    let normal_ok = n["type"] == "BertNormalizer"
        && n["clean_text"] == true
        && n["handle_chinese_chars"] == true
        && n["strip_accents"] == false
        && n["lowercase"] == true;
    let pre = &j["pre_tokenizer"]["pretokenizers"];
    let pre_ok = pre[0]["type"] == "BertPreTokenizer"
        && pre[1]["type"] == "FixedLength"
        && pre[1]["length"] == 100;
    let m = &j["model"];
    let modelo_ok = m["type"] == "WordPiece"
        && m["continuing_subword_prefix"] == "##"
        && m["max_input_chars_per_word"] == 100;
    if !(normal_ok && pre_ok && modelo_ok) {
        return Err(invalido("tokenizador distinto del esperado"));
    }
    let unk_tok = m["unk_token"]
        .as_str()
        .ok_or_else(|| invalido("sin unk_token"))?;
    let vocab = m["vocab"]
        .as_object()
        .ok_or_else(|| invalido("sin vocabulario"))?;
    let unk = vocab
        .get(unk_tok)
        .and_then(serde_json::Value::as_u64)
        .ok_or_else(|| invalido("unk fuera del vocabulario"))? as u32;

    let mut registros: Vec<(u32, Clase, &str)> = Vec::with_capacity(vocab.len() + 30_002);
    for (tok, id) in vocab {
        let id = id.as_u64().ok_or_else(|| invalido("id no numérico"))? as u32;
        match tok.strip_prefix("##") {
            Some(resto) if !resto.is_empty() => registros.push((id, Clase::Continuacion, resto)),
            _ => registros.push((id, Clase::Inicio, tok)),
        }
    }
    for a in j["added_tokens"].as_array().into_iter().flatten() {
        let (Some(id), Some(tok)) = (a["id"].as_u64(), a["content"].as_str()) else {
            continue;
        };
        if a["normalized"] == true || a["single_word"] == true {
            return Err(invalido("token agregado con opciones no soportadas"));
        }
        registros.push((id as u32, Clase::Agregado, tok));
    }
    registros.sort_unstable_by_key(|r| r.0);

    let mut out = Vec::with_capacity(registros.len() * 12);
    out.extend_from_slice(MAGIA);
    out.extend_from_slice(&unk.to_le_bytes());
    out.extend_from_slice(&(registros.len() as u32).to_le_bytes());
    for (id, clase, tok) in registros {
        let largo = u16::try_from(tok.len()).map_err(|_| invalido("token demasiado largo"))?;
        out.extend_from_slice(&id.to_le_bytes());
        out.push(match clase {
            Clase::Inicio => 0,
            Clase::Continuacion => 1,
            Clase::Agregado => 2,
        });
        out.extend_from_slice(&largo.to_le_bytes());
        out.extend_from_slice(tok.as_bytes());
    }
    Ok(out)
}

/// Lee `vocab.bin` y arma el tokenizador.
pub fn cargar(bytes: &[u8]) -> io::Result<Tokenizador> {
    let corto = || invalido("vocab.bin truncado");
    if bytes.get(..8) != Some(MAGIA.as_slice()) {
        return Err(invalido("vocab.bin con otra cabecera"));
    }
    let u32_en = |i: usize| -> io::Result<u32> {
        let b = bytes.get(i..i + 4).ok_or_else(corto)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    };
    let unk = u32_en(8)?;
    let n = u32_en(12)? as usize;
    let mut tokens = Vec::with_capacity(n);
    let mut i = 16;
    for _ in 0..n {
        let id = u32_en(i)?;
        let clase = match bytes.get(i + 4).ok_or_else(corto)? {
            0 => Clase::Inicio,
            1 => Clase::Continuacion,
            2 => Clase::Agregado,
            _ => return Err(invalido("clase desconocida")),
        };
        let l = bytes.get(i + 5..i + 7).ok_or_else(corto)?;
        let largo = usize::from(u16::from_le_bytes([l[0], l[1]]));
        let tok = bytes.get(i + 7..i + 7 + largo).ok_or_else(corto)?;
        let tok = std::str::from_utf8(tok).map_err(|_| invalido("token no UTF-8"))?;
        tokens.push((tok, id, clase));
        i += 7 + largo;
    }
    if i != bytes.len() {
        return Err(invalido("vocab.bin con datos de más"));
    }
    Ok(Tokenizador::new(tokens, unk))
}

#[cfg(test)]
mod tests {
    use super::*;

    const JSON: &str = r###"{
        "normalizer": {"type": "BertNormalizer", "clean_text": true, "handle_chinese_chars": true,
                       "strip_accents": false, "lowercase": true},
        "pre_tokenizer": {"type": "Sequence", "pretokenizers": [{"type": "BertPreTokenizer"},
                          {"type": "FixedLength", "length": 100}]},
        "model": {"type": "WordPiece", "unk_token": "[UNK]", "continuing_subword_prefix": "##",
                  "max_input_chars_per_word": 100,
                  "vocab": {"[PAD]": 0, "[UNK]": 1, "perro": 2, "##s": 3, "##": 4}},
        "added_tokens": [
            {"id": 0, "content": "[PAD]", "normalized": false, "single_word": false},
            {"id": 1, "content": "[UNK]", "normalized": false, "single_word": false},
            {"id": 5, "content": "一个", "normalized": false, "single_word": false}
        ]
    }"###;

    #[test]
    fn ida_y_vuelta() {
        let bin = convertir(JSON.as_bytes()).unwrap();
        let t = cargar(&bin).unwrap();
        let mut ids = Vec::new();
        t.ids("Perros 一个", &mut ids);
        assert_eq!(ids, [2, 3, 5]);
        assert_eq!(t.unk(), 1);
        // Truncado o con otra cabecera: error, nunca pánico.
        assert!(cargar(&bin[..bin.len() - 1]).is_err());
        assert!(cargar(b"OTRACOSA").is_err());
    }

    #[test]
    fn rechaza_otro_tokenizador() {
        let otro = JSON.replace("\"strip_accents\": false", "\"strip_accents\": true");
        assert!(convertir(otro.as_bytes()).is_err());
    }
}
