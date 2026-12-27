//! Programas de Node y esperas que usan las pruebas de red.
#![allow(dead_code)]

use std::{
    io::{BufRead, BufReader, Write},
    path::Path,
    process::{Child, Command, Stdio},
    sync::mpsc::{self, Receiver},
    thread,
    time::{Duration, Instant},
};

use red::{
    identity::Identity,
    session::{End, Join, RoomId, Servers, Session, Status},
    sync::{Notice, Profile},
};

pub const ROOM: &str = "salalocal01";

/// Un guion de `arbitro/`. Se para al soltarlo.
pub struct Script {
    process: Child,
    lines: Receiver<String>,
}

impl Script {
    pub fn start(name: &str, options: &[&str]) -> Self {
        let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../arbitro").join(name);
        let mut process = Command::new("node")
            .arg(script)
            .args(options)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("falta Node");
        let output = BufReader::new(process.stdout.take().unwrap());
        let (sender, lines) = mpsc::channel();
        thread::spawn(move || output.lines().map_while(Result::ok).try_for_each(|line| sender.send(line)));
        Self { process, lines }
    }

    /// Espera una línea que contenga `text`.
    pub fn wait_for(&self, text: &str) -> String {
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            let line = self.lines.recv_timeout(left).unwrap_or_else(|_| panic!("no dijo {text}"));
            if line.contains(text) {
                return line;
            }
        }
    }

    /// El puerto que anuncia al empezar.
    pub fn port(&self) -> u16 {
        let ready = self.wait_for("\"puerto\":");
        ready.split(|c: char| !c.is_ascii_digit()).find(|n| !n.is_empty()).unwrap().parse().unwrap()
    }

    pub fn kill(&mut self) {
        self.process.kill().unwrap();
    }

    pub fn write(&mut self, text: &str) {
        self.process.stdin.as_mut().unwrap().write_all(text.as_bytes()).unwrap();
    }
}

impl Drop for Script {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

pub fn servers(port: u16) -> Servers {
    Servers {
        signaling: format!("ws://127.0.0.1:{port}/"),
        api: format!("http://127.0.0.1:{port}/api/"),
        origin: "http://127.0.0.1".into(),
        stun: None,
        retry: Duration::from_millis(300),
    }
}

pub fn join(port: u16, room: &str, password: Option<&str>, identity: Identity) -> Session {
    Session::join(Join {
        room: RoomId::parse(room).unwrap(),
        password: password.map(Into::into),
        profile: Profile { name: "prueba ñ 🙂".into(), flag: "co".into(), avatar: Some("🙂".into()) },
        identity,
        servers: servers(port),
        token: None,
        record_matches: true,
        extrapolation: 0,
    })
}

pub fn wait(session: &Session, what: &str, done: impl Fn(&Status) -> bool) -> Status {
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

pub fn ended(session: &Session) -> End {
    match wait(session, "terminar", |s| matches!(s, Status::Ended(_))) {
        Status::Ended(end) => end,
        _ => unreachable!(),
    }
}

/// Juega pulsando teclas al azar. Devuelve cuántas veces se comparó la partida.
pub fn play(session: &Session, time: Duration) -> u32 {
    let start = Instant::now();
    let mut seed = 11u32;
    let (mut last, mut moved, mut stalls) = (0, Instant::now(), Vec::new());
    while start.elapsed() < time {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        session.set_input((seed >> 8) as i32 & 31);
        for notice in session.take_notices() {
            assert!(!matches!(notice, Notice::Desynced(_)), "se desincronizó a los {:?}", start.elapsed());
        }
        let snapshot = session.snapshot().unwrap().1;
        if snapshot.frame() != last {
            stalls.extend(Some(moved.elapsed().as_millis()).filter(|&ms| ms > 250));
            (last, moved) = (snapshot.frame(), Instant::now());
        }
        snapshot.simulate();
        assert_eq!(session.status(), Status::Playing);
        thread::sleep(Duration::from_millis(40));
    }
    println!("atascos en ms: {stalls:?}");
    assert!(moved.elapsed() < Duration::from_secs(3), "la partida se quedó parada");
    session.health().checks
}
