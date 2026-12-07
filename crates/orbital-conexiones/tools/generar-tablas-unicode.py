#!/usr/bin/env python3
"""Genera src/modelo/unicode.rs: rangos de puntuación (P*) y de «otros» (Cc, Cf, Co, Cs) para el
normalizador y el pretokenizador BERT del modelo (080, R2). Uso desde la raíz del crate:

    python3 -I tools/generar-tablas-unicode.py > src/modelo/unicode.rs
"""
import sys
import unicodedata


def rangos(pred):
    out, ini = [], None
    for cp in range(0x110000):
        si = pred(unicodedata.category(chr(cp)))
        if si and ini is None:
            ini = cp
        elif not si and ini is not None:
            out.append((ini, cp - 1))
            ini = None
    if ini is not None:
        out.append((ini, 0x10FFFF))
    return out


def tabla(nombre, doc, rs):
    print(f"/// {doc}")
    print(f"pub const {nombre}: &[(u32, u32)] = &[")
    for a, b in rs:
        print(f"    (0x{a:X}, 0x{b:X}),")
    print("];")


print("//! Generado por `tools/generar-tablas-unicode.py` con Unicode "
      f"{unicodedata.unidata_version}. No editar a mano.")
print()
tabla("PUNTUACION", "Categorías Pc, Pd, Ps, Pe, Pi, Pf y Po.", rangos(lambda c: c.startswith("P")))
print()
tabla("OTROS", "Categorías Cc, Cf, Co y Cs (se quitan al limpiar el texto).",
      rangos(lambda c: c in ("Cc", "Cf", "Co", "Cs")))
