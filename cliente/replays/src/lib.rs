//! Replays `.hbr2`: el estado inicial de la sala y los mensajes que llegaron después.
//! Reproducirlos es volver a simular la partida.

use std::fmt;

use nucleo::{
    bytes::{Malformed, Reader, Result as ReadResult},
    event::{Action, Event},
    room::{Observer, Room},
    stadium::Team,
};

pub mod recorder;
pub mod reference;

const MAX_BYTES: usize = 100 << 20;
/// 24 horas.
const MAX_FRAMES: u32 = 24 * 60 * 60 * 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    Invalid,
    Version,
    TooLong,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(match self {
            Self::Invalid => "No es un replay válido",
            Self::Version => "Versión de replay no compatible",
            Self::TooLong => "El replay es demasiado largo",
        })
    }
}
impl std::error::Error for Error {}
impl From<Malformed> for Error {
    fn from(_: Malformed) -> Self {
        Self::Invalid
    }
}

pub struct Replay {
    content: Vec<u8>,
    /// Dónde empieza el próximo mensaje dentro de `content`.
    position: usize,
    next_frame: Option<u32>,
    frame: u32,
    total_frames: u32,
    goals: Vec<(u32, Team)>,
    checks: Checks,
    room: Room,
}

/// Un punto del replay al que se puede volver.
#[derive(Clone)]
pub struct Mark {
    position: usize,
    next_frame: Option<u32>,
    frame: u32,
    room: Room,
}

impl Mark {
    pub fn frame(&self) -> u32 {
        self.frame
    }
}

/// Las sumas que mandó el anfitrión, comparadas con las de aquí.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Checks {
    pub equal: u32,
    /// Fotograma, suma propia y suma del anfitrión.
    pub wrong: Vec<(u32, i32, i32)>,
}

impl Replay {
    /// Abre un replay y comprueba todos sus mensajes, para no fallar a mitad de partida.
    pub fn open(file: &[u8]) -> Result<Self, Error> {
        let mut header = Reader::new(file);
        if header.bytes(4)? != b"HBR2" {
            return Err(Error::Invalid);
        }
        if header.u32()? != 3 {
            return Err(Error::Version);
        }
        let total_frames = header.u32()?;
        if total_frames > MAX_FRAMES {
            return Err(Error::TooLong);
        }
        let content = miniz_oxide::inflate::decompress_to_vec_with_limit(&file[12..], MAX_BYTES).map_err(|e| {
            if e.status == miniz_oxide::inflate::TINFLStatus::HasMoreOutput { Error::TooLong } else { Error::Invalid }
        })?;

        let mut r = Reader::new(&content);
        let mut goals = Vec::new();
        let mut frame = 0;
        for _ in 0..r.u16()? {
            frame = next_frame(&mut r, frame)?;
            goals.push((frame, if r.u8()? == Team::Red.id() { Team::Red } else { Team::Blue }));
        }
        let room = Room::read(&mut r)?;
        let start = content.len() - r.remaining();
        let mut frame = 0;
        while !r.is_empty() {
            frame = next_frame(&mut r, frame)?;
            Event::read(&mut r)?;
        }
        let mut replay = Self {
            content,
            position: start,
            next_frame: None,
            frame: 0,
            total_frames,
            goals,
            checks: Checks::default(),
            room,
        };
        replay.read_next_frame(0)?;
        Ok(replay)
    }

    /// Avanza un fotograma. Devuelve `false` cuando ya no quedan.
    pub fn step(&mut self, observer: &mut dyn Observer) -> bool {
        if self.frame >= self.total_frames {
            return false;
        }
        while self.apply_next(observer) {}
        self.frame += 1;
        self.room.step(observer);
        true
    }

    /// Aplica el próximo mensaje de este fotograma. Devuelve `false` si ya no queda ninguno.
    /// Solo hace falta para mirar la sala entre un mensaje y otro: `step` los aplica todos.
    pub fn apply_next(&mut self, observer: &mut dyn Observer) -> bool {
        if self.frame >= self.total_frames || self.next_frame != Some(self.frame) {
            return false;
        }
        let mut r = Reader::new(&self.content[self.position..]);
        let event = Event::read(&mut r);
        self.position = self.content.len() - r.remaining();
        // Al abrir ya se comprobó que todos se leen bien.
        if let Ok(event) = event {
            if let (0, &Action::ConsistencyCheck(expected)) = (event.by, &event.action) {
                match self.room.checksum() {
                    own if own == expected => self.checks.equal += 1,
                    own => self.checks.wrong.push((self.frame, own, expected)),
                }
            }
            self.room.apply(event, observer);
        }
        if self.read_next_frame(self.frame).is_err() {
            self.next_frame = None;
        }
        true
    }

    fn read_next_frame(&mut self, current: u32) -> ReadResult<()> {
        let mut r = Reader::new(&self.content[self.position..]);
        self.next_frame = if r.is_empty() { None } else { Some(next_frame(&mut r, current)?) };
        self.position = self.content.len() - r.remaining();
        Ok(())
    }

    pub fn mark(&self) -> Mark {
        Mark { position: self.position, next_frame: self.next_frame, frame: self.frame, room: self.room.clone() }
    }

    /// Vuelve a un punto de este mismo replay.
    pub fn go_to(&mut self, mark: &Mark) {
        let Mark { position, next_frame, frame, room } = mark.clone();
        // Un punto de otro replay no debe leer fuera de este.
        self.position = position.min(self.content.len());
        (self.next_frame, self.frame, self.room) = (next_frame, frame, room);
    }

    pub fn frame(&self) -> u32 {
        self.frame
    }

    pub fn total_frames(&self) -> u32 {
        self.total_frames
    }

    /// Goles apuntados en el archivo: fotograma y equipo que lo recibió.
    pub fn goals(&self) -> &[(u32, Team)] {
        &self.goals
    }

    pub fn checks(&self) -> &Checks {
        &self.checks
    }

    pub fn room(&self) -> &Room {
        &self.room
    }
}

/// Los fotogramas se guardan como distancia al anterior.
fn next_frame(r: &mut Reader, current: u32) -> ReadResult<u32> {
    let delta = u32::try_from(r.varint()?).map_err(|_| Malformed)?;
    current.checked_add(delta).ok_or(Malformed)
}
