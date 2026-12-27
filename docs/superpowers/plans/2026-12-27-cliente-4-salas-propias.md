# Cliente, paso 4: salas propias - Plan de implementación

**Goal:** Que Luis pueda crear una sala con la app, administrarla y jugar en ella con sus mapas.

**Architecture:** El anfitrión se separa en dos piezas. `host.rs` lleva la partida que manda y no conoce la red ni el reloj, igual que `sync.rs`. `hosting.rs` habla con el servidor de HaxBall y con cada jugador. El propio Luis juega en su sala como un jugador más, por un canal que no sale del programa: así la predicción, la grabación, los avisos y el dibujo son los mismos que en una sala ajena.

**Tech Stack:** lo del paso 3, más `rfd` (la ventana de Windows para elegir archivos).

**Spec:** `docs/superpowers/specs/2026-12-27-cliente-rust-design.md`

Luis pidió construir este paso y detenerse. No se sube nada.

## Reglas para todo el paso

- Lo que manda cada jugador es no fiable: límites de tamaño, de mensajes por segundo y de permisos, los mismos que aplica la web. Quien se los salta queda fuera; la sala sigue.
- Las pruebas usan un servidor de conexión local. No se crea ninguna sala en los servidores de HaxBall: la primera la crea Luis.
- El permiso para crear salas lo da la página oficial de HaxBall para anfitriones, después de que el usuario resuelva su captcha. La app recoge ese permiso y nada más.
- La dirección del PC en su red solo se enseña a quien entra desde esa misma red.
- No se enseñan las direcciones de los jugadores.
- Un mapa que su autor marcó como "no guardar" no se puede guardar.

## Piezas

| Archivo | Responsabilidad |
|---|---|
| `cliente/nucleo/src/event.rs` | `Action::write`: escribir cualquier mensaje. Sustituye a `Command` |
| `cliente/nucleo/src/json5.rs` | Leer el JSON con licencias de los `.hbs` |
| `cliente/nucleo/src/hbs.rs` | De `.hbs` a `Stadium` y al revés |
| `cliente/nucleo/src/room.rs` | `Room::new`: una sala vacía |
| `cliente/red/src/host.rs` | La partida que manda: orden de los mensajes, permisos, límites, expulsiones |
| `cliente/red/src/hosting.rs` | Hilo de red de la sala y trato con cada jugador que llega |
| `cliente/red/src/signaling.rs`, `transport.rs` | Anunciar la sala y responder ofertas WebRTC |
| `cliente/red/src/session.rs` | `Session::host(Open)` y las órdenes de administrador |
| `cliente/app/src/create.rs` | Pantalla de crear sala |
| `cliente/app/src/admin.rs` | Controles de administrador dentro de la sala |
| `cliente/app/src/maps.rs` | Elegir, ver y guardar mapas |
| `cliente/arbitro/` | `servidor.mjs` (servidor de conexión), `jugadores.mjs` (jugadores de node-haxball), `mapas.mjs` (mapas de referencia) |

## Tareas

1. **Mensajes.** `Action::write(&self, &mut Writer)`. Prueba: leer y volver a escribir los mensajes de las 13 partidas inventadas da los mismos bytes.
2. **Mapas.** `hbs::parse(&str) -> Result<Stadium, Problem>` y `hbs::export(&Stadium) -> String`. Pruebas: los mismos bytes que node-haxball con el mapa inventado, con cientos de mapas al azar y con los de los 67 replays de Luis; un archivo dañado da un error que se entiende.
3. **La partida que manda.** `Host::{new, connect, receive, step_to, command, leave}`. Pruebas sin red: varios `Timeline` con mensajes desordenados acaban igual; un jugador sin permiso no cambia nada; exceso de mensajes, nick largo o mensaje prohibido expulsan solo a ese jugador; la expulsión llega con su motivo.
4. **Conexión.** Respuesta WebRTC, lista de salas, contraseña, sala llena, versión, vetados, reconexión con el servidor. Pruebas en local con nuestro cliente y con node-haxball.
5. **Crear.** Nombre, contraseña, plazas, visible o no, recordados para la próxima vez. Captcha si HaxBall lo pide.
6. **Administrar.** Empezar, parar, pausa, límites, equipos (arrastrar, automático, al azar, vaciar, cerrar), admin, expulsar, vetar, contraseña, colores, `/kick_ratelimit`. También en salas ajenas donde Luis sea administrador.
7. **Elegir mapa.** Oficiales y carpeta `Documentos\HaxBall\Mapas`, con dibujo previo; abrir o soltar un archivo; guardar el de la sala.
8. **Partida completa 4 contra 4** en una sala creada con la app, con retraso y pérdida de paquetes, y medidas.

## Review Focus

- Un jugador con mala conexión no debe frenar a los demás ni al anfitrión.
- Luis cierra la app o la ventana queda minimizada mientras la sala está llena.
- Se cae el servidor de HaxBall a media partida: quienes ya están dentro siguen jugando.
- Mapas con comentarios, comas de más, rasgos repetidos o números imposibles.
- Un jugador expulsado o vetado que intenta volver a entrar.

## Queda fuera

Bots y programas de sala (como los de la versión sin ventana de HaxBall), y ver replays dentro del cliente.

## Resultado

Partida completa de 4 contra 4, 3-2, en una sala creada con la app: siete bots de node-haxball con unos 110 ms de ping y un 3 % de paquetes perdidos. Nadie se cayó ni se desincronizó. node-haxball reproduce igual la grabación que hizo el anfitrión. También entró un Chrome 156 real, con contraseña, y se probaron el chat y el movimiento. Todo en salas locales.

| Medida, en el PC de Luis | Resultado |
|---|---|
| Tamaño del programa | 13,4 MB |
| Memoria siendo anfitrión de ocho | 103 a 107 MB de memoria de trabajo; hasta 162 MB reservados |
| FPS | 120, los del monitor. Sin límite, unos 650 |
| De tecla a imagen entregada | 12,6 ms de mediana, igual que en el paso 3 |

Las cifras con la partida en marcha son de una compilación sin optimizar. Las de la versión final son de una sala llena sin empezar.

- Pruebas: 6000 mapas inventados y 12 reales leídos igual que node-haxball, y los 67 replays reales siguen iguales.
- En la ventana: crear, contraseña, arrastrar jugadores, expulsar, mapas, pausa, minimizar, cerrar la sala, corte del servidor y permiso caducado.

### Sin comprobar

- Una sala real en HaxBall y su captcha: solo se probó con un servidor y una página locales.
- Entrar desde otra red, con otro router de por medio.
- Elegir un archivo en el diálogo de Windows y soltarlo sobre la ventana. El diálogo se abre, y leer el archivo tiene prueba aparte.
