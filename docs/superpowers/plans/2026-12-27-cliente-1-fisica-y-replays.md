# Cliente, paso 1: física y replays - Plan de implementación

**Goal:** Un programa en Rust, sin ventana, que reproduce un `.hbr2` y obtiene exactamente las mismas posiciones y goles que node-haxball.

**Architecture:** `nucleo` contiene el estado de la sala, la física y las reglas, sin red, reloj ni archivos. `replays` descomprime el archivo y aplica cada mensaje en su fotograma. Un árbitro con node-haxball genera una huella por fotograma para comparar.

**Tech Stack:** Rust estable, `libm`, `miniz_oxide`. Árbitro: Node y node-haxball 2.3.1.

**Spec:** `docs/superpowers/specs/2026-12-27-cliente-rust-design.md`

Luis pidió construir este paso y detenerse.

## Reglas para todo el paso

- Exactitud de bits: se comparan los 64 bits de cada número, no valores aproximados. Se conserva el orden de las operaciones del original, también con `-0` y `NaN`.
- Todo archivo es no fiable: un replay dañado da un error, nunca un cierre inesperado. Límites: 100 MB descomprimidos y 24 horas de partida.
- El código se escribe de nuevo. node-haxball (MIT) es la referencia del formato y el árbitro.
- Los replays reales y sus huellas no se suben al repositorio.

## Piezas

| Archivo | Responsabilidad |
|---|---|
| `cliente/nucleo/src/bytes.rs` | Leer y escribir números y textos del protocolo |
| `cliente/nucleo/src/stadium.rs` | Mapas: los 10 oficiales y los personalizados en binario |
| `cliente/nucleo/src/physics.rs` | Un paso de física: discos, paredes, vértices y uniones |
| `cliente/nucleo/src/room.rs` | Sala, jugadores y reglas de la partida |
| `cliente/nucleo/src/event.rs` | Los mensajes que cambian la sala |
| `cliente/replays/src/lib.rs` | Abrir el `.hbr2` y avanzar fotograma a fotograma |
| `cliente/replays/src/bin/reproducir.rs` | Programa de consola: resumen y comparación con el árbitro |
| `cliente/arbitro/*.mjs` | Huellas con node-haxball y partidas inventadas |

## Qué se compara

- **Cada fotograma:** posición, velocidad, gravedad y propiedades de todos los discos; estado, marcador, reloj y pausa; equipo, teclas y contadores de patada de cada jugador.
- **Cada 10 segundos:** la suma de control de la sala completa, la misma que usa el protocolo para detectar desincronizaciones. Obliga a escribir el estado byte a byte igual, y servirá en el paso 2.
- **Al final:** fotograma y equipo de cada gol, contra node-haxball y contra los goles que el propio HaxBall apuntó en el archivo.

## Tareas

1. Árbitro y partidas inventadas: 10 mapas oficiales y uno con curvas, uniones y gravedad.
2. Lectura de bytes, mapas y estado de la sala. Prueba: la suma de control del primer fotograma coincide.
3. Física, reglas y mensajes. Prueba: coinciden las partidas inventadas completas.
4. Los 67 replays reales, y archivos dañados.
5. Documentación.

## Queda para otros pasos

- Escribir `.hbr2`: paso 3, con la grabación. El estado de la sala sí se escribe ya.
- Leer mapas `.hbs`: paso 4.

## Resultado

- 67 de 67 replays reales iguales: 4.641.462 fotogramas, 7.771 sumas de control y 350 goles, sin ninguna diferencia.
- 13 partidas inventadas iguales: los 10 mapas oficiales y 3 variantes de uno con curvas, uniones, gravedad y retroceso.
- 19.500 archivos dañados al azar: ningún cierre inesperado.
