# Cliente, paso 3: para usar a diario - Plan de implementación

**Goal:** Que Luis pueda jugar una semana sin abrir otro cliente.

**Architecture:** `red` aprende a pedir la lista de salas y a grabar lo que confirma el anfitrión. `app` se reparte en pantallas (salas, partida, ajustes) y añade sonido y una ventana aparte para el captcha. El hilo de las teclas no espera a nada de esto.

**Tech Stack:** lo del paso 2, más `ureq` (lista de salas), `cpal` (sonido) y `webview2-com` (captcha).

**Spec:** `docs/superpowers/specs/2026-12-27-cliente-rust-design.md`

Luis pidió construir este paso y detenerse. No se sube nada.

## Reglas para todo el paso

- Todo lo del paso 2 sigue en pie: lo que llega de fuera es no fiable, y las pruebas automáticas solo entran en salas locales.
- El captcha lo resuelve el usuario en la página oficial de HaxBall. La app recoge el permiso que da esa página para esa sala, y nada más.
- Las claves no salen del Administrador de credenciales salvo que Luis pida copiarlas. Nunca se sobrescribe una clave: traer la de la web crea otro perfil.
- Ninguna ayuda para jugar: los atajos solo escriben en el chat.
- Los sonidos se generan en el programa. No se copian los de HaxBall.

## Piezas

| Archivo | Responsabilidad |
|---|---|
| `cliente/replays/src/recorder.rs` | Escribir un `.hbr2` a partir de los mensajes confirmados |
| `cliente/red/src/rooms.rs` | Pedir y leer la lista de salas y la posición aproximada; distancias |
| `cliente/red/src/sync.rs`, `session.rs` | Grabar, avatar, aviso de "escribiendo", extrapolación, permiso del captcha |
| `cliente/app/src/screen.rs` | Pestañas y paso de una pantalla a otra |
| `cliente/app/src/lobby.rs` | Lista de salas: búsqueda, filtros, orden, favoritas |
| `cliente/app/src/playing.rs`, `chat.rs` | La partida; el chat con comandos, menciones e historial |
| `cliente/app/src/options.rs`, `settings.rs`, `keys.rs` | Ajustes, perfiles y teclas |
| `cliente/app/src/sound.rs` | Sonidos generados y su mezcla |
| `cliente/app/src/captcha.rs` | Ventana WebView2 con la página oficial |
| `cliente/app/src/recordings.rs` | Guardar las grabaciones en disco |

## Tareas

1. **Grabación.** `Recorder::new(&Room)`, `event(frame, by, bytes)`, `goal(frame, Team)`, `finish(frames) -> Vec<u8>`. Prueba: volver a grabar las 13 partidas inventadas da el mismo contenido, byte a byte, que el original de node-haxball.
2. **Sesión.** `start_recording`, `stop_recording`, grabación automática por partida, `set_avatar`, `typing`, `set_extrapolation`. Prueba en la sala local: lo grabado se reproduce y acaba en el mismo estado que la sala.
3. **Lista de salas.** `rooms::fetch() -> Result<Vec<Listed>, _>` y `rooms::place()`. Pruebas: lista buena, cortada, con basura y con tamaños mentirosos.
4. **Pantalla de salas.** Filtrar, ordenar, favoritas por nombre, contraseña, versión distinta, enlace directo. La búsqueda ignora mayúsculas y tildes.
5. **Captcha.** `4004` abre la ventana; el permiso se usa para repetir la entrada; cerrar la ventana vuelve a la lista. Prueba: la sala local exige el permiso y una página local hace de oficial.
6. **Chat y perfiles.** Comandos `/avatar`, `/clear_avatar`, `/extrapolation`; menciones con Tab; mensajes anteriores con las flechas; estilos de los anuncios.
7. **Ajustes.** Teclas, imágenes por segundo, pantalla completa, resolución, volumen, atajos de chat, tamaño del chat.
8. **Sonido.** Patada, gol, chat, mención, entrar, salir y público.
9. Prueba larga, medidas, capturas y documentación.

## Review Focus

- Se cae la conexión o se cierra la ventana mientras se graba: la grabación se conserva.
- Ajustes del paso 2 ya guardados: el nick, el avatar y la clave de Luis siguen siendo los mismos.
- Sin tarjeta de sonido, sin WebView2 o sin internet: se puede seguir usando lo demás.
- Una tecla asignada a dos acciones, o un ajuste que deja sin teclas para moverse.
- Nombres de sala larguísimos o con caracteres raros en una lista de más de mil salas.

## Queda fuera

Ver replays dentro del cliente: el diseño lo pide, pero ningún paso lo tenía asignado. De momento se abren con la app anterior.

## Resultado

Diez minutos con la ventana final en una sala local, con unos 95 ms de ping, un 2 % de paquetes perdidos y grabando: 60 comprobaciones contra el anfitrión y ninguna desincronización. node-haxball reproduce esa grabación igual, fotograma a fotograma. Los 67 replays reales siguen iguales.

| Medida, en el PC de Luis | Objetivo | Resultado |
|---|---|---|
| Tamaño del programa | Menos de 40 MB | 13 MB |
| Memoria en partida | Menos de 150 MB | 99 a 112 MB de memoria de trabajo; 152 a 170 MB reservados. Sube por los emojis y el sonido |
| Arranque hasta la primera imagen | Menos de 2 s | 0,2 s |
| FPS | Los del monitor | 120, con el 99 % de las imágenes por debajo de 13 ms |
| De tecla a imagen entregada | No peor que en el paso 2 | 12,5 ms de mediana, igual |

Con una sala local y una página de mentira se probó el captcha completo, cerrarlo a medias y no tener WebView2. También la contraseña equivocada, la conexión perdida mientras se graba, las teclas, los atajos, los comandos, la resolución y la pantalla completa.

### Sin comprobar

- Un captcha real. La página oficial se abre con el nick puesto, pero nadie la ha resuelto desde aquí.
- Cómo suenan los sonidos: se comprobó que se generan sin saturar, no si gustan.
- Crear, borrar y cambiar de perfil desde la pantalla. Guardar y borrar las claves sí tiene prueba.
- Cambiar de auriculares a mitad de partida.
- Un PC modesto y la comparación con otros clientes, pendientes del paso 2.

### Limitaciones conocidas

- Los emojis se ven de un solo color, y las banderas hechas con emojis salen como dos cuadros.
- Los nombres de las teclas siguen el teclado inglés: la Ñ aparece como `Semicolon`.
