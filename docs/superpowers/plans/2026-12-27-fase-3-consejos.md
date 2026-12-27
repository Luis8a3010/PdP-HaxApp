# Fase 3: consejos - Plan de implementación

**Goal:** El usuario indica quién es y ve hasta 3 consejos, cada uno con sus jugadas enlazadas.

**Architecture:** `computeTips(data, match, stats, player)` es una función pura. `computeStats` añade lo que falta: el toque que originó cada gol o pérdida y qué equipo tiene el balón en cada fotograma.

**Spec:** `docs/superpowers/specs/2026-12-26-analizador-replays-design.md` (sección "Consejos")

Luis pidió hacer esta fase y detenerse. Evolución, la pantalla de Ajustes y el instalador quedan para la fase 4.

## Decisiones

- **Quién eres:** se elige en la pestaña Consejos y el nick se recuerda. Si en la partida hay exactamente un jugador con un nick recordado, se elige solo.
- **Por delante del balón:** se mide en el último toque antes del gol. En el momento del gol el balón ya está en la portería y todos estarían por delante.
- **Portería tapada:** parte de la portería que tapan los rivales vista desde el balón. Así un portero sobre la línea no cuenta como tapada.
- **Pegado a un compañero:** como mucho un caso por ataque rival, y solo si dura.
- **Compañero libre:** sin rivales cerca y con la línea de pase despejada, en tu último toque antes de perderla.
- **Mínimos:** 3 casos, como pide el diseño, y además una proporción mínima por regla. Tres casos entre cincuenta no justifican un consejo.
- **Orden:** primero los que tienen más casos seguidos de un gol en contra.
- Los umbrales están en `TIP_RULES`, en `src/core/tips/compute.ts`.

## Tareas

1. Reglas con pruebas de situaciones a mano: caso claro, caso contrario, tamaño de equipo y datos no disponibles.
2. Ajuste de umbrales con los replays locales.
3. Revisión de una muestra de jugadas reales de cada regla. La que falle se corrige o no se publica.
4. Pestaña Consejos y prueba completa en la app.
5. Ejecutable y documentación.
