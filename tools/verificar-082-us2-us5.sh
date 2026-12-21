#!/usr/bin/env bash
# Garden (US2–US5) por AT-SPI: instancia propia, bóveda temporal, sin teclado sintético.
# US2 ficha («me gusta», «La vi hoy»); US3 pastillas y búsqueda; US4 Diario; US5 listas.
# La puntuación con estrellas no se expone como valor por AT-SPI: la cubren las pruebas GTK
# (window::garden_tests) con las teclas 0–5.
set -euo pipefail
cd "$(dirname "$0")/.."
test_root=$(mktemp -d -t orbital-082-us25-XXXXXX)
PID=''
stop() {
    if [ -n "$PID" ]; then
        kill "$PID" 2>/dev/null || true
        wait "$PID" 2>/dev/null || true
        PID=''
    fi
}
cleanup() { stop; rm -rf -- "$test_root"; }
trap cleanup EXIT
export XDG_CONFIG_HOME="$test_root/config"
export XDG_CACHE_HOME="$test_root/cache"
export ORBITAL_INSTANCIA_PROPIA=1
export ORBITAL_TEST_VAULT="$test_root/vault"
m="$ORBITAL_TEST_VAULT/wiki/garden/medios"
mkdir -p "$m/peliculas" "$m/libros" "$ORBITAL_TEST_VAULT/wiki/garden/listas" "$ORBITAL_TEST_VAULT/raw" \
    "$XDG_CONFIG_HOME" "$XDG_CACHE_HOME"
cat > "$m/peliculas/Nosferatu (1922).md" <<'NOTE'
---
type: obra
medio: pelicula
title: Nosferatu
anio: 1922
creador: [F. W. Murnau]
puntuacion: 4.5
me-gusta: true
registros: [2026-03-01, 2025-10-31]
---
NOTE
cat > "$m/peliculas/Metropolis (1927).md" <<'NOTE'
---
type: obra
medio: pelicula
title: Metrópolis
anio: 1927
creador: [Fritz Lang]
registros: [2026-02-10]
---
NOTE
cat > "$m/libros/Drácula (1897).md" <<'NOTE'
---
type: obra
medio: libro
title: Drácula
anio: 1897
creador: [Bram Stoker]
registros: [2026-03-05]
---
NOTE
cat > "$ORBITAL_TEST_VAULT/wiki/garden/listas/Terror de los 20.md" <<'NOTE'
---
type: lista-medios
title: Terror de los 20
numerada: true
---
Lo mejor del expresionismo.

1. [[Nosferatu (1922)]] — la escena de la escalera
2. [[Metropolis (1927)]]
3. [[Drácula (1897)]] — el libro detrás de todo
NOTE
CARGO_BUILD_JOBS=1 cargo build --offline
launch() {
    bash -c 'exec -a orbital ./target/debug/orbital "$1"' _ "$ORBITAL_TEST_VAULT" > "$test_root/orbital.log" 2>&1 &
    PID=$!
    export ORBITAL_PID="$PID"
}
phase() {
    if ! python3 -I tools/verificar_082.py "$1"; then
        cat "$test_root/orbital.log"
        exit 1
    fi
}
# Cada fase en una instancia nueva: US3 y US4 cuentan las tres obras de partida.
for f in us3 us4 us5 us2; do
    launch
    phase "$f"
    stop
done
printf '%s\n' 'OK: Garden US2–US5 por AT-SPI.' 'Pendiente: teclado físico y lector de pantalla (Orca).'
