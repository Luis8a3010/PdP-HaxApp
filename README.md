# haxball-appversionluih

Cliente de escritorio no oficial para [HaxBall](https://www.haxball.com), centrado en el **análisis de partidas**: replays, estadísticas y consejos para mejorar.

> Estado: el analizador está completo (fases 1 a 4) y listo para probar. El cliente para jugar está en construcción, en [Rust](cliente/README.md): ya permite buscar salas, jugar, grabar partidas y crear salas propias.

## Esquema de trabajo (propuesta)

| Fase | Resultado |
|---|---|
| 0. Prueba técnica (hecha) | 67 replays `.hbr2` reales leídos; los goles coinciden |
| 1. Visor (lista para probar) | Abrir un replay, reproducirlo y saltar en el tiempo |
| 2. Estadísticas (lista para probar) | Resumen, jugadores y línea de tiempo |
| 3. Consejos (listos para probar) | Recomendaciones enlazadas a la jugada que las justifica |
| 4. Evolución e instalador (listos para probar) | Comparación entre partidas y versión instalable |
| Cliente en Rust, paso 1 (listo para revisar) | Física y replays, idénticos a node-haxball |
| Cliente, pasos 2 y 3 (listos para probar) | Lista de salas, juego, chat, perfiles, ajustes, sonido, captcha y grabación |
| Cliente, paso 4 (listo para probar) | Salas propias: crear, administrar y mapas `.hbs` |
| Cliente, pasos 5 y 6 | Análisis y entrega |

Detalles en el [documento de diseño](docs/superpowers/specs/2026-12-26-analizador-replays-design.md).

## Instalarlo

`npm run dist` crea dos archivos en `dist/`:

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
