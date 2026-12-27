# Cliente de HaxBall en Rust

En construcción. Ya sirve para jugar: lista de salas públicas, chat, perfiles, ajustes, sonido, captcha y grabación. Faltan crear salas propias, el análisis y el instalador. Los replays todavía se ven con la app anterior. El plan completo está en el [diseño](../docs/superpowers/specs/2026-12-27-cliente-rust-design.md).

- `nucleo`: física, mapas, reglas y estado de la sala.
- `replays`: lectura y escritura de `.hbr2`, y el programa `reproducir`.
- `red`: lista de salas, conexión, sincronización y grabación de la partida. No sabe nada de la ventana.
- `app`: ventana, dibujo, teclas, sonido y captcha.
- `arbitro`: programas de Node que calculan lo mismo con node-haxball para comparar. No forman parte del cliente.
- `pruebas`: partidas inventadas y sus huellas.

## Probarlo

Hace falta [Rust](https://rustup.rs). Desde la raíz del repositorio:

```sh
cargo run --release --manifest-path cliente/Cargo.toml --bin haxball-cliente
cargo run --release --manifest-path cliente/Cargo.toml --bin reproducir -- partida.hbr2
cargo test --manifest-path cliente/Cargo.toml
```

El programa queda en `cliente/target/release/haxball-cliente.exe`. Solo funciona en Windows.

| Tecla | Acción |
|---|---|
| WASD o flechas | Moverse |
| X, espacio, Ctrl, Mayús o 0 numérico | Patear |
| Enter | Escribir en el chat. Tab completa un nombre tras `@`, y las flechas recuperan mensajes |
| Esc | Equipos, ajustes y salir |
| F9 | Empezar o terminar una grabación |
| F11 | Pantalla completa |
| Rueda del ratón | Acercar o alejar |

Las teclas de moverse y patear se cambian en Ajustes. En el chat funcionan `/avatar`, `/clear_avatar` y `/extrapolation`; cualquier otra cosa que empiece por `/` se queda en el PC.

- **Ajustes:** en `%APPDATA%\haxball-cliente`.
- **Claves:** cada perfil tiene la suya, que es lo que las salas usan para reconocerte. Las guarda cifradas el Administrador de credenciales de Windows, con el nombre `haxball-cliente`. Para usar la de la web, crea un perfil nuevo y pégala.
- **Grabaciones:** en `Documentos\HaxBall`. Se puede grabar a mano o todas las partidas; las automáticas de menos de 30 segundos se descartan.
- **Captcha:** si una sala lo pide, se abre la página oficial en una ventana aparte. Lo resuelve el jugador; el programa solo recoge el permiso que da la página. Hace falta WebView2, que ya viene con Windows 11.

## Probar la conexión sin salir de este PC

Con `npm install` hecho, estas pruebas abren salas locales con node-haxball de anfitrión:

```sh
cargo test --manifest-path cliente/Cargo.toml -p red -- --ignored
```

`MINUTOS=30` alarga la prueba `media_hora`. Para ver la ventana en una sala local, con bots, retraso y pérdida de paquetes:

```sh
node cliente/arbitro/sala.mjs --puerto 9000 --mapa 3 --retraso 40 --perdida 0.02
cliente/target/release/haxball-cliente.exe --prueba 9000
```

Con `--captcha`, la sala lo exige y una página local hace de oficial. En este modo no se leen ni se guardan ajustes ni claves, y las grabaciones van a la carpeta temporal.

Si se añaden segundos al final (`--prueba 9000 60`), pulsa teclas sola, escribe las medidas y se cierra.

## Comparar replays propios con node-haxball

Con `npm install` hecho y una carpeta `huellas` ya creada:

```sh
node cliente/arbitro/huellas.mjs huellas partida.hbr2
cargo run --release --manifest-path cliente/Cargo.toml --bin reproducir -- --comparar huellas partida.hbr2
```

Si se cambia `escenas.mjs`, hay que regenerar las pruebas:

```sh
node cliente/arbitro/escenas.mjs cliente/pruebas
node cliente/arbitro/huellas.mjs cliente/pruebas cliente/pruebas/*.hbr2
```
