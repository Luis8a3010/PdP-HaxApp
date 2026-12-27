//! Entra en una sala local cuyo anfitrión es node-haxball. Hacen falta Node y `npm install`:
//!   cargo test --manifest-path cliente/Cargo.toml -p red -- --ignored

mod comun;

use std::{
    thread,
    time::{Duration, Instant},
};

use comun::{Script, ended, play, wait};
use nucleo::stadium::Team;
use red::{
    identity::Identity,
    session::{End, Rejection, Session, Status},
    sync::{Failure, Notice},
};

struct Host {
    script: Script,
    port: u16,
}

impl Host {
    fn start(options: &[&str]) -> Self {
        let script = Script::start("sala.mjs", options);
        let port = script.port();
        Self { script, port }
    }

    fn wait_for(&self, text: &str) -> String {
        self.script.wait_for(text)
    }

    fn join(&self, room: &str, password: Option<&str>, identity: Identity) -> Session {
        comun::join(self.port, room, password, identity)
    }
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
    host.script.kill();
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

/// Una sala con mucha gente y un bot que lo cambia todo: MAPAS=carpeta con .hbs cargo test … -- --ignored
#[test]
#[ignore = "necesita MAPAS, Node y npm install"]
fn una_sala_agitada_no_se_desincroniza() {
    let Ok(maps) = std::env::var("MAPAS") else { return };
    let cuts = std::env::var("CORTES").unwrap_or_else(|_| "0".into());
    let mut options =
        vec!["--retraso", "40", "--perdida", "0.02", "--cortes", &cuts, "--bots", "16", "--agitada", &maps];
    let tricks = std::env::var("TRUCOS");
    if let Ok(tricks) = &tricks {
        options.extend(["--trucos", tricks]);
    }
    let host = Host::start(&options);
    let session = host.join("salalocal01", None, Identity::generate());
    wait(&session, "jugar", |s| *s == Status::Playing);
    let checks = play(&session, Duration::from_secs(std::env::var("SEGUNDOS").map_or(55, |s| s.parse().unwrap())));
    assert!(checks >= 5, "{checks}");
}

/// Entrar con la partida a medias y todo ya cambiado tiene que dar lo mismo que verla desde el principio.
#[test]
#[ignore = "necesita MAPAS, Node y npm install"]
fn se_puede_entrar_en_una_sala_agitada_en_cualquier_momento() {
    let Ok(maps) = std::env::var("MAPAS") else { return };
    let host = Host::start(&["--retraso", "20", "--bots", "14", "--agitada", &maps]);
    let results: Vec<_> = thread::scope(|scope| {
        let visits: Vec<_> = (0..12)
            .map(|i| {
                let port = host.port;
                scope.spawn(move || {
                    thread::sleep(Duration::from_millis(1500 + 2700 * i));
                    let session = comun::join(port, comun::ROOM, None, Identity::generate());
                    wait(&session, "jugar", |s| *s == Status::Playing);
                    let start = Instant::now();
                    while start.elapsed() < Duration::from_secs(16) {
                        if session.take_notices().contains(&Notice::Desynced(true)) {
                            return Err((i, start.elapsed()));
                        }
                        if !matches!(session.status(), Status::Playing) {
                            return Err((i, start.elapsed()));
                        }
                        thread::sleep(Duration::from_millis(50));
                    }
                    Ok(session.health().checks)
                })
            })
            .collect();
        visits.into_iter().map(|visit| visit.join().unwrap()).collect()
    });
    println!("{results:?}");
    assert!(results.iter().all(|result| result.is_ok_and(|checks| checks > 0)), "{results:?}");
}

/// Los mensajes de varios jugadores de verdad llegan cruzados, cosa que los bots del anfitrión no hacen.
#[test]
#[ignore = "necesita Node y npm install"]
fn diez_jugadores_con_mala_conexion_ven_la_misma_partida() {
    let map = std::env::var("MAPA").unwrap_or_else(|_| "propio".into());
    let host = Host::start(&["--mapa", &map, "--retraso", "35", "--perdida", "0.02", "--bots", "2"]);
    let port = host.port;
    thread::scope(|scope| {
        for i in 0..10 {
            scope.spawn(move || {
                thread::sleep(Duration::from_millis(300 * i));
                let session = comun::join(port, comun::ROOM, None, Identity::generate());
                // Con extrapolación, las teclas llegan al anfitrión antes de tiempo y esperan su fotograma.
                session.set_extrapolation(25 * i as i32);
                wait(&session, "jugar", |s| *s == Status::Playing);
                assert!(play(&session, Duration::from_secs(40)) >= 3);
            });
        }
    });
}

/// Lo que enseña el monitor se parece a lo que le pasa a la red.
#[test]
#[ignore = "necesita Node y npm install"]
fn el_monitor_mide_el_retraso_la_perdida_y_los_cortes() {
    let monitor = |options: &[&str]| {
        let host = Host::start(options);
        let session = host.join("salalocal01", None, Identity::generate());
        wait(&session, "jugar", |s| *s == Status::Playing);
        thread::sleep(Duration::from_secs(40));
        session.monitor()
    };
    thread::scope(|scope| {
        let good = scope.spawn(|| monitor(&[]));
        let bad = scope.spawn(|| monitor(&["--retraso", "30", "--perdida", "0.08"]));
        let cut = scope.spawn(|| monitor(&["--retraso", "30", "--cortes", "1200"]));
        let [good, bad, cut] = [good, bad, cut].map(|m| m.join().unwrap());
        for (name, m) in [("bien", &good), ("pérdida", &bad), ("cortes", &cut)] {
            println!(
                "{name}: perdidos {:?}, peor {:?}, cortes {:.0} ms {:?}",
                m.lost(),
                m.worst(),
                m.cut_time(),
                m.cuts
            );
        }
        assert_eq!((good.lost(), good.cuts.len()), (Some(0.0), 0));
        assert!(good.worst().unwrap() < 48.0 && bad.worst().unwrap() >= 48.0);
        // Ida y vuelta: se pierde alrededor del 15 %, y con 40 medidas la suerte cuenta mucho.
        assert!((0.01..0.4).contains(&bad.lost().unwrap()));
        // Un corte de 1,2 segundos cada 5: unos 8 en este rato.
        assert!((6..=11).contains(&cut.cuts.len()) && cut.cut_time() > 6000.0);
    });
}

/// Con un ping que va y viene, las teclas cuentan más cerca de donde se vieron. Con pérdidas sueltas no
/// hace nada: adelantarse por unas pocas empeoraría las demás.
#[test]
#[ignore = "necesita Node y npm install"]
fn la_extrapolacion_automatica_sigue_al_ping_y_no_a_las_perdidas() {
    let measure = |options: &[&str], automatic: bool| {
        let host = Host::start(options);
        let session = host.join("salalocal01", None, Identity::generate());
        wait(&session, "jugar", |s| *s == Status::Playing);
        session.set_automatic(automatic);
        let (start, mut seed) = (Instant::now(), 11u32);
        let (mut missed, mut most, mut times) = (0.0, 0f64, 0.0);
        while start.elapsed() < Duration::from_secs(34) {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            session.set_input((seed >> 8) as i32 & 15);
            thread::sleep(Duration::from_millis(230));
            let health = session.health();
            (missed, most, times) = (missed + health.missed, most.max(health.automatic), times + 1.0);
        }
        (missed / times, most)
    };
    let changing: &[&str] = &["--retraso", "30", "--saltos", "70"];
    let steady: &[&str] = &["--retraso", "20"];
    thread::scope(|scope| {
        let run = |options, on| [(); 3].map(|()| scope.spawn(move || measure(options, on)));
        let [off, on, calm] = [run(changing, false), run(changing, true), run(steady, true)]
            .map(|runs| runs.map(|run| run.join().unwrap()));
        println!("(fallo, adelanto) en ms. Sin: {off:.0?}. Con: {on:.0?}. Red estable: {calm:.0?}");
        let mean = |runs: [(f64, f64); 3]| runs.iter().map(|run| run.0).sum::<f64>() / 3.0;
        assert!(mean(on) < mean(off));
        assert!(on.iter().all(|run| run.1 > 15.0) && off.iter().all(|run| run.1 == 0.0));
        assert!(calm.iter().all(|run| run.1 < 10.0));
    });
}
