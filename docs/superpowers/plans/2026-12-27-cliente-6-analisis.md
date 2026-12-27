# Cliente, paso 6: cálculo del análisis - Plan de implementación

**Goal:** Que el cliente en Rust saque de un replay las mismas cifras que el analizador actual, sin pantallas todavía.

**Architecture:** Un crate nuevo, `cliente/analisis`, sin ventana, red, archivos ni reloj. `extract` reproduce el replay con `replays` y guarda de cada partida solo lo que usan las cuentas: el balón, los jugadores, los toques y los goles. `stats`, `tips` y `evolution` son funciones puras sobre eso. `summary` reduce un replay a lo que se guarda de él.

**Tech Stack:** Rust, `nucleo`, `replays`, `serde_json`. Para comparar, Node y el analizador de `src/core`.

**Spec:** `docs/superpowers/specs/2026-12-27-cliente-app-completa-design.md`, apartado «Análisis».

Luis pidió construir este paso y detenerse. No se sube nada.

## Reglas para todo el paso

- Las reglas y los umbrales no cambian: este paso traslada, no mejora. Lo que se encuentre mal en el analizador actual se apunta y se cuenta, no se arregla aquí.
- Un replay es un archivo no fiable: ni cierra el programa ni agota la memoria.
- Los replays de Luis se leen y no se copian al repositorio, ni ellos ni nada sacado de ellos. Las pruebas que se guardan usan las 13 partidas inventadas.

## Piezas

| Archivo | Responsabilidad |
|---|---|
| `cliente/replays/src/lib.rs` | `Replay::apply_next`: aplicar un solo mensaje, para ver la sala justo cuando empieza una partida |
| `cliente/analisis/src/extract.rs` | `extract(&[u8], progress) -> Result<Vec<Match>, Error>` |
| `cliente/analisis/src/stats.rs` | `Stats::of(&Match) -> Option<Stats>` y `heatmap` |
| `cliente/analisis/src/tips.rs` | `checks(&Match, &Stats, player) -> Vec<Check>`: las cinco reglas; `tips(&[Check])`: cuáles merecen consejo |
| `cliente/analisis/src/summary.rs` | `Summary`: partidas sin calentamientos, y su JSON de ida y vuelta |
| `cliente/analisis/src/evolution.rs` | `my_matches`, `modes`, `total_checks`, `trend` |
| `cliente/analisis/src/report.rs`, `src/bin/analizar.rs` | Todas las cifras en JSON y su comparación |
| `cliente/arbitro/analisis.mjs` | Las mismas cifras, según `src/core` |

## Tareas

1. **Extraer.** Mismos fotogramas de inicio y fin, goles, toques y marcador que `src/core/replay/extract.ts`. No se guardan camisetas, avatares ni los demás discos: la pantalla de «Una partida» volverá a simular el replay para dibujarlo. `progress` recibe de 0 a 1 y puede cancelar.
2. **Estadísticas y mapa de calor.** Se trasladan todas las pruebas de `tests/stats`.
3. **Consejos.** Se trasladan las pruebas de `tests/tips`, con los mismos textos.
4. **Resumen y evolución.** Pruebas de `tests/evolution`. El JSON de un resumen se comprueba al leerlo; uno de otra versión o dañado se descarta y se vuelve a calcular.
5. **Comparar.** `analizar --comparar <carpeta> <replay>...` dice en qué cifra está la primera diferencia. Las 13 partidas inventadas quedan como prueba; los 67 replays de Luis se comparan en su PC.
6. **Daños y medidas.** Miles de replays estropeados a propósito, tiempo y memoria.

## Review Focus

- Un replay que empieza o acaba a media partida, en pausa o sin ninguna partida.
- Jugadores que salen y vuelven, cambian de equipo o comparten nick.
- Mapas sin porterías, con varios balones o que usan el color del balón para otra cosa.
- Un archivo pequeño que dice durar horas con la cancha llena.
- Un resumen guardado que alguien editó o quedó a medias.

## Queda para el paso 7

El hilo aparte, guardar los resúmenes en disco, la fecha de cada replay y todas las pantallas.

## Resultado

- **Mismas cifras en los 67 replays de Luis:** 167 partidas, 350 goles, 76.059 toques, 22.204 jugadas, 1.824 fichas de jugador con sus mapas de calor, 313 consejos y la evolución de 335 nicks, sin ninguna diferencia. Los decimales se comparan con doce cifras.
- La primera comparación dio dos diferencias, ya resueltas: un toque en el fotograma que comparten dos partidas seguidas, y el balón transparente, que el analizador actual trata como blanco.
- 5 de las 167 partidas no tienen estadísticas, igual que antes: el mapa no tiene un único balón.
- **Velocidad:** 0,18 s en un replay típico y 0,7 s el más lento; los 67, en 11 s. **Memoria:** 41 MB como mucho entre los seis archivos más grandes.
- **Pruebas:** 67 nuevas. Se cambiaron 20 reglas a propósito y las pruebas detectan 19; la que falta no cambia ningún resultado. 19.500 replays estropeados no cerraron el programa.

Sin comprobar todavía: el programa del cliente no usa este cálculo hasta el paso 7.
