//! Prepara el modelo de significado (080) desde los archivos bajados a mano, sin red:
//!
//!     cargo run -p orbital-conexiones --example preparar-modelo -- <carpeta con model.safetensors
//!         y tokenizer.json> <destino>
//!
//! Sirve para las pruebas `#[ignore]` de `tests/modelo.rs` (`ORBITAL_MODELO_DIR=<destino>`).

fn main() -> std::io::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let [_, origen, destino] = args.as_slice() else {
        eprintln!("uso: preparar-modelo <origen> <destino>");
        std::process::exit(2);
    };
    let origen = std::path::Path::new(origen);
    let st = std::fs::read(origen.join("model.safetensors"))?;
    let tj = std::fs::read(origen.join("tokenizer.json"))?;
    orbital_conexiones::modelo::preparar(&st, &tj, std::path::Path::new(destino))?;
    println!("Modelo preparado en {destino}");
    Ok(())
}
