//! Cómo se mantiene la partida igual que la de los demás.
//!
//! El anfitrión numera cada mensaje con el fotograma en que se aplica. Aquí hay dos relojes:
//! la partida *confirmada*, que solo avanza cuando se sabe que no falta ningún mensaje, y la
//! *extrapolada*, una copia adelantada hasta el presente con las teclas propias, para dibujar.
//!
//! Este módulo no usa la red ni el reloj: recibe bytes y la hora en milisegundos.

use idiomas::{t, tr};
use std::{
    collections::VecDeque,
    fmt,
    sync::mpsc::{Receiver, TryRecvError, channel},
    thread,
};

use nucleo::{
    bytes::{Malformed, Reader, Text, Writer},
    event::{Action, Event},
    feint::Feints,
    physics::Touch,
    room::{Observer, Room, input, phase},
    stadium::Team,
};
use replays::recorder::Recorder;

use crate::{
    link::{Link, Monitor},
    reel::{Clip, Reel},
    repair::Celebration,
    scorer::{Author, Touches},
};

pub(crate) const FRAMES_PER_MS: f64 = 0.06;
/// Más allá de 2 segundos no se adivina la partida.
const MAX_AHEAD: f64 = 120.0;
/// Un salto mayor que un minuto no puede ser una sala que funciona.
const MAX_JUMP: u32 = 60 * 60;
/// Con la ventana minimizada nadie lee los avisos.
const MAX_NOTICES: usize = 500;
const MAX_WAITING: usize = 10_000;
const MAX_STATE_BYTES: usize = 4 << 20;
const PING_EVERY_MS: f64 = 1000.0;
/// El anfitrión comprueba cada pocos segundos: de sobra para lo que cabe entre dos comprobaciones.
const MAX_TRACE: usize = 2000;

/// Canales, según lo que garantizan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Channel {
    /// Llega todo y en orden.
    Ordered,
    /// Llega todo, pero no siempre en orden.
    Unordered,
    /// Puede perderse, a cambio de no esperar.
    Fast,
}

impl Channel {
    pub fn is_reliable(self) -> bool {
        self != Self::Fast
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// La sala mandó algo que no se entiende.
    Protocol,
    /// El anfitrión nos ha echado.
    Kicked { reason: String, ban: bool, by: String },
}

impl From<Malformed> for Failure {
    fn from(_: Malformed) -> Self {
        Self::Protocol
    }
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::Protocol => f.write_str(t("La sala mandó datos que esta versión no entiende")),
            Self::Kicked { reason, ban, by } => {
                f.write_str(if *ban { t("Te han vetado de la sala") } else { t("Te han expulsado de la sala") })?;
                if !by.is_empty() {
                    f.write_str(&tr!(", por {}", by))?;
                }
                if reason.is_empty() { Ok(()) } else { write!(f, ": {reason}") }
            }
        }
    }
}

/// Algo que el jugador debe ver.
#[derive(Debug, Clone, PartialEq)]
pub enum Notice {
    Chat {
        from: String,
        team: Team,
        text: String,
    },
    Announcement {
        text: String,
        color: i32,
        style: u8,
        sound: u8,
    },
    Joined(String),
    Left {
        name: String,
        reason: Option<String>,
        ban: bool,
    },
    Moved {
        name: String,
        team: Team,
    },
    GameStarted,
    GameStopped,
    Goal {
        team: Team,
        /// Quién ha marcado, si está claro.
        author: Option<Author>,
    },
    Won(Team),
    /// Este jugador ha dado a la pelota.
    Kick(i32),
    /// Este jugador ha enseñado que pateaba con la pelota cerca, y no ha pateado.
    Fake(i32),
    Paused(bool),
    /// La partida propia ya no es la del anfitrión, o ha vuelto a serlo.
    Desynced(bool),
}

#[derive(Debug, Clone)]
pub(crate) struct Scheduled {
    pub frame: u32,
    pub order: u32,
    /// Número que le puso quien lo mandó.
    pub sequence: u32,
    pub event: Event,
    /// La acción tal como llegó, para grabarla o repetirla.
    pub bytes: Box<[u8]>,
}

/// Mensajes ordenados por fotograma y, dentro de cada uno, por orden de llegada al anfitrión.
#[derive(Debug, Clone, Default)]
pub(crate) struct Queue(Vec<Scheduled>);

impl Queue {
    /// Lo coloca en su sitio y devuelve el orden que le ha tocado dentro de su fotograma.
    pub fn insert(&mut self, mut new: Scheduled) -> u32 {
        let mut at = 0;
        for waiting in &self.0 {
            if (waiting.frame, waiting.order) > (new.frame, new.order) {
                break;
            }
            if (waiting.frame, waiting.order) == (new.frame, new.order) {
                new.order += 1;
            }
            at += 1;
        }
        let order = new.order;
        self.0.insert(at, new);
        order
    }

    pub fn iter(&self) -> std::slice::Iter<'_, Scheduled> {
        self.0.iter()
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// Saca el primero si le toca.
    pub fn take_first(&mut self, ready: impl Fn(&Scheduled) -> bool) -> Option<Scheduled> {
        if self.0.first().is_some_and(ready) { Some(self.0.remove(0)) } else { None }
    }

    fn before(&self, frame: u32) -> usize {
        self.0.partition_point(|e| e.frame < frame)
    }
}

/// Mediana en la que pesan más las muestras recientes.
struct Median {
    samples: Vec<(f64, f64, u32)>,
}

impl Median {
    const SIZE: usize = 50;
    const DECAY: f64 = 0.97;

    fn push(&mut self, value: f64) {
        for (_, weight, age) in &mut self.samples {
            *weight *= Self::DECAY;
            *age += 1;
        }
        if self.samples.len() >= Self::SIZE
            && let Some(oldest) = (0..self.samples.len()).max_by_key(|&i| self.samples[i].2)
        {
            self.samples.remove(oldest);
        }
        let at = self.samples.partition_point(|&(other, ..)| other <= value);
        self.samples.insert(at, (value, 1.0, 0));
    }

    fn get(&self) -> f64 {
        let half = self.samples.iter().map(|s| s.1).sum::<f64>() / 2.0;
        let mut sum = 0.0;
        for &(value, weight, _) in &self.samples {
            sum += weight;
            if sum >= half {
                return value;
            }
        }
        self.samples.last().map_or(0.0, |s| s.0)
    }
}

/// Lo que el jugador manda al entrar.
#[derive(Debug, Clone)]
pub struct Profile {
    pub name: Text,
    pub flag: Text,
    pub avatar: Option<Text>,
}

/// Respuesta al saludo del anfitrión: la firma de la identidad y los datos del jugador.
pub fn hello(signature: &[u8], profile: &Profile) -> Vec<u8> {
    let Profile { mut name, mut flag, mut avatar } = profile.clone();
    name.truncate(25);
    flag.truncate(3);
    if let Some(avatar) = &mut avatar {
        avatar.truncate(2);
    }
    let mut data = Writer::default();
    data.text(&name);
    data.text(&flag);
    data.optional_text(avatar.as_ref());
    let data = data.into_bytes();
    let mut w = Writer::default();
    w.u8(0);
    for part in [signature, &data] {
        w.varint(part.len() as i32);
        w.bytes(part);
    }
    w.into_bytes()
}

/// Mensaje del anfitrión antes de estar dentro.
pub enum Welcome {
    /// Bytes que hay que firmar para demostrar la identidad.
    Challenge(Vec<u8>),
    Inside(Box<Timeline>),
    /// Se ha adelantado al estado de la sala por otro canal: hay que guardarlo para después.
    Early,
}

pub fn welcome(message: &[u8]) -> Result<Welcome, Failure> {
    let mut r = Reader::new(message);
    match r.u8()? {
        0 => {
            let len = r.len()?;
            Ok(Welcome::Challenge(r.bytes(len)?.to_vec()))
        }
        1 => Timeline::open(r.bytes(r.remaining())?).map(|timeline| Welcome::Inside(Box::new(timeline))),
        5 => Err(kicked(&mut r)?),
        _ => Ok(Welcome::Early),
    }
}

fn kicked(r: &mut Reader) -> Result<Failure, Failure> {
    let (ban, reason) = (r.bool()?, r.text()?.to_string());
    let by = if r.is_empty() { String::new() } else { r.text()?.to_string() };
    Ok(Failure::Kicked { reason, ban, by })
}

/// Una grabación terminada. Convertirla en archivo lleva un rato: mejor fuera de la red.
pub struct Recording {
    recorder: Recorder,
    end: u32,
    /// La pidió el jugador; si no, es la automática de una partida.
    pub by_hand: bool,
}

impl Recording {
    pub(crate) fn new(recorder: Recorder, end: u32) -> Self {
        Self { recorder, end, by_hand: false }
    }

    pub fn seconds(&self) -> u32 {
        self.recorder.frames(self.end) / 60
    }

    pub fn into_file(self) -> Vec<u8> {
        self.recorder.finish(self.end)
    }
}

/// Comprobaciones malas seguidas que se graban; hay una cada diez segundos.
const MAX_FAILED: u32 = 6;

/// Lo que ha pasado desde la última vez que la partida coincidía, para saber qué la separó.
#[derive(Default)]
struct Trace {
    good: Option<u32>,
    /// Fotograma y tipo de cada mensaje, sin su contenido: ahí van nombres y chat.
    /// Los que llegan solo para nosotros suman 100.
    events: Vec<(u32, u8)>,
    report: Option<String>,
    /// La partida desde la última comprobación buena, por si la siguiente falla.
    black_box: Option<Recorder>,
    /// Comprobaciones malas desde entonces.
    failed: u32,
    separated: Option<Recording>,
}

/// Una comprobación mala que quizá se explique por la celebración de un gol. Se busca aparte.
struct Search {
    found: Receiver<Option<i32>>,
    frame: u32,
    /// Lo que se contará si no tiene arreglo.
    report: String,
}

/// Tras el aviso del protocolo, nadie espera una extrapolación mayor de un segundo.
pub const EXTRAPOLATION: std::ops::RangeInclusive<i32> = -200..=1000;

/// Aprende cuánto más tarde de lo previsto cuentan las teclas propias. Con mala red llegan tarde: la
/// ficha arranca aquí, y al volver la tecla da un salto atrás.
#[derive(Default)]
struct Lateness {
    active: bool,
    /// Número de cada tecla enviada, el fotograma pedido y el que se enseñó.
    sent: VecDeque<(u32, u32, u32)>,
    /// Fotogramas de retraso de las últimas teclas, y lo que falló lo enseñado.
    late: VecDeque<f64>,
    missed: VecDeque<f64>,
    /// Lo que se adelanta ahora, en fotogramas.
    shift: f64,
    moved: f64,
}

impl Lateness {
    const KEPT: usize = 7;
    /// 200 ms. Más allá se adivina demasiado.
    const MAX: f64 = 12.0;
    /// Fotogramas por milisegundo: 100 ms de cambio tardan medio segundo.
    const PACE: f64 = 0.012;

    fn sent(&mut self, sequence: u32, asked: u32, shown: u32) {
        self.sent.push_back((sequence, asked, shown));
        if self.sent.len() > 256 {
            self.sent.pop_front();
        }
    }

    fn returned(&mut self, sequence: u32, frame: u32) {
        let Some(at) = self.sent.iter().position(|sent| sent.0 == sequence) else { return };
        let (_, asked, shown) = self.sent[at];
        self.sent.drain(..=at);
        let after = |from: u32| f64::from(frame) - f64::from(from);
        for (list, value) in [(&mut self.late, after(asked)), (&mut self.missed, after(shown).abs())] {
            list.push_back(value);
            if list.len() > Self::KEPT {
                list.pop_front();
            }
        }
    }

    fn update(&mut self, now: f64) {
        let most = (now - self.moved).max(0.0) * Self::PACE;
        self.moved = now;
        let mut late: Vec<_> = self.late.iter().copied().collect();
        late.sort_by(f64::total_cmp);
        // Si llegan tarde casi todas es que el ping ha subido. Unas pocas son paquetes perdidos, y
        // adelantarse por ellas empeoraría las demás.
        let usual = late.get(1).filter(|_| late.len() == Self::KEPT).map_or(0.0, |late| late.clamp(0.0, Self::MAX));
        let wanted = if self.active { usual } else { 0.0 };
        self.shift += (wanted - self.shift).clamp(-most, most);
    }

    /// Lo que han fallado de media las últimas teclas, en fotogramas.
    fn missed(&self) -> f64 {
        self.missed.iter().sum::<f64>() / self.missed.len().max(1) as f64
    }
}

/// La tecla de patear, casi tal como se pulsa.
///
/// Con extrapolación se ve la pelota en el pie antes de que llegue, y un pase corto se queda por el camino.
/// Los toques de pase se sueltan un poco más tarde, con un tope. Los más cortos no se tocan, porque son
/// las fakes: enseñar que se patea y no llegar a hacerlo. No mira la pelota ni decide cuándo patear.
#[derive(Default)]
struct Tap {
    /// Sin ninguna ayuda: se suelta cuando se suelta.
    plain: bool,
    /// Lo último que se ha mandado.
    sent: i32,
    pressed: f64,
    /// Cuándo hay que soltarla, y las teclas que quedarán.
    waiting: Option<(f64, i32)>,
}

impl Tap {
    /// Dos fotogramas. Uno más corto puede llegar a la sala pulsado y soltado a la vez, y no cuenta.
    const SHORTEST: f64 = 33.0;
    /// Lo que dura una fake como mucho, en milisegundos.
    const FAKE: f64 = 100.0;
    /// La parte del adelanto que se añade a un pase, y su tope.
    const HELP: f64 = 0.25;
    const MOST: f64 = 50.0;

    /// Cuándo soltar una tecla que el jugador ha soltado en `now`.
    fn release(&self, now: f64, ahead: i32) -> f64 {
        if self.plain {
            return now;
        }
        if now - self.pressed < Self::FAKE {
            return now.max(self.pressed + Self::SHORTEST);
        }
        now + (f64::from(ahead) * Self::HELP).clamp(0.0, Self::MOST)
    }

    /// Lo que hay que mandar cuando el jugador cambia las teclas.
    fn change(&mut self, keys: i32, now: f64, ahead: i32) -> Vec<i32> {
        let (kick, was) = (keys & input::KICK != 0, self.sent & input::KICK != 0);
        let mut send = Vec::new();
        if kick {
            // Otro toque sin haber soltado el anterior.
            if self.waiting.take().is_some() {
                send.push(keys & !input::KICK);
            }
            if !was || !send.is_empty() {
                self.pressed = now;
            }
            send.push(keys);
        } else if was {
            let at = match self.waiting {
                Some((at, _)) => at,
                None => self.release(now, ahead),
            };
            if at > now {
                self.waiting = Some((at, keys));
                send.push(keys | input::KICK);
            } else {
                self.waiting = None;
                send.push(keys);
            }
        } else {
            send.push(keys);
        }
        send.retain(|&keys| std::mem::replace(&mut self.sent, keys) != keys);
        send
    }

    /// Si ya toca soltarla, las teclas que quedan.
    fn due(&mut self, now: f64) -> Option<i32> {
        let (_, keys) = self.waiting.take_if(|(at, _)| *at <= now)?;
        self.sent = keys;
        Some(keys)
    }
}

pub struct Timeline {
    room: Room,
    me: i32,
    frame: u32,
    /// Mensajes aplicados en los fotogramas ya cerrados, y en el actual.
    closed: u32,
    applied: u32,
    waiting: Queue,
    /// Teclas propias que el anfitrión todavía no ha devuelto.
    predicted: Queue,
    /// Avisos del anfitrión: en tal fotograma se han mandado tantos mensajes.
    marks: Vec<(u32, u32)>,
    /// Diferencia entre el reloj del anfitrión y el de aquí, en fotogramas.
    offset: Median,
    ping: Median,
    last_ping: f64,
    next_sequence: u32,
    desynced: bool,
    checks: u32,
    trace: Trace,
    /// El último gol, hasta que una comprobación confirme lo que vino después.
    celebration: Option<Celebration>,
    search: Option<Search>,
    /// Cuándo avanzó por última vez la partida confirmada.
    advanced: Option<f64>,
    link: Link,
    /// Milisegundos que el jugador quiere adelantar, además del retraso medido.
    extrapolation: i32,
    lateness: Lateness,
    tap: Tap,
    recorder: Option<(Recorder, bool)>,
    record_matches: bool,
    recordings: Vec<Recording>,
    reel: Reel,
    notices: Vec<Notice>,
    touches: Touches,
    feints: Feints,
    outgoing: Vec<(Channel, Vec<u8>)>,
}

impl Timeline {
    fn open(compressed: &[u8]) -> Result<Self, Failure> {
        let content = miniz_oxide::inflate::decompress_to_vec_with_limit(compressed, MAX_STATE_BYTES)
            .map_err(|_| Failure::Protocol)?;
        let mut r = Reader::new(&content);
        let (me, frame, closed) = (r.u16()?.into(), r.u32()?, r.u32()?);
        let applied = r.varint()? as u32;
        let room = Room::read(&mut r)?;
        let black_box = Some(Recorder::new(&room, frame));
        let mut timeline = Self {
            room,
            me,
            frame,
            closed,
            applied,
            waiting: Queue::default(),
            predicted: Queue::default(),
            marks: Vec::new(),
            offset: Median { samples: Vec::new() },
            ping: Median { samples: Vec::new() },
            last_ping: f64::NEG_INFINITY,
            next_sequence: 1,
            desynced: false,
            checks: 0,
            trace: Trace { black_box, ..Trace::default() },
            celebration: None,
            search: None,
            advanced: None,
            link: Link::default(),
            extrapolation: 0,
            lateness: Lateness::default(),
            tap: Tap::default(),
            recorder: None,
            record_matches: false,
            recordings: Vec::new(),
            reel: Reel::default(),
            notices: Vec::new(),
            touches: Touches::default(),
            feints: Feints::default(),
            outgoing: Vec::new(),
        };
        while !r.is_empty() {
            let scheduled = read_scheduled(&mut r)?;
            timeline.schedule(scheduled)?;
        }
        Ok(timeline)
    }

    pub fn receive(&mut self, message: &[u8], now: f64) -> Result<(), Failure> {
        let before = self.frame;
        let result = self.read(message, now);
        self.settle();
        if self.frame != before || self.advanced.is_none() {
            self.link.advanced(self.advanced.unwrap_or(now), now);
            self.advanced = Some(now);
        }
        result
    }

    fn read(&mut self, message: &[u8], now: f64) -> Result<(), Failure> {
        let unread = self.notices.len().saturating_sub(MAX_NOTICES - 1);
        self.notices.drain(..unread);
        let mut r = Reader::new(message);
        match r.u8()? {
            // Otra vez el estado entero. Lo hacen las salas que enseñan a cada uno algo distinto.
            1 => self.renew(Self::open(r.bytes(r.remaining())?)?),
            2 => {
                let scheduled = read_scheduled(&mut r)?;
                if scheduled.event.by == self.me {
                    self.predicted.0.retain(|e| e.sequence != scheduled.sequence);
                    self.lateness.returned(scheduled.sequence, scheduled.frame);
                }
                self.schedule(scheduled)?;
                self.advance()?;
            }
            3 => {
                self.marks.push((r.u32()?, r.u32()?));
                self.advance()?;
            }
            4 => {
                let (host_frame, sent) = (r.f64()?, r.f64()?);
                // Solo cuentan las respuestas posibles: ni del futuro ni de hace un minuto.
                if host_frame.is_finite() && (0.0..60_000.0).contains(&(now - sent)) {
                    self.offset.push(host_frame - sent * FRAMES_PER_MS);
                    self.ping.push(now - sent);
                    self.link.answered(sent, now);
                }
            }
            5 => return Err(kicked(&mut r)?),
            // Mensaje solo para nosotros, fuera del orden de la partida.
            6 => {
                let kind = 100 + message.get(1).copied().unwrap_or_default() % 100;
                let event = Event { by: 0, action: Action::read(&mut r)? };
                self.note(kind);
                self.apply(event);
            }
            _ => {}
        }
        Ok(())
    }

    /// Sigue desde otro estado, como si se acabara de entrar, sin perder lo elegido ni lo grabado.
    fn renew(&mut self, new: Self) {
        let by_hand = self.recorder.as_ref().map(|(_, by_hand)| *by_hand);
        self.stop_recording();
        if new.frame.abs_diff(self.frame) > 120 {
            // Cuenta los fotogramas de otra manera: lo medido hasta ahora ya no vale.
            self.offset = Median { samples: Vec::new() };
        }
        let separated = self.trace.separated.take();
        Self {
            room: self.room,
            me: self.me,
            frame: self.frame,
            closed: self.closed,
            applied: self.applied,
            waiting: self.waiting,
            predicted: self.predicted,
            marks: self.marks,
            trace: self.trace,
            celebration: self.celebration,
            search: self.search,
            touches: self.touches,
            feints: self.feints,
            ..
        } = new;
        self.trace.separated = separated;
        self.reel.cut();
        if std::mem::take(&mut self.desynced) {
            self.notices.push(Notice::Desynced(false));
        }
        match by_hand {
            Some(true) => self.record(true),
            _ if self.record_matches && self.room.game.is_some() => self.record(false),
            _ => {}
        }
    }

    fn schedule(&mut self, scheduled: Scheduled) -> Result<(), Failure> {
        if scheduled.frame < self.frame || self.waiting.0.len() >= MAX_WAITING {
            return Err(Failure::Protocol);
        }
        if scheduled.frame == self.frame && scheduled.order <= self.applied {
            self.apply_in_order(scheduled);
        } else {
            self.waiting.insert(scheduled);
        }
        Ok(())
    }

    /// Avanza hasta la última marca de la que ya se tienen todos los mensajes.
    fn advance(&mut self) -> Result<(), Failure> {
        for (frame, sent) in std::mem::take(&mut self.marks) {
            if frame <= self.frame {
                continue;
            }
            let known = self.closed.wrapping_add(self.applied).wrapping_add(self.waiting.before(frame) as u32);
            if known == sent {
                self.advance_to(frame)?;
            } else {
                self.marks.push((frame, sent));
            }
        }
        if self.marks.len() > MAX_WAITING {
            return Err(Failure::Protocol);
        }
        let frame = self.frame;
        self.marks.retain(|&(marked, _)| marked > frame);
        self.predicted.0.retain(|e| e.frame >= frame);
        Ok(())
    }

    fn advance_to(&mut self, target: u32) -> Result<(), Failure> {
        if target - self.frame > MAX_JUMP {
            return Err(Failure::Protocol);
        }
        while self.frame < target {
            while let Some(next) = self.waiting.take_first(|e| e.frame == self.frame) {
                self.apply_in_order(next);
            }
            let mut notices = std::mem::take(&mut self.notices);
            let (seen, playing) = (notices.len(), self.room.game.is_some());
            let celebrating = |room: &Room| room.game.as_ref().is_some_and(|g| g.phase == phase::AFTER_GOAL);
            let celebrated = celebrating(&self.room);
            let mut noted = Noted { notices: &mut notices, touches: &mut self.touches, frame: self.frame };
            self.room.step(&mut noted);
            self.feints.look(&self.room, &mut noted);
            for notice in &mut notices[seen..] {
                if let Notice::Goal { team, author } = notice {
                    *author = self.touches.author(&self.room, *team, self.frame);
                    if let Some((recorder, _)) = &mut self.recorder {
                        recorder.goal(self.frame + 1, *team);
                    }
                    self.reel.goal(self.frame + 1, *team, author.clone());
                }
            }
            self.notices = notices;
            self.closed = self.closed.wrapping_add(self.applied);
            self.applied = 0;
            self.frame += 1;
            if self.celebration.as_ref().is_some_and(|c| c.too_long(self.frame)) {
                self.celebration = None;
            }
            if !celebrated && celebrating(&self.room) && self.celebration.is_none() && !self.desynced {
                self.celebration = Some(Celebration::new(&self.room, self.frame));
            }
            self.match_changed(playing);
            self.reel.tick(&self.room, self.frame);
        }
        while let Some(next) = self.waiting.take_first(|e| e.frame == self.frame && e.order == self.applied) {
            self.apply_in_order(next);
        }
        Ok(())
    }

    /// Aplica un mensaje que forma parte de la partida de todos.
    fn apply_in_order(&mut self, scheduled: Scheduled) {
        self.applied += 1;
        if let Some((recorder, _)) = &mut self.recorder {
            recorder.event(self.frame, scheduled.event.by, &scheduled.bytes);
        }
        self.reel.event(self.frame, scheduled.event.by, &scheduled.bytes);
        if let Some(black_box) = &mut self.trace.black_box {
            black_box.event(self.frame, scheduled.event.by, &scheduled.bytes);
        }
        if self.trace.black_box.as_ref().is_some_and(Recorder::full) {
            self.trace.black_box = None;
        }
        if !matches!(scheduled.event.action, Action::ConsistencyCheck(_)) {
            self.note(scheduled.bytes.first().copied().unwrap_or_default());
        }
        let playing = self.room.game.is_some();
        self.apply(scheduled.event);
        self.match_changed(playing);
    }

    fn note(&mut self, kind: u8) {
        if self.trace.events.len() < MAX_TRACE {
            self.trace.events.push((self.frame, kind));
        }
    }

    /// Empieza y termina las grabaciones automáticas.
    fn match_changed(&mut self, was_playing: bool) {
        let playing = self.room.game.is_some();
        if self.recorder.as_ref().is_some_and(|(recorder, by_hand)| recorder.full() || !by_hand && !playing) {
            self.stop_recording();
        }
        if playing && !was_playing && self.record_matches && self.recorder.is_none() {
            self.record(false);
        }
    }

    fn record(&mut self, by_hand: bool) {
        self.recorder = Some((Recorder::new(&self.room, self.frame), by_hand));
    }

    pub fn start_recording(&mut self) {
        self.stop_recording();
        self.record(true);
    }

    /// Termina la grabación en curso, si la hay.
    pub fn stop_recording(&mut self) {
        if let Some((recorder, by_hand)) = self.recorder.take() {
            self.recordings.push(Recording { recorder, end: self.frame, by_hand });
        }
    }

    pub fn recording(&self) -> bool {
        self.recorder.is_some()
    }

    /// Graba sola cada partida, también la que ya esté en marcha.
    pub fn record_matches(&mut self, wanted: bool) {
        if wanted && !self.record_matches && self.recorder.is_none() && self.room.game.is_some() {
            self.record(false);
        }
        self.record_matches = wanted;
    }

    pub fn take_recordings(&mut self) -> Vec<Recording> {
        std::mem::take(&mut self.recordings)
    }

    /// Tener siempre a mano los últimos segundos, para las repeticiones de los goles.
    pub fn keep_reel(&mut self, wanted: bool) {
        self.reel.want(wanted);
    }

    pub fn take_clips(&mut self) -> Vec<Clip> {
        self.reel.take()
    }

    /// Se adelanta sola lo que suelen tardar de más las teclas. A la sala no se le manda nada distinto.
    pub fn set_automatic(&mut self, wanted: bool) {
        self.lateness.active = wanted;
    }

    /// Lo que se está adelantando sola y lo que han fallado las últimas teclas, en milisegundos.
    pub fn lateness(&self) -> (f64, f64) {
        (self.lateness.shift / FRAMES_PER_MS, self.lateness.missed() / FRAMES_PER_MS)
    }

    /// Que la tecla de patear dure justo lo que se pulsa.
    pub fn set_plain(&mut self, wanted: bool) {
        self.tap.plain = wanted;
    }

    pub fn set_extrapolation(&mut self, ms: i32) {
        self.extrapolation = ms.clamp(*EXTRAPOLATION.start(), *EXTRAPOLATION.end());
    }

    fn apply(&mut self, event: Event) {
        let name = |room: &Room, id| {
            room.player(id).and_then(|p| p.name.as_ref()).map(ToString::to_string).unwrap_or_default()
        };
        let by = event.by;
        if let Some(celebration) = &mut self.celebration {
            celebration.note(self.frame, &event);
        }
        match &event.action {
            Action::Chat(text) => {
                if let Some(player) = self.room.player(by) {
                    let (from, team) = (name(&self.room, by), player.team);
                    self.notices.push(Notice::Chat { from, team, text: text.to_string() });
                }
            }
            Action::Announcement { text, color, style, sound } if by == 0 => {
                let text = text.to_string();
                self.notices.push(Notice::Announcement { text, color: *color, style: *style, sound: *sound });
            }
            Action::Join { name, .. } if by == 0 => {
                self.notices.push(Notice::Joined(name.as_ref().map(ToString::to_string).unwrap_or_default()));
            }
            Action::Kick { player, reason, ban } if self.room.player(*player).is_some() => {
                let (name, reason) = (name(&self.room, *player), reason.as_ref().map(ToString::to_string));
                self.notices.push(Notice::Left { name, reason, ban: *ban });
            }
            &Action::ConsistencyCheck(expected) if by == 0 => {
                self.checks += 1;
                let sum = self.room.checksum();
                if sum == expected {
                    self.checked(None);
                } else {
                    let report = self.describe(sum, expected);
                    // Si ya se estaba buscando, la comprobación anterior no llegó a explicarse.
                    match self.celebration.clone().filter(|_| self.search.is_none() && !self.desynced) {
                        Some(celebration) => {
                            let ((sender, found), frame) = (channel(), self.frame);
                            // Pueden ser cientos de repeticiones: ni la red ni el dibujo deben esperar.
                            thread::spawn(move || sender.send(celebration.search(frame, expected)));
                            self.search = Some(Search { found, frame, report });
                        }
                        None => self.checked(Some(report)),
                    }
                }
            }
            _ => {}
        }
        let paused = |room: &Room| room.game.as_ref().is_some_and(|g| g.pause == 120);
        let was_paused = paused(&self.room);
        let moved = match event.action {
            Action::SetTeam { player, .. } => self.room.player(player).map(|p| (player, p.team)),
            _ => None,
        };
        let mut notices = std::mem::take(&mut self.notices);
        self.room.apply(event, &mut Noted { notices: &mut notices, touches: &mut self.touches, frame: self.frame });
        self.notices = notices;
        if self.room.game.is_some() && paused(&self.room) != was_paused {
            self.notices.push(Notice::Paused(!was_paused));
        }
        if let Some((id, before)) = moved
            && let Some(player) = self.room.player(id)
            && player.team != before
        {
            self.notices.push(Notice::Moved { name: name(&self.room, id), team: player.team });
        }
    }

    /// Manda un comando. Las teclas se aplican ya en la partida extrapolada.
    pub fn command(&mut self, command: &Action, now: f64) {
        let Action::Input(input) = command else {
            return self.send(command, 0);
        };
        for input in self.tap.change(*input, now, self.chosen()) {
            self.send_input(input, now);
        }
    }

    /// Lo que se adelanta la imagen a mano, en milisegundos. Con la automática no cuenta.
    fn chosen(&self) -> i32 {
        if self.lateness.active { 0 } else { self.extrapolation }
    }

    fn send_input(&mut self, input: i32, now: f64) {
        let ahead = self.ahead(now);
        let (frame, shown) = (self.frame + ahead as u32, self.frame + (ahead + self.lateness.shift) as u32);
        let event = Event { by: self.me, action: Action::Input(input) };
        let sequence = self.next_sequence;
        self.predicted.insert(Scheduled { frame: shown, order: 0, sequence, event, bytes: Box::default() });
        self.lateness.sent(sequence, frame, shown);
        self.send(&Action::Input(input), frame);
    }

    fn send(&mut self, command: &Action, frame: u32) {
        let mut w = Writer::default();
        w.u8(1);
        w.u32(frame);
        w.u32(self.next_sequence);
        command.write(&mut w);
        self.next_sequence += 1;
        self.outgoing.push((Channel::Ordered, w.into_bytes()));
    }

    /// Fotogramas entre la partida confirmada y el momento en que llegaría una tecla pulsada ahora.
    fn ahead(&self, now: f64) -> f64 {
        (now * FRAMES_PER_MS + self.offset.get() - f64::from(self.frame)).clamp(0.0, MAX_AHEAD)
    }

    /// Mensajes por enviar, incluido el que mide el retraso cada segundo.
    pub fn take_outgoing(&mut self, now: f64) -> Vec<(Channel, Vec<u8>)> {
        self.lateness.update(now);
        if let Some(input) = self.tap.due(now) {
            self.send_input(input, now);
        }
        if now - self.last_ping > PING_EVERY_MS {
            self.last_ping = now;
            self.link.sent(now);
            let mut w = Writer::default();
            w.u8(2);
            w.f64(now);
            w.varint(self.ping.get() as i32);
            self.outgoing.push((Channel::Fast, w.into_bytes()));
        }
        std::mem::take(&mut self.outgoing)
    }

    /// Cómo ha ido la conexión en el último minuto.
    pub fn monitor(&self, now: f64) -> Monitor {
        self.link.monitor(now, self.advanced)
    }

    pub fn take_notices(&mut self) -> Vec<Notice> {
        std::mem::take(&mut self.notices)
    }

    /// Lo necesario para calcular la partida en el instante `now`, sin detener la red mientras tanto.
    pub fn snapshot(&self, now: f64) -> Snapshot {
        let mut inputs: Vec<_> = [&self.waiting, &self.predicted]
            .into_iter()
            .flat_map(|queue| &queue.0)
            .filter(|e| matches!(e.event.action, Action::Input(_) | Action::Pause(_)))
            .map(|e| (e.frame, e.event.clone()))
            .collect();
        if let Some((at, input)) = self.tap.waiting {
            // Que se vea ya soltada cuando le toca.
            let frame = self.frame + (self.ahead(at) + self.lateness.shift) as u32;
            inputs.push((frame, Event { by: self.me, action: Action::Input(input) }));
        }
        inputs.sort_by_key(|(frame, _)| *frame);
        // Mientras cambia entre la automática y la elegida se suman, sin saltos.
        let ahead = (self.ahead(now + f64::from(self.chosen())) + self.lateness.shift).min(MAX_AHEAD);
        Snapshot { room: self.room.clone(), frame: self.frame, ahead, inputs }
    }

    pub fn room(&self) -> &Room {
        &self.room
    }

    pub fn me(&self) -> i32 {
        self.me
    }

    pub fn frame(&self) -> u32 {
        self.frame
    }

    /// Retraso de ida y vuelta, en milisegundos.
    pub fn ping(&self) -> f64 {
        self.ping.get()
    }

    fn describe(&self, sum: i32, expected: i32) -> String {
        let room = &self.room;
        let good = self.trace.good.map_or_else(|| "ninguna".into(), |frame| format!("fotograma {frame}"));
        let events: Vec<_> = self.trace.events.iter().map(|(frame, kind)| format!("{frame}:{kind}")).collect();
        format!(
            "fotograma {}, suma propia {sum:08x}, del anfitrión {expected:08x}\n\
             comprobaciones: {}, última comprobación buena: {good}\n\
             mapa: {}, jugadores: {}, en partida: {}\n\
             mensajes desde entonces: {}\n",
            self.frame,
            self.checks,
            room.stadium.name.as_ref().map(ToString::to_string).unwrap_or_default(),
            room.players.len(),
            room.game.is_some(),
            events.join(" "),
        )
    }

    /// Qué pasó antes de separarse, una sola vez.
    pub fn take_report(&mut self) -> Option<String> {
        self.trace.report.take()
    }

    /// Resultado de una comprobación: nada, o qué se sabe de la separación.
    fn checked(&mut self, wrong: Option<String>) {
        self.search = None;
        self.celebration = None;
        self.trace.events.clear();
        let desynced = wrong.is_some();
        // Lo que pase después de separarse también cuenta: cada suma mala es otra pista.
        if desynced {
            if !self.desynced {
                self.trace.report = wrong;
            }
            self.trace.failed += 1;
            if self.trace.failed == MAX_FAILED {
                self.close_black_box();
            }
        } else {
            if self.trace.failed > 0 {
                self.trace.report = Some(format!(
                    "fotograma {}, vuelve a coincidir tras {} comprobaciones malas\n",
                    self.frame, self.trace.failed
                ));
                self.close_black_box();
            }
            self.trace.failed = 0;
            self.trace.good = Some(self.frame);
            self.trace.black_box = Some(Recorder::new(&self.room, self.frame));
        }
        if desynced != self.desynced {
            self.desynced = desynced;
            self.notices.push(Notice::Desynced(desynced));
            self.send(&Action::Desynced(desynced), 0);
        }
    }

    /// Si ya se sabe cuánto duró la celebración, rehace la partida desde el gol.
    fn settle(&mut self) {
        let Some(search) = &self.search else { return };
        let found = match search.found.try_recv() {
            Err(TryRecvError::Empty) => return,
            found => found.ok().flatten(),
        };
        let Some(search) = self.search.take() else { return };
        let (Some(countdown), Some(celebration)) = (found, &self.celebration) else {
            return self.checked(Some(search.report));
        };
        let playing = self.room.game.is_some();
        let report = format!(
            "fotograma {}, corregida: la celebración del gol del fotograma {} duró {countdown} fotogramas\n",
            search.frame,
            celebration.frame()
        );
        self.room = celebration.replay(countdown, self.frame);
        self.reel.cut();
        self.checked(None);
        self.trace.report = Some(report);
        self.match_changed(playing);
    }

    fn close_black_box(&mut self) {
        if let Some(recorder) = self.trace.black_box.take() {
            // El fotograma de más es para que se repita también la última comprobación.
            self.trace.separated = Some(Recording { recorder, end: self.frame + 1, by_hand: false });
        }
    }

    /// La partida separada, desde la última vez que coincidía hasta que vuelve a coincidir.
    /// Al salir de la sala, hasta donde haya llegado.
    pub fn take_black_box(&mut self, leaving: bool) -> Option<Recording> {
        if leaving && self.trace.failed > 0 {
            self.close_black_box();
        }
        self.trace.separated.take()
    }

    /// Milisegundos desde que la partida confirmada no avanza.
    pub fn waited(&self, now: f64) -> f64 {
        self.advanced.map_or(0.0, |at| (now - at).max(0.0))
    }

    pub fn desynced(&self) -> bool {
        self.desynced
    }

    /// Veces que se ha comparado la partida con la del anfitrión.
    pub fn checks(&self) -> u32 {
        self.checks
    }
}

fn read_scheduled(r: &mut Reader) -> Result<Scheduled, Malformed> {
    let (frame, order) = (r.u32()?, r.varint()? as u32);
    let (by, sequence) = (r.u16()?.into(), r.u32()?);
    let before = r.rest();
    let action = Action::read(r)?;
    let bytes = before[..before.len() - r.remaining()].into();
    Ok(Scheduled { frame, order, sequence, event: Event { by, action }, bytes })
}

pub(crate) fn write_scheduled(scheduled: &Scheduled, w: &mut Writer) {
    w.u32(scheduled.frame);
    w.varint(scheduled.order as i32);
    w.u16(scheduled.event.by as u16);
    w.u32(scheduled.sequence);
    w.bytes(&scheduled.bytes);
}

pub struct Snapshot {
    room: Room,
    frame: u32,
    ahead: f64,
    inputs: Vec<(u32, Event)>,
}

impl Snapshot {
    /// El fotograma confirmado del que parte.
    pub fn frame(&self) -> u32 {
        self.frame
    }

    /// El instante que enseña, en fotogramas.
    pub fn at(&self) -> f64 {
        f64::from(self.frame) + self.ahead
    }

    /// Adelanta la copia hasta el presente.
    pub fn simulate(self) -> Room {
        self.simulate_with(None).0
    }

    /// Además, cómo estaba en otro instante cercano, si no es anterior a lo confirmado.
    pub fn simulate_with(self, other: Option<f64>) -> (Room, Option<Room>) {
        let Self { mut room, frame, ahead, inputs } = self;
        let mut inputs = inputs.into_iter().peekable();
        let split = |ahead: f64| (ahead as u32, ahead - f64::from(ahead as u32));
        let (whole, fraction) = split(ahead);
        let other = other.map(|at| at - f64::from(frame)).filter(|ahead| (0.0..=MAX_AHEAD).contains(ahead)).map(split);
        let (mut shown, mut before) = (None, None);
        for step in 0..=other.map_or(whole, |(other, _)| other.max(whole)) {
            while let Some(input) = inputs.next_if(|(at, _)| *at <= frame + step) {
                room.apply(input.1, &mut ());
            }
            if let Some((other, fraction)) = other
                && step == other
            {
                let mut room = room.clone();
                room.step_fraction(fraction, &mut ());
                before = Some(room);
            }
            if step == whole {
                let mut room = room.clone();
                room.step_fraction(fraction, &mut ());
                shown = Some(room);
            }
            room.step(&mut ());
        }
        (shown.unwrap_or(room), before)
    }
}

struct Noted<'a> {
    notices: &'a mut Vec<Notice>,
    touches: &'a mut Touches,
    frame: u32,
}

impl Observer for Noted<'_> {
    fn game_started(&mut self) {
        *self.touches = Touches::default();
        self.notices.push(Notice::GameStarted);
    }
    fn game_stopped(&mut self) {
        self.notices.push(Notice::GameStopped);
    }
    fn kicked_off(&mut self) {
        self.touches.kicked_off();
    }
    fn goal(&mut self, scorer: Team) {
        self.notices.push(Notice::Goal { team: scorer, author: None });
    }
    fn game_won(&mut self, winner: Team) {
        self.notices.push(Notice::Won(winner));
    }
    fn ball_kicked(&mut self, player: i32) {
        self.touches.touch(player, self.frame, true);
        self.notices.push(Notice::Kick(player));
    }
    fn faked(&mut self, player: i32) {
        self.notices.push(Notice::Fake(player));
    }
    fn collision(&mut self, a: Touch, b: Touch) {
        // La pelota es el disco 0, y siempre llega primero el de menor número.
        if let ((0, _), (_, Some(player))) = (a, b) {
            self.touches.touch(player, self.frame, false);
        }
    }
}

#[cfg(test)]
mod tests {
    use nucleo::{event::DiscChange, stadium::Stadium};

    use super::*;
    use crate::{glide::Glide, link::Probe};

    /// Un anfitrión de mentira: numera los mensajes y lleva la partida de referencia.
    struct Host {
        room: Room,
        frame: u32,
        closed: u32,
        applied: u32,
    }

    impl Host {
        fn new() -> Self {
            let mut w = Writer::default();
            w.optional_text(Some(&"Sala".into()));
            w.bool(false);
            w.i32(3);
            w.i32(3);
            w.i16(1);
            w.u8(0);
            w.u8(2);
            Stadium::builtins()[0].write(&mut w);
            w.bool(false);
            w.u8(0);
            for _ in 0..2 {
                w.u8(0);
                w.i32(-1);
                w.u8(1);
                w.i32(0xff0000);
            }
            let room = Room::read(&mut Reader::new(&w.into_bytes())).unwrap();
            let mut host = Self { room, frame: 500, closed: 40, applied: 0 };
            for id in [1, 2] {
                let name = Some(format!("j{id}").as_str().into());
                host.event(0, 0, |w| {
                    w.u8(5);
                    w.i32(id);
                    w.optional_text(name.as_ref());
                    w.optional_text(None);
                    w.optional_text(None);
                });
                host.command(0, 0, &Action::SetTeam { player: id, team: if id == 1 { Team::Red } else { Team::Blue } });
            }
            host.event(0, 0, |w| w.u8(7));
            host
        }

        fn state(&self, me: u16) -> Vec<u8> {
            let mut w = Writer::default();
            w.u16(me);
            w.u32(self.frame);
            w.u32(self.closed);
            w.varint(self.applied as i32);
            self.room.write(&mut w);
            let mut message = vec![1];
            message.extend(miniz_oxide::deflate::compress_to_vec(&w.into_bytes(), 6));
            message
        }

        fn join(&self, me: u16) -> Timeline {
            match welcome(&self.state(me)) {
                Ok(Welcome::Inside(timeline)) => *timeline,
                _ => panic!("no se pudo entrar"),
            }
        }

        fn event(&mut self, by: u16, sequence: u32, write: impl Fn(&mut Writer)) -> Vec<u8> {
            let mut body = Writer::default();
            write(&mut body);
            let body = body.into_bytes();
            let action = Action::read(&mut Reader::new(&body)).unwrap();
            self.room.apply(Event { by: by.into(), action }, &mut ());
            let mut w = Writer::default();
            w.u8(2);
            w.u32(self.frame);
            w.varint(self.applied as i32);
            w.u16(by);
            w.u32(sequence);
            w.bytes(&body);
            self.applied += 1;
            w.into_bytes()
        }

        fn command(&mut self, by: u16, sequence: u32, command: &Action) -> Vec<u8> {
            self.event(by, sequence, |w| command.write(w))
        }

        fn check(&mut self) -> Vec<u8> {
            let sum = self.room.checksum();
            self.event(0, 0, |w| {
                w.u8(2);
                w.varint(4);
                w.i32(sum);
            })
        }

        fn step(&mut self) {
            self.room.step(&mut ());
            self.closed += self.applied;
            self.applied = 0;
            self.frame += 1;
        }

        fn mark(&self) -> Vec<u8> {
            let mut w = Writer::default();
            w.u8(3);
            w.u32(self.frame);
            w.u32(self.closed + self.applied);
            w.into_bytes()
        }

        fn pong(&self, host_frame: f64, sent: f64) -> Vec<u8> {
            let mut w = Writer::default();
            w.u8(4);
            w.f64(host_frame);
            w.f64(sent);
            w.into_bytes()
        }
    }

    fn position(room: &Room, id: i32) -> f64 {
        room.game.as_ref().unwrap().discs[room.player(id).unwrap().disc.unwrap()].pos.x
    }

    #[test]
    fn si_la_sala_vuelve_a_mandarlo_todo_se_empieza_de_nuevo() {
        let host = Host::new();
        let mut client = host.join(1);
        client.receive(&host.mark(), 0.0).unwrap();
        client.start_recording();
        // Otra sala distinta, con otros jugadores y otro mapa, como hacen las que tienen un menú para cada uno.
        let mut other = Host::new();
        (other.frame, other.closed) = (90_000, 7);
        other.event(0, 0, |w| w.u8(8));
        for id in 10..40 {
            other.event(0, 0, |w| {
                w.u8(5);
                w.i32(id);
                w.optional_text(Some(&"letra".into()));
                w.optional_text(None);
                w.optional_text(None);
            });
        }
        client.receive(&other.state(2), 20.0).unwrap();
        assert_eq!((client.me(), client.frame(), client.room().players.len()), (2, 90_000, 32));
        assert_eq!(client.room().checksum(), other.room.checksum());
        // Lo grabado hasta ahí se guarda, y se sigue grabando aparte.
        assert!(client.recording() && client.take_recordings().len() == 1);
        // Desde ahí se sigue como siempre.
        let join = other.event(0, 0, |w| w.u8(7));
        client.receive(&join, 30.0).unwrap();
        for _ in 0..30 {
            other.step();
        }
        client.receive(&other.mark(), 40.0).unwrap();
        let check = other.check();
        client.receive(&check, 50.0).unwrap();
        client.receive(&other.mark(), 60.0).unwrap();
        assert_eq!((client.frame(), client.room().checksum()), (other.frame, other.room.checksum()));
        assert!(!client.take_notices().contains(&Notice::Desynced(true)));
        // Un estado roto se rechaza sin caerse.
        assert!(client.receive(&[1, 9, 9, 9], 70.0).is_err());
    }

    #[test]
    fn no_avanza_mientras_falte_un_mensaje() {
        let mut host = Host::new();
        let mut client = host.join(1);
        let missing = host.command(2, 1, &Action::Input(input::LEFT));
        for _ in 0..10 {
            host.step();
        }
        client.receive(&host.mark(), 0.0).unwrap();
        assert_eq!(client.frame(), 500);
        client.receive(&missing, 0.0).unwrap();
        assert_eq!(client.frame(), 510);
        assert_eq!(client.room().checksum(), host.room.checksum());
    }

    #[test]
    fn mensajes_desordenados_dan_la_misma_partida() {
        let mut host = Host::new();
        let mut client = host.join(1);
        let mut seed = 5u32;
        let mut random = move |limit: usize| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) as usize % limit
        };
        let mut travelling: Vec<Vec<u8>> = Vec::new();
        for frame in 0..6000 {
            for by in [1, 2] {
                if random(6) == 0 {
                    travelling.push(host.command(by, 0, &Action::Input(random(32) as i32)));
                }
            }
            if frame % 600 == 599 {
                travelling.push(host.check());
            }
            host.step();
            if frame % 7 == 0 {
                travelling.push(host.mark());
            }
            while travelling.len() > 12 {
                let message = travelling.remove(random(travelling.len()));
                client.receive(&message, 0.0).unwrap();
            }
        }
        travelling.push(host.mark());
        for message in travelling {
            client.receive(&message, 0.0).unwrap();
        }
        assert_eq!(client.frame(), host.frame);
        assert_eq!(client.room().checksum(), host.room.checksum());
        assert_eq!((client.checks(), client.desynced()), (10, false));
    }

    #[test]
    fn las_teclas_propias_se_ven_al_momento_y_no_se_aplican_dos_veces() {
        let mut host = Host::new();
        let mut client = host.join(1);
        // Un paquete tarda 50 ms en ir: 3 fotogramas.
        client.receive(&host.pong(506.0, 0.0), 100.0).unwrap();
        let start = position(client.room(), 1);
        let still = position(&client.snapshot(200.0).simulate(), 1);
        assert_eq!(still, start);

        client.command(&Action::Input(input::RIGHT), 100.0);
        let predicted = position(&client.snapshot(200.0).simulate(), 1);
        assert!(predicted > start, "{predicted}");
        assert_eq!(position(client.room(), 1), start);

        let sent = client.take_outgoing(100.0);
        assert_eq!(sent.iter().filter(|(channel, _)| *channel == Channel::Ordered).count(), 1);
        for _ in 0..12 {
            host.step();
        }
        let echo = host.command(1, 1, &Action::Input(input::RIGHT));
        client.receive(&echo, 150.0).unwrap();
        client.receive(&host.mark(), 150.0).unwrap();
        assert_eq!(client.predicted.0.len(), 0);
        let confirmed = position(&client.snapshot(200.0).simulate(), 1);
        assert_eq!(confirmed, predicted);
    }

    #[test]
    fn avisa_si_la_partida_se_separa_de_la_del_anfitrion() {
        let mut host = Host::new();
        let mut client = host.join(1);
        client.take_outgoing(0.0);
        client.room.score_limit = 9;
        let check = host.check();
        client.receive(&check, 0.0).unwrap();
        assert!(client.desynced());
        assert_eq!(client.take_notices(), [Notice::Desynced(true)]);
        assert_eq!(client.take_outgoing(0.0).len(), 1);
        client.room.score_limit = 3;
        let check = host.check();
        client.receive(&check, 0.0).unwrap();
        assert_eq!(client.take_notices(), [Notice::Desynced(false)]);
    }

    #[test]
    fn al_separarse_queda_apuntado_lo_que_paso_justo_antes() {
        let mut host = Host::new();
        let mut client = host.join(1);
        let good = host.check();
        client.receive(&good, 0.0).unwrap();
        assert_eq!(client.take_report(), None);
        let long = host.command(1, 1, &Action::SetAvatar(Some("🙂🙂".into())));
        client.receive(&long, 0.0).unwrap();
        client.room.score_limit = 9;
        let bad = host.check();
        client.receive(&bad, 0.0).unwrap();
        let report = client.take_report().unwrap();
        assert!(report.contains(&format!("última comprobación buena: fotograma {}", client.frame())), "{report}");
        assert!(report.contains(&format!("mensajes desde entonces: {}:18", client.frame())), "{report}");
        assert_eq!(client.take_report(), None);
    }

    /// Un gol cuya celebración alarga el anfitrión sin avisar, y la comprobación tras `frames`.
    fn after_long_celebration(frames: u32) -> (Host, Timeline) {
        let mut host = Host::new();
        let game = host.room.game.as_mut().unwrap();
        game.phase = nucleo::room::phase::PLAYING;
        game.discs[0].pos.x = 360.0;
        game.discs[0].speed.x = 9.0;
        let mut client = host.join(1);
        let countdown = |host: &Host| host.room.game.as_ref().unwrap().countdown;
        while countdown(&host) == 0 {
            host.step();
        }
        host.step();
        host.room.game.as_mut().unwrap().countdown = 240;
        for frame in 0..frames {
            // Aquí ya se ha sacado, y allí no: esta tecla mueve en una partida y en la otra se pierde.
            if frame == 200 {
                client.receive(&host.command(1, 0, &Action::Input(input::RIGHT)), 0.0).unwrap();
            }
            host.step();
        }
        client.receive(&host.check(), 0.0).unwrap();
        host.step();
        client.receive(&host.mark(), 0.0).unwrap();
        (host, client)
    }

    /// Sigue la partida hasta que se decide si tiene arreglo.
    fn settle(host: &mut Host, client: &mut Timeline) -> String {
        for _ in 0..500 {
            host.step();
            client.receive(&host.mark(), 0.0).unwrap();
            if let Some(report) = client.take_report() {
                return report;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("no se decide");
    }

    #[test]
    fn una_celebracion_alargada_sin_avisar_se_corrige_sola() {
        // La comprobación llega celebrando todavía, o cuando el anfitrión ya ha sacado.
        for frames in [100, 270] {
            let (mut host, mut client) = after_long_celebration(frames);
            client.take_notices();
            let report = settle(&mut host, &mut client);
            assert!(report.contains("corregida"), "{report}");
            // Una vez sacado, varias duraciones pueden dar la misma partida.
            assert!(frames > 240 || report.contains("241"), "{report}");
            assert_eq!(client.room().checksum(), host.room.checksum());
            for _ in 0..300 {
                host.step();
            }
            client.receive(&host.check(), 0.0).unwrap();
            host.step();
            client.receive(&host.mark(), 0.0).unwrap();
            assert_eq!(client.room().checksum(), host.room.checksum());
            assert!(!client.desynced() && client.take_black_box(true).is_none());
            assert!(!client.take_notices().iter().any(|n| matches!(n, Notice::Desynced(_))));
        }
    }

    #[test]
    fn lo_que_no_arregla_la_celebracion_se_avisa() {
        let mut host = Host::new();
        let game = host.room.game.as_mut().unwrap();
        game.phase = nucleo::room::phase::PLAYING;
        game.discs[0].pos.x = 360.0;
        game.discs[0].speed.x = 9.0;
        let mut client = host.join(1);
        for _ in 0..60 {
            host.step();
        }
        host.room.score_limit = 9;
        client.receive(&host.check(), 0.0).unwrap();
        host.step();
        client.receive(&host.mark(), 0.0).unwrap();
        assert!(settle(&mut host, &mut client).contains("suma propia"));
        assert!(client.desynced() && client.take_black_box(true).is_some());
        assert!(client.take_notices().iter().any(|n| matches!(n, Notice::Desynced(true))));
    }

    #[test]
    fn al_separarse_se_graba_hasta_que_vuelve_a_coincidir() {
        let mut host = Host::new();
        let mut client = host.join(1);
        let mut say = |client: &mut Timeline, action: Option<Action>| {
            for _ in 0..90 {
                host.step();
            }
            let mark = host.mark();
            client.receive(&mark, 0.0).unwrap();
            let message = match action {
                Some(action) => host.command(1, 0, &action),
                None => host.check(),
            };
            client.receive(&message, 0.0).unwrap();
        };
        let repeat = |recording: Recording| {
            let mut replay = replays::Replay::open(&recording.into_file()).unwrap();
            while replay.step(&mut ()) {}
            (replay.frame(), replay.checks().equal, replay.checks().wrong.len())
        };
        // Lo anterior a la última comprobación buena no hace falta.
        say(&mut client, Some(Action::Input(input::RIGHT)));
        say(&mut client, None);
        say(&mut client, None);
        assert!(client.take_black_box(true).is_none());
        // Aquí se cambia algo que no viene en los mensajes: al repetirlos no aparece.
        let limit = std::mem::replace(&mut client.room.score_limit, 9);
        say(&mut client, None);
        assert!(client.take_report().unwrap().contains("suma propia"));
        say(&mut client, Some(Action::Input(input::LEFT)));
        say(&mut client, None);
        assert!(client.take_black_box(false).is_none());
        client.room.score_limit = limit;
        say(&mut client, None);
        assert!(client.take_report().unwrap().contains("vuelve a coincidir"));
        assert_eq!(repeat(client.take_black_box(false).unwrap()), (361, 3, 0));
        // Si se sale antes, se guarda lo que haya.
        client.room.score_limit = 9;
        say(&mut client, None);
        assert_eq!(repeat(client.take_black_box(true).unwrap()), (91, 1, 0));
        // Y si no vuelve a coincidir, no se graba sin fin.
        client.room.score_limit = limit;
        say(&mut client, None);
        client.room.score_limit = 9;
        for _ in 0..MAX_FAILED {
            assert!(client.take_black_box(false).is_none());
            say(&mut client, None);
        }
        assert_eq!(repeat(client.take_black_box(false).unwrap()), (90 * MAX_FAILED + 1, MAX_FAILED, 0));
        say(&mut client, None);
        assert!(client.take_black_box(true).is_none());
    }

    #[test]
    fn se_sabe_cuanto_hace_que_la_partida_no_avanza() {
        let mut host = Host::new();
        let mut client = host.join(1);
        host.step();
        client.receive(&host.mark(), 100.0).unwrap();
        assert_eq!(client.waited(100.0), 0.0);
        // Una respuesta al ping no es un avance.
        client.receive(&host.pong(1.0, 1500.0), 1600.0).unwrap();
        assert_eq!(client.waited(1600.0), 1500.0);
        host.step();
        client.receive(&host.mark(), 1700.0).unwrap();
        assert_eq!(client.waited(1700.0), 0.0);
    }

    /// Reproduce una grabación entera y devuelve la sala en la que acaba.
    fn replay(recording: Recording) -> (Room, usize) {
        let mut replay = replays::Replay::open(&recording.into_file()).unwrap();
        while replay.step(&mut ()) {}
        (replay.room().clone(), replay.goals().len())
    }

    #[test]
    fn la_grabacion_acaba_igual_que_la_sala() {
        let mut host = Host::new();
        // La pelota ya va hacia la portería: habrá un gol grabado.
        let game = host.room.game.as_mut().unwrap();
        game.phase = nucleo::room::phase::PLAYING;
        (game.discs[0].pos.x, game.discs[0].speed.x) = (0.0, 5.0);
        let mut client = host.join(1);
        let advance = |host: &mut Host, client: &mut Timeline, frames: u32, seed: i32| {
            for frame in 0..frames {
                if frame % 9 == 0 {
                    let input = (frame as i32 * 7 + seed) % 32;
                    let message = host.command(1 + (frame % 2) as u16, 0, &Action::Input(input));
                    client.receive(&message, 0.0).unwrap();
                }
                host.step();
            }
            client.receive(&host.mark(), 0.0).unwrap();
        };
        advance(&mut host, &mut client, 10, 3);
        client.start_recording();
        assert!(client.recording());
        advance(&mut host, &mut client, 1200, 5);
        client.stop_recording();
        let recording = client.take_recordings().pop().unwrap();
        assert_eq!((recording.seconds(), recording.by_hand), (20, true));
        let (room, goals) = replay(recording);
        assert_eq!(room.checksum(), client.room().checksum());
        let seen = client.take_notices().iter().filter(|n| matches!(n, Notice::Goal { .. })).count();
        assert_eq!((goals, seen > 0), (seen, true));
        assert!(!client.recording() && client.take_recordings().is_empty());
    }

    #[test]
    fn graba_sola_cada_partida() {
        let mut host = Host::new();
        let mut client = host.join(1);
        // La que ya estaba en marcha también cuenta.
        client.record_matches(true);
        assert!(client.recording());
        let mut say = |client: &mut Timeline, kind: u8| {
            for _ in 0..60 {
                host.step();
            }
            client.receive(&host.mark(), 0.0).unwrap();
            let message = host.event(0, 0, |w| w.u8(kind));
            client.receive(&message, 0.0).unwrap();
        };
        say(&mut client, 8);
        assert!(!client.recording());
        say(&mut client, 7);
        assert!(client.recording());
        say(&mut client, 8);
        let recordings = client.take_recordings();
        assert_eq!(recordings.iter().map(|r| (r.seconds(), r.by_hand)).collect::<Vec<_>>(), [(1, false), (1, false)]);
        recordings.into_iter().for_each(|recording| assert!(replay(recording).0.game.is_some()));
        // La que pide el jugador no se corta al acabar la partida.
        client.start_recording();
        say(&mut client, 7);
        say(&mut client, 8);
        assert!(client.recording() && client.take_recordings().is_empty());
    }

    #[test]
    fn una_fake_no_se_toca_y_un_pase_se_alarga_un_poco() {
        let (kick, up) = (input::KICK, input::UP);
        let mut tap = Tap::default();
        // Lo justo para que la sala lo vea, se adelante lo que se adelante la imagen.
        assert_eq!(tap.change(kick, 1000.0, 300), [kick]);
        assert!(tap.change(0, 1010.0, 300).is_empty());
        assert_eq!((tap.due(1032.0), tap.due(1033.0), tap.due(1100.0)), (None, Some(0), None));
        assert_eq!(tap.change(kick, 1500.0, 300), [kick]);
        assert_eq!(tap.change(0, 1590.0, 300), [0]);
        // Un pase, la cuarta parte del adelanto. Moverse mientras tanto no se retrasa.
        assert_eq!(tap.change(kick, 2000.0, 120), [kick]);
        assert!(tap.change(0, 2110.0, 120).is_empty());
        assert_eq!(tap.change(up, 2120.0, 120), [up | kick]);
        assert_eq!((tap.due(2139.0), tap.due(2140.0)), (None, Some(up)));
        // Nunca más de 50 ms, y dos toques seguidos siguen siendo dos.
        assert_eq!(tap.change(kick, 3000.0, 1000), [kick]);
        assert!(tap.change(0, 3120.0, 1000).is_empty());
        assert_eq!(tap.change(kick, 3150.0, 1000), [0, kick]);
        assert!(tap.change(0, 3300.0, 1000).is_empty());
        assert_eq!((tap.due(3349.0), tap.due(3350.0)), (None, Some(0)));
        // Sin adelanto, o al revés, tal cual.
        for ahead in [0, -200] {
            assert_eq!(tap.change(kick, 4000.0, ahead), [kick]);
            assert_eq!(tap.change(0, 4200.0, ahead), [0]);
        }
    }

    #[test]
    fn las_correcciones_se_recorren_poco_a_poco() {
        let mut host = Host::new();
        let mut client = host.join(1);
        client.receive(&host.pong(500.0, 0.0), 0.0).unwrap();
        client.set_extrapolation(200);
        let mut glide = Glide::default();
        let plain = position(&client.snapshot(0.0).simulate(), 2);
        // La primera imagen no tiene de dónde venir.
        assert_eq!(position(&glide.show(client.snapshot(0.0), 1, 0.0, true), 2), plain);
        // Se sabe ahora que el otro ya corría: su sitio de verdad es otro.
        client.receive(&host.command(2, 1, &Action::Input(input::LEFT)), 0.0).unwrap();
        let real = position(&client.snapshot(0.0).simulate(), 2);
        assert!(plain - real > 2.0, "{plain} {real}");
        let shown = position(&glide.show(client.snapshot(0.0), 1, 16.0, true), 2);
        assert!(plain - shown > 0.0 && plain - shown < (plain - real) * 0.4, "{plain} {shown} {real}");
        let shown = position(&glide.show(client.snapshot(0.0), 1, 1000.0, true), 2);
        assert!((shown - real).abs() < 0.03, "{shown} {real}");
        // La partida de verdad no se ha tocado.
        assert_eq!(client.room().checksum(), host.room.checksum());
    }

    #[test]
    fn un_saque_no_se_recorre() {
        let mut host = Host::new();
        let mut client = host.join(1);
        client.receive(&host.pong(500.0, 0.0), 0.0).unwrap();
        let mut glide = Glide::default();
        glide.show(client.snapshot(0.0), 1, 0.0, true);
        let values = [Some(300.0), Some(50.0), None, None, None, None, None, None, None, None];
        let change = DiscChange { id: 0, of_player: false, values, flags: [None; 3] };
        client.receive(&host.command(0, 0, &Action::SetDisc(Box::new(change))), 0.0).unwrap();
        let room = glide.show(client.snapshot(0.0), 1, 5.0, true);
        assert_eq!(room.game.unwrap().discs[0].pos.x, 300.0);
    }

    #[test]
    fn la_extrapolacion_solo_adelanta_lo_que_se_ve() {
        let mut host = Host::new();
        let mut client = host.join(1);
        let run = host.command(2, 1, &Action::Input(input::LEFT));
        client.receive(&run, 0.0).unwrap();
        client.receive(&host.pong(500.0, 0.0), 0.0).unwrap();
        let normal = position(&client.snapshot(100.0).simulate(), 2);
        client.set_extrapolation(100);
        assert!(position(&client.snapshot(100.0).simulate(), 2) < normal);
        client.take_outgoing(0.0);
        client.command(&Action::Input(input::RIGHT), 0.0);
        let sent = client.take_outgoing(0.0).pop().unwrap().1;
        assert_eq!(sent[1..5], 500u32.to_be_bytes());
        client.set_extrapolation(-200);
        assert_eq!(position(&client.snapshot(100.0).simulate(), 2), position(client.room(), 2));
    }

    #[test]
    fn la_automatica_solo_se_adelanta_si_llegan_tarde_casi_todas() {
        let run = |late: fn(u32) -> u32| {
            let mut lateness = Lateness { active: true, ..Lateness::default() };
            for key in 0..20 {
                lateness.sent(key, 100 * key, 100 * key);
                lateness.returned(key, 100 * key + late(key));
                lateness.update(f64::from(key) * 200.0);
            }
            lateness
        };
        assert_eq!(run(|key| if key % 3 == 0 { 30 } else { 0 }).shift, 0.0);
        assert!((run(|_| 6).shift - 6.0).abs() < 1e-9);
        // No pasa de 200 ms, y al apagarla vuelve poco a poco.
        let mut lateness = run(|_| 60);
        assert_eq!(lateness.shift, Lateness::MAX);
        lateness.active = false;
        lateness.update(19.0 * 200.0 + 100.0);
        assert!((10.0..12.0).contains(&lateness.shift));
        lateness.update(60_000.0);
        assert_eq!(lateness.shift, 0.0);
    }

    #[test]
    fn el_monitor_ve_lo_que_tarda_lo_que_se_pierde_y_los_cortes() {
        let mut host = Host::new();
        let mut client = host.join(1);
        client.take_outgoing(0.0);
        client.receive(&host.pong(500.0, 0.0), 45.0).unwrap();
        client.take_outgoing(1100.0);
        host.step();
        client.receive(&host.mark(), 1200.0).unwrap();
        let monitor = client.monitor(4000.0);
        assert_eq!(monitor.probes, [(4000.0, Probe::Answered(45.0)), (2900.0, Probe::Lost)]);
        assert_eq!(monitor.cuts, [(3955.0, 2800.0), (2800.0, 0.0)]);
    }

    #[test]
    fn se_sabe_quien_escribe() {
        let mut host = Host::new();
        let mut client = host.join(1);
        for typing in [true, false] {
            let message = host.command(2, 0, &Action::ChatIndicator((!typing).into()));
            client.receive(&message, 0.0).unwrap();
            assert_eq!(client.room().player(2).unwrap().typing, typing);
            assert_eq!(client.room().checksum(), host.room.checksum());
        }
        let message = host.command(2, 0, &Action::SetAvatar(Some("10x".into())));
        client.receive(&message, 0.0).unwrap();
        assert_eq!(client.room().player(2).unwrap().avatar, Some("10".into()));
    }

    #[test]
    fn el_nick_y_el_avatar_respetan_los_limites_de_haxball() {
        // Los emojis cuentan doble.
        let profile =
            Profile { name: "🙂".repeat(20).as_str().into(), flag: "".into(), avatar: Some("🙂🙂".into()) };
        let message = hello(&[], &profile);
        let mut r = Reader::new(&message);
        assert_eq!((r.u8(), r.varint()), (Ok(0), Ok(0)));
        assert_eq!(r.len(), Ok(r.remaining()));
        assert_eq!(r.text().unwrap().len(), 25);
        assert!(r.text().unwrap().is_empty());
        assert_eq!(r.optional_text().unwrap(), Some("🙂".into()));
    }

    #[test]
    fn los_avisos_sin_leer_no_crecen_sin_limite() {
        let mut host = Host::new();
        let mut client = host.join(1);
        for i in 0..MAX_NOTICES + 50 {
            let chat = host.command(2, 0, &Action::Chat(i.to_string().as_str().into()));
            client.receive(&chat, 0.0).unwrap();
        }
        let notices = client.take_notices();
        assert_eq!(notices.len(), MAX_NOTICES);
        let last = (MAX_NOTICES + 49).to_string();
        assert!(matches!(notices.last(), Some(Notice::Chat { text, .. }) if *text == last));
    }

    #[test]
    fn la_expulsion_dice_quien_y_por_que() {
        let mut client = Host::new().join(1);
        let mut w = Writer::default();
        w.u8(5);
        w.bool(false);
        w.text(&"afk".into());
        w.text(&"Ana".into());
        let failure = client.receive(&w.into_bytes(), 0.0).unwrap_err();
        assert_eq!(failure.to_string(), "Te han expulsado de la sala, por Ana: afk");
    }

    #[test]
    fn mensajes_danados_dan_error_y_no_cierran_el_programa() {
        let mut host = Host::new();
        let state = host.state(1);
        assert!(welcome(&state[..state.len() / 2]).is_err());
        assert!(welcome(&[]).is_err());
        assert!(matches!(welcome(&host.mark()), Ok(Welcome::Early)));
        let messages = [
            host.command(2, 1, &Action::Input(8)),
            host.mark(),
            host.pong(f64::NAN, 0.0),
            host.check(),
            vec![5, 1, 200],
            vec![6, 23],
        ];
        let mut seed = 3u32;
        for _ in 0..20_000 {
            let mut random = |limit: usize| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (seed >> 8) as usize % limit
            };
            let mut client = host.join(1);
            for _ in 0..3 {
                let mut message = messages[random(messages.len())].clone();
                let at = random(message.len());
                message[at] = random(256) as u8;
                message.truncate(1 + random(message.len()));
                if client.receive(&message, 10.0).is_err() {
                    break;
                }
                client.snapshot(20.0).simulate();
            }
        }
        // Un anfitrión que promete un futuro lejano no puede dejar el programa calculando.
        let mut far = vec![3];
        far.extend(u32::MAX.to_be_bytes());
        far.extend((host.closed + host.applied).to_be_bytes());
        assert_eq!(host.join(1).receive(&far, 0.0), Err(Failure::Protocol));
    }
}
