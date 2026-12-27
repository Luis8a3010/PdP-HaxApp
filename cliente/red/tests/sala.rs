//! Entra en una sala local cuyo anfitrión es node-haxball. Hacen falta Node y `npm install`:
//!   cargo test --manifest-path cliente/Cargo.toml -p red -- --ignored

use std::{
    io::{BufRead, BufReader},
    path::Path,
    process::{Child, Command, Stdio},
    sync::mpsc::{self, Receiver},
    thread,
    time::{Duration, Instant},
};

use nucleo::stadium::Team;
use red::{
    identity::Identity,
    session::{End, Join, Rejection, RoomId, Servers, Session, Status},
    sync::{Failure, Notice, Profile},
};

struct Host {
    process: Child,
    lines: Receiver<String>,
    port: u16,
}

impl Host {
    fn start(options: &[&str]) -> Self {
        let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../arbitro/sala.mjs");
        let mut process =
            Command::new("node").arg(script).args(options).stdout(Stdio::piped()).spawn().expect("falta Node");
        let output = BufReader::new(process.stdout.take().unwrap());
        let (sender, lines) = mpsc::channel();
        thread::spawn(move || output.lines().map_while(Result::ok).try_for_each(|line| sender.send(line)));
        let mut host = Self { process, lines, port: 0 };
        let ready = host.wait_for("\"puerto\":");
        host.port = ready.split(|c: char| !c.is_ascii_digit()).find(|n| !n.is_empty()).unwrap().parse().unwrap();
        host
    }

    /// Espera una línea del anfitrión que contenga `text`.
    fn wait_for(&self, text: &str) -> String {
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            let line = self.lines.recv_timeout(left).unwrap_or_else(|_| panic!("el anfitrión no dijo {text}"));
            if line.contains(text) {
                return line;
            }
        }
    }

    fn join(&self, room: &str, password: Option<&str>, identity: Identity) -> Session {
        Session::join(Join {
            room: RoomId::parse(room).unwrap(),
            password: password.map(Into::into),
            profile: Profile { name: "prueba ñ 🙂".into(), flag: "co".into(), avatar: Some("🙂".into()) },
            identity,
            servers: Servers {
                signaling: format!("ws://127.0.0.1:{}/", self.port),
                origin: "http://127.0.0.1".into(),
                stun: None,
            },
            token: None,
            record_matches: true,
            extrapolation: 0,
        })
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

fn wait(session: &Session, what: &str, done: impl Fn(&Status) -> bool) -> Status {
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let status = session.status();
        if done(&status) {
            return status;
        }
        assert!(Instant::now() < deadline, "no se llegó a: {what}; está en {status:?}");
        thread::sleep(Duration::from_millis(10));
    }
}

fn ended(session: &Session) -> End {
    match wait(session, "terminar", |s| matches!(s, Status::Ended(_))) {
        Status::Ended(end) => end,
        _ => unreachable!(),
    }
}

/// Juega pulsando teclas al azar. Devuelve cuántas veces se comparó la partida.
fn play(session: &Session, time: Duration) -> u32 {
    let start = Instant::now();
    let mut seed = 11u32;
    while start.elapsed() < time {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        session.set_input((seed >> 8) as i32 & 31);
        for notice in session.take_notices() {
            assert!(!matches!(notice, Notice::Desynced(_)), "se desincronizó a los {:?}", start.elapsed());
        }
        session.snapshot().unwrap().1.simulate();
        assert_eq!(session.status(), Status::Playing);
        thread::sleep(Duration::from_millis(40));
    }
    session.health().checks
}

#[test]
#[ignore = "necesita Node y npm install"]
fn entra_juega_y_sale_sin_desincronizarse() {
    let host = Host::start(&["--mapa", "propio"]);
    let identity = Identity::generate();
    let session = host.join("salalocal01", None, identity.clone());
    wait(&session, "jugar", |s| *s == Status::Playing);
    // El anfitrión comprobó la firma: conoce la parte pública de la clave.
    let joined = host.wait_for("\"entra\"");
    assert!(joined.contains("prueba ñ 🙂") && joined.contains(identity.public()), "{joined}");

    assert!(play(&session, Duration::from_secs(25)) >= 2);
    assert!(host.wait_for("\"tecla\"").contains("tecla"));
    println!("ping sin red de por medio: {:.1} ms", session.health().ping);
    let (me, snapshot) = session.snapshot().unwrap();
    assert!(snapshot.simulate().player(me).unwrap().disc.is_some());

    // Lo grabado se puede volver a abrir y dura lo que se ha jugado.
    session.stop_recording();
    let recording = session.take_recordings().pop().expect("no grabó la partida");
    assert!((20..30).contains(&recording.seconds()), "{}", recording.seconds());
    let mut replay = replays::Replay::open(&recording.into_file()).unwrap();
    while replay.step(&mut ()) {}
    assert!(replay.room().player(me).is_some());

    session.chat("!eco");
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut heard = Vec::new();
    let echoed = |n: &Notice| matches!(n, Notice::Announcement { text, .. } if text == "eco ñ 🙂");
    let own = |n: &Notice| matches!(n, Notice::Chat { text, team: Team::Red, .. } if text == "!eco");
    while !(heard.iter().any(echoed) && heard.iter().any(own)) {
        assert!(Instant::now() < deadline, "falta el mensaje o su respuesta: {heard:?}");
        heard.extend(session.take_notices());
        thread::sleep(Duration::from_millis(10));
    }

    let left = Instant::now();
    drop(session);
    host.wait_for("\"sale\"");
    assert!(left.elapsed() < Duration::from_secs(3), "tardó {:?} en salir", left.elapsed());
}

#[test]
#[ignore = "necesita Node y npm install"]
fn aguanta_retraso_y_perdida_de_paquetes() {
    let host = Host::start(&["--retraso", "60", "--perdida", "0.05", "--mapa", "3"]);
    let session = host.join("salalocal01", None, Identity::generate());
    wait(&session, "jugar", |s| *s == Status::Playing);
    assert!(play(&session, Duration::from_secs(25)) >= 2);
    let ping = session.health().ping;
    assert!((100.0..250.0).contains(&ping), "{ping}");
}

#[test]
#[ignore = "necesita Node y npm install"]
fn explica_por_que_no_se_puede_entrar() {
    let host = Host::start(&["--clave", "secreta"]);
    let rejected = |room, password| ended(&host.join(room, password, Identity::generate()));
    assert_eq!(rejected("salalocal01", None), End::Rejected(Rejection::WrongPassword));
    assert_eq!(rejected("salalocal01", Some("otra")), End::Rejected(Rejection::WrongPassword));
    assert_eq!(rejected("otrasala123", None), End::Rejected(Rejection::Closed));

    let session = host.join("salalocal01", Some("secreta"), Identity::generate());
    wait(&session, "jugar", |s| *s == Status::Playing);
    session.chat("!fuera");
    let kicked = Failure::Kicked { reason: "prueba".into(), ban: false, by: String::new() };
    assert_eq!(ended(&session), End::Failed(kicked));
}

#[test]
#[ignore = "necesita Node y npm install"]
fn si_los_pc_no_se_ven_lo_intenta_dos_veces_y_lo_dice() {
    let host = Host::start(&["--perdida", "1"]);
    let start = Instant::now();
    let session = host.join("salalocal01", None, Identity::generate());
    assert_eq!(ended(&session), End::Rejected(Rejection::NoRoute));
    // 4 segundos del primer intento y 10 del segundo.
    assert!(start.elapsed() > Duration::from_secs(13), "{:?}", start.elapsed());
}

#[test]
#[ignore = "necesita Node y npm install"]
fn avisa_si_el_anfitrion_desaparece() {
    let mut host = Host::start(&[]);
    let session = host.join("salalocal01", None, Identity::generate());
    wait(&session, "jugar", |s| *s == Status::Playing);
    host.process.kill().unwrap();
    assert_eq!(ended(&session), End::Lost);
}

/// La prueba larga del paso 2: MINUTOS=30 cargo test … -- --ignored media_hora
#[test]
#[ignore = "dura lo que diga MINUTOS"]
fn media_hora() {
    let Some(minutes) = std::env::var("MINUTOS").ok().and_then(|m| m.parse::<u64>().ok()) else {
        return;
    };
    let map = std::env::var("MAPA").unwrap_or_else(|_| "propio".into());
    let host = Host::start(&["--retraso", "40", "--perdida", "0.02", "--mapa", &map]);
    let session = host.join("salalocal01", None, Identity::generate());
    wait(&session, "jugar", |s| *s == Status::Playing);
    let checks = play(&session, Duration::from_secs(minutes * 60));
    println!("mapa {map}: {minutes} minutos, {checks} comprobaciones, ping {:.0} ms", session.health().ping);
    assert!(u64::from(checks) >= minutes * 5);
}
