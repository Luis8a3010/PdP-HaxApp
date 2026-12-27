# Cliente de HaxBall en Rust

En construcción. De momento reproduce replays sin ventana, con la misma física que el juego. El plan completo está en el [diseño](../docs/superpowers/specs/2026-12-27-cliente-rust-design.md).

- `nucleo`: física, mapas, reglas y estado de la sala.
- `replays`: lectura de `.hbr2` y el programa `reproducir`.
- `arbitro`: programas de Node que calculan lo mismo con node-haxball para comparar. No forman parte del cliente.
- `pruebas`: partidas inventadas y sus huellas.

## Probarlo

Hace falta [Rust](https://rustup.rs). Desde la raíz del repositorio:

```sh
cargo run --release --manifest-path cliente/Cargo.toml -- partida.hbr2
cargo test --manifest-path cliente/Cargo.toml
```

## Comparar replays propios con node-haxball

Con `npm install` hecho y una carpeta `huellas` ya creada:

```sh
node cliente/arbitro/huellas.mjs huellas partida.hbr2
cargo run --release --manifest-path cliente/Cargo.toml -- --comparar huellas partida.hbr2
```

Si se cambia `escenas.mjs`, hay que regenerar las pruebas:

```sh
node cliente/arbitro/escenas.mjs cliente/pruebas
node cliente/arbitro/huellas.mjs cliente/pruebas cliente/pruebas/*.hbr2
```
