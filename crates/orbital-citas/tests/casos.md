# Casos de referencia de SC-001 (081)

Copia de los casos revisados de la spec, en un formato que la prueba `casos.rs` lee sin YAML.
Cada fuente es un bloque de líneas `campo: valor` (las personas, una por línea). Cada estilo
es una lista de líneas `clave | cita escrita | cita esperada | entrada esperada`. `*…*` es cursiva.

## fuentes

citekey: kafka1985
csl-type: book
author: Kafka, Franz
translator: Borges, Jorge Luis
title: La metamorfosis
edition: 2
publisher: Losada
publisher-place: Buenos Aires
issued: 1985

citekey: fernandez2018
csl-type: chapter
author: Fernández, Marta
editor: López, Ana
editor: Ruiz, Pedro
title: Memoria y archivo
container-title: Historia oral en América Latina
publisher: Trilce
publisher-place: Montevideo
page: 45-67
issued: 2018

citekey: perez2020
csl-type: article-journal
author: Pérez, Ana
author: Gómez, Luis
author: Ruiz, María
title: La entropía en sistemas abiertos
container-title: Revista de Física
volume: 12
issue: 3
page: 45-67
DOI: 10.1234/rf.2020.3
issued: 2020

citekey: vidal2023
csl-type: article-newspaper
author: Vidal, Clara
title: El agua que falta
container-title: El País
issued: 2023-03-05
URL: https://example.org/agua

citekey: sosa2021
csl-type: paper-conference
author: Sosa, Jorge
author: Méndez, Laura
title: Redes neuronales para el español
container-title: Actas del XII Congreso de Lingüística Computacional
publisher: Universidad Nacional de Córdoba
publisher-place: Córdoba
page: 112-120
issued: 2021

citekey: rivas2019
csl-type: thesis
genre: Tesis doctoral
author: Rivas, Paula
title: Hongos del bosque nativo
publisher: Universidad de Buenos Aires
publisher-place: Buenos Aires
issued: 2019

citekey: oms2022
csl-type: report
author: Organización Mundial de la Salud
title: Informe mundial sobre la salud mental
issued: 2022

citekey: ine2024
csl-type: webpage
author: Instituto Nacional de Estadística
title: Censo 2023: resultados
issued: 2024-02-01
accessed: 2024-03-12
URL: https://example.org/censo

citekey: lida2010
csl-type: book
editor: Lida, Clara E.
title: Historia de la inmigración
publisher: El Colegio de México
publisher-place: México
issued: 2010

citekey: ramirez-sf
csl-type: manuscript
genre: Manuscrito inédito
author: Ramírez, Elena
title: Cuaderno de campo

## apa

kafka1985 | [@kafka1985, p. 23] | (Kafka, 1985, p. 23) | Kafka, F. (1985). *La metamorfosis* (J. L. Borges, Trad.; 2.ª ed.). Losada.
fernandez2018 | [@fernandez2018] | (Fernández, 2018) | Fernández, M. (2018). Memoria y archivo. En A. López y P. Ruiz (Eds.), *Historia oral en América Latina* (pp. 45–67). Trilce.
perez2020 | [@perez2020, p. 23] | (Pérez et al., 2020, p. 23) | Pérez, A., Gómez, L. y Ruiz, M. (2020). La entropía en sistemas abiertos. *Revista de Física*, *12*(3), 45–67. https://doi.org/10.1234/rf.2020.3
vidal2023 | [@vidal2023] | (Vidal, 2023) | Vidal, C. (2023, 5 de marzo). El agua que falta. *El País*. https://example.org/agua
sosa2021 | [@sosa2021] | (Sosa y Méndez, 2021) | Sosa, J. y Méndez, L. (2021). Redes neuronales para el español. En *Actas del XII Congreso de Lingüística Computacional* (pp. 112–120). Universidad Nacional de Córdoba.
rivas2019 | [@rivas2019] | (Rivas, 2019) | Rivas, P. (2019). *Hongos del bosque nativo* [Tesis doctoral, Universidad de Buenos Aires].
oms2022 | [@oms2022] | (Organización Mundial de la Salud, 2022) | Organización Mundial de la Salud. (2022). *Informe mundial sobre la salud mental*.
ine2024 | [@ine2024] | (Instituto Nacional de Estadística, 2024) | Instituto Nacional de Estadística. (2024, 1 de febrero). *Censo 2023: resultados*. https://example.org/censo
lida2010 | [@lida2010] | (Lida, 2010) | Lida, C. E. (Ed.). (2010). *Historia de la inmigración*. El Colegio de México.
ramirez-sf | [@ramirez-sf] | (Ramírez, s. f.) | Ramírez, E. (s. f.). *Cuaderno de campo* [Manuscrito inédito].

## chicago

kafka1985 | [@kafka1985, p. 23] | (Kafka 1985, 23) | Kafka, Franz. 1985. *La metamorfosis*. Traducido por Jorge Luis Borges. 2.ª ed. Buenos Aires: Losada.
fernandez2018 | [@fernandez2018] | (Fernández 2018) | Fernández, Marta. 2018. «Memoria y archivo». En *Historia oral en América Latina*, editado por Ana López y Pedro Ruiz, 45–67. Montevideo: Trilce.
perez2020 | [@perez2020, p. 23] | (Pérez, Gómez y Ruiz 2020, 23) | Pérez, Ana, Luis Gómez y María Ruiz. 2020. «La entropía en sistemas abiertos». *Revista de Física* 12 (3): 45–67. https://doi.org/10.1234/rf.2020.3.
vidal2023 | [@vidal2023] | (Vidal 2023) | Vidal, Clara. 2023. «El agua que falta». *El País*, 5 de marzo de 2023. https://example.org/agua.
sosa2021 | [@sosa2021] | (Sosa y Méndez 2021) | Sosa, Jorge, y Laura Méndez. 2021. «Redes neuronales para el español». En *Actas del XII Congreso de Lingüística Computacional*, 112–20. Córdoba: Universidad Nacional de Córdoba.
rivas2019 | [@rivas2019] | (Rivas 2019) | Rivas, Paula. 2019. «Hongos del bosque nativo». Tesis doctoral, Universidad de Buenos Aires.
oms2022 | [@oms2022] | (Organización Mundial de la Salud 2022) | Organización Mundial de la Salud. 2022. *Informe mundial sobre la salud mental*.
ine2024 | [@ine2024] | (Instituto Nacional de Estadística 2024) | Instituto Nacional de Estadística. 2024. «Censo 2023: resultados». 1 de febrero de 2024. https://example.org/censo.
lida2010 | [@lida2010] | (Lida 2010) | Lida, Clara E., ed. 2010. *Historia de la inmigración*. México: El Colegio de México.
ramirez-sf | [@ramirez-sf] | (Ramírez s. f.) | Ramírez, Elena. s. f. «Cuaderno de campo». Manuscrito inédito.

## mla

kafka1985 | [@kafka1985, p. 23] | (Kafka 23) | Kafka, Franz. *La metamorfosis*. Traducido por Jorge Luis Borges, 2.ª ed., Losada, 1985.
fernandez2018 | [@fernandez2018] | (Fernández) | Fernández, Marta. «Memoria y archivo». *Historia oral en América Latina*, editado por Ana López y Pedro Ruiz, Trilce, 2018, pp. 45–67.
perez2020 | [@perez2020, p. 23] | (Pérez et al. 23) | Pérez, Ana, et al. «La entropía en sistemas abiertos». *Revista de Física*, vol. 12, n.º 3, 2020, pp. 45–67, https://doi.org/10.1234/rf.2020.3.
vidal2023 | [@vidal2023] | (Vidal) | Vidal, Clara. «El agua que falta». *El País*, 5 de marzo de 2023, example.org/agua.
sosa2021 | [@sosa2021] | (Sosa y Méndez) | Sosa, Jorge, y Laura Méndez. «Redes neuronales para el español». *Actas del XII Congreso de Lingüística Computacional*, Universidad Nacional de Córdoba, 2021, pp. 112–20.
rivas2019 | [@rivas2019] | (Rivas) | Rivas, Paula. *Hongos del bosque nativo*. 2019. Universidad de Buenos Aires, tesis doctoral.
oms2022 | [@oms2022] | (Organización Mundial de la Salud) | Organización Mundial de la Salud. *Informe mundial sobre la salud mental*. 2022.
ine2024 | [@ine2024] | (Instituto Nacional de Estadística) | Instituto Nacional de Estadística. «Censo 2023: resultados». 1 de febrero de 2024, example.org/censo.
lida2010 | [@lida2010] | (Lida) | Lida, Clara E., editor. *Historia de la inmigración*. El Colegio de México, 2010.
ramirez-sf | [@ramirez-sf] | (Ramírez) | Ramírez, Elena. «Cuaderno de campo». Manuscrito inédito.

## vancouver

kafka1985 | [@kafka1985, p. 23] | [1, p. 23] | Kafka F. La metamorfosis. Borges JL, traductor. 2.ª ed. Buenos Aires: Losada; 1985.
fernandez2018 | [@fernandez2018] | [1] | Fernández M. Memoria y archivo. En: López A, Ruiz P, editores. Historia oral en América Latina. Montevideo: Trilce; 2018. p. 45-67.
perez2020 | [@perez2020, p. 23] | [1, p. 23] | Pérez A, Gómez L, Ruiz M. La entropía en sistemas abiertos. Revista de Física. 2020;12(3):45-67. doi:10.1234/rf.2020.3
vidal2023 | [@vidal2023] | [1] | Vidal C. El agua que falta. El País. 5 de marzo de 2023. Disponible en: https://example.org/agua
sosa2021 | [@sosa2021] | [1] | Sosa J, Méndez L. Redes neuronales para el español. En: Actas del XII Congreso de Lingüística Computacional. Córdoba: Universidad Nacional de Córdoba; 2021. p. 112-20.
rivas2019 | [@rivas2019] | [1] | Rivas P. Hongos del bosque nativo [tesis doctoral]. Buenos Aires: Universidad de Buenos Aires; 2019.
oms2022 | [@oms2022] | [1] | Organización Mundial de la Salud. Informe mundial sobre la salud mental. 2022.
ine2024 | [@ine2024] | [1] | Instituto Nacional de Estadística. Censo 2023: resultados [Internet]. 2024 [citado 12 de marzo de 2024]. Disponible en: https://example.org/censo
lida2010 | [@lida2010] | [1] | Lida CE, editor. Historia de la inmigración. México: El Colegio de México; 2010.
ramirez-sf | [@ramirez-sf] | [1] | Ramírez E. Cuaderno de campo [manuscrito inédito].
