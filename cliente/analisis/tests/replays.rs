//! Replays enteros: los inventados de `pruebas`, y los mismos estropeados a propósito.

use std::{fs, ops::ControlFlow, path::PathBuf};

use analisis::{
    evolution::Entry,
    extract::{Error, Match, Pace, extract},
    report::{differences, evolution_report, report},
    stats::Stats,
    summary::Summary,
};
use nucleo::{
    bytes::Writer,
    event::{Action, Event},
    room::{Room, input},
    stadium::Team,
};
use serde_json::{Value, json};

fn folder() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../pruebas")
}

/// Nombre y contenido.
fn scenes() -> Vec<(String, Vec<u8>)> {
    let mut files: Vec<_> = fs::read_dir(folder()).unwrap().map(|f| f.unwrap().path()).collect();
    files.retain(|f| f.extension().is_some_and(|e| e == "hbr2"));
    files.sort();
    files.iter().map(|f| (f.file_stem().unwrap().to_string_lossy().into_owned(), fs::read(f).unwrap())).collect()
}

fn figures(name: &str) -> Value {
    serde_json::from_str(&fs::read_to_string(folder().join(format!("cifras/{name}.json"))).unwrap()).unwrap()
}

#[test]
fn da_las_mismas_cifras_que_el_analizador_en_typescript() {
    let scenes = scenes();
    assert_eq!(scenes.len(), 13);
    let mut summaries = Vec::new();
    for (name, file) in &scenes {
        let own = report(file);
        assert_eq!(differences(&own, &figures(name)), [""; 0], "{name}");
        summaries.push(Summary::from_json(&own["summary"]).unwrap());
    }
    let entries = (0..).zip(&scenes).zip(&summaries);
    let entries: Vec<_> = entries.map(|((date, (id, _)), summary)| Entry { id, date, summary }).collect();
    assert_eq!(differences(&evolution_report(&entries), &figures("evolucion")), [""; 0]);
}

#[test]
fn la_comparacion_encuentra_cada_diferencia() {
    let own = json!({ "a": [1, 2.0, "x"], "b": 0.1 });
    assert_eq!(differences(&own, &json!({ "a": [1.0, 2, "x"], "b": 0.10000000000000002 })), [""; 0]);
    let other = json!({ "a": [1, 3, "y"], "b": 0.1001 });
    assert_eq!(differences(&own, &other), ["/a/1: 2.0 y no 3", "/a/2: \"x\" y no \"y\"", "/b: 0.1 y no 0.1001"]);
    assert_eq!(differences(&own, &json!({ "a": [1, 2, "x"] })).len(), 1);
}

#[test]
fn las_partidas_no_comparten_fotogramas_y_cada_uno_tiene_sus_datos() {
    for (name, file) in scenes() {
        let matches = matches(&file);
        for game in &matches {
            assert!(game.end > game.start, "{name}");
            assert_eq!(game.frames.len(), (game.end - game.start + 1) as usize, "{name}");
            for track in &game.tracks {
                assert!(track.first >= game.start && track.first + track.spots.len() as u32 <= game.end + 1, "{name}");
            }
        }
        assert!(matches.windows(2).all(|pair| pair[0].end < pair[1].start), "{name}");
    }
}

#[test]
fn informa_del_progreso_y_se_puede_cancelar() {
    let (_, file) = &scenes()[0];
    let mut seen = Vec::new();
    extract(file, |ratio| {
        seen.push(ratio);
        ControlFlow::Continue(())
    })
    .unwrap();
    assert!(seen.is_sorted() && seen.last() == Some(&1.0) && seen.len() <= 100);
    let cancel = |ratio| if ratio >= 0.5 { ControlFlow::Break(()) } else { ControlFlow::Continue(()) };
    assert_eq!(extract(file, cancel).unwrap_err(), Error::Cancelled);
}

#[test]
fn un_archivo_que_no_es_un_replay_explica_por_que() {
    assert_eq!(report(b"hola"), json!({ "error": "No es un replay válido" }));
    let (_, mut file) = scenes().remove(0);
    // Más de seis horas, aunque el archivo sea pequeño.
    file[8..12].copy_from_slice(&(7u32 * 60 * 60 * 60).to_be_bytes());
    assert_eq!(report(&file), json!({ "error": "El replay es demasiado largo" }));
}

/// Un replay hecho a mano: la sala al empezar y los mensajes, cada uno en su fotograma.
fn record(room: &Room, frames: u32, events: &[(u32, i32, Action)]) -> Vec<u8> {
    let mut content = Writer::default();
    content.u16(0);
    room.write(&mut content);
    let mut last = 0;
    for (frame, by, action) in events {
        content.varint((frame - last) as i32);
        content.u16(*by as u16);
        action.write(&mut content);
        last = *frame;
    }
    let mut file = b"HBR2\0\0\0\x03".to_vec();
    file.extend(frames.to_be_bytes());
    file.extend(miniz_oxide::deflate::compress_to_vec(&content.into_bytes(), 6));
    file
}

/// Una sala sin límites, con esos equipos y la partida recién empezada.
fn playing(teams: &[Team]) -> Room {
    let mut room = Room::new("prueba".into());
    let mut send = |action| room.apply(Event { by: 0, action }, &mut ());
    send(Action::TimeLimit(0));
    for (id, &team) in (1..).zip(teams) {
        send(Action::Join { id, name: Some("ana".into()), flag: None, avatar: None });
        send(Action::SetTeam { player: id, team });
    }
    send(Action::StartGame);
    room
}

fn matches(file: &[u8]) -> Vec<Match> {
    extract(file, |_| ControlFlow::Continue(())).unwrap()
}

/// Ana corre hacia la derecha y empuja el balón hasta la portería azul.
const RUN: (u32, i32, Action) = (0, 1, Action::Input(input::RIGHT));

#[test]
fn un_gol_cuenta_aunque_la_sala_pare_la_partida_en_ese_instante() {
    let room = playing(&[Team::Red]);
    let whole = matches(&record(&room, 900, &[RUN]));
    let goal = whole[0].goals[0];
    assert_eq!((goal.team, goal.red, goal.blue), (Team::Red, 1, 0));
    let stopped = matches(&record(&room, 900, &[RUN, (goal.frame, 0, Action::StopGame)]));
    assert_eq!((&stopped[0].goals, stopped[0].red, stopped[0].end), (&vec![goal], 1, goal.frame));
    // La vio desde el saque hasta que la sala la paró. A la otra le falta el final.
    assert_eq!((stopped[0].partial, whole[0].partial), (false, true));
}

#[test]
fn dos_partidas_seguidas_no_comparten_el_fotograma_ni_pierden_su_ultimo_toque() {
    let room = playing(&[Team::Red]);
    let touch = matches(&record(&room, 900, &[RUN]))[0].touches[0];
    let events = [RUN, (touch.frame, 0, Action::StopGame), (touch.frame, 0, Action::StartGame)];
    let both = matches(&record(&room, 900, &events));
    assert_eq!((both.len(), both[0].end, both[1].start), (2, touch.frame - 1, touch.frame));
    assert_eq!(Stats::of(&both[0]).unwrap().players[0].touches, 1);
    assert_eq!(both[0].frames.len() as u32, touch.frame);
}

#[test]
fn en_pausa_no_pasa_el_tiempo_de_juego() {
    let room = playing(&[Team::Red]);
    let paused = |on| Action::Pause(on);
    let game = &matches(&record(&room, 900, &[RUN, (100, 0, paused(true)), (400, 0, paused(false))]))[0];
    // Al reanudar, la cuenta atrás de dos segundos tampoco cuenta.
    assert_eq!(game.frames.iter().filter(|f| f.pace == Pace::Paused).count(), 300 + 119);
    assert_eq!(game.active_frames(), 901 - 419);
    assert!(game.tracks[0].at(450).is_some());
}

#[test]
fn un_archivo_pequeno_no_agota_la_memoria() {
    let room = playing(&[Team::Red, Team::Blue].repeat(125));
    let file = record(&room, 5 * 60 * 60 * 60, &[(0, 0, Action::Pause(true))]);
    assert!(file.len() < 10_000);
    assert_eq!(report(&file), json!({ "error": "El replay es demasiado largo" }));
}

/// Un archivo dañado puede dar error o cifras absurdas, pero nunca un cierre.
#[test]
fn un_replay_danado_no_cierra_el_programa() {
    let mut seed = 11u32;
    let mut random = move |limit: usize| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 8) as usize % limit
    };
    let rounds = std::env::var("VUELTAS").ok().and_then(|n| n.parse().ok()).unwrap_or(40);
    let mut analyzed = 0;
    for (_, bytes) in scenes() {
        let content = miniz_oxide::inflate::decompress_to_vec(&bytes[12..]).unwrap();
        for _ in 0..rounds {
            let mut damaged = content.clone();
            for _ in 0..=random(4) {
                // La mitad de los daños van al principio, donde están el mapa y los jugadores.
                let at = if random(2) == 0 { random(damaged.len().min(600)) } else { random(damaged.len()) };
                damaged[at] = random(256) as u8;
            }
            let mut file = bytes[..12].to_vec();
            file.extend(miniz_oxide::deflate::compress_to_vec(&damaged, 1));
            let report = report(&file);
            if let Some(matches) = report["matches"].as_array() {
                analyzed += usize::from(matches.iter().any(|game| !game["stats"].is_null()));
                let summary = &report["summary"];
                assert_eq!(&Summary::from_json(summary).unwrap().to_json(), summary);
            }
        }
    }
    assert!(analyzed > 100, "solo se analizaron {analyzed}: la prueba no ejercita las cuentas");
}
