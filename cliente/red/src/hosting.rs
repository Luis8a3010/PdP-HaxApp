//! La red de una sala creada aquí: el servidor de HaxBall presenta a quien quiere entrar, y a
//! partir de ahí cada jugador habla directamente con este PC.
//!
//! Todos comparten un solo puerto UDP. Si el servidor se cae, quienes ya están dentro siguen
//! jugando; solo deja de poder entrar gente hasta que se recupera.

use std::{
    collections::{BTreeMap, HashSet},
    net::{IpAddr, SocketAddr, UdpSocket},
    sync::{
        Arc,
        atomic::Ordering,
        mpsc::{self, SyncSender},
    },
    thread,
    time::{Duration, Instant},
};

use nucleo::room::Room;
use str0m::{Candidate, CandidateKind};

use crate::{
    host::{Host, OWN, Order, PeerId},
    rooms::{Place, VERSION},
    session::{Rejection, RoomId, Servers, Shared},
    signaling::{FromServer, HostSignaling, IncomingOffer, ToServer},
    transport::{Port, Transport, parse_candidate, read_candidate},
};

/// Quienes están a medio entrar, como mucho.
const MAX_PENDING: usize = 16;
/// Hay clientes que pierden lo que les llega nada más conectarse.
const SETTLE: Duration = Duration::from_millis(100);
const OPEN_WAIT: Duration = Duration::from_secs(10);
/// Sin un solo paquete de un jugador durante este tiempo, se da por ido.
const SILENCE: Duration = Duration::from_secs(10);
/// A quien se echa se le da un momento para que le llegue el motivo.
const GOODBYE: Duration = Duration::from_millis(1000);
/// Algunos routers solo dejan pasar si el otro lado habla primero.
const REVERSE_WAIT: Duration = Duration::from_millis(2500);
const MAX_CANDIDATES: usize = 40;
const LIST_EVERY: Duration = Duration::from_secs(10);
const KEEP_ALIVE: Duration = Duration::from_secs(40);
/// El router olvida el puerto si no se usa.
const REFRESH_PORT: Duration = Duration::from_secs(15);

/// Cómo se anuncia una sala.
#[derive(Debug, Clone)]
pub struct Notice {
    pub name: String,
    pub password: Option<String>,
    /// Contando a quien la crea.
    pub max_players: u8,
    /// Si aparece en la lista pública.
    pub listed: bool,
    pub flag: String,
    pub place: Place,
}

/// Lo que hay que saber de la sala propia para enseñarla en pantalla.
#[derive(Debug, Clone, PartialEq)]
pub struct Hosted {
    /// Falta mientras el servidor no le da un enlace.
    pub room: Option<RoomId>,
    pub password: Option<String>,
    pub captcha: bool,
    pub max_players: u8,
    /// Por qué ahora mismo no puede entrar nadie nuevo.
    pub problem: Option<Rejection>,
}

struct Guest {
    transport: Transport,
    /// Cómo lo llama el servidor. Tras una reconexión puede repetirse: solo sirve mientras entra.
    client: Option<u32>,
    /// Desde dónde dice el servidor que se conecta, y sus direcciones públicas.
    conn: Vec<u8>,
    addresses: Vec<IpAddr>,
    since: Instant,
    heard: Instant,
    candidates: usize,
    /// Direcciones suyas que todavía no se deben probar.
    held: Vec<Candidate>,
    hold_until: Option<Instant>,
    /// Cuándo se abrió la conexión.
    open: Option<Instant>,
    inside: bool,
    leaving: Option<Instant>,
}

pub(crate) struct Hosting {
    pub host: Host,
    notice: Notice,
    captcha: bool,
    port: Port,
    refreshed: Instant,
    guests: BTreeMap<PeerId, Guest>,
    next: PeerId,
    banned_conns: HashSet<Vec<u8>>,
    banned_addresses: HashSet<IpAddr>,
    room: Option<RoomId>,
    problem: Option<Rejection>,
    to_server: Vec<ToServer>,
    names: SyncSender<(PeerId, String)>,
}

impl Hosting {
    pub fn new(host: Host, notice: Notice, port: Port, names: SyncSender<(PeerId, String)>) -> Self {
        Self {
            host,
            notice,
            captcha: false,
            port,
            refreshed: Instant::now(),
            guests: BTreeMap::new(),
            next: OWN + 1,
            banned_conns: HashSet::new(),
            banned_addresses: HashSet::new(),
            room: None,
            problem: None,
            to_server: Vec::new(),
            names,
        }
    }

    pub fn hosted(&self) -> Hosted {
        Hosted {
            room: self.room.clone(),
            password: self.notice.password.clone(),
            captcha: self.captcha,
            max_players: self.notice.max_players,
            problem: self.problem,
        }
    }

    pub fn set_password(&mut self, password: Option<String>) {
        self.notice.password = password;
    }

    /// Pide el captcha a quien quiera entrar.
    pub fn set_captcha(&mut self, wanted: bool) {
        self.captcha = wanted;
    }

    pub fn clear_bans(&mut self) {
        self.banned_conns.clear();
        self.banned_addresses.clear();
        self.host.clear_bans();
    }

    fn reject(&mut self, client: u32, code: u16) {
        self.to_server.push(ToServer::Reject { client, code });
    }

    fn on_server(&mut self, message: FromServer) {
        match message {
            FromServer::Offer { client, conn, offer } => match offer {
                Some(offer) => {
                    if let Err(code) = self.offer(client, conn, offer) {
                        self.reject(client, code);
                    }
                }
                None => self.reject(client, 0),
            },
            FromServer::Candidate { client, candidate } => {
                if let Some(id) = self.guests.iter().find(|(_, g)| g.client == Some(client)).map(|(&id, _)| id) {
                    self.add_candidate(id, &candidate);
                }
            }
            FromServer::Link(room) => self.room = Some(room),
            FromServer::Token(_) => {}
        }
    }

    /// Alguien quiere entrar. Si no puede, devuelve el código que le explica por qué.
    fn offer(&mut self, client: u32, conn: Vec<u8>, offer: IncomingOffer) -> Result<(), u16> {
        const FULL: u16 = 4100;
        if self.guests.values().filter(|g| !g.inside).count() >= MAX_PENDING {
            return Err(4104);
        }
        let addresses: Vec<_> = offer.candidates.iter().filter_map(|c| public_address(c)).collect();
        if self.banned_conns.contains(&conn) || addresses.iter().any(|a| self.banned_addresses.contains(a)) {
            return Err(4102);
        }
        if self.is_full() {
            return Err(FULL);
        }
        if offer.version != Some(VERSION) {
            return Err(4103);
        }
        if self.notice.password.is_some() && self.notice.password != offer.password {
            return Err(4101);
        }
        let neighbour = self.port.is_neighbour(&conn);
        let (transport, sdp, candidates) = Transport::answer(&self.port, &offer.sdp, neighbour).map_err(|_| 0u16)?;
        self.to_server.push(ToServer::Answer { client, sdp, candidates });
        let id = self.next;
        self.next += 1;
        let now = Instant::now();
        let guest = Guest {
            transport,
            client: Some(client),
            conn,
            addresses,
            since: now,
            heard: now,
            candidates: 0,
            held: Vec::new(),
            hold_until: offer.reverse.then(|| now + REVERSE_WAIT),
            open: None,
            inside: false,
            leaving: None,
        };
        self.guests.insert(id, guest);
        for candidate in &offer.candidates {
            self.add_candidate(id, candidate);
        }
        Ok(())
    }

    fn is_full(&self) -> bool {
        self.host.guests() + 1 >= self.notice.max_players.into()
    }

    fn add_candidate(&mut self, id: PeerId, text: &str) {
        let Some(guest) = self.guests.get_mut(&id).filter(|g| !g.inside && g.candidates < MAX_CANDIDATES) else {
            return;
        };
        guest.candidates += 1;
        if let Some(address) = public_address(text) {
            if self.banned_addresses.contains(&address) {
                return;
            }
            guest.addresses.push(address);
        }
        match read_candidate(text) {
            Some(candidate) if candidate.addr().is_ipv4() => guest.offer_candidate(candidate),
            Some(_) => {}
            // Buscar un nombre tarda: lo hace otro hilo. Si hay demasiados, se pierde.
            None => {
                let _ = self.names.try_send((id, text.into()));
            }
        }
    }

    /// Un paquete del puerto de la sala.
    pub fn receive(&mut self, from: SocketAddr, bytes: &[u8]) {
        if self.port.learn(from, bytes) {
            return;
        }
        for guest in self.guests.values_mut() {
            match guest.transport.receive(from, bytes) {
                Ok(true) => {
                    guest.heard = Instant::now();
                    return;
                }
                Ok(false) => {}
                Err(_) => {
                    guest.leaving = Some(Instant::now());
                    return;
                }
            }
        }
    }

    /// Lleva la sala hasta ahora. Devuelve lo que hay que entregar al propio jugador.
    pub fn attend(&mut self, now: f64) -> Vec<Arc<[u8]>> {
        self.host.advance(now);
        if self.refreshed.elapsed() > REFRESH_PORT {
            self.refreshed = Instant::now();
            self.port.ask();
        }
        let ids: Vec<_> = self.guests.keys().copied().collect();
        for id in ids {
            self.attend_guest(id, now);
        }
        self.deliver()
    }

    fn attend_guest(&mut self, id: PeerId, now: f64) {
        let Some(guest) = self.guests.get_mut(&id) else { return };
        if guest.hold_until.is_some_and(|until| Instant::now() > until) {
            guest.hold_until = None;
            for candidate in std::mem::take(&mut guest.held) {
                guest.transport.add_candidate(candidate);
            }
        }
        let lost = guest.transport.poll().is_err()
            || guest.leaving.is_some_and(|since| since.elapsed() > GOODBYE)
            || if guest.inside { guest.heard.elapsed() > SILENCE } else { guest.since.elapsed() > OPEN_WAIT };
        if lost {
            return self.drop_guest(id);
        }
        if guest.leaving.is_some() {
            guest.transport.take_received();
            return;
        }
        if !guest.inside {
            if !guest.transport.is_open() || guest.open.get_or_insert_with(Instant::now).elapsed() < SETTLE {
                return;
            }
            guest.inside = true;
            guest.client = None;
            let mut challenge = [0; 8];
            // Pudo llenarse mientras se conectaba.
            if self.host.guests() + 1 >= self.notice.max_players.into() || getrandom::fill(&mut challenge).is_err() {
                return self.drop_guest(id);
            }
            self.host.connect(id, challenge, now);
        }
        for message in guest.transport.take_received() {
            self.host.receive(id, &message, now);
        }
    }

    fn drop_guest(&mut self, id: PeerId) {
        if let Some(mut guest) = self.guests.remove(&id) {
            guest.transport.close();
            self.host.disconnect(id);
        }
    }

    /// Reparte lo que ha decidido la partida.
    pub fn deliver(&mut self) -> Vec<Arc<[u8]>> {
        let mut own = Vec::new();
        // Al irse alguien hay más que contar a los demás: se repite hasta que no quede nada.
        loop {
            let orders = self.host.take_orders();
            if orders.is_empty() {
                return own;
            }
            let mut touched = HashSet::new();
            for order in orders {
                match order {
                    Order::Send(OWN, _, message) => own.push(message),
                    Order::Send(id, channel, message) => {
                        let Some(guest) = self.guests.get_mut(&id).filter(|g| g.leaving.is_none()) else { continue };
                        touched.insert(id);
                        // Lo que se puede perder, se pierde. Si no cabe algo que no, es que el
                        // jugador ya no da abasto: esperarlo frenaría a los demás.
                        if guest.transport.send(channel, &message).is_err() && channel.is_reliable() {
                            self.drop_guest(id);
                        }
                    }
                    Order::Close { peer, ban } => {
                        let Some(guest) = self.guests.get_mut(&peer) else { continue };
                        guest.leaving = Some(Instant::now());
                        if ban {
                            self.banned_conns.insert(guest.conn.clone());
                            self.banned_addresses.extend(guest.addresses.iter());
                        }
                    }
                }
            }
            for id in touched {
                if self.guests.get_mut(&id).is_some_and(|g| g.transport.poll().is_err()) {
                    self.drop_guest(id);
                }
            }
        }
    }

    pub fn close(&mut self) {
        for guest in self.guests.values_mut() {
            guest.transport.close();
        }
        self.guests.clear();
    }
}

impl Guest {
    fn offer_candidate(&mut self, candidate: Candidate) {
        if self.hold_until.is_some() {
            self.held.push(candidate);
        } else {
            self.transport.add_candidate(candidate);
        }
    }
}

/// La dirección pública que enseña un jugador, si esto lo es.
fn public_address(candidate: &str) -> Option<IpAddr> {
    let candidate = read_candidate(candidate)?;
    (candidate.kind() == CandidateKind::ServerReflexive).then(|| candidate.addr().ip())
}

/// Así se describe la sala en la lista pública. Esta parte viaja con los bytes al revés.
fn listing(notice: &Notice, room: &Room) -> Vec<u8> {
    let mut bytes = VERSION.to_le_bytes().to_vec();
    for (text, max) in [(&notice.name, 40), (&notice.flag, 3)] {
        let short: String = text.chars().take(max).collect();
        let mut len = short.len().min(255);
        while !short.is_char_boundary(len) {
            len -= 1;
        }
        bytes.push(len as u8);
        bytes.extend(&short.as_bytes()[..len]);
    }
    bytes.extend(notice.place.lat.to_le_bytes());
    bytes.extend(notice.place.lon.to_le_bytes());
    bytes.push(notice.password.is_some().into());
    bytes.push(notice.max_players);
    bytes.push(room.players.len().min(255) as u8);
    bytes
}

/// Busca los nombres `.local` de los jugadores de esta misma red, sin detener a nadie.
pub(crate) fn find_names(shared: &Arc<Shared>) -> SyncSender<(PeerId, String)> {
    let (sender, names) = mpsc::sync_channel::<(PeerId, String)>(100);
    // Una referencia débil: este hilo no debe mantener viva la sala.
    let shared = Arc::downgrade(shared);
    thread::spawn(move || {
        for (id, text) in names {
            let Some(candidate) = parse_candidate(&text) else { continue };
            let Some(shared) = shared.upgrade() else { return };
            let mut state = shared.lock();
            if let Some(guest) = state.hosting.as_mut().and_then(|h| h.guests.get_mut(&id)) {
                guest.offer_candidate(candidate);
            }
        }
    });
    sender
}

/// Atiende el puerto de la sala hasta que se cierre.
pub(crate) fn attend(shared: &Shared, socket: &UdpSocket) {
    let mut buffer = [0; 2048];
    // Al cerrarse un puerto lejano, Windows avisa con un error en el siguiente envío o espera.
    if socket.set_read_timeout(Some(Duration::from_millis(4))).is_err() {
        return;
    }
    loop {
        {
            let mut state = shared.lock();
            if state.hosting.is_none() {
                return;
            }
            state.attend_hosting(shared, shared.now());
        }
        // Lo que haya llegado junto se atiende junto.
        let mut arrived = socket.recv_from(&mut buffer).ok();
        if arrived.is_some() {
            let mut state = shared.lock();
            let Some(hosting) = &mut state.hosting else { return };
            let _ = socket.set_nonblocking(true);
            for _ in 0..64 {
                let Some((len, from)) = arrived else { break };
                hosting.receive(from, &buffer[..len]);
                arrived = socket.recv_from(&mut buffer).ok();
            }
            let _ = socket.set_nonblocking(false);
        }
    }
}

/// Mantiene la sala anunciada. Devuelve el error solo si no llegó a abrirse nunca.
pub(crate) fn announce(shared: &Shared, servers: &Servers, mut token: String) -> Result<(), Rejection> {
    let mut opened = false;
    loop {
        let result = attend_server(shared, servers, &mut token, &mut opened);
        if shared.leaving.load(Ordering::Relaxed) {
            return Ok(());
        }
        let Err(rejection) = result else { return Ok(()) };
        if !opened {
            return Err(rejection);
        }
        with(shared, |hosting| hosting.problem = Some(rejection));
        let retry = Instant::now() + servers.retry.mul_f32(1.0 + (crate::random() % 256) as f32 / 51.0);
        // Hay errores que no se arreglan solos: se espera a un permiso nuevo.
        let hopeless = matches!(rejection, Rejection::Captcha | Rejection::Closed);
        loop {
            if shared.leaving.load(Ordering::Relaxed) {
                return Ok(());
            }
            if let Some(new) = shared.take_token() {
                token = new;
                break;
            }
            if !hopeless && Instant::now() > retry {
                break;
            }
            thread::sleep(Duration::from_millis(100));
        }
    }
}

fn with<T>(shared: &Shared, action: impl FnOnce(&mut Hosting) -> T) -> Option<T> {
    shared.lock().hosting.as_mut().map(action)
}

/// Una conexión con el servidor, desde que se abre hasta que se corta.
fn attend_server(shared: &Shared, servers: &Servers, token: &mut String, opened: &mut bool) -> Result<(), Rejection> {
    let mut server = HostSignaling::open(servers, token)?;
    let mut listed: Option<(Instant, Vec<u8>)> = None;
    let mut captcha = false;
    let mut alive = Instant::now();
    // Lo que quedó sin mandar era para la conexión anterior.
    with(shared, |hosting| hosting.to_server.clear());
    loop {
        let Some((outgoing, info, wanted)) = with(shared, |h| {
            let info = h.notice.listed.then(|| listing(&h.notice, h.host.room()));
            (std::mem::take(&mut h.to_server), info, h.captcha)
        }) else {
            server.close();
            return Ok(());
        };
        for message in outgoing {
            server.send(&message)?;
        }
        if let Some(info) = info
            && listed.as_ref().is_none_or(|(when, before)| when.elapsed() > LIST_EVERY && *before != info)
        {
            server.send(&ToServer::Listing(info.clone()))?;
            listed = Some((Instant::now(), info));
        }
        if wanted != captcha {
            server.send(&ToServer::Captcha(wanted))?;
            captcha = wanted;
        }
        if alive.elapsed() > KEEP_ALIVE {
            server.send(&ToServer::Alive)?;
            alive = Instant::now();
        }
        match server.poll()? {
            None => {}
            Some(FromServer::Token(new)) => *token = new,
            Some(message) => {
                let link = matches!(message, FromServer::Link(_));
                let mut state = shared.lock();
                if let Some(hosting) = &mut state.hosting {
                    hosting.on_server(message);
                    if link {
                        *opened = true;
                        hosting.problem = None;
                    }
                }
                if link {
                    state.opened();
                }
            }
        }
    }
}

/// Reserva el puerto de la sala.
pub(crate) fn open_port(servers: &Servers) -> Result<Port, Rejection> {
    Port::open(servers.stun.as_deref()).map_err(|_| Rejection::Unreachable)
}

#[cfg(test)]
mod tests {
    use nucleo::{event::Action, stadium::Team};

    use super::*;
    use crate::{rooms, signaling::Offer, sync::Profile};

    fn hosting(max_players: u8, password: Option<&str>) -> Hosting {
        let profile = Profile { name: "Luih".into(), flag: "ec".into(), avatar: None };
        let host = Host::new("Sala".into(), &profile, 0.0);
        let notice = Notice {
            name: "Sala".into(),
            password: password.map(Into::into),
            max_players,
            listed: true,
            flag: "ec".into(),
            place: Place { lat: -2.5, lon: -79.0 },
        };
        Hosting::new(host, notice, Port::open(None).unwrap(), mpsc::sync_channel(10).0)
    }

    fn offer(password: Option<&str>) -> IncomingOffer {
        let (_, sdp, candidates) = Transport::new(None).unwrap();
        let offer = Offer { sdp, candidates, password: password.map(Into::into), reverse: false };
        IncomingOffer {
            sdp: offer.sdp,
            candidates: offer.candidates,
            password: offer.password,
            reverse: offer.reverse,
            version: Some(9),
        }
    }

    const SRFLX: &str = "candidate:1 1 udp 1677729535 203.0.113.9 5000 typ srflx raddr 0.0.0.0 rport 0";

    #[test]
    fn dice_por_que_no_se_puede_entrar() {
        let mut room = hosting(2, Some("clave"));
        assert_eq!(room.offer(1, vec![1], offer(None)), Err(4101));
        assert_eq!(room.offer(1, vec![1], offer(Some("otra"))), Err(4101));
        assert_eq!(room.offer(1, vec![1], IncomingOffer { version: Some(8), ..offer(Some("clave")) }), Err(4103));
        assert_eq!(room.offer(1, vec![1], IncomingOffer { sdp: "x".into(), ..offer(Some("clave")) }), Err(0));
        room.banned_conns.insert(vec![7]);
        room.banned_addresses.insert("203.0.113.9".parse().unwrap());
        assert_eq!(room.offer(1, vec![7], offer(Some("clave"))), Err(4102));
        let hidden = IncomingOffer { candidates: vec![SRFLX.into()], ..offer(Some("clave")) };
        assert_eq!(room.offer(1, vec![1], hidden), Err(4102));
        room.clear_bans();
        assert_eq!(room.offer(1, vec![7], offer(Some("clave"))), Ok(()));
        room.host.connect(1, [0; 8], 0.0);
        assert_eq!(room.offer(2, vec![1], offer(Some("clave"))), Err(4100));
    }

    #[test]
    fn no_atiende_a_demasiados_a_la_vez() {
        let mut room = hosting(20, None);
        for client in 0..16 {
            assert_eq!(room.offer(client, vec![1], offer(None)), Ok(()));
        }
        assert_eq!(room.offer(16, vec![1], offer(None)), Err(4104));
    }

    #[test]
    fn la_direccion_del_pc_solo_la_ve_quien_esta_en_la_misma_red() {
        let mut room = hosting(20, None);
        for (conn, neighbour) in [(vec![203, 0, 113, 5], false), (vec![127, 0, 0, 1], true)] {
            room.offer(1, conn, offer(None)).unwrap();
            let Some(ToServer::Answer { sdp, candidates, .. }) = room.to_server.pop() else { panic!() };
            assert!(!sdp.contains("a=candidate"), "{sdp}");
            assert_eq!(!candidates.is_empty(), neighbour);
        }
    }

    #[test]
    fn se_anuncia_como_las_demas() {
        let mut room = hosting(12, Some("x"));
        room.notice.name = "ñ".repeat(60);
        room.host.command(&Action::Join { id: 1, name: None, flag: None, avatar: None });
        room.host.command(&Action::SetTeam { player: 1, team: Team::Red });
        let data = listing(&room.notice, room.host.room());
        let listed = rooms::read_room(RoomId::parse("abcdef123").unwrap(), &data).unwrap();
        assert_eq!((listed.version, listed.name, listed.flag.as_str()), (9, "ñ".repeat(40), "ec"));
        assert_eq!((listed.password, listed.players, listed.max_players), (true, 2, 12));
        assert_eq!(listed.place, room.notice.place);
    }
}
