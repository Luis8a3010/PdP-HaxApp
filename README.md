# haxball-appversionluih

Cliente de escritorio no oficial para [HaxBall](https://www.haxball.com), centrado en el **análisis de partidas**: replays, estadísticas y consejos para mejorar.

> Estado: visor, estadísticas y consejos funcionando (fases 1 a 3). La evolución entre partidas viene después.

## Esquema de trabajo (propuesta)

| Fase | Resultado |
|---|---|
| 0. Prueba técnica (hecha) | 67 replays `.hbr2` reales leídos; los goles coinciden |
| 1. Visor (lista para probar) | Abrir un replay, reproducirlo y saltar en el tiempo |
| 2. Estadísticas (lista para probar) | Resumen, jugadores y línea de tiempo |
| 3. Consejos (listos para probar) | Recomendaciones enlazadas a la jugada que las justifica |
| 4. Evolución e instalador | Comparación entre partidas y versión instalable |
| Después | Entrar a salas y jugar online |

Detalles en el [documento de diseño](docs/superpowers/specs/2026-12-26-analizador-replays-design.md).

## Usarlo desde el código

Hace falta Node.js 22 o posterior y Windows 10 u 11 de 64 bits.

```powershell
npm install
npm run dev
```

| Comando | Qué hace |
|---|---|
| `npm run dist` | Crea el ejecutable portable en `dist/` |
| `npm test` | Pruebas del lector, las estadísticas, los consejos, la biblioteca y el visor |
| `npm run test:e2e` | Pruebas de la app completa |
| `npm run typecheck` | Comprueba los tipos |

Los replays reales no están en el repo porque contienen nicks y chat de otras personas. Las pruebas que los necesitan los buscan en `replays-local/` (o en `REPLAYS_DIR`) y se omiten si no están.

## Principios

- Sin hacks ni ventajas sobre otros jugadores.
- Respetar las licencias de los proyectos en los que nos apoyemos.

Este proyecto no está afiliado a HaxBall ni a su autor.
