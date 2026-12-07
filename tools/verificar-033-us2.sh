#!/usr/bin/env bash
# Galería: instancia y archivos propios; sin teclas sintéticas.
set -euo pipefail
exec bash "$(dirname "$0")/verificar-galerias.sh" 033 2 "$@"
