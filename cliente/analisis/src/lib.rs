//! Análisis de replays: qué pasó en cada partida, qué hizo cada jugador y cómo evoluciona.
//! No conoce la ventana, la red, los archivos ni el reloj.
//!
//! Las reglas y los umbrales son los del analizador en TypeScript (`src/core`), y las cifras
//! deben ser las mismas: `arbitro/analisis.mjs` las calcula allí para compararlas.

pub mod evolution;
pub mod extract;
pub mod report;
pub mod stats;
pub mod summary;
pub mod tips;

/// Fotogramas por segundo.
pub const FPS: u32 = 60;

fn distance(a: (f64, f64), b: (f64, f64)) -> f64 {
    let (dx, dy) = (a.0 - b.0, a.1 - b.1);
    (dx * dx + dy * dy).sqrt()
}
