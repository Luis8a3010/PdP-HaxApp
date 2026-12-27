//! Cómo se mantiene la partida igual que la de los demás.
//!
//! El anfitrión numera cada mensaje con el fotograma en que se aplica. Aquí hay dos relojes:
//! la partida *confirmada*, que solo avanza cuando se sabe que no falta ningún mensaje, y la
//! *extrapolada*, una copia adelantada hasta el presente con las teclas propias, para dibujar.
//!
//! Este módulo no usa la red ni el reloj: recibe bytes y la hora en milisegundos.

use std::fmt;

use nucleo::{
    bytes::{Malformed, Reader, Text, Writer},
    event::{Action, Command, Event},
    room::{Observer, Room},
    stadium::Team,
};

const FRAMES_PER_MS: f64 = 0.06;
/// Más allá de 2 segundos no se adivina la partida.
const MAX_AHEAD: f64 = 120.0;
/// Un salto mayor que un minuto no puede ser una sala que funciona.
const MAX_JUMP: u32 = 60 * 60;
/// Con la ventana minimizada nadie lee los avisos.
const MAX_NOTICES: usize = 500;
const MAX_WAITING: usize = 10_000;
const MAX_STATE_BYTES: usize = 4 << 20;
const PING_EVERY_MS: f64 = 1000.0;

/// Canales, según lo que garantizan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Channel {
    /// Llega todo y en orden.
    Ordered,
    /// Puede perderse, a cambio de no esperar.
    Fast,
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
            Self::Protocol => f.write_str("La sala mandó datos que esta versión no entiende"),
            Self::Kicked { reason, ban, by } => {
                f.write_str(if *ban { "Te han vetado de la sala" } else { "Te han expulsado de la sala" })?;
                if !by.is_empty() {
                    write!(f, ", por {by}")?;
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
    Goal(Team),
    Won(Team),
    /// La partida propia ya no es la del anfitrión, o ha vuelto a serlo.
    Desynced(bool),
}

#[derive(Debug, Clone)]
struct Scheduled {
    frame: u32,
    order: u32,
    /// Número que le puso quien lo mandó.
    sequence: u32,
    event: Event,
}

/// Mensajes ordenados por fotograma y, dentro de cada uno, por orden de llegada al anfitrión.
#[derive(Debug, Clone, Default)]
struct Queue(Vec<Scheduled>);

impl Queue {
    fn insert(&mut self, mut new: Scheduled) {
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
        self.0.insert(at, new);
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
    notices: Vec<Notice>,
    outgoing: Vec<(Channel, Vec<u8>)>,
}

impl Timeline {
    fn open(compressed: &[u8]) -> Result<Self, Failure> {
        let content = miniz_oxide::inflate::decompress_to_vec_with_limit(compressed, MAX_STATE_BYTES)
            .map_err(|_| Failure::Protocol)?;
        let mut r = Reader::new(&content);
        let (me, frame, closed) = (r.u16()?.into(), r.u32()?, r.u32()?);
        let applied = r.varint()? as u32;
        let mut timeline = Self {
            room: Room::read(&mut r)?,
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
            notices: Vec::new(),
            outgoing: Vec::new(),
        };
        while !r.is_empty() {
            let scheduled = read_scheduled(&mut r)?;
            timeline.schedule(scheduled)?;
        }
        Ok(timeline)
    }

    pub fn receive(&mut self, message: &[u8], now: f64) -> Result<(), Failure> {
        let unread = self.notices.len().saturating_sub(MAX_NOTICES - 1);
        self.notices.drain(..unread);
        let mut r = Reader::new(message);
        match r.u8()? {
            2 => {
                let scheduled = read_scheduled(&mut r)?;
                if scheduled.event.by == self.me {
                    self.predicted.0.retain(|e| e.sequence != scheduled.sequence);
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
                }
            }
            5 => return Err(kicked(&mut r)?),
            // Mensaje solo para nosotros, fuera del orden de la partida.
            6 => {
                let event = Event { by: 0, action: Action::read(&mut r)? };
                self.apply(event);
            }
            _ => {}
        }
        Ok(())
    }

    fn schedule(&mut self, scheduled: Scheduled) -> Result<(), Failure> {
        if scheduled.frame < self.frame || self.waiting.0.len() >= MAX_WAITING {
            return Err(Failure::Protocol);
        }
        if scheduled.frame == self.frame && scheduled.order <= self.applied {
            self.applied += 1;
            self.apply(scheduled.event);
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
            while self.waiting.0.first().is_some_and(|e| e.frame == self.frame) {
                self.apply_next();
            }
            let mut notices = std::mem::take(&mut self.notices);
            self.room.step(&mut Noted(&mut notices));
            self.notices = notices;
            self.closed = self.closed.wrapping_add(self.applied);
            self.applied = 0;
            self.frame += 1;
        }
        while self.waiting.0.first().is_some_and(|e| e.frame == self.frame && e.order == self.applied) {
            self.apply_next();
        }
        Ok(())
    }

    fn apply_next(&mut self) {
        let next = self.waiting.0.remove(0);
        self.applied += 1;
        self.apply(next.event);
    }

    fn apply(&mut self, event: Event) {
        let name = |room: &Room, id| {
            room.player(id).and_then(|p| p.name.as_ref()).map(ToString::to_string).unwrap_or_default()
        };
        let by = event.by;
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
                let desynced = self.room.checksum() != expected;
                if desynced != self.desynced {
                    self.desynced = desynced;
                    self.notices.push(Notice::Desynced(desynced));
                    self.send(&Command::Desynced(desynced), 0);
                }
            }
            _ => {}
        }
        let moved = match event.action {
            Action::SetTeam { player, .. } => self.room.player(player).map(|p| (player, p.team)),
            _ => None,
        };
        let mut notices = std::mem::take(&mut self.notices);
        self.room.apply(event, &mut Noted(&mut notices));
        self.notices = notices;
        if let Some((id, before)) = moved
            && let Some(player) = self.room.player(id)
            && player.team != before
        {
            self.notices.push(Notice::Moved { name: name(&self.room, id), team: player.team });
        }
    }

    /// Manda un comando. Las teclas se aplican ya en la partida extrapolada.
    pub fn command(&mut self, command: &Command, now: f64) {
        let Command::Input(input) = command else {
            return self.send(command, 0);
        };
        let frame = self.frame + self.ahead(now) as u32;
        let event = Event { by: self.me, action: Action::Input(*input) };
        self.predicted.insert(Scheduled { frame, order: 0, sequence: self.next_sequence, event });
        self.send(command, frame);
    }

    fn send(&mut self, command: &Command, frame: u32) {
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
        if now - self.last_ping > PING_EVERY_MS {
            self.last_ping = now;
            let mut w = Writer::default();
            w.u8(2);
            w.f64(now);
            w.varint(self.ping.get() as i32);
            self.outgoing.push((Channel::Fast, w.into_bytes()));
        }
        std::mem::take(&mut self.outgoing)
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
            .cloned()
            .collect();
        inputs.sort_by_key(|e| e.frame);
        Snapshot { room: self.room.clone(), frame: self.frame, ahead: self.ahead(now), inputs }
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
    Ok(Scheduled { frame, order, sequence, event: Event { by, action: Action::read(r)? } })
}

pub struct Snapshot {
    room: Room,
    frame: u32,
    ahead: f64,
    inputs: Vec<Scheduled>,
}

impl Snapshot {
    /// Adelanta la copia hasta el presente.
    pub fn simulate(self) -> Room {
        let Self { mut room, frame, ahead, inputs } = self;
        let mut inputs = inputs.into_iter().peekable();
        let whole = ahead as u32;
        for step in 0..=whole {
            while let Some(input) = inputs.next_if(|e| e.frame <= frame + step) {
                room.apply(input.event, &mut ());
            }
            if step < whole {
                room.step(&mut ());
            }
        }
        room.step_fraction(ahead - f64::from(whole), &mut ());
        room
    }
}

struct Noted<'a>(&'a mut Vec<Notice>);

impl Observer for Noted<'_> {
    fn game_started(&mut self) {
        self.0.push(Notice::GameStarted);
    }
    fn game_stopped(&mut self) {
        self.0.push(Notice::GameStopped);
    }
    fn goal(&mut self, scorer: Team) {
        self.0.push(Notice::Goal(scorer));
    }
    fn game_won(&mut self, winner: Team) {
        self.0.push(Notice::Won(winner));
    }
}

#[cfg(test)]
mod tests {
    use nucleo::{room::input, stadium::Stadium};

    use super::*;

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
                host.command(
                    0,
                    0,
                    &Command::SetTeam { player: id, team: if id == 1 { Team::Red } else { Team::Blue } },
                );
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

        fn command(&mut self, by: u16, sequence: u32, command: &Command) -> Vec<u8> {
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
    fn no_avanza_mientras_falte_un_mensaje() {
        let mut host = Host::new();
        let mut client = host.join(1);
        let missing = host.command(2, 1, &Command::Input(input::LEFT));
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
                    travelling.push(host.command(by, 0, &Command::Input(random(32) as i32)));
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

        client.command(&Command::Input(input::RIGHT), 100.0);
        let predicted = position(&client.snapshot(200.0).simulate(), 1);
        assert!(predicted > start, "{predicted}");
        assert_eq!(position(client.room(), 1), start);

        let sent = client.take_outgoing(100.0);
        assert_eq!(sent.iter().filter(|(channel, _)| *channel == Channel::Ordered).count(), 1);
        for _ in 0..12 {
            host.step();
        }
        let echo = host.command(1, 1, &Command::Input(input::RIGHT));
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
            let chat = host.command(2, 0, &Command::Chat(i.to_string().as_str().into()));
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
            host.command(2, 1, &Command::Input(8)),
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
