#!/usr/bin/env bash
# Garden (US1–US3): instancia propia, bóveda temporal, sin teclado sintético ni bóveda real.
# Fases: alternar Ground/Garden, reabrir en el último modo, agregar una obra y puntuarla.
set -euo pipefail
cd "$(dirname "$0")/.."
test_root=$(mktemp -d -t orbital-082-us1-XXXXXX)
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
mkdir -p "$ORBITAL_TEST_VAULT/wiki/garden/medios/peliculas" "$ORBITAL_TEST_VAULT/raw" "$XDG_CONFIG_HOME" "$XDG_CACHE_HOME"
printf '# Nota común\n\nTexto.\n' > "$ORBITAL_TEST_VAULT/wiki/nota.md"
cat > "$ORBITAL_TEST_VAULT/wiki/garden/medios/peliculas/Nosferatu (1922).md" <<'NOTE'
---
type: obra
medio: pelicula
title: Nosferatu
anio: 1922
puntuacion: 4.5
me-gusta: true
---
La sombra en la escalera.
NOTE
cat > "$ORBITAL_TEST_VAULT/wiki/garden/medios/peliculas/Metropolis (1927).md" <<'NOTE'
---
type: obra
medio: pelicula
title: Metropolis
anio: 1927
---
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
launch
phase alternar
stop
launch
phase reabrir
stop
printf '%s\n' 'OK: Garden por AT-SPI (alternar, reabrir en Garden, obra nueva y puntuación).' \
    'Pendiente: teclado físico y lector de pantalla (Orca).'
