#!/usr/bin/env bash
# Común a 033 y 034: AT-SPI real y cobertura GTK de lo que no expone acciones.
set -euo pipefail
cd "$(dirname "$0")/.."
spec=${1:?}; us=${2:?}; modo=${3:-}
case "$spec-$us" in
  033-1) pruebas=(editor::galeria_tests::galeria_vacia_videos_y_grupos editor::galeria_tests::galeria_cuatro_layouts_y_visor);;
  033-2) pruebas=(editor::galeria_tests::galeria_cuatro_layouts_y_visor editor::galeria_tests::insertar_galeria_con_el_dialogo);;
  033-3) pruebas=(editor::galeria_tests::galeria_cuatro_layouts_y_visor carrusel::animacion::tests::visor_gif_cambia_cuadros_y_cancela);;
  033-4) pruebas=(editor::galeria_tests::galeria_grande_carga_perezosa editor::galeria_tests::galeria_teclado_y_paginas);;
  034-1) pruebas=(window::galeria_lateral_tests::galeria_lateral_grupos_busqueda_visor_y_embed);;
  034-2) pruebas=(window::galeria_lateral_tests::galeria_lateral_grupos_busqueda_visor_y_embed window::galeria_lateral_tests::galeria_lateral_teclado_y_titulo_fijo);;
  034-3) pruebas=(window::galeria_lateral_tests::galeria_lateral_ir_al_embed_en_nota_grande);;
  *) echo 'Especificación o historia desconocida' >&2; exit 2;;
esac
[[ -z "$modo" || "$modo" == --keep || "$modo" == --manual ]] || { echo 'Uso: lanzador [--keep|--manual]' >&2; exit 2; }
test_root=$(mktemp -d -t "orbital-$spec-us$us-XXXXXX")
PID=''
cleanup() {
  if [[ -n "$PID" ]]; then kill "$PID" 2>/dev/null || true; wait "$PID" 2>/dev/null || true; fi
  if [[ -z "$modo" ]]; then rm -rf -- "$test_root"; else printf 'Artefactos: %s\n' "$test_root"; fi
}
trap cleanup EXIT
export XDG_CONFIG_HOME="$test_root/config" XDG_CACHE_HOME="$test_root/cache"
export ORBITAL_INSTANCIA_PROPIA=1 ORBITAL_TEST_VAULT="$test_root/Bóveda ñandú"
mkdir -p "$ORBITAL_TEST_VAULT/wiki/fotos" "$XDG_CONFIG_HOME" "$XDG_CACHE_HOME"
python3 -I - "$ORBITAL_TEST_VAULT" <<'PY'
import pathlib, struct, sys, zlib
root = pathlib.Path(sys.argv[1])
def chunk(tipo, datos):
    return struct.pack('>I', len(datos)) + tipo + datos + struct.pack('>I', zlib.crc32(tipo + datos))
for i in range(3):
    pixels = (b'\0' + bytes([255, 40 + 50*i, 140]) * 80) * 60
    png = b'\x89PNG\r\n\x1a\n' + chunk(b'IHDR', struct.pack('>IIBBBBB',80,60,8,2,0,0,0)) + chunk(b'IDAT',zlib.compress(pixels)) + chunk(b'IEND',b'')
    (root / f'wiki/fotos/foto-{i}.png').write_bytes(png)
(root/'wiki/galeria.md').write_text('# Galería de prueba\n\n## Uno\n\n![[fotos/foto-0.png]]\n\n## Dos\n\n![[fotos/foto-1.png]]\n\n```galeria\ncarpeta: wiki/fotos\npaginar: 2\n```\n')
PY
find "$ORBITAL_TEST_VAULT" -type f -exec sha256sum '{}' + > "$test_root/fuentes.sha256"
for prueba in "${pruebas[@]}"; do
  timeout 300 cargo test --bin orbital "$prueba" -- --ignored --exact --nocapture 2>&1 | tee "$test_root/${prueba//::/_}.log"
  # Un filtro roto no puede pasar con cero pruebas.
  rg -q 'test result: ok\. 1 passed; 0 failed' "$test_root/${prueba//::/_}.log"
done
cargo build --bin orbital
binario="${CARGO_TARGET_DIR:-target}/debug/orbital"
"$binario" "$ORBITAL_TEST_VAULT" > "$test_root/orbital.log" 2>&1 &
PID=$!
export ORBITAL_PID="$PID"
if ! timeout 120 python3 -I tools/verificar_galerias.py "$spec" "$us"; then cat "$test_root/orbital.log"; exit 1; fi
sha256sum -c "$test_root/fuentes.sha256"
if [[ "$modo" == --manual ]]; then
  printf '%s\n' 'Revisión manual pendiente: recorrer con Tab y Orca los mosaicos, las páginas y el visor; flechas e Inicio/Fin; +/−/0, arrastre y doble clic; I, P y Escape. En 033 revisar Insertar galería y sus cuatro layouts. En 034 revisar búsqueda, tipo, tamaño y E para volver al embed.'
  read -r -p 'Enter para cerrar la instancia propia: ' _
else
  echo 'Automatización completada. Teclado físico, gestos y lector de pantalla: pendientes de revisión manual (--manual).'
fi
