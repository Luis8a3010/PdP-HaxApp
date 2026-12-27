# Cliente, paso 2: entrar y jugar - Plan de implementación

**Goal:** Una ventana mínima en la que Luis pega el enlace de una sala, entra y juega sin desincronizarse.

**Architecture:** `red` conecta y mantiene la partida al día, sin saber nada de la ventana. `app` dibuja y lee el teclado. La red tiene su hilo, el dibujo otro, y las teclas se envían desde el hilo de la ventana en cuanto llegan.

**Tech Stack:** `str0m` (WebRTC), `tungstenite` con el TLS de Windows, `p256`; `winit`, `glutin`, `egui`. Árbitro: node-haxball como anfitrión de una sala local.

**Spec:** `docs/superpowers/specs/2026-12-27-cliente-rust-design.md`

Luis pidió construir este paso, detenerse y no subir nada.

## Reglas para todo el paso

- Lo que llega de la sala es no fiable: tamaños limitados y ningún cierre inesperado.
- Las pruebas automáticas usan un servidor de conexión local y salas locales. No se entra en salas ajenas.
- Igual que en la web, no se envían a la sala las direcciones internas del PC.
- La clave de identidad se guarda en el Administrador de credenciales de Windows y no aparece en mensajes ni errores.
- Captcha: no se resuelve ni se evita. Si la sala lo pide, se dice; llega en el paso 3.

## Piezas

| Archivo | Responsabilidad |
|---|---|
| `cliente/red/src/sync.rs` | Orden de los mensajes, avance confirmado y extrapolación. Sin red ni reloj |
| `cliente/red/src/identity.rs` | Clave de identidad y firma |
| `cliente/red/src/signaling.rs` | Conexión inicial con el servidor de HaxBall |
| `cliente/red/src/transport.rs` | Canales WebRTC sobre UDP y dirección pública |
| `cliente/red/src/session.rs` | Une las anteriores: entrar, enviar teclas, leer el estado, salir |
| `cliente/app/src/*.rs` | Ventana, dibujo de la cancha, controles y pantalla de entrada |
| `cliente/arbitro/sala.mjs` | Servidor de conexión y sala locales |

## Tareas

1. `nucleo`: escribir los mensajes que envía el cliente y poder simular una fracción de fotograma, solo para dibujar.
2. `sync`: avance confirmado, mensajes repetidos o adelantados, y extrapolación con las teclas propias.
3. Conexión: identidad, servidor, WebRTC y sesión. Prueba: entrar en la sala local, jugar y comparar la suma de control con la del anfitrión.
4. Ventana: entrar por enlace, contraseña, cancha, marcador, equipos, avisos y teclas.
5. Media hora seguida en la sala local, con retraso y pérdida de paquetes.
6. Medidas del diseño y documentación.

## Añadido al alcance

- Chat de texto sencillo: muchas salas piden escribir un comando para registrarse o jugar.
- Elegir equipo, cuando la sala lo permite.

## Queda para el paso 3

Lista de salas, perfiles, ajustes de teclas, sonido, captcha y grabación.
