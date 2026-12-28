//! Reparte los saltos de la imagen.
//!
//! Lo que se dibuja va adelantado y supone que los demás siguen pulsando lo último que se sabe de
//! ellos. Cuando llega lo que hicieron de verdad, la ficha o la pelota aparecen de golpe en otro
//! sitio. Aquí esa diferencia se recorre en unas centésimas. Solo cambia lo que se ve: ni la
//! partida ni lo que se manda a la sala.

use nucleo::{room::Room, stadium::Vec2};

use crate::sync::Snapshot;

/// Lo que tarda en quedarse en un tercio la diferencia, en milisegundos. De la pelota y de la ficha
/// propia hay que fiarse más que de los demás.
const OWN: f64 = 25.0;
const OTHERS: f64 = 65.0;
/// Más lejos no es una corrección: es un saque, o la sala ha movido el disco.
const FAR: f64 = 80.0;

struct Shown {
    /// El instante de la partida que se enseñó, en fotogramas, y la hora a la que se enseñó.
    at: f64,
    now: f64,
    discs: Vec<Disc>,
}

struct Disc {
    player: Option<i32>,
    pos: Vec2,
    /// Lo que le falta para llegar a su sitio.
    gap: Vec2,
}

#[derive(Default)]
pub struct Glide(Option<Shown>);

impl Glide {
    /// La partida que toca dibujar a la hora `now`, en milisegundos. Sin suavizar es la calculada, tal cual.
    pub fn show(&mut self, snapshot: Snapshot, me: i32, now: f64, smooth: bool) -> Room {
        if !smooth {
            self.0 = None;
            return snapshot.simulate();
        }
        let at = snapshot.at();
        let last = self.0.take();
        let (mut room, before) = snapshot.simulate_with(last.as_ref().map(|last| last.at));
        let Some(game) = &mut room.game else { return room };
        let discs = game.discs.iter().map(|disc| Disc { player: disc.player, pos: disc.pos, gap: Vec2::default() });
        let mut discs: Vec<_> = discs.collect();
        if let Some(last) = last.filter(|last| last.discs.len() == discs.len()) {
            let before = before.and_then(|room| room.game).filter(|game| game.discs.len() == discs.len());
            let passed = (now - last.now).max(0.0);
            for (index, (disc, last)) in discs.iter_mut().zip(&last.discs).enumerate() {
                // Si lo confirmado ya pasó de aquel instante, queda recorrer lo que faltara.
                let gap = before.as_ref().map_or(last.gap, |game| last.pos - game.discs[index].pos);
                let slow = if disc.player.is_some_and(|id| id != me) { OTHERS } else { OWN };
                let left = (-passed / slow).exp();
                let length = gap.dot(gap).sqrt();
                // Con un `NaN` tampoco se toca.
                if disc.player == last.player && length < FAR && length * left > 0.02 {
                    disc.gap = gap * left;
                    disc.pos = disc.pos + disc.gap;
                }
            }
            for (disc, shown) in game.discs.iter_mut().zip(&discs) {
                disc.pos = shown.pos;
            }
        }
        self.0 = Some(Shown { at, now, discs });
        room
    }
}
