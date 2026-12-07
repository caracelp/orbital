#!/usr/bin/env python3
"""AT-SPI de galerías: solo el PID del lanzador; las acciones ausentes fallan."""
import os
import runpy
import sys
import time

assert os.environ.get('ORBITAL_PID'), 'Falta ORBITAL_PID'
assert '/orbital-' in os.environ.get('ORBITAL_TEST_VAULT', ''), 'Falta bóveda temporal'
h = runpy.run_path('tools/verificar_004_us4.py')

def buscar(nombre, rol='*', raiz=None):
    print(f'AT-SPI: buscando {nombre}', flush=True)
    limite = time.monotonic() + 15
    while time.monotonic() < limite:
        if raiz is None:
            nodos = h['find_all'](rol, nombre)
        else:
            nodos = [n for n, _ in h['walk'](raiz)
                     if nombre.lower() in (n.get_name() or '').lower()
                     and (rol == '*' or rol in n.get_role_name())]
        visibles = [n for n in nodos if n.get_state_set().contains(h['Atspi'].StateType.SHOWING)]
        if visibles:
            return visibles[0]
        time.sleep(0.1)
    raise AssertionError(f'No aparece: {nombre}')

def activar(nombre):
    n = buscar(nombre, 'button')
    assert h['do_action'](n), f'AT-SPI no pudo accionar {nombre}'

# La selección virtual se prueba con el helper que confirma la nota abierta.
import subprocess
buscar('Contenido de la bóveda')
activar('wiki')
subprocess.run([sys.executable, '-I', 'tools/atspi.py', 'elegir', 'galeria.md'], check=True)
if sys.argv[1] == '034':
    activar('Galería de la nota')
    buscar('Buscar medios por nombre o encabezado')
    buscar('Tipo de medio')
    grilla = buscar('Medios de la nota')
    mosaico = buscar('Imagen 1 de', 'button', grilla)
    assert h['do_action'](mosaico), 'No se pudo abrir el mosaico lateral'
    buscar('Información del archivo (I)', 'button')
    activar('Ir al embed en la nota (E)')
    print('AT-SPI accionó Ir al embed. La posición y el foco se verifican en GTK: GTK 4.24 puede retirar el árbol tras unfullscreen.', flush=True)
else:
    modo = buscar('Modo de vista:', 'button')
    if 'Código' in modo.get_name():
        assert h['do_action'](modo), 'No se pudo pasar a Lectura'
    activar('Imagen 1 de')
    buscar('Información del archivo (I)', 'button')
    activar('Información del archivo (I)')
    buscar('Información del archivo')
    activar('Salir de pantalla completa')
print('AT-SPI: controles y visor accionados; las pruebas GTK cubren grillas, diálogo y teclado en proceso.')
