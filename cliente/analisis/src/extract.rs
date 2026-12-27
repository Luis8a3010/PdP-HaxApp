//! Vuelve a jugar el replay y apunta de cada partida lo que hace falta para las cuentas.

use std::{collections::HashMap, fmt, mem, ops::ControlFlow, sync::Arc};

use nucleo::{
    bytes::Text,
    physics::Touch as Collision,
    room::{Game, Observer, Room, phase},
    stadium::{Stadium, Team, group},
};
use replays::Replay;

use crate::FPS;

const MAX_FRAMES: u32 = 6 * 60 * 60 * FPS;
/// Posiciones de jugadores que se guardan como mucho: unos 256 MB, o tres horas de 11 contra 11.
const MAX_SPOTS: usize = 16 << 20;
/// Contactos separados por estos fotogramas o menos son el mismo.
const CONTACT_GAP: u32 = 6;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    Replay(replays::Error),
    /// Lo pidió quien llamó.
    Cancelled,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::Replay(error) => error.fmt(f),
            Self::Cancelled => f.write_str("Análisis cancelado"),
        }
    }
}
impl std::error::Error for Error {}
impl From<replays::Error> for Error {
    fn from(error: replays::Error) -> Self {
        Self::Replay(error)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pace {
    /// Entre el saque y el gol.
    Playing,
    /// Antes del saque, tras un gol o ya terminada.
    Waiting,
    Paused,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Frame {
    /// Posición y color del balón, sin contar su transparencia.
    pub x: f32,
    pub y: f32,
    pub color: u32,
    /// Segundos de partida.
    pub clock: f32,
    pub pace: Pace,
}

/// Dónde está un jugador en un fotograma. Fuera de la cancha es espectador.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spot {
    pub x: f32,
    pub y: f32,
    pub radius: f32,
    pub team: Team,
}

impl Spot {
    pub const OUT: Self = Self { x: 0.0, y: 0.0, radius: 0.0, team: Team::Spectators };

    pub(crate) fn pos(&self) -> (f64, f64) {
        (self.x.into(), self.y.into())
    }
}

#[derive(Debug, Clone)]
pub struct Track {
    pub id: i32,
    pub name: Text,
    /// Fotograma de `spots[0]`: la primera vez que pisó la cancha en esta partida.
    pub first: u32,
    pub spots: Vec<Spot>,
}

impl Track {
    /// `None` si en ese fotograma no está en la cancha.
    pub fn at(&self, frame: u32) -> Option<&Spot> {
        let at = frame.checked_sub(self.first)?;
        self.spots.get(at as usize).filter(|spot| spot.team != Team::Spectators)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Goal {
    pub frame: u32,
    /// Quien marca, aunque sea en propia.
    pub team: Team,
    /// Marcador después del gol.
    pub red: i32,
    pub blue: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Touch {
    pub frame: u32,
    pub player: i32,
    /// Una patada, y no un simple contacto.
    pub kick: bool,
}

#[derive(Debug, Clone)]
pub struct Match {
    /// Primer y último fotograma, contados desde el principio del replay.
    pub start: u32,
    pub end: u32,
    pub goals: Vec<Goal>,
    /// Toques al balón en juego. Los contactos seguidos de un jugador cuentan como uno.
    pub touches: Vec<Touch>,
    pub red: i32,
    pub blue: i32,
    /// Falta el principio o el final de la partida.
    pub partial: bool,
    pub stadium: Arc<Stadium>,
    /// Discos del mapa que pueden marcar gol.
    pub ball_count: usize,
    /// Fracción de velocidad que conserva el balón en cada fotograma.
    pub ball_damping: f64,
    /// Uno por fotograma desde `start`.
    pub frames: Vec<Frame>,
    /// En el orden en que aparecieron en el replay.
    pub tracks: Vec<Track>,
}

impl Match {
    /// El fotograma pedido, o el más cercano si cae fuera de la partida.
    pub fn frame(&self, frame: u32) -> &Frame {
        &self.frames[(frame.clamp(self.start, self.end) - self.start) as usize]
    }

    pub(crate) fn ball(&self, frame: u32) -> (f64, f64) {
        let frame = self.frame(frame);
        (frame.x.into(), frame.y.into())
    }

    /// Minutos jugados, sin pausas.
    pub fn minutes(&self) -> f64 {
        self.active_frames() as f64 / f64::from(FPS * 60)
    }

    pub fn active_frames(&self) -> usize {
        self.frames.iter().filter(|f| f.pace != Pace::Paused).count()
    }
}

/// Saca las partidas de un replay. `progress` recibe de 0 a 1 y puede cancelar.
pub fn extract(file: &[u8], mut progress: impl FnMut(f32) -> ControlFlow<()>) -> Result<Vec<Match>, Error> {
    let mut replay = Replay::open(file)?;
    let total = replay.total_frames();
    if total >= MAX_FRAMES {
        return Err(replays::Error::TooLong.into());
    }
    let mut recorder = Recorder::default();
    let mut notes = Notes::default();
    // Un replay puede empezar justo en el saque inicial.
    if let Some(game) = &replay.room().game {
        let from_start = game.time < 1.0 && game.red.wrapping_add(game.blue) == 0;
        recorder.open(replay.room(), 0, from_start)?;
    }
    let mut percent = 0;
    while replay.frame() < total {
        while replay.apply_next(&mut notes) {
            recorder.read(&mut notes, replay.room(), replay.frame(), phase::ENDED)?;
        }
        // El fotograma guarda lo que había justo antes de moverse. En pausa nada se mueve.
        let frame = replay.frame() + 1;
        let game = replay.room().game.as_ref();
        let phase = game.map_or(phase::ENDED, |game| game.phase);
        if game.is_some_and(|game| game.pause <= 0) {
            recorder.sample(replay.room(), frame)?;
        }
        replay.step(&mut notes);
        recorder.read(&mut notes, replay.room(), frame, phase)?;
        if replay.room().game.as_ref().is_some_and(|game| game.pause != 0) {
            recorder.sample(replay.room(), frame)?;
        }
        let now = u64::from(frame) * 100 / u64::from(total);
        if now > percent {
            percent = now;
            if progress(now as f32 / 100.0).is_break() {
                return Err(Error::Cancelled);
            }
        }
    }
    recorder.close(total, true)?;
    Ok(recorder.matches)
}

enum Note {
    Started,
    Stopped,
    Won,
    Goal(Team),
    Kick(i32),
    Contact(i32),
}

#[derive(Default)]
struct Notes(Vec<Note>);
impl Observer for Notes {
    fn game_started(&mut self) {
        self.0.push(Note::Started);
    }
    fn game_stopped(&mut self) {
        self.0.push(Note::Stopped);
    }
    fn game_won(&mut self, _: Team) {
        self.0.push(Note::Won);
    }
    fn goal(&mut self, scorer: Team) {
        self.0.push(Note::Goal(scorer));
    }
    fn ball_kicked(&mut self, player: i32) {
        self.0.push(Note::Kick(player));
    }
    fn collision(&mut self, a: Collision, b: Collision) {
        // El balón es el disco 0, y siempre llega primero el de menor número.
        if let ((0, _), (_, Some(player))) = (a, b) {
            self.0.push(Note::Contact(player));
        }
    }
}

struct Open {
    game: Match,
    saw_start: bool,
    /// Ya hubo un ganador, aunque la sala no la haya cerrado.
    finished: bool,
    pending: Vec<(u32, Team)>,
    last_contact: HashMap<i32, u32>,
    /// Posición de cada jugador en `game.tracks`.
    index: HashMap<i32, usize>,
}

#[derive(Default)]
struct Recorder {
    matches: Vec<Match>,
    open: Option<Open>,
    /// Orden de aparición y nick de cada jugador en todo el replay.
    known: HashMap<i32, (usize, Text)>,
    spots: usize,
}

impl Recorder {
    fn read(&mut self, notes: &mut Notes, room: &Room, frame: u32, phase: i32) -> Result<(), Error> {
        for note in mem::take(&mut notes.0) {
            match note {
                Note::Started => {
                    self.close(frame, false)?;
                    self.trim_last(frame);
                    self.open(room, frame, true)?;
                }
                Note::Stopped => self.close(frame, false)?,
                Note::Won => {
                    if let Some(open) = &mut self.open {
                        open.finished = true;
                    }
                }
                Note::Goal(team) => {
                    if let Some(open) = &mut self.open {
                        open.pending.push((frame, team));
                    }
                }
                Note::Kick(player) => self.touch(frame, phase, player, true),
                Note::Contact(player) => self.touch(frame, phase, player, false),
            }
        }
        Ok(())
    }

    fn touch(&mut self, frame: u32, phase: i32, player: i32, kick: bool) {
        let Some(open) = self.open.as_mut().filter(|_| matches!(phase, phase::KICKOFF | phase::PLAYING)) else {
            return;
        };
        if !kick {
            let last = open.last_contact.insert(player, frame);
            if last.is_some_and(|last| frame - last <= CONTACT_GAP) {
                return;
            }
        }
        open.game.touches.push(Touch { frame, player, kick });
    }

    fn open(&mut self, room: &Room, frame: u32, saw_start: bool) -> Result<(), Error> {
        let Some(game) = &room.game else { return Ok(()) };
        self.open = Some(Open {
            game: Match {
                start: frame,
                end: frame,
                goals: Vec::new(),
                touches: Vec::new(),
                red: game.red,
                blue: game.blue,
                partial: true,
                stadium: Arc::clone(&room.stadium),
                ball_count: map_discs(room, game).iter().filter(|d| d.group & group::SCORE != 0).count(),
                ball_damping: game.discs.first().map_or(1.0, |ball| ball.damping),
                frames: Vec::new(),
                tracks: Vec::new(),
            },
            saw_start,
            finished: false,
            pending: Vec::new(),
            last_contact: HashMap::new(),
            index: HashMap::new(),
        });
        self.sample(room, frame)
    }

    /// Guarda cómo está la partida en un fotograma. Repetirlo sustituye lo anterior.
    fn sample(&mut self, room: &Room, frame: u32) -> Result<(), Error> {
        if self.open.as_ref().is_none_or(|open| frame < open.game.start) {
            return Ok(());
        }
        self.fill_pause(frame.saturating_sub(1))?;
        let (Some(open), Some(state)) = (&mut self.open, &room.game) else { return Ok(()) };
        let game = &mut open.game;
        if (state.red, state.blue) != (game.red, game.blue) {
            (game.red, game.blue) = (state.red, state.blue);
            if !open.pending.is_empty() {
                let (frame, team) = open.pending.remove(0);
                game.goals.push(Goal { frame, team, red: state.red, blue: state.blue });
            }
        }

        // Un mismo fotograma puede guardarse dos veces, con alguien que ya no está.
        for track in &mut game.tracks {
            track.spots.truncate((frame - track.first) as usize);
        }
        for player in &room.players {
            let Some(disc) = player.disc.and_then(|disc| state.discs.get(disc)) else { continue };
            let order = self.known.len();
            let (_, name) =
                self.known.entry(player.id).or_insert_with(|| (order, player.name.clone().unwrap_or_default()));
            let at = *open.index.entry(player.id).or_insert_with(|| {
                game.tracks.push(Track { id: player.id, name: name.clone(), first: frame, spots: Vec::new() });
                game.tracks.len() - 1
            });
            let track = &mut game.tracks[at];
            let before = (frame - track.first) as usize;
            self.spots += before + 1 - track.spots.len().min(before);
            if self.spots > MAX_SPOTS {
                return Err(replays::Error::TooLong.into());
            }
            track.spots.resize(before, Spot::OUT);
            let (x, y) = (disc.pos.x as f32, disc.pos.y as f32);
            track.spots.push(Spot { x, y, radius: disc.radius as f32, team: player.team });
        }

        game.frames.truncate((frame - game.start) as usize);
        let ball = state.discs.first();
        game.frames.push(Frame {
            x: ball.map_or(0.0, |ball| ball.pos.x as f32),
            y: ball.map_or(0.0, |ball| ball.pos.y as f32),
            color: ball.map_or(0, |ball| ball.color & 0xff_ffff),
            clock: state.time as f32,
            pace: match state.phase {
                _ if state.pause != 0 => Pace::Paused,
                phase::PLAYING => Pace::Playing,
                _ => Pace::Waiting,
            },
        });
        game.end = frame;
        Ok(())
    }

    /// Los fotogramas que nadie guardó repiten el último, en pausa.
    fn fill_pause(&mut self, until: u32) -> Result<(), Error> {
        let Some(Open { game, .. }) = &mut self.open else { return Ok(()) };
        let Some(&last) = game.frames.last() else { return Ok(()) };
        while game.end < until {
            for track in &mut game.tracks {
                if let Some(&spot) = track.at(game.end) {
                    track.spots.push(spot);
                    self.spots += 1;
                }
            }
            if self.spots > MAX_SPOTS {
                return Err(replays::Error::TooLong.into());
            }
            game.frames.push(Frame { pace: Pace::Paused, ..last });
            game.end += 1;
        }
        Ok(())
    }

    fn close(&mut self, frame: u32, cut_by_end: bool) -> Result<(), Error> {
        self.fill_pause(frame)?;
        let Some(Open { mut game, saw_start, finished, pending, .. }) = self.open.take() else { return Ok(()) };
        // Un gol en el último fotograma puede no haber llegado al marcador.
        for (frame, team) in pending {
            let score = if team == Team::Red { &mut game.red } else { &mut game.blue };
            *score = score.wrapping_add(1);
            game.goals.push(Goal { frame, team, red: game.red, blue: game.blue });
        }
        game.partial = !saw_start || cut_by_end && !finished;
        game.tracks.retain(|track| !track.spots.is_empty());
        game.tracks.sort_by_key(|track| self.known[&track.id].0);
        if game.end > game.start {
            self.matches.push(game);
        }
        Ok(())
    }

    /// La partida nueva se queda con su primer fotograma: la anterior acaba uno antes.
    fn trim_last(&mut self, start: u32) {
        let Some(last) = self.matches.last_mut().filter(|last| last.end >= start) else { return };
        if start <= last.start + 1 {
            self.matches.pop();
            return;
        }
        last.end = start - 1;
        last.frames.truncate((start - last.start) as usize);
        last.tracks.retain(|track| track.first < start);
        for track in &mut last.tracks {
            track.spots.truncate((start - track.first) as usize);
        }
    }
}

fn map_discs<'a>(room: &Room, game: &'a Game) -> &'a [nucleo::stadium::Disc] {
    let players = room.players.iter().filter(|p| p.disc.is_some()).count();
    &game.discs[..game.discs.len().saturating_sub(players)]
}
