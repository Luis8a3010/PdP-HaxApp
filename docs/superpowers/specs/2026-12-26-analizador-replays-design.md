# Diseño: analizador de replays de HaxBall

- Fecha: 2026-12-26
- Estado: aprobado por Luis el 2026-12-26; fase 0 superada; fases 1, 2 y 3 construidas
- Alcance: primera versión de la app. Jugar online tendrá su propio diseño.

Lo marcado con **(propuesta)** lo decidió Claude y Luis todavía puede cambiarlo.

## Intención

Una app de HaxBall que vaya más allá de las existentes. Luis eligió destacar en el análisis de partidas (replays, estadísticas y consejos para mejorar), con un apartado visual básico, y empezar por el analizador antes que por el juego online.

Los clientes actuales ya ofrecen FPS libres, temas y grabación, y Haxora también muestra estadísticas. La diferencia buscada **(propuesta)**: consejos que enseñan la jugada que los justifica y la evolución del jugador entre partidas.

## Objetivos

1. Abrir un `.hbr2` y entender en un par de minutos qué pasó y qué mejorar.
2. Llegar desde cualquier dato o consejo a la jugada exacta con un clic.
3. Comparar el rendimiento propio entre partidas.
4. Funcionar con replays grabados en la web o en cualquier cliente.

## Fuera de esta versión

- Entrar a salas, jugar o grabar partidas.
- Cuentas, servidor, ranking o compartir en línea.
- Edición de clips y exportación a vídeo.
- Consejos con IA, xG y análisis táctico de equipo.
- macOS, Linux y móvil.

## Lo que sería un fracaso

- Dar consejos falsos o sin una jugada que los respalde.
- Mostrar números que no coinciden con lo que se ve en el replay.
- Subir replays o datos del usuario a internet.
- Incluir ventajas o hacks para partidas en vivo.

## Enfoques considerados

| Orden de construcción | A favor | En contra |
|---|---|---|
| **Analizador primero (elegido por Luis)** | Prueba pronto lo que distingue a la app; sirve con cualquier cliente | Al principio no se puede jugar desde la app |
| Cliente primero | Se juega desde el inicio | Mucho trabajo rehaciendo lo que ya existe |
| Ambos a la vez | Experiencia completa | Más riesgo y más tiempo hasta tener algo usable |

| Forma de leer replays | Decisión |
|---|---|
| **node-haxball (propuesta)** | Licencia MIT, lee `.hbr2` versión 3, simula la física y servirá después para el juego online |
| Lector propio | Obligaría a reproducir la física exacta de HaxBall: demasiado costoso |

## Qué verá el usuario

### Biblioteca (pantalla inicial)

```
+--------------------------------------------------------------+
|  Partidas | Evolución | Ajustes              [Abrir replay]  |
|  +--------------------------------------------------------+  |
|  |           Arrastra aquí tus archivos .hbr2             |  |
|  +--------------------------------------------------------+  |
|  26 dic   Futsal x3     Rojo 3 - 1 Azul   tú: Rojo    Listo  |
|  25 dic   Classic       Rojo 0 - 2 Azul   tú: Azul    Listo  |
+--------------------------------------------------------------+
```

### Partida

```
+--------------------------------------+-----------------------+
|                                      | Resumen Jugadores     |
|               CANCHA                 | Consejos              |
|                                      |                       |
|                                      | Quedaste por delante  |
|                                      | del balón en 3 de 4   |
|                                      | goles recibidos       |
|  > x1   02:31 / 07:00                | [1:12] [2:31] [5:40]  |
|  ---G-----T--G-------T---G---------- |                       |
+--------------------------------------+-----------------------+
```

- **Resumen:** marcador, posesión y comparación entre equipos.
- **Jugadores:** tabla de estadísticas y mapa de calor de cada uno.
- **Consejos:** cada uno con sus jugadas enlazadas.
- **Línea de tiempo:** goles, tiros y pérdidas. Al pulsar un evento, la reproducción empieza 5 segundos antes.
- **Controles:** pausa, velocidad 0.5x, 1x y 2x, y saltos de 5 segundos.

### Evolución

Gráficas por partida de las estadísticas propias, filtradas por mapa y tamaño de equipo. No se mezclan modos distintos. Con menos de 5 partidas comparables se muestran los datos, pero no se afirma ninguna tendencia. Con 5 o más se usa la prueba de Mann-Kendall al 95 %; si no la supera, se dice que no hay una tendencia clara.

Las partidas incompletas quedan fuera salvo que el usuario marque una casilla. Se añadió porque muchas grabaciones reales se cortan antes del final y las cifras ya son por cada 10 minutos.

### Ajustes

Los nicks del usuario, para reconocerlo en cada replay. Si no aparece ninguno o hay varios candidatos, la partida pregunta quién es y permite no elegir a nadie.

## Reglas de las estadísticas (propuesta)

Son definiciones iniciales. Los umbrales estarán en un solo lugar y se ajustarán comparando con replays revisados a mano.

| Dato | Definición inicial |
|---|---|
| Toque | El jugador patea el balón o choca con él |
| Posesión | Desde el toque de un jugador hasta que toca un rival; el balón parado antes del saque no cuenta |
| Pase | Patada de un jugador seguida de un toque de un compañero, sin toque rival entre medias |
| Pérdida | La posesión pasa de un jugador a un rival, salvo tras un tiro |
| Tiro | Patada cuya trayectoria, sin más toques, cruzaría la portería rival o pasaría cerca |
| Atajada | Toque de un rival que evita que un tiro a puerta entre |
| Gol y asistencia | Último toque del equipo que marca, y el compañero que tocó antes sin toque rival; si el último toque es del rival, es gol en propia, salvo que desviara un tiro que ya iba a puerta. Un rebote de menos de 0,5 s en un rival no anula la asistencia |

Casos que debe manejar:

- Un replay con varias partidas: cada una se analiza por separado.
- Un replay que empieza o termina a mitad de partida: se marca como parcial y no entra en Evolución, salvo que el usuario lo pida. Si se grabó desde el saque inicial, o ya hubo un ganador, ese extremo no cuenta como cortado.
- Jugadores que entran, salen o cambian de equipo: solo cuenta el tiempo jugado y las cifras se comparan por minuto.
- Mapas sin porterías reconocibles o con más de un balón: se pueden ver, pero la app avisa de qué estadísticas no están disponibles.
- Pausas: no suman tiempo.
- Balón muerto: en Real Soccer el balón se recoloca en saques de banda, córners y faltas. Un salto brusco de posición corta la posesión y anula el pase o tiro en curso.

## Consejos (propuesta)

Reglas fijas, sin IA. Cada consejo indica qué ocurrió, cuántas veces y sobre cuántas ocasiones, y enlaza las jugadas. Solo aparece con al menos 3 casos. Se muestran como máximo 3 por partida, primero los más relacionados con goles recibidos.

Las cinco reglas iniciales:

1. Estabas más lejos de tu portería que el balón al recibir un gol.
2. Perdiste el balón cerca de tu portería y hubo tiro o gol rival en los 5 segundos siguientes.
3. Tiraste muchas veces con la portería tapada por un rival.
4. Estuviste demasiado cerca de un compañero mientras el rival tenía el balón.
5. Perdiste muchos balones teniendo un compañero libre.

Cada regla declara en qué tamaños de equipo se aplica; las de compañeros no se usan en 1v1. Una regla solo se publica si sus jugadas resultan correctas al revisarlas a mano.

## Construcción (propuesta)

Electron, React, TypeScript y Vite, con Vitest para las pruebas. Empieza solo para Windows 10 y 11 de 64 bits, en español.

```
.hbr2 -> Lector -> Fotogramas y eventos -> Estadísticas -> Consejos
            |                                   |             |
            +-> Visor                           +-> Biblioteca local
```

| Parte | Responsabilidad |
|---|---|
| Lector | Única parte que conoce node-haxball; entrega datos en un formato propio |
| Estadísticas | Funciones puras: reciben fotogramas y eventos, devuelven datos y sus momentos |
| Consejos | Funciones puras: reciben estadísticas y eventos, devuelven consejos con jugadas |
| Visor | Dibuja la cancha y se mueve a un momento dado |
| Biblioteca | Guarda la copia del replay y su análisis en la carpeta de datos de la app |

- El análisis corre fuera de la interfaz para no congelarla, muestra progreso y se puede cancelar.
- Un archivo repetido se reconoce por su contenido y no se duplica.
- Cada análisis guarda la versión de las reglas; si cambian, se recalcula desde el replay.
- Todo queda en el ordenador del usuario, y la app no necesita internet.
- Los replays son archivos ajenos: se leen sin permisos de sistema en la interfaz y se limita su tamaño.
- La versión de node-haxball queda fijada, y se conserva su aviso de licencia.
- No se copia código de clientes GPL o sin licencia.

## Errores

- Archivo dañado o de otra versión: mensaje claro, sin afectar al resto de la biblioteca.
- Fallo a mitad del análisis: el replay se conserva y se puede reintentar.
- Fallo de una estadística: se muestra como no disponible, nunca como cero.

## Fases

| Fase | Resultado | Se da por buena cuando |
|---|---|---|
| 0. Prueba desechable | Leer replays reales con node-haxball sin interfaz | Los goles y el marcador coinciden con la partida, y 10 minutos de juego se procesan en menos de 30 segundos |
| 1. Visor | Abrir, reproducir y saltar en el tiempo | Cancha, jugadores y marcador coinciden con el visor oficial |
| 2. Estadísticas | Resumen, jugadores y línea de tiempo | Coinciden con al menos 3 partidas anotadas a mano |
| 3. Consejos | Las cinco reglas con sus jugadas | Las jugadas enlazadas son correctas al revisarlas |
| 4. Evolución e instalador | Comparación entre partidas y versión instalable | Funciona en un Windows limpio |

Si la fase 0 falla, se vuelve a este diseño antes de seguir.

## Pruebas

- Estadísticas y consejos: situaciones pequeñas creadas a mano, como un pase, un rebote o un gol en propia.
- Lector: replays reales con resultados conocidos. Solo se suben al repo si Luis lo permite, porque contienen nicks y chat.
- App: abrir un replay, analizarlo y saltar a una jugada.

## Resultado de la fase 0 (2026-12-26)

Prueba hecha con 67 replays locales de Luis (1289 minutos), sin subir ninguno:

- Los 67 se leen. Uno no contiene ninguna partida en juego.
- En los 60 que tienen goles, la simulación y las marcas del archivo coinciden en número y momento, con 1 fotograma de diferencia como máximo.
- `goalMarkers` guarda el equipo que **recibe** el gol; `onTeamGoal` da el que **marca**. Se comprobó con el marcador en 7 replays (72 goles). Se usa `onTeamGoal`.
- Los 67 se procesaron en 60 segundos: menos de 1 segundo por cada 10 minutos de juego en la mayoría, y hasta unos 2 en partidas x11.
- Las patadas y los choques con el balón se emiten a máxima velocidad. Los choques se repiten en cada fotograma de contacto, así que hay que agruparlos.
- Basta con cargar `node-haxball/src/api.js` con un reloj propio: no hacen falta `node-datachannel` ni red.
- Retroceder obliga a simular desde el inicio (0,6 a 1,4 segundos). El visor guardará las posiciones para saltar al instante.
- Casi todos los replays son de Real Soccer con 8 jugadores en cancha; hay algunos x11 y uno de futsal.

## Resultado de la fase 2 (2026-12-27)

Los bots de las salas anuncian el autor de cada gol en el chat. Se compararon los 298 goles anunciados en los replays locales:

- **Autor, 274 goles con un solo nombre:** coinciden 273. El otro es un tiro que, según el cálculo, no iba a puerta y tocó un defensa: el bot lo da al que tiró y la app, en propia.
- **Autor, 24 goles desviados:** el bot nombra al que tiró y al que desvió. La app da 15 al primero y 9 en propia, según si el tiro iba a puerta.
- **Asistencias, 253 goles comparables:** coinciden 215. El resto viene de la regla: los bots la dan aunque el rival conserve el balón un rato, y algunos la anulan si pasa mucho tiempo.
- En 1103 minutos no hay contradicciones entre tiros, goles y atajadas.
- Por cada 10 minutos salen de media 119 pases, 81 pérdidas y 8 tiros, sumando los dos equipos.
- **Corrección hecha en la fase 3:** desviar el balón con el cuerpo contaba como ganarlo. Ahora el rival tiene que patearlo o volver a tocarlo. Las pérdidas bajan de 81 a 67 por cada 10 minutos. Las asistencias iguales a las del bot suben de 229 a 233 de 278, contando aquí también los goles desviados.

## Resultado de la fase 3 (2026-12-27)

Claude revisó en imágenes 12 jugadas reales de cada regla, solo el instante señalado. Tres reglas marcaban jugadas injustas y se endurecieron; después se revisaron otras 12 de cada una de esas tres:

| Regla | Qué cambió | Tras revisar |
|---|---|---|
| Por delante del balón | Hay que estar claramente más lejos de la portería que el balón (1/15 del campo) | Bien, con 2 casos dudosos de 12 |
| Pérdida cerca de tu portería | Dejó de contar desvíos con el cuerpo | Bien en la primera muestra; no se repitió tras el cambio |
| Portería tapada | Nada | Bien |
| Pegado a un compañero | No cuenta si cada uno cubre a un rival, ni con el balón cerca de la portería propia | La más discutible: unas 4 de 12 son cercanía sin importancia clara |
| Compañero libre | Más espacio alrededor y línea de pase más ancha | Bien |

- Las proporciones mínimas se ajustaron con 918 fichas de jugador y partida. Sale algún consejo en el 29 % de ellas.
- Con unos pocos goles y tiros por partida, «portería tapada» casi nunca llega a 3 casos. Tendrá más sentido sumando partidas, en Evolución.

## Sin comprobar todavía

- Pases, pérdidas, tiros y atajadas contra partidas anotadas a mano: los bots no los anuncian. Hasta entonces, la fase 2 no se da por cerrada.
- Que las jugadas de los consejos le parezcan correctas a Luis al verlas en movimiento. Hasta entonces, la fase 3 no se da por cerrada.
