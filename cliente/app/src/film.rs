//! Reproduce una partida de un replay. Volver a simular es rápido, así que para saltar basta con
//! guardar la sala cada pocos segundos.

use analisis::{FPS, extract::Match};
use nucleo::{
    feint::Feints,
    room::{Observer, Room},
};
use replays::{Error, Mark, Replay};

/// Fotogramas entre dos puntos guardados. Volver a cualquier sitio cuesta como mucho simular estos.
const EVERY: u32 = 20 * FPS;
/// Lo que se retrocede para ver cómo se llegó a una jugada.
const LEAD: u32 = 5 * FPS;
/// Un disco que se mueve más que esto en un fotograma se ha recolocado.
const JUMP: f64 = 40.0;
pub const SPEEDS: [(f64, &str); 4] = [(0.5, "0,5x"), (1.0, "1x"), (2.0, "2x"), (4.0, "4x")];

pub struct Film {
    /// Va un fotograma por delante de lo que se ve.
    replay: Replay,
    before: Room,
    feints: Feints,
    marks: Vec<Mark>,
    pub start: u32,
    pub end: u32,
    /// Dónde está, en fotogramas del replay.
    position: f64,
    pub playing: bool,
    /// Posición en `SPEEDS`.
    pub speed: usize,
}

impl Film {
    pub fn open(file: &[u8], game: &Match) -> Result<Self, Error> {
        // El saque entra al avanzar: en el primer fotograma todavía está lo de antes.
        Self::between(file, game.start + 1, game.end)
    }

    /// Un replay corto entero, con la partida ya empezada.
    pub fn whole(file: &[u8]) -> Result<Self, Error> {
        Self::between(file, 1, u32::MAX)
    }

    fn between(file: &[u8], start: u32, end: u32) -> Result<Self, Error> {
        let mut replay = Replay::open(file)?;
        let mut end = end.min(replay.total_frames());
        let start = start.min(end);
        while replay.frame() < start {
            replay.step(&mut ());
        }
        let mut marks = vec![replay.mark()];
        while replay.frame() < end {
            replay.step(&mut ());
            if replay.room().game.is_none() {
                // Al cerrarse la partida se vacía la cancha: se acaba en lo último que se vio.
                end = replay.frame() - 1;
                break;
            }
            if (replay.frame() - start).is_multiple_of(EVERY) {
                marks.push(replay.mark());
            }
        }
        let before = replay.room().clone();
        let feints = Feints::default();
        let mut film = Self { replay, before, feints, marks, start, end, position: 0.0, playing: true, speed: 1 };
        film.seek(start);
        Ok(film)
    }

    pub fn frame(&self) -> u32 {
        self.position as u32
    }

    /// El fotograma del último gol apuntado.
    pub fn last_goal(&self) -> Option<u32> {
        self.replay.goals().last().map(|(frame, _)| *frame)
    }

    /// Por dónde va, de 0 a 1.
    pub fn share(&self) -> f32 {
        ((self.position - f64::from(self.start)) / f64::from((self.end - self.start).max(1))) as f32
    }

    pub fn seek(&mut self, frame: u32) {
        let frame = frame.clamp(self.start, self.end);
        self.position = f64::from(frame);
        self.feints = Feints::default();
        let near = self.marks.iter().rev().find(|mark| mark.frame() <= frame).unwrap_or(&self.marks[0]);
        // Si ya está entre medias, es más corto seguir desde ahí.
        if !(near.frame()..=frame).contains(&self.replay.frame()) {
            self.replay.go_to(near);
        }
        while self.replay.frame() < frame && self.replay.step(&mut ()) {}
        self.before = self.replay.room().clone();
        if frame < self.end {
            self.replay.step(&mut ());
        }
    }

    pub fn seek_share(&mut self, share: f32) {
        let length = f64::from(self.end - self.start);
        self.seek(self.start + (length * f64::from(share.clamp(0.0, 1.0))) as u32);
    }

    pub fn skip(&mut self, seconds: i32) {
        self.seek(self.frame().saturating_add_signed(seconds * FPS as i32));
    }

    /// Reproduce desde un poco antes de una jugada.
    pub fn show(&mut self, frame: u32) {
        self.seek(frame.saturating_sub(LEAD));
        self.playing = true;
    }

    /// Pausa o sigue. Al final, empieza otra vez.
    pub fn toggle(&mut self) {
        if !self.playing && self.frame() >= self.end {
            self.seek(self.start);
        }
        self.playing = !self.playing;
    }

    pub fn advance(&mut self, seconds: f64, observer: &mut dyn Observer) {
        if !self.playing {
            return;
        }
        let end = f64::from(self.end);
        self.position = (self.position + seconds * f64::from(FPS) * SPEEDS[self.speed].0).min(end);
        while self.replay.frame() <= self.frame() && self.replay.frame() < self.end {
            self.before = self.replay.room().clone();
            self.replay.step(observer);
            self.feints.look(self.replay.room(), observer);
        }
        if self.position >= end {
            self.before = self.replay.room().clone();
            self.playing = false;
        }
    }

    /// La sala como se ve ahora: entre un fotograma y el siguiente, los discos van a medio camino.
    pub fn room(&self) -> Room {
        let mut room = self.before.clone();
        let share = self.position.fract();
        if let (Some(now), Some(next)) = (&mut room.game, &self.replay.room().game)
            && now.discs.len() == next.discs.len()
        {
            for (disc, next) in now.discs.iter_mut().zip(&next.discs) {
                let step = next.pos - disc.pos;
                if step.dot(step) < JUMP * JUMP {
                    disc.pos = disc.pos + step * share;
                }
            }
        }
        room
    }
}

#[cfg(test)]
mod tests {
    use std::ops::ControlFlow;

    use analisis::extract::extract;

    use super::*;

    fn films() -> Vec<(Vec<u8>, Match)> {
        let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../pruebas");
        let files = std::fs::read_dir(folder).unwrap().map(|file| file.unwrap().path());
        let files = files.filter(|path| path.extension().is_some_and(|e| e == "hbr2"));
        let read = |path| {
            let file = std::fs::read(path).unwrap();
            let games = extract(&file, |_| ControlFlow::Continue(())).unwrap();
            games.into_iter().map(move |game| (file.clone(), game)).collect::<Vec<_>>()
        };
        files.flat_map(read).collect()
    }

    fn state(film: &Film) -> (i32, i32) {
        (film.before.checksum(), film.replay.room().checksum())
    }

    #[test]
    fn saltar_da_lo_mismo_que_reproducir_hasta_ahi() {
        let films = films();
        assert!(films.len() >= 13);
        for (file, game) in films {
            let mut played = Film::open(&file, &game).unwrap();
            let mut jumped = Film::open(&file, &game).unwrap();
            for share in [0.7, 0.1, 0.35, 1.0, 0.0] {
                jumped.seek_share(share);
                played.seek(played.start);
                played.playing = true;
                while played.frame() < jumped.frame() {
                    played.advance(1.0 / f64::from(FPS), &mut ());
                }
                assert_eq!((played.frame(), state(&played)), (jumped.frame(), state(&jumped)), "{share}");
            }
        }
    }

    #[test]
    fn no_se_sale_de_la_partida_y_al_acabar_se_para() {
        let (file, game) = films().swap_remove(0);
        let mut film = Film::open(&file, &game).unwrap();
        film.skip(-30);
        assert_eq!((film.frame(), film.share()), (film.start, 0.0));
        film.speed = 3;
        film.advance(1e6, &mut ());
        assert_eq!((film.frame(), film.share(), film.playing), (film.end, 1.0, false));
        film.skip(99_999);
        assert_eq!(film.frame(), film.end);
        film.toggle();
        assert_eq!((film.frame(), film.playing), (film.start, true));
        film.show(0);
        assert_eq!(film.frame(), film.start);
    }

    #[test]
    fn entre_dos_fotogramas_los_discos_van_a_medio_camino() {
        let (file, game) = films().swap_remove(0);
        let mut film = Film::open(&file, &game).unwrap();
        let place = |room: &Room| room.game.as_ref().unwrap().discs[0].pos;
        for _ in 0..600 {
            film.advance(0.25 / f64::from(FPS), &mut ());
            let (from, now, to) = (place(&film.before), place(&film.room()), place(film.replay.room()));
            let step = to - from;
            if step.dot(step) < JUMP * JUMP {
                let wanted = from + step * film.position.fract();
                assert!((wanted.x - now.x).abs() < 1e-9 && (wanted.y - now.y).abs() < 1e-9);
            }
        }
    }
}
