//! Escribe un `.hbr2` mientras se juega: el estado de la sala al empezar y cada mensaje aplicado.

use nucleo::{bytes::Writer, room::Room, stadium::Team};

/// Muy por debajo de lo que se acepta al abrir. Una hora de partida ocupa unos pocos MB.
const MAX_BYTES: usize = 64 << 20;

#[derive(Clone)]
pub struct Recorder {
    /// Fotograma de la sala en el que empezó.
    start: u32,
    last_event: u32,
    last_goal: u32,
    goals: u16,
    goal_marks: Writer,
    content: Writer,
}

impl Recorder {
    pub fn new(room: &Room, frame: u32) -> Self {
        let mut content = Writer::default();
        room.write(&mut content);
        Self { start: frame, last_event: frame, last_goal: frame, goals: 0, goal_marks: Writer::default(), content }
    }

    /// Anota un mensaje justo antes o después de aplicarlo. `bytes` es la acción tal como llegó.
    pub fn event(&mut self, frame: u32, by: i32, bytes: &[u8]) {
        self.content.varint((frame - self.last_event) as i32);
        self.content.u16(by as u16);
        self.content.bytes(bytes);
        self.last_event = frame;
    }

    /// `frame` es el fotograma al que se llega con el gol.
    pub fn goal(&mut self, frame: u32, scorer: Team) {
        let Some(goals) = self.goals.checked_add(1) else { return };
        self.goals = goals;
        self.goal_marks.varint((frame - self.last_goal) as i32);
        // El archivo guarda quién recibe el gol.
        self.goal_marks.u8(if scorer == Team::Red { Team::Blue } else { Team::Red }.id());
        self.last_goal = frame;
    }

    /// Fotogramas grabados hasta `frame`.
    pub fn frames(&self, frame: u32) -> u32 {
        frame - self.start
    }

    /// Ya no debe crecer más.
    pub fn full(&self) -> bool {
        self.content.len() > MAX_BYTES
    }

    /// El archivo completo, terminado en `frame`.
    pub fn finish(self, frame: u32) -> Vec<u8> {
        let total = self.frames(frame);
        let mut content = Writer::default();
        content.u16(self.goals);
        content.bytes(&self.goal_marks.into_bytes());
        content.bytes(&self.content.into_bytes());
        let mut file = Writer::default();
        file.bytes(b"HBR2");
        file.u32(3);
        file.u32(total);
        file.bytes(&miniz_oxide::deflate::compress_to_vec(&content.into_bytes(), 6));
        file.into_bytes()
    }
}

#[cfg(test)]
mod tests {
    use std::{fs, path::Path};

    use nucleo::{bytes::Reader, event::Event, room::Observer};

    use super::*;
    use crate::{Replay, next_frame};

    struct Goals(Option<Team>);
    impl Observer for Goals {
        fn goal(&mut self, scorer: Team) {
            self.0 = Some(scorer);
        }
    }

    fn content(file: &[u8]) -> Vec<u8> {
        miniz_oxide::inflate::decompress_to_vec(&file[12..]).unwrap()
    }

    #[test]
    fn volver_a_grabar_una_partida_da_el_mismo_archivo() {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../pruebas");
        let mut goals = 0;
        for path in fs::read_dir(folder).unwrap().map(|f| f.unwrap().path()) {
            if path.extension().is_none_or(|e| e != "hbr2") {
                continue;
            }
            let original = fs::read(&path).unwrap();
            let mut replay = Replay::open(&original).unwrap();
            let bytes = content(&original);
            let mut r = Reader::new(&bytes);
            for _ in 0..r.u16().unwrap() {
                next_frame(&mut r, 0).unwrap();
                r.u8().unwrap();
            }
            Room::read(&mut r).unwrap();

            // La sala no empieza en el fotograma 0.
            let base = 5000;
            let mut recorder = Recorder::new(replay.room(), base);
            let mut frame = 0;
            while !r.is_empty() {
                frame = next_frame(&mut r, frame).unwrap();
                let at = bytes.len() - r.remaining();
                let event = Event::read(&mut r).unwrap();
                recorder.event(base + frame, event.by, &bytes[at + 2..bytes.len() - r.remaining()]);
            }
            let mut seen = Goals(None);
            while replay.step(&mut seen) {
                if let Some(scorer) = seen.0.take() {
                    recorder.goal(base + replay.frame(), scorer);
                    goals += 1;
                }
            }
            let copy = recorder.finish(base + replay.total_frames());
            assert!(replay.checks().wrong.is_empty(), "{:?}", replay.checks());
            assert_eq!(copy[..12], original[..12], "{}", path.display());
            assert!(content(&copy) == bytes, "{} no coincide", path.display());
        }
        assert!(goals > 0);
    }
}
