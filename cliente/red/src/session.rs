//! Una visita a una sala, desde que se pide entrar hasta que se sale.
//!
//! Un hilo entra en la sala y otro atiende la red. Las teclas se envían desde el hilo que las
//! lee, sin esperar a ninguno de los dos.

use idiomas::{t, tr};
use std::{
    fmt,
    net::UdpSocket,
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use nucleo::{event::Action, stadium::Team};

use crate::{
    host::{Host, OWN},
    hosting::{self, Hosted, Hosting, Notice as RoomNotice},
    identity::Identity,
    link::Monitor,
    reel::Clip,
    rooms,
    signaling::{Offer, Reply, Signaling},
    sync::{self, Channel, Failure, Notice, Profile, Recording, Snapshot, Timeline, Welcome},
    transport::{Lost, Transport, parse_candidate},
};

/// Tiempo para abrir los canales tras la respuesta del anfitrión: primer intento y segundo.
const OPEN_WAIT: [Duration; 2] = [Duration::from_secs(4), Duration::from_secs(10)];
const ANSWER_WAIT: Duration = Duration::from_secs(10);
/// Sin noticias del anfitrión durante este tiempo, la conexión se da por perdida.
const SILENCE: Duration = Duration::from_secs(10);
/// Lo que se espera un paquete antes de repasar los temporizadores.
const MAX_WAIT: Duration = Duration::from_millis(10);

const MAX_EARLY: usize = 1000;

/// Identificador de una sala, sacado de su enlace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoomId(String);

impl RoomId {
    /// Acepta el enlace completo o solo el identificador.
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        let id = match text.split_once('?') {
            Some((_, query)) => {
                let query = query.split('#').next()?;
                query.split('&').find_map(|pair| pair.strip_prefix("c="))?
            }
            None => text,
        };
        let valid = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
        ((6..=64).contains(&id.len()) && id.chars().all(valid)).then(|| Self(id.into()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Servidores que presentan a los jugadores. Solo cambian en las pruebas.
#[derive(Debug, Clone)]
pub struct Servers {
    pub signaling: String,
    /// Donde se pide permiso para abrir una sala.
    pub api: String,
    pub origin: String,
    /// Servidor que dice cuál es nuestra dirección pública.
    pub stun: Option<String>,
    /// Lo que se espera, al menos, para volver a anunciar una sala. Hasta seis veces más, al azar, para no volver todos a la vez.
    pub retry: Duration,
}

impl Default for Servers {
    fn default() -> Self {
        Self {
            signaling: "wss://p2p.haxball.com/".into(),
            api: rooms::SERVER.into(),
            origin: "https://www.haxball.com".into(),
            stun: Some("stun.l.google.com:19302".into()),
            retry: Duration::from_secs(10),
        }
    }
}

/// Por qué no se pudo entrar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rejection {
    Unreachable,
    Closed,
    Captcha,
    Full,
    WrongPassword,
    Banned,
    Version,
    /// Hubo respuesta, pero los dos PC no consiguen verse.
    NoRoute,
    Server(u16),
}

impl Rejection {
    pub(crate) fn from_code(code: u16) -> Self {
        match code {
            0 | 1005 | 1006 => Self::Unreachable,
            4001 => Self::Closed,
            4004 => Self::Captcha,
            4100 => Self::Full,
            4101 => Self::WrongPassword,
            4102 => Self::Banned,
            4103 => Self::Version,
            code => Self::Server(code),
        }
    }
}

impl fmt::Display for Rejection {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(match self {
            Self::Unreachable => t("No se pudo conectar con el servidor de HaxBall. Revisa tu conexión"),
            Self::Closed => t("Esa sala no existe o ya se ha cerrado"),
            Self::Captcha => t("La sala pide resolver un captcha"),
            Self::Full => t("La sala está llena"),
            Self::WrongPassword => t("La contraseña no es correcta"),
            Self::Banned => t("Estás vetado en esa sala"),
            Self::Version => t("La sala usa otra versión de HaxBall"),
            Self::NoRoute => t("No se pudo llegar al PC del anfitrión"),
            Self::Server(code) => {
                return f.write_str(&tr!("El servidor de HaxBall respondió con el error {}", code));
            }
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum End {
    Rejected(Rejection),
    Lost,
    Failed(Failure),
    /// Un fallo de este programa.
    Broken,
    Left,
}

impl fmt::Display for End {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::Rejected(rejection) => rejection.fmt(f),
            Self::Lost => f.write_str(t("Se perdió la conexión con la sala")),
            Self::Failed(failure) => failure.fmt(f),
            Self::Broken => f.write_str(t("El programa falló al seguir la partida")),
            Self::Left => f.write_str(t("Has salido de la sala")),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Status {
    Contacting,
    Connecting,
    Playing,
    Ended(End),
}

pub struct Join {
    pub room: RoomId,
    pub password: Option<String>,
    pub profile: Profile,
    pub identity: Identity,
    pub servers: Servers,
    /// Permiso que da HaxBall a quien resuelve el captcha de una sala.
    pub token: Option<String>,
    pub record_matches: bool,
    pub extrapolation: i32,
}

/// Una sala nueva.
pub struct Open {
    pub notice: RoomNotice,
    pub profile: Profile,
    pub servers: Servers,
    /// Permiso que da HaxBall a quien resuelve su captcha para anfitriones.
    pub token: Option<String>,
    pub record_matches: bool,
    pub extrapolation: i32,
}

pub(crate) struct State {
    status: Status,
    /// La conexión con el anfitrión, si la sala es de otro.
    transport: Option<Transport>,
    /// Todo lo de la sala, si es propia.
    pub hosting: Option<Hosting>,
    timeline: Option<Timeline>,
    /// Mensajes que llegaron antes que el estado de la sala.
    early: Vec<Vec<u8>>,
    last_heard: Instant,
}

pub(crate) struct Shared {
    state: Mutex<State>,
    pub leaving: AtomicBool,
    /// Permiso nuevo para volver a anunciar la sala.
    token: Mutex<Option<String>>,
    start: Instant,
    /// Lo que se enseña al entrar en la sala de otro. En la propia no hace falta.
    credentials: Option<(Identity, Profile)>,
    record_matches: bool,
    extrapolation: i32,
}

pub struct Session {
    shared: Arc<Shared>,
}

/// Datos de la conexión, para enseñarlos en pantalla.
#[derive(Debug, Clone, Copy, Default)]
pub struct Health {
    pub ping: f64,
    pub desynced: bool,
    pub checks: u32,
    pub recording: bool,
    /// Milisegundos sin noticias de la partida.
    pub waited: f64,
    /// Lo que adelanta sola la extrapolación automática, y lo que fallan las teclas, en milisegundos.
    pub automatic: f64,
    pub missed: f64,
}

impl Session {
    pub fn join(join: Join) -> Self {
        let Join { room, password, profile, identity, servers, token, record_matches, extrapolation } = join;
        let shared = Shared::new(Some((identity, profile)), record_matches, extrapolation);
        let worker = Arc::clone(&shared);
        thread::spawn(move || {
            if let Err(rejection) = enter(&worker, &room, password.as_deref(), token.as_deref(), &servers) {
                worker.lock().end(End::Rejected(rejection));
            }
        });
        Self { shared }
    }

    /// Abre una sala propia. Se está jugando cuando HaxBall le da un enlace.
    pub fn host(open: Open) -> Self {
        let Open { notice, profile, servers, token, record_matches, extrapolation } = open;
        let shared = Shared::new(None, record_matches, extrapolation);
        let worker = Arc::clone(&shared);
        thread::spawn(move || {
            let result = hosting::open_port(&servers).and_then(|port| {
                let socket = port.socket();
                let names = hosting::find_names(&worker);
                let now = worker.now();
                let host = Host::new(notice.name.as_str().into(), &profile, now);
                {
                    let mut state = worker.lock();
                    if worker.leaving.load(Ordering::Relaxed) {
                        return Ok(());
                    }
                    state.hosting = Some(Hosting::new(host, notice, port, names));
                    state.attend_hosting(&worker, now);
                }
                let network = Arc::clone(&worker);
                thread::spawn(move || watched(&network, || hosting::attend(&network, &socket)));
                hosting::announce(&worker, &servers, token.unwrap_or_default())
            });
            if let Err(rejection) = result {
                worker.lock().end(End::Rejected(rejection));
            }
        });
        Self { shared }
    }

    /// Cómo está la sala propia. `None` si es la de otro.
    pub fn hosted(&self) -> Option<Hosted> {
        self.shared.lock().hosting.as_ref().map(Hosting::hosted)
    }

    pub fn set_password(&self, password: Option<&str>) {
        self.hosting(|h| h.set_password(password.map(Into::into)));
    }

    /// Pide el captcha a quien quiera entrar en la sala propia.
    pub fn set_captcha(&self, wanted: bool) {
        self.hosting(|h| h.set_captcha(wanted));
    }

    pub fn clear_bans(&self) {
        self.hosting(Hosting::clear_bans);
    }

    /// Permiso nuevo para que la sala propia vuelva a tener enlace.
    pub fn announce_again(&self, token: String) {
        *self.shared.token.lock().unwrap_or_else(PoisonError::into_inner) = Some(token);
    }

    fn hosting(&self, action: impl FnOnce(&mut Hosting)) {
        if let Some(hosting) = &mut self.shared.lock().hosting {
            action(hosting);
        }
    }

    pub fn status(&self) -> Status {
        self.shared.lock().status.clone()
    }

    pub fn set_input(&self, input: i32) {
        self.command(&Action::Input(input));
    }

    pub fn chat(&self, text: &str) {
        self.command(&Action::Chat(text.into()));
    }

    /// Pide cambiar de equipo. La sala puede no permitirlo.
    pub fn set_team(&self, team: Team) {
        let me = self.shared.lock().timeline.as_ref().map(Timeline::me);
        if let Some(player) = me {
            self.command(&Action::SetTeam { player, team });
        }
    }

    pub fn set_avatar(&self, avatar: Option<&str>) {
        self.command(&Action::SetAvatar(avatar.map(Into::into)));
    }

    /// Avisa a los demás de que se está escribiendo.
    pub fn typing(&self, typing: bool) {
        self.command(&Action::ChatIndicator((!typing).into()));
    }

    pub fn set_extrapolation(&self, ms: i32) {
        self.timeline(|t| t.set_extrapolation(ms));
    }

    pub fn set_plain(&self, wanted: bool) {
        self.timeline(|t| t.set_plain(wanted));
    }

    pub fn set_automatic(&self, wanted: bool) {
        self.timeline(|t| t.set_automatic(wanted));
    }

    pub fn start_recording(&self) {
        self.timeline(Timeline::start_recording);
    }

    pub fn stop_recording(&self) {
        self.timeline(Timeline::stop_recording);
    }

    pub fn record_matches(&self, wanted: bool) {
        self.timeline(|t| t.record_matches(wanted));
    }

    /// Las grabaciones terminadas. Siguen aquí aunque se haya cortado la conexión.
    pub fn take_recordings(&self) -> Vec<Recording> {
        self.timeline(Timeline::take_recordings).unwrap_or_default()
    }

    /// Tener a mano los últimos segundos, para repetir los goles y guardar sus clips.
    pub fn keep_reel(&self, wanted: bool) {
        self.timeline(|t| t.keep_reel(wanted));
    }

    pub fn take_clips(&self) -> Vec<Clip> {
        self.timeline(Timeline::take_clips).unwrap_or_default()
    }

    fn timeline<T>(&self, action: impl FnOnce(&mut Timeline) -> T) -> Option<T> {
        self.shared.lock().timeline.as_mut().map(action)
    }

    /// Manda una orden a la sala. Si no hay permiso, no pasa nada.
    pub fn command(&self, command: &Action) {
        let now = self.shared.now();
        let mut state = self.shared.lock();
        if let Some(timeline) = &mut state.timeline {
            timeline.command(command, now);
            state.flush(&self.shared, now);
        }
    }

    /// La partida en este instante. `None` si todavía no se ha entrado.
    pub fn snapshot(&self) -> Option<(i32, Snapshot)> {
        let state = self.shared.lock();
        state.timeline.as_ref().map(|t| (t.me(), t.snapshot(self.shared.now())))
    }

    pub fn take_notices(&self) -> Vec<Notice> {
        self.shared.lock().timeline.as_mut().map(Timeline::take_notices).unwrap_or_default()
    }

    /// Lo que se sabe de una partida que acaba de separarse de la del anfitrión.
    pub fn take_report(&self) -> Option<String> {
        self.timeline(Timeline::take_report).flatten()
    }

    /// Y lo que hace falta para repetirla. Lleva nombres y chat: no debe salir de este PC.
    pub fn take_black_box(&self, leaving: bool) -> Option<Recording> {
        self.timeline(|t| t.take_black_box(leaving)).flatten()
    }

    /// Cómo ha ido la conexión en el último minuto.
    pub fn monitor(&self) -> Monitor {
        self.timeline(|t| t.monitor(self.shared.now())).unwrap_or_default()
    }

    pub fn health(&self) -> Health {
        let state = self.shared.lock();
        state.timeline.as_ref().map_or_else(Health::default, |t| Health {
            ping: t.ping(),
            desynced: t.desynced(),
            checks: t.checks(),
            recording: t.recording(),
            waited: t.waited(self.shared.now()),
            automatic: t.lateness().0,
            missed: t.lateness().1,
        })
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.shared.leaving.store(true, Ordering::Relaxed);
        self.shared.lock().end(End::Left);
    }
}

impl Shared {
    fn new(credentials: Option<(Identity, Profile)>, record_matches: bool, extrapolation: i32) -> Arc<Self> {
        let start = Instant::now();
        let state = State {
            status: Status::Contacting,
            transport: None,
            hosting: None,
            timeline: None,
            early: Vec::new(),
            last_heard: start,
        };
        Arc::new(Self {
            state: Mutex::new(state),
            leaving: AtomicBool::new(false),
            token: Mutex::new(None),
            start,
            credentials,
            record_matches,
            extrapolation,
        })
    }

    pub fn take_token(&self) -> Option<String> {
        self.token.lock().unwrap_or_else(PoisonError::into_inner).take()
    }

    pub fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn now(&self) -> f64 {
        self.start.elapsed().as_secs_f64() * 1000.0
    }
}

impl State {
    /// Cierra la conexión. Solo cuenta el primer motivo.
    fn end(&mut self, end: End) {
        if !matches!(self.status, Status::Ended(_)) {
            self.status = Status::Ended(end);
        }
        if let Some(mut transport) = self.transport.take() {
            transport.close();
        }
        if let Some(mut hosting) = self.hosting.take() {
            hosting.close();
        }
    }

    /// La sala propia ya tiene enlace.
    pub fn opened(&mut self) {
        if self.status == Status::Contacting {
            self.status = Status::Playing;
        }
    }

    pub fn attend_hosting(&mut self, shared: &Shared, now: f64) {
        let messages = self.hosting.as_mut().map(|h| h.attend(now)).unwrap_or_default();
        self.receive_own(&messages, shared, now);
        self.flush(shared, now);
    }

    /// Lo que la sala propia le manda a su dueño.
    fn receive_own(&mut self, messages: &[Arc<[u8]>], shared: &Shared, now: f64) {
        for message in messages {
            if let Err(failure) = self.handle(message, shared, now) {
                return self.end(End::Failed(failure));
            }
        }
    }

    fn flush(&mut self, shared: &Shared, now: f64) {
        if self.hosting.is_some() {
            let outgoing = self.timeline.as_mut().map(|t| t.take_outgoing(now)).unwrap_or_default();
            if let Some(hosting) = &mut self.hosting
                && !outgoing.is_empty()
            {
                outgoing.iter().for_each(|(_, message)| hosting.host.receive(OWN, message, now));
                let messages = hosting.deliver();
                self.receive_own(&messages, shared, now);
            }
            return;
        }
        let Some(transport) = &mut self.transport else {
            return;
        };
        let outgoing = self.timeline.as_mut().map(|t| t.take_outgoing(now)).unwrap_or_default();
        for (channel, message) in outgoing {
            // Lo que se puede perder, se pierde si no cabe: para eso es ese canal.
            if let Err(Lost) = transport.send(channel, &message)
                && channel.is_reliable()
            {
                return self.end(End::Lost);
            }
        }
        self.poll();
    }

    fn poll(&mut self) {
        if self.transport.as_mut().is_some_and(|transport| transport.poll().is_err()) {
            self.end(End::Lost);
        }
    }

    /// Procesa lo que haya llegado del anfitrión.
    fn handle_received(&mut self, shared: &Shared, now: f64) {
        let messages = self.transport.as_mut().map(Transport::take_received).unwrap_or_default();
        for message in messages {
            self.last_heard = Instant::now();
            if let Err(failure) = self.handle(&message, shared, now) {
                return self.end(End::Failed(failure));
            }
        }
    }

    fn handle(&mut self, message: &[u8], shared: &Shared, now: f64) -> Result<(), Failure> {
        if let Some(timeline) = &mut self.timeline {
            return timeline.receive(message, now);
        }
        match sync::welcome(message)? {
            Welcome::Challenge(challenge) => {
                let (identity, profile) = shared.credentials.as_ref().ok_or(Failure::Protocol)?;
                let hello = sync::hello(&identity.sign(&challenge), profile);
                if let Some(transport) = &mut self.transport
                    && transport.send(Channel::Ordered, &hello).is_err()
                {
                    self.end(End::Lost);
                }
            }
            Welcome::Inside(timeline) => {
                let timeline = self.timeline.insert(*timeline);
                timeline.set_extrapolation(shared.extrapolation);
                timeline.record_matches(shared.record_matches);
                for message in std::mem::take(&mut self.early) {
                    timeline.receive(&message, now)?;
                }
                // En una sala propia se espera además al enlace.
                if self.hosting.is_none() {
                    self.status = Status::Playing;
                }
            }
            Welcome::Early if self.early.len() < MAX_EARLY => self.early.push(message.to_vec()),
            Welcome::Early => return Err(Failure::Protocol),
        }
        Ok(())
    }
}

/// Intenta entrar; si los dos PC no se ven, lo repite una vez al revés, como la web.
fn enter(
    shared: &Arc<Shared>,
    room: &RoomId,
    password: Option<&str>,
    token: Option<&str>,
    servers: &Servers,
) -> Result<(), Rejection> {
    match attempt(shared, room, password, token, servers, false) {
        Err(Rejection::NoRoute) => attempt(shared, room, password, token, servers, true),
        result => result,
    }
}

fn attempt(
    shared: &Arc<Shared>,
    room: &RoomId,
    password: Option<&str>,
    token: Option<&str>,
    servers: &Servers,
    reverse: bool,
) -> Result<(), Rejection> {
    let (transport, sdp, candidates) = Transport::new(servers.stun.as_deref()).map_err(|_| Rejection::Unreachable)?;
    let socket = transport.socket();
    {
        let mut state = shared.lock();
        if shared.leaving.load(Ordering::Relaxed) {
            return Ok(());
        }
        state.status = Status::Contacting;
        state.transport = Some(transport);
    }
    let offer = Offer { sdp, candidates, password: password.map(Into::into), reverse };
    let mut signaling = Signaling::connect(servers, room, token, &offer)?;
    let network = Arc::clone(shared);
    let network_socket = Arc::clone(&socket);
    thread::spawn(move || watched(&network, || attend(&network, &network_socket)));

    let mut deadline = Instant::now() + ANSWER_WAIT;
    let mut answered = false;
    let result = loop {
        {
            let state = shared.lock();
            match &state.transport {
                // Los canales están abiertos: el servidor ya no hace falta.
                Some(transport) if transport.is_open() => break Ok(()),
                Some(_) => {}
                None => break Ok(()),
            }
        }
        if Instant::now() > deadline {
            break Err(if answered { Rejection::NoRoute } else { Rejection::Closed });
        }
        match signaling.poll() {
            Ok(None) => {}
            Ok(Some(Reply::Answer { sdp, candidates })) => {
                answered = true;
                deadline = Instant::now() + OPEN_WAIT[usize::from(reverse)];
                let mut state = shared.lock();
                state.status = Status::Connecting;
                let Some(transport) = &mut state.transport else {
                    break Ok(());
                };
                if transport.accept_answer(&sdp).is_err() {
                    break Err(Rejection::NoRoute);
                }
                drop(state);
                add_candidates(shared, &candidates);
            }
            Ok(Some(Reply::Candidate(candidate))) => add_candidates(shared, &[candidate]),
            // Tras la respuesta el servidor puede cortar: lo que falta es entre los dos PC.
            Err(_) if answered => thread::sleep(Duration::from_millis(50)),
            Err(rejection) => break Err(rejection),
        }
    };
    signaling.close();
    if result.is_err() {
        // El hilo de red termina al ver que ya no hay transporte.
        shared.lock().transport = None;
    }
    result
}

fn add_candidates(shared: &Shared, candidates: &[String]) {
    // Antes de tomar el candado, para no detener la red mientras se buscan nombres.
    let candidates: Vec<_> = candidates.iter().filter_map(|c| parse_candidate(c)).collect();
    let mut state = shared.lock();
    if let Some(transport) = &mut state.transport {
        candidates.into_iter().for_each(|c| transport.add_candidate(c));
    }
    state.poll();
}

/// Si el trabajo falla, termina la sesión: una sala que nadie atiende parecería una partida congelada.
fn watched(shared: &Shared, work: impl FnOnce()) {
    if catch_unwind(AssertUnwindSafe(work)).is_err() {
        shared.lock().end(End::Broken);
    }
}

/// Atiende la red hasta que se cierre la conexión de este socket.
fn attend(shared: &Shared, socket: &Arc<UdpSocket>) {
    let mut buffer = [0; 2048];
    shared.lock().last_heard = Instant::now();
    loop {
        let wait = {
            let now = shared.now();
            let mut state = shared.lock();
            // Primero se saca lo que trajo el último paquete, para no dejarlo hasta el siguiente.
            state.poll();
            state.handle_received(shared, now);
            state.flush(shared, now);
            if state.timeline.is_some() && state.last_heard.elapsed() > SILENCE {
                state.end(End::Lost);
            }
            let Some(transport) = state.transport.as_mut().filter(|t| Arc::ptr_eq(&t.socket(), socket)) else {
                return;
            };
            let Ok(when) = transport.poll() else {
                return state.end(End::Lost);
            };
            when.saturating_duration_since(Instant::now()).clamp(Duration::from_millis(1), MAX_WAIT)
        };
        // La espera se hace sin el candado, para que las teclas salgan sin esperar.
        if socket.set_read_timeout(Some(wait)).is_err() {
            return shared.lock().end(End::Lost);
        }
        // Los errores aquí son esperas agotadas o avisos de paquetes que nadie recogió.
        if let Ok((len, from)) = socket.recv_from(&mut buffer) {
            let mut state = shared.lock();
            if let Some(transport) = &mut state.transport
                && transport.receive(from, &buffer[..len]).is_err()
            {
                return state.end(End::Lost);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_fallo_propio_termina_la_partida_en_vez_de_congelarla() {
        let shared = Shared::new(None, false, 0);
        watched(&shared, || {
            let _state = shared.lock();
            panic!("a propósito");
        });
        assert_eq!(shared.lock().status, Status::Ended(End::Broken));
    }

    #[test]
    fn saca_la_sala_de_un_enlace() {
        for text in [
            "https://www.haxball.com/play?c=abcDEF_-123",
            " https://www.haxball.com/play?p=1&c=abcDEF_-123#x ",
            "abcDEF_-123",
        ] {
            assert_eq!(RoomId::parse(text).unwrap().as_str(), "abcDEF_-123");
        }
        for text in ["", "https://www.haxball.com/play", "https://a.com/?c=ab%20cdefgh", "hola mundo", "abc&token=1"] {
            assert_eq!(RoomId::parse(text), None, "{text}");
        }
    }

    #[test]
    fn cada_rechazo_tiene_su_mensaje() {
        assert_eq!(Rejection::from_code(4101), Rejection::WrongPassword);
        assert_eq!(Rejection::from_code(4004), Rejection::Captcha);
        assert_eq!(Rejection::from_code(4999).to_string(), "El servidor de HaxBall respondió con el error 4999");
    }
}
