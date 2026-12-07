# Notas parecidas

Orbital te muestra qué notas de tu bóveda se parecen a la que estás escribiendo, para que
encuentres lo que ya escribiste sobre un tema y lo enlaces. Todo se calcula en tu computadora.

## El panel

`Ctrl+Alt+K`, o «Notas parecidas a la abierta» en la paleta de comandos (`Ctrl+Mayús+P`), abre el
panel en la barra derecha. Muestra hasta 20 notas, de la más parecida a la menos, cada una con un
extracto del fragmento que más se parece. Debajo de la lista, una línea dice cómo se calculó el
parecido.

Arriba podés elegir el alcance:

- **Nota**: compara la nota entera.
- **Sección**: compara solo la sección donde está el cursor y se actualiza cuando lo movés a otra.
  Sirve en notas largas que tocan varios temas. También está en la paleta: «Notas parecidas a esta
  sección».

Enter o un clic abren la nota en el fragmento parecido. El botón de cada fila, la tecla Menú o
`Mayús+F10` abren sus acciones:

- **Insertar enlace**: escribe `[[nota]]` donde está el cursor.
- **Agregar conexión…**: elegís el tipo de relación y, si querés, el motivo. Se agrega a la parte
  de conexiones de la nota abierta, en el formato de las
  [conexiones con tipo](formato-boveda.md).

Las dos se deshacen con `Ctrl+Z`. Funcionan en notas Markdown.

El panel no ocupa nada mientras no lo abrís: el cálculo se prepara la primera vez que lo pedís
y después sigue los cambios de la bóveda.

## Buscar por significado

«Buscar por significado…» en la paleta abre un cuadro donde escribís una frase, por ejemplo
«cómo cuidar plantas de interior», y te lista las notas que más se le parecen, aunque no tengan
esas palabras exactas en el título.

## Cómo se calcula el parecido

Sin nada más, Orbital compara **las palabras en común**: las raíces de las palabras del español
(«perros» y «perro» cuentan como la misma), dándole más peso a las palabras raras de tu bóveda
que a las comunes. No usa la red ni descarga nada.

### El modelo de significado (opcional)

Las palabras en común no alcanzan cuando dos notas dicen lo mismo con otras palabras («hornear un
bizcocho» y «receta de torta»). Para eso, en **Preferencias → Notas parecidas** podés activar
**Usar modelo de significado**:

- Orbital te pide confirmación y descarga una sola vez el modelo
  [`blink-multilingual-64M-int8`](https://huggingface.co/minishlab/blink-multilingual-64M-int8)
  (76 MB) desde Hugging Face. Podés cancelar la descarga: no queda nada a medias.
- Se verifica que los archivos sean exactamente los esperados antes de usarlos.
- No se envía nada de tus notas: el modelo trabaja en tu computadora y sin conexión.
- Con el modelo, el puntaje mezcla mitad palabras en común y mitad significado. La línea de abajo
  del panel dice «Parecido por significado y palabras en común».
- La primera vez calcula un vector por nota y por sección (unos segundos en una bóveda de miles
  de notas). Los guarda en una caché para no repetirlo.
- Si dejás el panel cerrado y no lo usás por 5 minutos, el modelo se descarga de la memoria. Se
  vuelve a cargar solo la próxima vez.

El modelo es multilingüe pero chico. A veces confunde palabras cortas que existen en otros idiomas:
«can» (perro) se le parece más al verbo inglés.

### Preferencias

En **Preferencias → Notas parecidas**:

- **Usar modelo de significado**: activa o apaga el modelo.
- **Carpetas excluidas**: carpetas, separadas por comas, que no se sugieren nunca (por ejemplo
  `plantillas, archivo`).
- **Borrar caché de Notas parecidas**: borra los vectores guardados. Se vuelven a calcular cuando
  hacen falta.
- **Borrar modelo descargado**: borra el modelo y apaga la opción.

## Dónde se guarda

| Qué | Dónde |
|---|---|
| El modelo | `~/.local/share/orbital/modelos/blink-multilingual-64M-int8/` |
| Los vectores de cada bóveda | `~/.cache/orbital/conexiones/` |

Los dos son datos derivados: podés borrarlos cuando quieras.

## Licencia del modelo

El modelo `blink-multilingual-64M-int8` es de [Minish Lab](https://huggingface.co/minishlab) y
se distribuye con la licencia MIT. Orbital no lo incluye: lo descarga a pedido, de una versión
fija.
