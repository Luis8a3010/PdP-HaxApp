//! La partida que manda: la de una sala creada aquí.
//!
//! Numera los mensajes de todos y decide en qué fotograma se aplica cada uno. Los demás los
//! aplican en el mismo orden y llegan al mismo resultado. Quien creó la sala juega como uno más,
//! con el número 0, por un canal que no sale del programa.
//!
//! No usa la red ni el reloj: recibe bytes y la hora en milisegundos. Lo que mandan los
//! jugadores no es de fiar: quien se salta el protocolo queda fuera y la sala sigue.

use std::{
    collections::{BTreeMap, HashSet, VecDeque},
    sync::Arc,
};

use nucleo::{
    bytes::{Malformed, Reader, Text, Writer},
    event::{Action, Event},
    room::Room,
};

use crate::{
    identity,
    sync::{Channel, FRAMES_PER_MS, Profile, Queue, Scheduled, write_scheduled},
};

/// Una conexión. No es el número del jugador, que solo lo tiene quien ya está dentro.
pub type PeerId = u32;
/// Quien creó la sala.
pub const OWN: PeerId = 0;

/// Fotogramas de margen que se dan a las teclas para que lleguen a tiempo a todos.
const DELAY: u32 = 2;
/// Lo máximo que un jugador puede adelantar sus teclas.
const MAX_EARLY: u32 = 20;
const MARK_EVERY: u32 = 7;
const CHECK_EVERY: u32 = 600;
const PINGS_EVERY: u32 = 180;
/// Para decir quién es, al entrar.
const HELLO_WAIT_MS: f64 = 10_000.0;
/// Si el PC se durmió, se recupera a trozos.
const MAX_STEPS: u32 = 600;
const MAX_WAITING: usize = 10_000;
const CHALLENGE: usize = 8;

/// Lo que hay que hacer en la red.
#[derive(Debug, Clone, PartialEq)]
pub enum Order {
    Send(PeerId, Channel, Arc<[u8]>),
    /// Echar a un jugador. Con `ban`, que no vuelva a entrar.
    Close {
        peer: PeerId,
        ban: bool,
    },
}

/// Cuántos mensajes seguidos se aceptan, y cada cuánto se recupera uno.
struct Allowance {
    max: f64,
    every_ms: f64,
    left: f64,
    since: f64,
}

impl Allowance {
    fn new(max: f64, every_ms: f64, now: f64) -> Self {
        Self { max, every_ms, left: max, since: now }
    }

    fn spend(&mut self, now: f64) -> bool {
        self.left = (self.left + (now - self.since).max(0.0) / self.every_ms).min(self.max);
        self.since = now;
        let enough = self.left >= 1.0;
        if enough {
            self.left -= 1.0;
        }
        enough
    }
}

struct Peer {
    challenge: [u8; CHALLENGE],
    since: f64,
    /// Su número en la partida, cuando ya está dentro.
    player: Option<u16>,
    /// Parte pública de su identidad, si la demostró.
    auth: Option<String>,
    ping: i32,
    messages: Allowance,
    chats: Allowance,
    stadiums: Allowance,
    desyncs: Allowance,
    /// Adelanto de sus últimas teclas, en fotogramas, y el fotograma de la última.
    early: VecDeque<i32>,
    last_input: u32,
}

impl Peer {
    fn new(challenge: [u8; CHALLENGE], now: f64) -> Self {
        Self {
            challenge,
            since: now,
            player: None,
            auth: None,
            ping: 0,
            messages: Allowance::new(100.0, 16.0, now),
            chats: Allowance::new(10.0, 900.0, now),
            stadiums: Allowance::new(10.0, 2_000.0, now),
            desyncs: Allowance::new(2.0, 10_000.0, now),
            early: VecDeque::new(),
            last_input: 0,
        }
    }

    /// Fotograma en el que se aplica una tecla que el jugador pidió para `wanted`.
    fn input_frame(&mut self, wanted: u32, now: u32) -> u32 {
        let earliest = now + DELAY;
        let mut frame = wanted.clamp(now, now + MAX_EARLY);
        let early = i64::from(wanted) - i64::from(earliest);
        if early < -5 {
            frame = earliest;
        } else {
            self.early.push_back(early.clamp(-2, 2) as i32);
            if self.early.len() > 15 {
                self.early.pop_front();
            }
        }
        // A quien suele llegar tarde se le aplican con margen, para que a los demás no les salte.
        if frame < earliest && f64::from(self.early.iter().sum::<i32>()) / 15.0 < -0.85 {
            frame = earliest;
        }
        self.last_input = self.last_input.max(frame);
        self.last_input
    }
}

/// El jugador se ha saltado el protocolo.
struct BadActor;

impl From<Malformed> for BadActor {
    fn from(_: Malformed) -> Self {
        Self
    }
}

pub struct Host {
    room: Room,
    start: f64,
    frame: u32,
    /// Mensajes aplicados en los fotogramas ya cerrados, y en el actual.
    closed: u32,
    applied: u32,
    waiting: Queue,
    peers: BTreeMap<PeerId, Peer>,
    next_player: u16,
    marked: u32,
    checked: u32,
    pinged: u32,
    /// Identidades vetadas.
    banned: HashSet<String>,
    orders: Vec<Order>,
}

impl Host {
    pub fn new(name: Text, profile: &Profile, now: f64) -> Self {
        let mut own = Peer::new([0; CHALLENGE], now);
        own.player = Some(0);
        let mut host = Self {
            room: Room::new(name),
            start: now,
            frame: 0,
            closed: 0,
            applied: 0,
            waiting: Queue::default(),
            peers: BTreeMap::from([(OWN, own)]),
            next_player: 1,
            marked: 0,
            checked: 0,
            pinged: 0,
            banned: HashSet::new(),
            orders: Vec::new(),
        };
        host.room.apply(Event { by: 0, action: join(0, profile) }, &mut ());
        for owner in &mut host.room.players {
            owner.admin = true;
        }
        host.send_state(OWN, 0);
        host
    }

    pub fn room(&self) -> &Room {
        &self.room
    }

    /// Conexiones de otros, contando a quienes aún no están dentro.
    pub fn guests(&self) -> usize {
        self.peers.len() - 1
    }

    /// Retraso de un jugador, en milisegundos.
    fn pings(&self) -> Vec<i32> {
        let ping = |id: i32| self.peers.values().find(|p| p.player.map(i32::from) == Some(id)).map_or(0, |p| p.ping);
        self.room.players.iter().map(|p| ping(p.id)).collect()
    }

    /// Alguien ha abierto la conexión: se le pide que demuestre quién es.
    pub fn connect(&mut self, peer: PeerId, challenge: [u8; CHALLENGE], now: f64) {
        self.peers.insert(peer, Peer::new(challenge, now));
        let mut w = Writer::default();
        w.u8(0);
        w.varint(CHALLENGE as i32);
        w.bytes(&challenge);
        self.send(peer, Channel::Ordered, w.into_bytes());
    }

    /// La conexión se ha cortado.
    pub fn disconnect(&mut self, peer: PeerId) {
        self.remove(peer, None);
    }

    pub fn clear_bans(&mut self) {
        self.banned.clear();
    }

    pub fn take_orders(&mut self) -> Vec<Order> {
        std::mem::take(&mut self.orders)
    }

    fn send(&mut self, peer: PeerId, channel: Channel, message: Vec<u8>) {
        self.orders.push(Order::Send(peer, channel, message.into()));
    }

    /// Manda algo a todos los que están dentro.
    fn broadcast(&mut self, channel: Channel, message: Vec<u8>) {
        let message: Arc<[u8]> = message.into();
        let inside = self.peers.iter().filter(|(_, peer)| peer.player.is_some());
        self.orders.extend(inside.map(|(&id, _)| Order::Send(id, channel, Arc::clone(&message))));
    }

    pub fn receive(&mut self, peer: PeerId, message: &[u8], now: f64) {
        self.advance(now);
        if self.peers.contains_key(&peer) && self.handle(peer, message, now).is_err() {
            self.remove(peer, Some("Bad actor"));
            self.orders.push(Order::Close { peer, ban: false });
        }
    }

    fn remove(&mut self, peer: PeerId, reason: Option<&str>) {
        if peer == OWN {
            return;
        }
        if let Some(Peer { player: Some(player), .. }) = self.peers.remove(&peer) {
            let kick = Action::Kick { player: player.into(), reason: reason.map(Text::from), ban: false };
            self.command(&kick);
        }
    }

    fn handle(&mut self, id: PeerId, message: &[u8], now: f64) -> Result<(), BadActor> {
        let peer = self.peers.get_mut(&id).ok_or(BadActor)?;
        if id != OWN && !peer.messages.spend(now) {
            return Err(BadActor);
        }
        let mut r = Reader::new(message);
        match (r.u8()?, peer.player) {
            (0, None) => self.welcome(id, &mut r)?,
            (1, Some(player)) => {
                let (frame, sequence) = (r.u32()?, r.u32()?);
                self.handle_action(id, player, frame, sequence, &mut r, now)?;
            }
            (2, Some(_)) => {
                let sent = r.f64()?;
                peer.ping = r.varint()?.clamp(0, 99_999);
                let mut w = Writer::default();
                w.u8(4);
                w.f64((now - self.start) * FRAMES_PER_MS + f64::from(DELAY));
                w.f64(sent);
                self.send(id, Channel::Fast, w.into_bytes());
            }
            _ => return Err(BadActor),
        }
        if r.is_empty() { Ok(()) } else { Err(BadActor) }
    }

    /// Comprueba la firma y los datos del jugador, y le abre la puerta.
    fn welcome(&mut self, id: PeerId, r: &mut Reader) -> Result<(), BadActor> {
        let len = r.len()?;
        let signature = r.bytes(len)?;
        let len = r.len()?;
        let mut data = Reader::new(r.bytes(len)?);
        let profile = Profile { name: data.text()?, flag: data.text()?, avatar: data.optional_text()? };
        if profile.name.len() > 25 || profile.flag.len() > 3 || profile.avatar.as_ref().is_some_and(|a| a.len() > 2) {
            return Err(BadActor);
        }
        let peer = self.peers.get_mut(&id).ok_or(BadActor)?;
        // Como en la web, quien no demuestra su identidad entra igual, pero sin ella.
        peer.auth = identity::verify(signature, &peer.challenge);
        if let Some(auth) = &peer.auth
            && self.banned.contains(auth)
        {
            self.peers.remove(&id);
            self.kick_message(id, true, None, "");
            return Ok(());
        }
        let taken: HashSet<_> = self.peers.values().filter_map(|p| p.player).collect();
        while self.next_player == 0 || taken.contains(&self.next_player) {
            self.next_player = self.next_player.wrapping_add(1);
        }
        let player = self.next_player;
        self.next_player = player.wrapping_add(1);
        // Primero se enteran los demás, y después él recibe la sala ya con su nombre.
        self.command(&join(player.into(), &profile));
        if let Some(peer) = self.peers.get_mut(&id) {
            peer.player = Some(player);
        }
        self.send_state(id, player);
        Ok(())
    }

    fn send_state(&mut self, id: PeerId, player: u16) {
        let mut w = Writer::default();
        w.u16(player);
        w.u32(self.frame);
        w.u32(self.closed);
        w.varint(self.applied as i32);
        self.room.write(&mut w);
        for scheduled in self.waiting.iter() {
            write_scheduled(scheduled, &mut w);
        }
        let mut message = vec![1];
        message.extend(miniz_oxide::deflate::compress_to_vec(&w.into_bytes(), 6));
        self.send(id, Channel::Ordered, message);
    }

    fn handle_action(
        &mut self,
        id: PeerId,
        player: u16,
        wanted: u32,
        sequence: u32,
        r: &mut Reader,
        now: f64,
    ) -> Result<(), BadActor> {
        const SET_STADIUM: u8 = 11;
        let peer = self.peers.get_mut(&id).ok_or(BadActor)?;
        if id != OWN && r.rest().first() == Some(&SET_STADIUM) {
            if !peer.stadiums.spend(now) {
                return Err(BadActor);
            }
            // Leer un mapa cuesta: el de quien no puede ponerlo ni se mira.
            if !self.room.player(player.into()).is_some_and(|p| p.admin) {
                r.bytes(r.remaining())?;
                return Ok(());
            }
        }
        let before = r.rest();
        let action = Action::read(r)?;
        let bytes = &before[..before.len() - r.remaining()];
        if id != OWN {
            match &action {
                Action::ConsistencyCheck(_) => return Err(BadActor),
                Action::Chat(_) if !peer.chats.spend(now) => return Err(BadActor),
                Action::Desynced(_) if !peer.desyncs.spend(now) => return Err(BadActor),
                // Solo los puede mandar la sala: los demás los ignorarían.
                Action::Announcement { .. }
                | Action::Join { .. }
                | Action::Pings(_)
                | Action::Reorder { .. }
                | Action::SetRoomAvatar { .. }
                | Action::SetDisc(_)
                | Action::Other => return Ok(()),
                _ => {}
            }
        }
        let frame = match action {
            Action::Input(_) | Action::Pause(_) => peer.input_frame(wanted, self.frame),
            _ => wanted.clamp(self.frame, self.frame + MAX_EARLY),
        };
        if self.waiting.len() >= MAX_WAITING {
            return Err(BadActor);
        }
        self.schedule(Scheduled {
            frame,
            order: 0,
            sequence,
            event: Event { by: player.into(), action },
            bytes: bytes.into(),
        });
        Ok(())
    }

    /// Hace algo en nombre de la sala, ya.
    pub fn command(&mut self, action: &Action) {
        let mut w = Writer::default();
        action.write(&mut w);
        let event = Event { by: 0, action: action.clone() };
        self.schedule(Scheduled { frame: self.frame, order: 0, sequence: 0, event, bytes: w.into_bytes().into() });
        self.mark();
    }

    fn schedule(&mut self, mut scheduled: Scheduled) {
        let now = scheduled.frame == self.frame && scheduled.order <= self.applied;
        scheduled.order = if now { self.applied } else { self.waiting.insert(scheduled.clone()) };
        let mut w = Writer::default();
        w.u8(2);
        write_scheduled(&scheduled, &mut w);
        self.broadcast(Channel::Unordered, w.into_bytes());
        if now {
            self.applied += 1;
            self.apply(scheduled.event);
        }
    }

    fn apply(&mut self, event: Event) {
        let kicked = match &event.action {
            Action::Kick { player, reason, ban } if self.room.player(event.by).is_some_and(|p| p.admin) => {
                let by = self.room.player(event.by).and_then(|p| p.name.as_ref());
                Some((*player, reason.clone(), *ban, by.map(ToString::to_string).unwrap_or_default()))
            }
            _ => None,
        };
        self.room.apply(event, &mut ());
        if let Some((player, reason, ban, by)) = kicked
            && player != 0
            && let Some(id) =
                self.peers.iter().find(|(_, p)| p.player.map(i32::from) == Some(player)).map(|(&id, _)| id)
            && let Some(peer) = self.peers.remove(&id)
        {
            if ban {
                self.banned.extend(peer.auth);
            }
            self.kick_message(id, ban, reason, &by);
        }
    }

    /// Le dice a alguien por qué se queda fuera, y lo saca.
    fn kick_message(&mut self, peer: PeerId, ban: bool, reason: Option<Text>, by: &str) {
        let mut w = Writer::default();
        w.u8(5);
        w.bool(ban);
        w.text(&reason.unwrap_or_default());
        w.text(&by.into());
        self.send(peer, Channel::Ordered, w.into_bytes());
        self.orders.push(Order::Close { peer, ban });
    }

    /// Avisa de hasta dónde está todo dicho.
    fn mark(&mut self) {
        if self.frame <= self.marked {
            return;
        }
        self.marked = self.frame;
        let mut w = Writer::default();
        w.u8(3);
        w.u32(self.frame);
        w.u32(self.closed);
        self.broadcast(Channel::Fast, w.into_bytes());
    }

    /// Lleva la partida hasta la hora `now`.
    pub fn advance(&mut self, now: f64) {
        let target = ((now - self.start) * FRAMES_PER_MS) as u32;
        let steps = target.saturating_sub(self.frame).min(MAX_STEPS);
        for _ in 0..steps {
            while let Some(next) = self.waiting.take_first(|e| e.frame == self.frame) {
                self.applied += 1;
                self.apply(next.event);
            }
            self.room.step(&mut ());
            self.closed = self.closed.wrapping_add(self.applied);
            self.applied = 0;
            self.frame += 1;
        }
        while let Some(next) = self.waiting.take_first(|e| e.frame == self.frame && e.order == self.applied) {
            self.applied += 1;
            self.apply(next.event);
        }
        if self.frame - self.marked >= MARK_EVERY {
            self.mark();
        }
        if self.frame - self.checked >= CHECK_EVERY {
            self.check();
        }
        if self.frame - self.pinged >= PINGS_EVERY {
            self.pinged = self.frame;
            self.command(&Action::Pings(self.pings()));
        }
        let silent = |p: &Peer| p.player.is_none() && now - p.since > HELLO_WAIT_MS;
        let silent: Vec<_> = self.peers.iter().filter(|(_, p)| silent(p)).map(|(&id, _)| id).collect();
        for peer in silent {
            self.peers.remove(&peer);
            self.orders.push(Order::Close { peer, ban: false });
        }
    }

    /// Manda la huella de la partida, para que cada uno la compare con la suya.
    fn check(&mut self) {
        self.checked = self.frame;
        self.mark();
        let mut bytes = Writer::default();
        let action = Action::ConsistencyCheck(self.room.checksum());
        action.write(&mut bytes);
        let bytes = bytes.into_bytes().into();
        let event = Event { by: 0, action };
        let mut w = Writer::default();
        w.u8(2);
        write_scheduled(&Scheduled { frame: self.frame, order: self.applied, sequence: 0, event, bytes }, &mut w);
        self.applied += 1;
        self.broadcast(Channel::Ordered, w.into_bytes());
    }
}

fn join(id: i32, profile: &Profile) -> Action {
    let Profile { name, flag, avatar } = profile.clone();
    Action::Join { id, name: Some(name), flag: Some(flag), avatar }
}

#[cfg(test)]
mod tests {
    use nucleo::{
        event::DiscChange,
        room::input,
        stadium::{Stadium, Team},
    };

    use super::*;
    use crate::{
        glide::Glide,
        identity::Identity,
        sync::{self, Failure, Notice, Timeline, Welcome},
    };

    /// Un jugador de verdad, con su propia copia de la partida.
    enum Client {
        Outside(Identity, Profile),
        Inside(Box<Timeline>),
        Out(Failure),
    }

    fn profile(name: &str) -> Profile {
        Profile { name: name.into(), flag: "co".into(), avatar: None }
    }

    /// Una sala con jugadores conectados por una red de mentira que desordena los mensajes.
    struct World {
        host: Host,
        clients: BTreeMap<PeerId, Client>,
        travelling: Vec<(f64, bool, PeerId, Vec<u8>)>,
        closed: Vec<(PeerId, bool)>,
        delay: f64,
        now: f64,
        seed: u32,
    }

    impl World {
        fn new(delay: f64) -> Self {
            let host = Host::new("Sala ñ".into(), &profile("Luih"), 1000.0);
            // El dueño no necesita identificarse.
            let own = Client::Outside(Identity::generate(), profile("Luih"));
            let clients = BTreeMap::from([(OWN, own)]);
            Self { host, clients, travelling: Vec::new(), closed: Vec::new(), delay, now: 1000.0, seed: 9 }
        }

        fn random(&mut self, limit: u32) -> u32 {
            self.seed = self.seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (self.seed >> 8) % limit
        }

        fn join(&mut self, id: PeerId, identity: Identity, profile: Profile) {
            self.clients.insert(id, Client::Outside(identity, profile));
            self.host.connect(id, [id as u8; 8], self.now);
        }

        fn enter(&mut self, id: PeerId) {
            self.join(id, Identity::generate(), profile(&format!("j{id}")));
            self.run(500.0);
        }

        fn timeline(&mut self, id: PeerId) -> &mut Timeline {
            match self.clients.get_mut(&id) {
                Some(Client::Inside(timeline)) => timeline,
                _ => panic!("{id} no está dentro"),
            }
        }

        fn command(&mut self, id: PeerId, action: &Action) {
            let now = self.now;
            self.timeline(id).command(action, now);
        }

        /// Manda bytes tal cual, como haría un cliente malintencionado.
        fn raw(&mut self, id: PeerId, action: &Action) {
            let mut w = Writer::default();
            w.u8(1);
            w.u32(0);
            w.u32(7);
            action.write(&mut w);
            self.host.receive(id, &w.into_bytes(), self.now);
        }

        fn run(&mut self, ms: f64) {
            let end = self.now + ms;
            while self.now < end {
                self.now += 5.0;
                self.tick();
            }
        }

        fn tick(&mut self) {
            let now = self.now;
            self.host.advance(now);
            let arrived: Vec<_> = self.travelling.extract_if(.., |(at, ..)| *at <= now).collect();
            for (_, to_host, id, message) in arrived {
                if to_host {
                    self.host.receive(id, &message, now);
                } else {
                    self.deliver(id, &message);
                }
            }
            for (&id, client) in &mut self.clients {
                if let Client::Inside(timeline) = client {
                    let delay = if id == OWN { 0.0 } else { self.delay };
                    let sent = timeline.take_outgoing(now).into_iter();
                    self.travelling.extend(sent.map(|(_, message)| (now + delay, true, id, message)));
                }
            }
            // Lo ordenado llega en orden; lo demás, cuando quiere.
            for order in self.host.take_orders() {
                match order {
                    Order::Send(id, channel, message) => {
                        let wander = if channel == Channel::Ordered { 0 } else { self.random(60) };
                        let delay = if id == OWN { 0.0 } else { self.delay + f64::from(wander) };
                        self.travelling.push((now + delay, false, id, message.to_vec()));
                    }
                    Order::Close { peer, ban } => self.closed.push((peer, ban)),
                }
            }
        }

        fn deliver(&mut self, id: PeerId, message: &[u8]) {
            let now = self.now;
            let Some(client) = self.clients.get_mut(&id) else { return };
            let result = match client {
                Client::Inside(timeline) => timeline.receive(message, now),
                Client::Out(_) => Ok(()),
                Client::Outside(identity, profile) => match sync::welcome(message) {
                    Ok(Welcome::Challenge(challenge)) => {
                        let hello = sync::hello(&identity.sign(&challenge), profile);
                        self.travelling.push((now + self.delay, true, id, hello));
                        Ok(())
                    }
                    Ok(Welcome::Inside(timeline)) => {
                        *client = Client::Inside(timeline);
                        Ok(())
                    }
                    // Se adelantó por otro canal: que espere.
                    Ok(Welcome::Early) => {
                        self.travelling.push((now + 5.0, false, id, message.to_vec()));
                        Ok(())
                    }
                    Err(failure) => Err(failure),
                },
            };
            if let Err(failure) = result {
                self.clients.insert(id, Client::Out(failure));
            }
        }

        /// Deja llegar todo y comprueba que nadie se ha separado de la partida.
        fn check(&mut self) {
            self.run(11_000.0);
            for (id, client) in &self.clients {
                let Client::Inside(timeline) = client else { continue };
                if self.closed.iter().any(|(peer, _)| peer == id) {
                    continue;
                }
                assert!(!timeline.desynced() && timeline.checks() > 0, "{id}: {} sumas", timeline.checks());
                assert!(self.host.frame - timeline.frame() < 60, "{id} se ha quedado atrás");
            }
        }

        fn player(&self, id: i32) -> &nucleo::room::Player {
            self.host.room.player(id).unwrap()
        }
    }

    /// Una pelota rueda hacia un jugador quieto, que toca la tecla cuando la ve en el pie. Devuelve si sale.
    fn first_touch(extrapolation: i32, held: f64, plain: bool) -> bool {
        let mut world = World::new(60.0);
        world.enter(1);
        world.command(OWN, &Action::SetTeam { player: 1, team: Team::Red });
        world.command(OWN, &Action::StartGame);
        world.run(1000.0);
        let place = |id, of_player, values: [f32; 4]| {
            let mut change = DiscChange { id, of_player, values: [None; 10], flags: [None; 3] };
            change.values[..4].copy_from_slice(&values.map(Some));
            Action::SetDisc(Box::new(change))
        };
        world.host.command(&place(1, true, [-200.0, 0.0, 0.0, 0.0]));
        world.host.command(&place(0, false, [0.0, 0.0, -4.0, 0.0]));
        world.timeline(1).set_extrapolation(extrapolation);
        world.timeline(1).set_plain(plain);
        // Más separada, la patada no llega.
        let gap = |room: &Room| {
            let discs = &room.game.as_ref().unwrap().discs;
            let me = &discs[room.player(1).unwrap().disc.unwrap()];
            discs[0].pos.x - me.pos.x - me.radius - discs[0].radius
        };
        world.run(200.0);
        while {
            let now = world.now;
            gap(&world.timeline(1).snapshot(now).simulate()) > 3.0
        } {
            world.run(5.0);
        }
        world.command(1, &Action::Input(input::KICK));
        world.run(held);
        world.command(1, &Action::Input(0));
        world.run(800.0);
        world.host.room.game.as_ref().unwrap().discs[0].speed.x > 1.0
    }

    #[test]
    fn como_en_haxball_un_toque_corto_finge_y_un_pase_sale() {
        // (extrapolación, lo que dura el toque, si sale)
        let touches = [(0, 60.0, true), (100, 60.0, false), (100, 120.0, true), (150, 90.0, false), (150, 130.0, true)];
        for (extrapolation, held, leaves) in touches {
            assert_eq!(first_touch(extrapolation, held, false), leaves, "{extrapolation} ms, {held} ms");
        }
    }

    #[test]
    fn en_la_clasica_la_patada_dura_lo_que_se_pulsa() {
        // Los dos primeros salen con la ayuda, y aquí no.
        let touches = [(100, 90.0, false), (150, 130.0, false), (0, 60.0, true), (150, 170.0, true)];
        for (extrapolation, held, leaves) in touches {
            assert_eq!(first_touch(extrapolation, held, true), leaves, "{extrapolation} ms, {held} ms");
        }
    }

    /// Milisegundos que tarda en verse casi todo lo que cambia al echar a andar, dibujando a 200 FPS.
    fn answer(smooth: bool) -> f64 {
        let mut world = World::new(40.0);
        world.enter(1);
        world.command(OWN, &Action::SetTeam { player: 1, team: Team::Red });
        world.command(OWN, &Action::StartGame);
        world.run(1000.0);
        world.timeline(1).set_extrapolation(180);
        let mut glide = Glide::default();
        let place = |room: &Room| room.game.as_ref().unwrap().discs[room.player(1).unwrap().disc.unwrap()].pos;
        for _ in 0..20 {
            world.run(5.0);
            let now = world.now;
            glide.show(world.timeline(1).snapshot(now), 1, now, smooth);
        }
        world.command(1, &Action::Input(input::RIGHT));
        let start = world.now;
        loop {
            let now = world.now;
            let exact = place(&world.timeline(1).snapshot(now).simulate());
            let shown = place(&glide.show(world.timeline(1).snapshot(now), 1, now, smooth));
            if (exact.x - shown.x).abs() < 0.25 {
                return now - start;
            }
            world.run(5.0);
        }
    }

    #[test]
    fn en_la_clasica_se_responde_en_el_acto() {
        assert_eq!(answer(false), 0.0);
        let smooth = answer(true);
        println!("suavizada: {smooth} ms");
        assert!(smooth > 20.0, "{smooth}");
    }

    #[test]
    fn todos_juegan_la_misma_partida() {
        let mut world = World::new(45.0);
        world.run(100.0);
        for id in 1..=7 {
            world.enter(id);
            let team = if id % 2 == 0 { Team::Red } else { Team::Blue };
            world.command(OWN, &Action::SetTeam { player: id as i32, team });
        }
        world.command(OWN, &Action::SetTeam { player: 0, team: Team::Red });
        world.command(OWN, &Action::StartGame);
        world.run(200.0);
        for _ in 0..3000 {
            let id = world.random(8);
            let keys = world.random(32) as i32;
            world.command(id, &Action::Input(keys));
            world.run(20.0);
        }
        // Quien entra a media partida la recibe tal como está.
        world.enter(8);
        world.check();
        assert_eq!(world.host.room.players.len(), 9);
        let game = world.host.room.game.as_ref().unwrap();
        assert!(game.time > 5.0 && game.discs.len() == 13, "{} s, {} discos", game.time, game.discs.len());
        assert!(world.timeline(1).ping() > 80.0);
        assert!(world.player(1).ping > 80 && world.player(0).ping < 20, "{}", world.player(0).ping);
        assert_eq!(world.closed, []);
    }

    #[test]
    fn cada_uno_puede_lo_que_le_toca() {
        let mut world = World::new(20.0);
        world.enter(1);
        world.enter(2);
        let stadium = Action::SetStadium(Arc::clone(&Stadium::builtins()[3]));
        for action in
            [Action::StartGame, Action::ScoreLimit(9), Action::SetAdmin { player: 1, admin: true }, stadium.clone()]
        {
            world.command(1, &action);
        }
        world.command(1, &Action::SetTeam { player: 1, team: Team::Red });
        world.command(1, &Action::SetTeam { player: 2, team: Team::Red });
        world.run(100.0);
        assert_eq!((world.player(1).team, world.player(2).team), (Team::Red, Team::Spectators));
        assert!(world.host.room.game.is_none() && !world.player(1).admin);
        assert_eq!((world.host.room.score_limit, world.host.room.stadium.builtin), (3, Some(0)));

        // Un administrador nombrado por el dueño manda, pero no sobre el dueño.
        world.command(OWN, &Action::SetAdmin { player: 1, admin: true });
        world.run(100.0);
        world.command(1, &Action::SetAdmin { player: 0, admin: false });
        world.command(1, &Action::Kick { player: 0, reason: None, ban: true });
        world.command(1, &stadium);
        world.command(1, &Action::Kick { player: 2, reason: Some("prueba".into()), ban: false });
        world.run(200.0);
        assert!(world.player(0).admin);
        assert_eq!(world.host.room.stadium.builtin, Some(3));
        assert_eq!(world.closed, [(2, false)]);
        let Some(Client::Out(failure)) = world.clients.get(&2) else { panic!("sigue dentro") };
        assert_eq!(*failure, Failure::Kicked { reason: "prueba".into(), ban: false, by: "j1".into() });
        assert_eq!(world.host.guests(), 1);
        world.check();
    }

    #[test]
    fn un_vetado_no_vuelve_con_la_misma_identidad() {
        let mut world = World::new(20.0);
        let identity = Identity::generate();
        world.join(1, identity.clone(), profile("malo"));
        world.run(300.0);
        world.command(OWN, &Action::Kick { player: 1, reason: None, ban: true });
        world.run(300.0);
        assert_eq!(world.closed, [(1, true)]);
        world.join(2, identity.clone(), profile("otro nick"));
        world.run(300.0);
        assert_eq!(world.closed, [(1, true), (2, true)]);
        assert_eq!(world.host.room.players.len(), 1);
        world.host.clear_bans();
        world.join(3, identity, profile("perdonado"));
        world.run(300.0);
        assert_eq!(world.host.room.players.len(), 2);
    }

    #[test]
    fn quien_se_salta_el_protocolo_queda_fuera_y_la_sala_sigue() {
        let mut world = World::new(20.0);
        world.enter(1);
        let mut expected = 0;
        let mut attack = |world: &mut World, attack: &dyn Fn(&mut World, PeerId)| {
            let id = 10 + expected as u32;
            world.enter(id);
            attack(world, id);
            expected += 1;
            world.run(100.0);
            assert_eq!(world.closed.len(), expected, "el ataque {expected} no lo echó");
        };
        attack(&mut world, &|w, id| w.host.receive(id, &[], w.now));
        attack(&mut world, &|w, id| w.host.receive(id, &[9, 1, 2], w.now));
        attack(&mut world, &|w, id| w.host.receive(id, &[1, 0, 0], w.now));
        attack(&mut world, &|w, id| w.host.receive(id, &[1, 0, 0, 0, 0, 0, 0, 0, 1, 7, 99], w.now));
        attack(&mut world, &|w, id| w.raw(id, &Action::ConsistencyCheck(1)));
        attack(&mut world, &|w, id| (0..11).for_each(|_| w.raw(id, &Action::Chat("spam".into()))));
        attack(&mut world, &|w, id| (0..101).for_each(|i| w.raw(id, &Action::Input(i))));
        // Un nick más largo de lo permitido no llega a entrar.
        world.host.connect(50, [1; 8], world.now);
        let mut data = Writer::default();
        data.text(&"n".repeat(26).as_str().into());
        data.text(&"co".into());
        data.optional_text(None);
        let data = data.into_bytes();
        let hello = [&[0, 0, data.len() as u8], data.as_slice()].concat();
        world.host.receive(50, &hello, world.now);
        world.run(10.0);
        assert_eq!(world.closed.last(), Some(&(50, false)));
        assert_eq!(world.host.room.players.len(), 2);
        // Lo que solo puede mandar la sala se ignora.
        world.raw(1, &Action::Join { id: 77, name: None, flag: None, avatar: None });
        world.raw(1, &Action::Announcement { text: "soy la sala".into(), color: 0, style: 0, sound: 0 });
        world.check();
        assert!(world.host.room.player(77).is_none());
        let heard = world.timeline(OWN).take_notices();
        assert!(!heard.iter().any(|n| matches!(n, Notice::Announcement { .. })), "{heard:?}");
    }

    #[test]
    fn quien_no_dice_quien_es_no_ocupa_sitio() {
        let mut world = World::new(20.0);
        world.host.connect(1, [1; 8], world.now);
        world.run(9_000.0);
        assert_eq!(world.host.guests(), 1);
        world.run(2_000.0);
        assert_eq!((world.host.guests(), world.closed.as_slice()), (0, [(1, false)].as_slice()));
    }

    #[test]
    fn sin_firma_se_entra_sin_identidad() {
        let mut world = World::new(20.0);
        world.host.connect(1, [1; 8], world.now);
        world.host.receive(1, &sync::hello(&[], &profile("anónimo")), world.now);
        assert_eq!(world.host.room.players.len(), 2);
        assert_eq!(world.host.peers[&1].auth, None);
        world.host.connect(2, [2; 8], world.now);
        let identity = Identity::generate();
        world.host.receive(2, &sync::hello(&identity.sign(&[2; 8]), &profile("con clave")), world.now);
        assert_eq!(world.host.peers[&2].auth.as_deref(), Some(identity.public()));
    }

    #[test]
    fn un_pc_que_se_durmio_se_recupera() {
        let mut world = World::new(20.0);
        world.enter(1);
        world.command(OWN, &Action::StartGame);
        world.now += 20.0 * 60_000.0;
        world.check();
        let expected = ((world.now - 1000.0) * FRAMES_PER_MS) as u32;
        assert_eq!(world.host.frame, expected);
    }

    #[test]
    fn las_teclas_de_quien_va_con_retraso_se_aplican_con_margen() {
        let mut peer = Peer::new([0; 8], 0.0);
        assert_eq!(peer.input_frame(100, 100), 100);
        for now in 101..120 {
            peer.input_frame(now, now);
        }
        assert_eq!(peer.input_frame(200, 200), 202);
        assert_eq!(peer.input_frame(10, 300), 302);
        assert_eq!(peer.input_frame(9999, 400), 420);
        // Nunca antes que su tecla anterior.
        assert_eq!(peer.input_frame(401, 401), 420);
    }
}
