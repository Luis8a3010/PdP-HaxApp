# Cliente de HaxBall en Rust

En construcción. Ya entra en una sala por su enlace y deja jugar. Faltan la lista de salas, el sonido, el captcha, los ajustes y la grabación. El plan completo está en el [diseño](../docs/superpowers/specs/2026-12-27-cliente-rust-design.md).

- `nucleo`: física, mapas, reglas y estado de la sala.
- `replays`: lectura de `.hbr2` y el programa `reproducir`.
- `red`: conexión con la sala y sincronización de la partida. No sabe nada de la ventana.
- `app`: ventana, dibujo y teclas.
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
| Enter | Escribir en el chat |
| Esc | Equipos y salir |
| Rueda del ratón | Acercar o alejar |

El nick, el avatar y el zoom se guardan en `%APPDATA%\haxball-cliente`. La clave que te identifica ante las salas se crea la primera vez y la guarda cifrada el Administrador de credenciales de Windows, con el nombre `haxball-cliente`.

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
