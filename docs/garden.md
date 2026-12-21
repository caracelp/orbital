# Garden y Medios

Orbital tiene dos partes. **Ground** es la bóveda de siempre: explorador, editor, grafo, bases.
**Garden** es la parte de arriba, con módulos propios; el primero es **Medios**, un registro de
películas, series, canciones, videojuegos y libros.

## Pasar de una a otra

- El botón de abajo del riel izquierdo (debajo de **Configuración general**) pasa a Garden y
  vuelve. Queda presionado mientras estás en Garden. Atajo: `Ctrl+Alt+Espacio`; en la paleta de
  comandos, «Ir a Garden» o «Volver a Ground».
- Ground queda como lo dejaste: la nota abierta, la vista, la posición y las pestañas.
- Orbital abre en el modo en que cerraste.
- Garden no se arma hasta que entrás por primera vez: si no lo usás, no cuesta nada.
- En Garden, los atajos de la nota (borrar, renombrar…) no hacen nada. Los que llevan a Ground
  (nota nueva, selector rápido, buscar, grafo…) primero vuelven a Ground.

## Medios

Arriba: **Colección**, **Diario** y **Listas**; la búsqueda (título, título original o
autoría), el orden, grilla o lista y **Agregar obra**. Debajo, las pastillas de tipo, el botón
**Filtros** (estado, puntuación mínima, solo las que te gustan, década y géneros) y el contador.

### Agregar una obra

1. **Agregar obra**. Elegí el tipo y completá al menos el título.
2. Opcional: año, autoría, géneros, estado, estrellas, «me gusta» y **Elegir portada…**.
3. **Guardar**. La obra queda en `wiki/garden/medios/<tipo>/Título (Año).md` y la ficha sigue
   abierta para el resto: datos del tipo, fechas, listas y reseña.

La portada se copia dentro de la bóveda (`wiki/garden/medios/portadas/`). Si es más grande que
900 px o pesa más de 300 KB, se guarda reducida; el archivo original no se toca.

### La ficha

Se abre con `Intro` o doble clic sobre una obra. Las estrellas, el «me gusta», el estado y las
fechas se guardan al momento; los campos de texto al salir del campo o con `Intro`; la reseña con
la misma demora que el editor. Si el cuerpo de la nota tiene más que una reseña (títulos, tablas,
bloques), la ficha lo avisa y ofrece **Abrir la nota**.

**Registrar hoy** («La vi hoy», «Lo leí hoy»…) suma la fecha de hoy; si la obra estaba pendiente,
pasa a terminada. Las fechas se pueden agregar a mano y quitar.

### Diario

Los registros del más nuevo al más viejo, agrupados por mes, con el tipo y el año como filtros.
Una obra vista varias veces aparece cada vez, marcada «otra vez».

### Listas

Una lista es una nota con `type: lista-medios`: el primer párrafo es la descripción y la primera
lista Markdown son las obras, en orden. **Numerada** la vuelve un ranking. Se reordena con
`Alt+↑` / `Alt+↓`; cada fila tiene «Quitar de la lista». Desde la ficha o el menú de una obra:
**Agregar a una lista…**.

## En disco

Todo son notas Markdown con propiedades: se pueden leer y editar sin Orbital, usar en Bases y en
consultas, y sincronizar como el resto de la bóveda. El formato completo está en
[formato-boveda.md](formato-boveda.md#garden-medios-y-listas). Las carpetas se cambian en
`.orbital/config.yaml`:

```yaml
garden:
  medios: wiki/garden/medios
  listas: wiki/garden/listas
```
