#!/usr/bin/env python3
"""Verificación de Garden (082) sobre la instancia propia. Toda acción ausente falla."""
import os
import runpy
import sys
import time
from pathlib import Path

helpers = runpy.run_path('tools/verificar_004_us4.py')
Atspi = helpers['Atspi']
assert os.environ.get('ORBITAL_PID'), 'Falta ORBITAL_PID'
vault = Path(os.environ['ORBITAL_TEST_VAULT']).resolve()
assert vault.parent.name.startswith('orbital-082-'), 'Bóveda ajena al lanzador'
phase = sys.argv[1]


def wait(check, message, seconds=25):
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        result = check()
        if result:
            return result
        time.sleep(.15)
    raise AssertionError(message)


def visible(node):
    try:
        node.clear_cache()
        return node.get_state_set().contains(Atspi.StateType.SHOWING)
    except Exception:
        return False


def exact(name):
    found = [n for n in helpers['find_all']('*', name)
             if n.get_name() == name and visible(n)]
    found.sort(key=lambda n: 'button' not in n.get_role_name())
    return found[0] if found else None


def click(name):
    node = wait(lambda: exact(name), f'No aparece {name}')
    assert helpers['do_action'](node), f'{name} no permite activarse por AT-SPI'


def checked(name):
    node = wait(lambda: exact(name), f'No aparece {name}')
    node.clear_cache()
    estados = node.get_state_set()
    # GTK 4 expone un botón alternable presionado como PRESSED (y a veces CHECKED).
    return estados.contains(Atspi.StateType.PRESSED) or estados.contains(Atspi.StateType.CHECKED)


def campo_de_texto(name):
    found = [n for n in helpers['find_all']('*', name)
             if n.get_name() == name and visible(n) and n.get_editable_text_iface() is not None]
    return found[0] if found else None


def text(name, value):
    node = wait(lambda: campo_de_texto(name), f'No aparece el campo {name}')
    assert helpers['set_text'](node, value), f'{name} no permite editarse por AT-SPI'
    # Los campos de la ficha guardan con Intro («Aplicar») o al salir; se aplica por AT-SPI.
    aplicar = [n for n in helpers['find_all']('*', 'Aplicar') if visible(n)]
    if aplicar:
        helpers['do_action'](aplicar[0])


wait(helpers['get_app'], 'No aparece la instancia de prueba')
if phase == 'alternar':
    wait(lambda: exact('Configuración general'), 'Falta Configuración en el riel')
    assert not checked('Garden'), 'Arranca en Ground'
    assert exact('Agregar obra') is None, 'Garden no se construye al arrancar'
    click('Garden')
    wait(lambda: checked('Garden'), 'El alternador no queda presionado')
    wait(lambda: exact('Agregar obra'), 'No aparece Medios')
    wait(lambda: exact('2 obras'), 'El contador no muestra 2 obras')
    print('OK: Ground → Garden, contador')
    click('Agregar obra')
    text('Título', 'Fausto')
    text('Año', '1926')
    click('Guardar')
    nueva = vault / 'wiki/garden/medios/peliculas/Fausto (1926).md'
    wait(nueva.exists, 'Guardar no creó la obra')
    t = nueva.read_text()
    assert 'type: obra' in t and 'title: Fausto' in t and 'anio: 1926' in t, t
    wait(lambda: exact('3 obras'), 'La colección no se puso al día')
    print('OK: obra nueva')
    click('Garden')
    wait(lambda: not checked('Garden'), 'No vuelve a Ground')
    wait(lambda: exact('Agregar obra') is None, 'Medios sigue visible en Ground')
    click('Garden')
    wait(lambda: checked('Garden'), 'No vuelve a Garden')
    print('OK: Garden → Ground → Garden')
elif phase == 'reabrir':
    wait(lambda: exact('Agregar obra'), 'No reabre en Garden')
    assert checked('Garden')
    print('OK: reabre en Garden')
