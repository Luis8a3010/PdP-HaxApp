//! Arregla la partida cuando el anfitrión alarga la celebración de un gol sin decirlo.
//!
//! Hay salas cuyo bot cambia la cuenta atrás tras algunos goles, y ningún mensaje lo cuenta: quien
//! juega saca antes que el anfitrión y ya no vuelve a coincidir con él. Su siguiente suma de control
//! basta para saber cuánto duró de verdad, probando hasta que salga la misma.

use nucleo::{
    event::Event,
    room::{Room, phase},
};

/// Una cuenta atrás que no se acaba.
const ENDLESS: i32 = 1 << 20;
/// Un minuto celebrando es más de lo que nadie espera.
const LONGEST: i32 = 60 * 60;
/// Sin comprobaciones durante tanto tiempo no merece la pena seguir guardando.
const MAX_FRAMES: u32 = 60 * 60;

/// La partida desde que entró un gol.
#[derive(Clone)]
pub struct Celebration {
    room: Room,
    frame: u32,
    events: Vec<(u32, Event)>,
}

impl Celebration {
    pub fn new(room: &Room, frame: u32) -> Self {
        Self { room: room.clone(), frame, events: Vec::new() }
    }

    pub fn frame(&self) -> u32 {
        self.frame
    }

    pub fn note(&mut self, frame: u32, event: &Event) {
        self.events.push((frame, event.clone()));
    }

    pub fn too_long(&self, frame: u32) -> bool {
        frame - self.frame > MAX_FRAMES
    }

    /// La partida en `end` si la celebración hubiera durado `countdown` fotogramas.
    pub fn replay(&self, countdown: i32, end: u32) -> Room {
        let mut room = self.room.clone();
        if let Some(game) = &mut room.game {
            game.countdown = countdown;
        }
        self.advance(&mut room, self.frame, 0, end, |_, _, _| ());
        room
    }

    /// Cuánto duró la celebración, si con eso la suma en `end` es la del anfitrión.
    pub fn search(&self, end: u32, expected: i32) -> Option<i32> {
        let mut room = self.room.clone();
        room.game.as_mut()?.countdown = ENDLESS;
        // Mientras se celebra da igual cuánto falte: se pasa una sola vez, y de ahí sale cada saque.
        let mut before: Vec<(u32, usize, Room)> = Vec::new();
        self.advance(&mut room, self.frame, 0, end, |frame, next, room| {
            if let Some(elapsed) = elapsed(room) {
                // En pausa la cuenta no baja: vale el último fotograma con cada valor.
                before.truncate(elapsed);
                before.push((frame, next, room.clone()));
            }
        });
        if let Some(elapsed) = elapsed(&room)
            && let Some(left) = countdown_for(&room, expected)
        {
            return Some(elapsed as i32 + left);
        }
        // Los bots cuentan en medios segundos y suelen hacerlo un fotograma después del gol.
        let likely = |countdown: &usize| countdown % 30 == 1;
        let all = 1..=before.len();
        all.clone()
            .filter(likely)
            .chain(all.filter(|c| !likely(c)))
            .map(|countdown| {
                let (frame, next, room) = &before[countdown - 1];
                let mut room = room.clone();
                if let Some(game) = &mut room.game {
                    game.countdown = 1;
                }
                room.step(&mut ());
                self.advance(&mut room, frame + 1, *next, end, |_, _, _| ());
                (countdown as i32, room.checksum())
            })
            .find(|&(_, sum)| sum == expected)
            .map(|(countdown, _)| countdown)
    }

    /// Avanza hasta `end`, con sus mensajes. `each` ve la partida justo antes de cada paso.
    fn advance(
        &self,
        room: &mut Room,
        mut frame: u32,
        mut next: usize,
        end: u32,
        mut each: impl FnMut(u32, usize, &Room),
    ) {
        loop {
            while let Some((_, event)) = self.events.get(next).filter(|(at, _)| *at <= frame) {
                room.apply(event.clone(), &mut ());
                next += 1;
            }
            if frame >= end {
                return;
            }
            each(frame, next, room);
            room.step(&mut ());
            frame += 1;
        }
    }
}

/// Fotogramas celebrados con la cuenta que no se acaba.
fn elapsed(room: &Room) -> Option<usize> {
    let game = room.game.as_ref().filter(|g| g.phase == phase::AFTER_GOAL)?;
    usize::try_from(ENDLESS - game.countdown).ok()
}

/// La cuenta atrás con la que la partida tendría esa suma.
fn countdown_for(room: &Room, expected: i32) -> Option<i32> {
    let mut room = room.clone();
    let countdown = room.game.as_ref()?.countdown;
    let sum = room.checksum();
    // La suma junta los bytes de cuatro en cuatro: la cuenta puede caer entre dos grupos.
    room.game.as_mut()?.countdown = countdown ^ 1;
    let shift = (room.checksum() ^ sum).trailing_zeros();
    let found = countdown ^ (sum ^ expected).rotate_right(shift);
    room.game.as_mut()?.countdown = found;
    ((1..=LONGEST).contains(&found) && room.checksum() == expected).then_some(found)
}
