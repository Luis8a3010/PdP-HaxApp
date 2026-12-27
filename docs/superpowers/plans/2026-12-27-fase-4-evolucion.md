# Fase 4: evolución e instalador - Plan de implementación

**Goal:** Ver cómo cambian las estadísticas propias entre partidas comparables, y poder instalar la app.

**Architecture:** El resumen que guarda la biblioteca incluye las estadísticas de cada jugador y la versión de las reglas. Evolución se calcula con funciones puras sobre esos resúmenes, sin volver a leer los replays.

**Spec:** `docs/superpowers/specs/2026-12-26-analizador-replays-design.md` (secciones "Evolución", "Ajustes" y "Construcción")

Luis pidió hacer esta fase y detenerse. Jugar online tendrá su propio diseño.

## Decisiones

- **Versión de las reglas:** si el resumen guardado es de otra versión, se recalcula desde el replay al abrir Evolución, con progreso visible. `SUMMARY_VERSION` sube cada vez que cambian las estadísticas o los consejos.
- **Modo:** mapa y tamaño de equipo (media redondeada). Nunca se mezclan modos.
- **Partidas incompletas:** fuera por defecto, como pide el diseño. Una casilla permite incluirlas, porque las cifras son por cada 10 minutos y muchas grabaciones se cortan antes del final.
- **Etiqueta de incompleta:** un replay que se abre con el reloj a cero tiene el principio, y una partida con ganador está completa aunque se corte después.
- **Mínimo:** 3 minutos jugados. Con menos, las cifras por cada 10 minutos se disparan.
- **Tendencia:** prueba de Mann-Kendall con al menos 5 partidas y 95 % de confianza. Si no llega, se dice que no hay una tendencia clara.
- **Errores acumulados:** las cinco reglas de los consejos sumadas entre todas las partidas del modo.
- **Nicks:** exactos, sin distinguir mayúsculas. Ajustes sugiere los nicks de la biblioteca que contienen uno ya guardado.
- **Instalador:** para el usuario actual, sin pedir permisos de administrador. Desinstalar conserva los replays. Se mantiene la versión portable.

## Tareas

1. Etiqueta de incompleta y resumen con estadísticas por jugador, con versión.
2. Funciones de evolución: partidas propias, modos y tendencia.
3. Pantallas Evolución y Ajustes, y recálculo de resúmenes antiguos.
4. Instalador e icono. Prueba: instalar, usar, desinstalar y comprobar que los datos siguen.
5. Documentación.
