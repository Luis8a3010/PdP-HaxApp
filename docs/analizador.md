# Analizador de HaxBall (la primera versión)

Esta fue la primera app del proyecto, hecha con Electron: solo analiza replays. Todo lo que hace está ahora dentro de [PdP HaxApp](../README.md).

Detalles en el [documento de diseño](superpowers/specs/2026-12-26-analizador-replays-design.md).

## Instalarlo

Desde la raíz del repositorio, `npm run dist` crea dos archivos en `dist/`:

- `Instalar-Analizador-HaxBall-<versión>.exe`: instala la app para el usuario actual, sin permisos de administrador. Desinstalarla conserva los replays guardados.
- `Analizador-HaxBall-<versión>.exe`: versión portable, sin instalación. Usa la misma biblioteca de replays.

Los ejecutables no están firmados, así que Windows puede mostrar un aviso de SmartScreen la primera vez.

## Usarlo desde el código

Hace falta Node.js 22 o posterior y Windows 10 u 11 de 64 bits.

```powershell
npm install
npm run dev
```

| Comando | Qué hace |
|---|---|
| `npm run dist` | Crea el instalador y la versión portable en `dist/` |
| `npm test` | Pruebas del lector, las estadísticas, los consejos, la evolución, la biblioteca y el visor |
| `npm run test:e2e` | Pruebas de la app completa |
| `npm run typecheck` | Comprueba los tipos |

Los replays reales no están en el repo porque contienen nicks y chat de otras personas. Las pruebas que los necesitan los buscan en `replays-local/` (o en `REPLAYS_DIR`) y se omiten si no están.

## Principios

- Sin hacks ni ventajas sobre otros jugadores.
- Respetar las licencias de los proyectos en los que nos apoyemos.

Este proyecto no está afiliado a HaxBall ni a su autor.
