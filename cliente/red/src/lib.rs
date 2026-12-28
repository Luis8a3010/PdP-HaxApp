//! Entrar en una sala de HaxBall, o crearla, y mantener la partida al día. No sabe nada de la ventana.

pub mod glide;
mod host;
pub mod hosting;
pub mod identity;
pub mod link;
pub mod originals;
pub mod reel;
pub mod releases;
mod repair;
pub mod rooms;
pub mod scorer;
pub mod session;
mod signaling;
pub mod sync;
mod transport;

/// Un número al azar cualquiera.
pub fn random() -> u32 {
    let mut bytes = [0; 4];
    // Sin azar no pasa nada grave: saldría siempre 0.
    let _ = getrandom::fill(&mut bytes);
    u32::from_ne_bytes(bytes)
}
