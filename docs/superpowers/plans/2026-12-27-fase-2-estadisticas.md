# Fase 2: estadísticas - Plan de implementación

**Goal:** Cada partida muestra resumen por equipo, tabla de jugadores con mapa de calor y una línea de tiempo con goles, tiros y pérdidas.

**Architecture:** El lector añade los toques al balón. `computeStats` es una función pura que convierte posiciones y toques en eventos y totales. La interfaz solo los muestra.

**Spec:** `docs/superpowers/specs/2026-12-26-analizador-replays-design.md` (secciones "Qué verá el usuario" y "Reglas de las estadísticas")

Luis pidió hacer esta fase y detenerse. Consejos, nicks propios y Evolución quedan para las fases 3 y 4.

## Referencia

Los bots de las salas anuncian goleador, asistencia y goles en propia: 298 goles en los replays locales. Es una referencia independiente para esos tres datos. Pases, tiros, pérdidas y atajadas no se anuncian: se prueban con situaciones creadas a mano y se comprueba que sus totales sean coherentes.

## Decisiones

- **Balón muerto:** en Real Soccer el balón cambia de color mientras espera un saque. Muerto = color distinto al del inicio de la partida, o salto de más de 25 unidades en un fotograma. Si el balón pasa más de la mitad del tiempo con otro color, el mapa usa el color para otra cosa y se ignora.
- **Saque:** la patada que pone el balón en juego inicia una posesión nueva. No puede ser pérdida, pero sí pase.
- **Pérdida:** el rival tiene que conservar el balón al menos 0,5 s. Así un rebote no cuenta.
- **Asistencia:** un rebote en un rival (menos de 0,5 s) no la anula, igual que no cuenta como pérdida. Así lo hacen también los bots de las salas.
- **Tiro:** patada en campo rival cuya trayectoria, con el frenado del balón, llega a la línea de gol en 2 s o menos y pasa entre los postes (a puerta) o a menos de media portería de ellos. Todo gol que no sea en propia cuenta como tiro a puerta.
- **Atajada:** primer toque rival tras un tiro a puerta, si no acaba en gol.
- **Jugadores:** una fila por jugador y equipo. Quien sale y vuelve con el mismo nick sigue en su fila.
- **Datos no disponibles:** con más de un balón no hay estadísticas; sin dos porterías no hay tiros ni atajadas. Se muestra el motivo, nunca un cero.
- Los umbrales están juntos en `RULES`, en `src/core/stats/compute.ts`.

## Tareas

1. **Toques.** `Match.touches: { frame, player, kind: 'kick' | 'contact' }[]`, `ballCount`, `ballDamping`, y `ReplayData.playing`. Los contactos seguidos del mismo jugador se agrupan. Pruebas con replays reales.
2. **Estadísticas.** `computeStats(data, match): MatchStats` con pruebas de situaciones a mano: pase, rebote, pérdida, tiro, atajada, asistencia, gol en propia, saque de banda, pausa, cambio de equipo y mapa sin porterías.
3. **Contraste.** Comparar goleador, asistencia y gol en propia con los anuncios. Objetivo: 95 % de goleadores. Revisar cada diferencia y anotar el resultado en el diseño.
4. **Interfaz.** Pestañas Resumen, Jugadores y Jugadas; mapa de calor y filtro al elegir jugador; línea de tiempo con filtros. Prueba completa en la app.
5. **Cierre.** Revisión independiente, correcciones, ejecutable y README.

## Casos a vigilar

1. Partida sin goles o sin toques: porcentajes sin divisiones entre cero.
2. Jugador que cambia de equipo a mitad de partida.
3. Dos jugadores con el mismo nick a la vez.
4. Partida incompleta que empieza con el marcador ya movido.
5. Calentamientos con otro mapa o sin porterías.
