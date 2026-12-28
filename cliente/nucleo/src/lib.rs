//! Física y reglas de HaxBall. No conoce la red, la ventana, los archivos ni el reloj.
//!
//! Cada PC calcula la partida por su cuenta, así que el resultado debe coincidir hasta
//! el último bit con el de los demás: no se puede reordenar ni simplificar una operación.

pub mod bytes;
pub mod event;
pub mod feint;
pub mod hbs;
mod json5;
pub mod physics;
pub mod room;
pub mod stadium;
