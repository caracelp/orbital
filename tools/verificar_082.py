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
elif phase in ('us2', 'us3', 'us4', 'us5'):
    # Las fases de US2–US5 usan la bóveda de verificar-082-us2-us5.sh.
    if not checked('Garden'):
        click('Garden')
    wait(lambda: exact('Agregar obra'), 'No aparece Medios')

    def items(rol, lista):
        nodos = [n for n in helpers['find_all'](rol) if visible(n) and n.get_name() == lista]
        if not nodos:
            return []
        hijos = []
        for n, _ in helpers['walk'](nodos[0]):
            if n.get_role_name() in ('table cell', 'list item') and visible(n) and n.get_name():
                hijos.append(n.get_name())
        return hijos

    def obras():
        return items('table', 'Colección')

    medios = vault / 'wiki/garden/medios'
    if phase == 'us2':
        click('Agregar obra')
        text('Título', 'Fausto')
        click('Guardar')
        nueva = medios / 'peliculas/Fausto.md'
        wait(nueva.exists, 'Guardar no creó la obra')
        wait(lambda: exact('Fausto'), 'La ficha no muestra la obra nueva')
        click('Me gusta')
        wait(lambda: 'me-gusta: true' in nueva.read_text(), '«Me gusta» no se guardó')
        print('OK: «me gusta» desde la ficha')
        click('La vi hoy')
        hoy = time.strftime('%Y-%m-%d')
        wait(lambda: hoy in nueva.read_text(), '«La vi hoy» no registró la fecha')
        print('OK: registro de hoy desde la ficha')
        wait(lambda: any(n.startswith('Fausto,') and 'me gusta' in n for n in obras()),
             'La celda no refleja el «me gusta»')
        print('OK: la grilla se pone al día')
    elif phase == 'us3':
        wait(lambda: len(obras()) == 3, 'Faltan obras en la colección')
        click('Películas')
        wait(lambda: len(obras()) == 2 and all(', película,' in n for n in obras()),
             'La pastilla Películas no filtra')
        print('OK: pastilla Películas:', obras())
        click('Todo')
        wait(lambda: len(obras()) == 3, 'Todo no vuelve a la colección entera')
        busqueda = wait(lambda: campo_de_texto('Buscar en la colección'), 'Falta la búsqueda')
        helpers['set_text'](busqueda, 'murnau')
        wait(lambda: [n.split(',')[0] for n in obras()] == ['Nosferatu'],
             'Buscar por creador no encuentra la obra')
        helpers['set_text'](busqueda, '')
        wait(lambda: len(obras()) == 3, 'Borrar la búsqueda no vuelve a la colección')
        print('OK: búsqueda por creador')
    elif phase == 'us4':
        click('Diario')
        esperado = [
            'Marzo de 2026 · 2',
            '5 de marzo de 2026, Drácula',
            '1 de marzo de 2026, Nosferatu',
            'Febrero de 2026 · 1',
            '10 de febrero de 2026, Metrópolis',
            'Octubre de 2025 · 1',
            '31 de octubre de 2025, Nosferatu',
        ]
        filas = wait(lambda: (f := items('list', 'Diario')) and len(f) >= 7 and f, 'El Diario está vacío')
        for fila, prefijo in zip(filas, esperado):
            assert fila.startswith(prefijo), (fila, prefijo)
        assert filas[2].endswith('otra vez'), filas[2]
        assert not filas[6].endswith('otra vez'), filas[6]
        print('OK: Diario por meses, con «otra vez»')
    elif phase == 'us5':
        click('Listas')
        lista = vault / 'wiki/garden/listas/Terror de los 20.md'
        antes = lista.read_text()
        nodo = wait(lambda: [n for n in helpers['find_all']('list', 'Listas') if visible(n)], 'Faltan las listas')[0]
        assert nodo.get_selection_iface().select_child(0), 'La lista no se puede elegir por AT-SPI'
        filas = wait(lambda: (f := items('list', 'Obras de la lista')) and len(f) == 3 and f,
                     'La lista no muestra sus tres obras')
        assert filas[0].startswith('1. Nosferatu') and filas[2].startswith('3. Drácula'), filas
        print('OK: lista numerada en orden')
        quitar = wait(lambda: [n for n in helpers['find_all']('button', 'Quitar de la lista') if visible(n)],
                      'Falta «Quitar de la lista»')
        assert helpers['do_action'](quitar[1])
        wait(lambda: '[[Metropolis (1927)]]' not in lista.read_text(), 'Quitar no tocó la nota')
        despues = lista.read_text()
        assert 'Lo mejor del expresionismo.' in despues and '[[Nosferatu (1922)]]' in despues, despues
        assert despues.replace('2. [[Drácula (1897)]]', '3. [[Drácula (1897)]]') != antes
        print('OK: quitar una obra conserva el resto de la nota')
