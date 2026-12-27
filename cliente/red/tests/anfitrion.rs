//! Crea salas en un servidor de conexión local y mete en ellas a jugadores de node-haxball:
//!   cargo test --manifest-path cliente/Cargo.toml -p red --test anfitrion -- --ignored

mod comun;

use std::{
    sync::Arc,
    thread,
    time::{Duration, Instant},
};

use comun::{ROOM, Script, ended, join, play, servers, wait};
use nucleo::{
    event::Action,
    hbs,
    room::Room,
    stadium::{Stadium, Team},
};
use red::{
    hosting::Notice as RoomNotice,
    identity::Identity,
    rooms::Place,
    session::{End, Open, Rejection, Session, Status},
    sync::{Failure, Notice, Profile},
};

struct World {
    server: Script,
    port: u16,
    room: Session,
}

fn open(port: u16, password: Option<&str>, max_players: u8, token: Option<&str>) -> Session {
    Session::host(Open {
        notice: RoomNotice {
            name: "Sala de Luih ñ".into(),
            password: password.map(Into::into),
            max_players,
            listed: true,
            flag: "ec".into(),
            place: Place { lat: -2.5, lon: -79.0 },
        },
        profile: Profile { name: "Luih".into(), flag: "ec".into(), avatar: None },
        servers: servers(port),
        token: token.map(Into::into),
        record_matches: true,
        extrapolation: 0,
    })
}

impl World {
    fn new(options: &[&str], password: Option<&str>, max_players: u8) -> Self {
        let server = Script::start("servidor.mjs", options);
        let port = server.port();
        let room = open(port, password, max_players, None);
        wait(&room, "abrir la sala", |s| *s == Status::Playing);
        assert_eq!(room.hosted().unwrap().room.unwrap().as_str(), ROOM);
        Self { server, port, room }
    }

    fn players(&self, options: &[&str]) -> Script {
        Script::start("jugadores.mjs", &[&[self.port.to_string().as_str()], options].concat())
    }

    fn state(&self) -> Room {
        self.room.snapshot().unwrap().1.simulate()
    }

    fn until(&self, what: &str, done: impl Fn(&Room) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(40);
        while !done(&self.state()) {
            assert!(Instant::now() < deadline, "no se llegó a: {what}");
            thread::sleep(Duration::from_millis(20));
        }
    }

    /// Reparte a todos en dos equipos y empieza.
    fn start(&self, stadium: Arc<Stadium>) {
        self.room.command(&Action::SetStadium(stadium));
        for (i, player) in self.state().players.iter().enumerate() {
            let team = if i % 2 == 0 { Team::Red } else { Team::Blue };
            self.room.command(&Action::SetTeam { player: player.id, team });
        }
        self.room.command(&Action::StartGame);
    }
}

fn custom() -> Arc<Stadium> {
    let text = include_str!("../../pruebas/mapas.txt").lines().next().unwrap();
    Arc::new(hbs::parse(text).unwrap())
}

/// Cuatro contra cuatro: el dueño, otro como nuestro cliente y seis de node-haxball.
#[test]
#[ignore = "necesita Node y npm install"]
fn ocho_jugadores_con_un_mapa_propio_y_mala_conexion() {
    let world = World::new(&["--retraso", "50", "--perdida", "0.03"], None, 12);
    let _players = world.players(&["--cuantos", "6"]);
    let ours = join(world.port, ROOM, None, Identity::generate());
    wait(&ours, "entrar", |s| *s == Status::Playing);
    world.until("que entren los ocho", |room| room.players.len() == 8);
    world.start(custom());
    thread::sleep(Duration::from_millis(500));
    thread::scope(|scope| {
        let other = scope.spawn(|| play(&ours, Duration::from_secs(32)));
        assert!(play(&world.room, Duration::from_secs(32)) >= 3);
        assert!(other.join().unwrap() >= 3);
    });
    let room = world.state();
    assert_eq!(room.players.len(), 8);
    assert!(room.players.iter().all(|p| !p.desynced && p.disc.is_some()));
    assert!(
        room.players[1..].iter().all(|p| p.ping > 60),
        "{:?}",
        room.players.iter().map(|p| p.ping).collect::<Vec<_>>()
    );
}

#[test]
#[ignore = "necesita Node y npm install"]
fn avisa_de_quien_se_desincroniza() {
    let world = World::new(&[], None, 12);
    let _players = world.players(&["--cuantos", "2", "--trampa"]);
    world.until("que entren", |room| room.players.len() == 3);
    world.start(Arc::clone(&Stadium::builtins()[0]));
    world.until("que se note", |room| room.players.iter().any(|p| p.desynced));
    assert_eq!(world.state().players.iter().filter(|p| p.desynced).count(), 1);
}

#[test]
#[ignore = "necesita Node y npm install"]
fn contrasena_plazas_expulsiones_y_vetos() {
    let world = World::new(&[], Some("clave"), 3);
    let refused = |password: Option<&str>| ended(&join(world.port, ROOM, password, Identity::generate()));
    assert_eq!(refused(None), End::Rejected(Rejection::WrongPassword));
    assert_eq!(refused(Some("otra")), End::Rejected(Rejection::WrongPassword));

    let players = world.players(&["--cuantos", "1", "--clave", "clave"]);
    world.until("que entre", |room| room.players.len() == 2);
    // El chat y los avisos llegan en los dos sentidos.
    world.room.chat("!eco");
    let announcement = Action::Announcement { text: "bienvenido ñ".into(), color: 0x00ff00, style: 1, sound: 1 };
    world.room.command(&announcement);
    players.wait_for("bienvenido ñ");
    let deadline = Instant::now() + Duration::from_secs(5);
    let answered = |n: &Notice| matches!(n, Notice::Chat { text, .. } if text == "eco de nodo 1 ñ");
    while !world.room.take_notices().iter().any(answered) {
        assert!(Instant::now() < deadline, "no contestó");
        thread::sleep(Duration::from_millis(10));
    }
    world.room.command(&Action::SetStadium(custom()));
    players.wait_for("Pruebas ñ 🙂 full");

    let ours = join(world.port, ROOM, Some("clave"), Identity::generate());
    wait(&ours, "entrar", |s| *s == Status::Playing);
    assert_eq!(refused(Some("clave")), End::Rejected(Rejection::Full));

    let id = |name: &str| {
        let named = |p: &&nucleo::room::Player| p.name.as_ref().is_some_and(|n| n.to_string() == name);
        world.state().players.iter().find(named).map(|p| p.id).unwrap()
    };
    world.room.command(&Action::Kick { player: id("nodo 1 ñ"), reason: Some("prueba".into()), ban: false });
    players.wait_for("prueba");
    world.room.command(&Action::Kick { player: id("prueba ñ 🙂"), reason: None, ban: true });
    let kicked = Failure::Kicked { reason: String::new(), ban: true, by: "Luih".into() };
    assert_eq!(ended(&ours), End::Failed(kicked));
    // En este PC todos vienen de la misma dirección: el veto alcanza a cualquiera.
    assert_eq!(refused(Some("clave")), End::Rejected(Rejection::Banned));
    world.room.clear_bans();
    world.room.set_password(None);
    let back = join(world.port, ROOM, None, Identity::generate());
    wait(&back, "volver", |s| *s == Status::Playing);

    // Al cerrar la sala, el que estaba dentro se entera enseguida.
    let closed = Instant::now();
    drop(world.room);
    assert_eq!(ended(&back), End::Lost);
    assert!(closed.elapsed() < Duration::from_secs(1), "{:?}", closed.elapsed());
    world.server.wait_for("se fue");
}

#[test]
#[ignore = "necesita Node y npm install"]
fn si_se_cae_el_servidor_la_partida_sigue_y_la_sala_vuelve() {
    let mut world = World::new(&[], None, 12);
    let first = world.server.wait_for("lista");
    let guest = join(world.port, ROOM, None, Identity::generate());
    wait(&guest, "entrar", |s| *s == Status::Playing);
    world.server.write("corta\n");
    world.server.wait_for("se fue");
    let deadline = Instant::now() + Duration::from_secs(10);
    while world.room.hosted().unwrap().problem.is_none() {
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(5));
    }
    // Al volver se anuncia de nuevo, ahora con un jugador más.
    let again = world.server.wait_for("lista");
    assert_ne!(again, first);
    play(&guest, Duration::from_secs(1));
    assert_eq!(world.room.hosted().unwrap().problem, None);
    let late = join(world.port, ROOM, None, Identity::generate());
    wait(&late, "entrar después", |s| *s == Status::Playing);
}

#[test]
#[ignore = "necesita Node y npm install"]
fn sin_permiso_no_se_abre_y_puede_pedir_captcha_a_los_demas() {
    let server = Script::start("servidor.mjs", &["--permiso"]);
    let port = server.port();
    assert_eq!(ended(&open(port, None, 12, None)), End::Rejected(Rejection::Captcha));
    let room = open(port, None, 12, Some("thr1.permiso_local-1.x"));
    wait(&room, "abrir la sala", |s| *s == Status::Playing);
    room.set_captcha(true);
    server.wait_for("\"pideCaptcha\":true");
    let refused = ended(&join(port, ROOM, None, Identity::generate()));
    assert_eq!(refused, End::Rejected(Rejection::Captcha));
}
