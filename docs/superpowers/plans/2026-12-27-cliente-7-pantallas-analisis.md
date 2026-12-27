# Cliente, paso 7: pantallas de análisis - Plan de implementación

**Goal:** Abrir los replays desde el cliente y ver Tus partidas, Una partida y el resumen en Jugar.

**Architecture:** `library` conoce los replays del disco y sus resúmenes; lee y calcula en un hilo aparte y no sabe nada de la ventana. `film` reproduce un replay con saltos, también sin ventana. `analysis` dibuja las pantallas con las piezas del menú limpio. Las cuentas siguen todas en `cliente/analisis`.

**Tech Stack:** Rust, egui, `analisis`, `replays`, `sha2` (ya estaba en el árbol de dependencias), `rfd`.

**Spec:** `docs/superpowers/specs/2026-12-27-cliente-app-completa-design.md`. Aspecto: «Análisis», «Dentro de Análisis» y «Dentro de una partida» de `docs/superpowers/bocetos/2026-12-27-menu-limpio.html`.

Luis pidió construir este paso y detenerse. No se sube nada.

## Reglas para todo el paso

- Los replays se leen donde están: ni se copian, ni se mueven, ni se borran. Quitar una carpeta de la app no toca la carpeta.
- Un replay dañado se marca en la lista y no detiene a los demás.
- Ninguna cifra sin origen: el acierto de pases es pases buenos entre pases buenos y pérdidas, y se dice; el recorrido va en largos de cancha.
- Mejora o empeora solo si lo dice la prueba estadística de `evolution::trend`.
- El cálculo se detiene mientras se juega en una sala.
- Nada de los replays de Luis entra en el repositorio.

## Piezas

| Archivo | Responsabilidad |
|---|---|
| `analisis/src/evolution.rs` | `my_match`: una partida del usuario aunque sea corta. `my_matches` sigue pidiendo 3 minutos |
| `analisis/src/tips.rs` | `Rule::{name, title, is_common}` para hablar de casos sumados de varias partidas |
| `analisis/src/stats.rs` | `run(&Match, &PlayerStats) -> Option<f64>`: recorrido en largos de cancha |
| `replays/src/lib.rs` | `Replay::{mark, go_to}`: guardar un punto y volver a él |
| `app/src/dates.rs` | Fecha de cada replay, por su nombre o por el archivo, y cómo se lee: hoy, ayer, lunes, 3 mar |
| `app/src/library.rs` | Lista de replays, resúmenes en `analisis.json`, hilo aparte y abrir una partida |
| `app/src/film.rs` | Reproducir: pausa, velocidad, saltos y posiciones intermedias |
| `app/src/analysis.rs` | Partidas, Evolución, Consejos y Abrir replay; y lo que se cuenta en el menú principal |
| `app/src/analysis/game.rs` | Una partida: Replay, Jugadores, Mapa de calor y Consejos |
| `app/src/analysis/charts.rs` | La gráfica de evolución y el mapa de calor |

## Decisiones

- **De dónde salen:** la carpeta de grabaciones siempre, más las carpetas y archivos que Luis añada. Una carpeta se mira sin entrar en sus subcarpetas.
- **Repetidos:** el mismo contenido (SHA-256) sale una vez, para no contar doble.
- **Quién es el usuario:** los nicks de sus perfiles y los que añada con «Soy yo». Si en un equipo hay dos candidatos, no se elige ninguno.
- **`analisis.json`** solo guarda lo que se puede volver a calcular. Si se borra o se daña, se rehace.
- «Grabaciones» del menú principal pasa a ser «Análisis». Abrir la carpeta de grabaciones y grabar todas quedan en «Abrir replay».
- El menú clásico abre estas mismas pantallas con su botón de replays, como ya hace con los ajustes.

## Tareas

1. **Piezas del cálculo** en `analisis` y `replays`, con sus pruebas.
2. **Fechas y biblioteca.** Pruebas: fecha por nombre y por archivo, repetidos, dañados, demasiado grandes, archivos que cambian o desaparecen, índice dañado o de otra versión, cancelar y esperar durante una partida.
3. **Película.** Pruebas: saltar adelante y atrás da el mismo estado que reproducir desde el principio, y no se sale de la partida.
4. **Tus partidas y resumen en Jugar.**
5. **Una partida.**
6. **Prueba en ventana** en varios tamaños con copias de los replays, y medidas contra los límites.

## Review Focus

- Nadie identificado, o dos candidatos con el mismo nick.
- Partidas incompletas: no se dice que ganó ni que perdió.
- Mapas sin porterías o sin un único balón.
- Nicks con símbolos raros o muy largos, y replays sin ninguna partida.
- Empezar a jugar o cerrar el programa a mitad de un cálculo.

## Resultado

- **Mismas cifras que el analizador anterior** en los 67 replays de Luis: 167 partidas y 22.204 jugadas, 0 diferencias.
- **Primera vez con 67 replays:** 13 s, con la lista llenándose desde el principio y un pico de 148 MB. Después salen del índice.
- **Medidas:** programa de 15,1 MB, ventana en 0,94 s, menú en reposo al 0,7 % de un núcleo y 123 MB; viendo una repetición, 131 MB y 10 % de un núcleo; jugando, 110 MB y 12,6 ms de tecla a imagen.
- **En ventana:** probado a 1280×720 y 744×521 con copias de los replays, en el menú limpio, y abierto también desde el clásico.
- Quien solo pasó un momento por un equipo mientras se repartían no sale en la tabla.

Pendiente:

- `ocho_jugadores_con_un_mapa_propio_y_mala_conexion` falla a veces (4 de 7) porque uno de los jugadores simulados no entra en 20 s con un 3 % de pérdida. `red`, `nucleo` y `arbitro` no cambian en este paso. Mirarlo en el paso 9.
- Los nombres en coreano, chino o japonés salen como cuadros: el programa no carga esas letras.
- No se ha probado de principio a fin que una partida recién grabada aparezca sola en la lista.
- Arrastrar archivos y los cuadros de abrir archivo o carpeta no se han probado con el ratón.
