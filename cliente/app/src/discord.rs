//! Lo que se está haciendo, en el perfil de Discord del jugador.
//!
//! El programa de Discord escucha en un canal del propio PC. Todo va por otro hilo: si Discord no
//! está, tarda o se cierra, la partida no lo nota. De una sala que no es pública no se dice ni el
//! nombre ni el enlace, y nunca quién más está dentro.

use std::{
    fs::{File, OpenOptions},
    io::{self, Read, Write},
    sync::mpsc::{self, Receiver, RecvTimeoutError, Sender},
    thread,
    time::Duration,
};

use idiomas::{t, tr};
use nucleo::stadium::Team;
use red::session::RoomId;
use serde_json::{Value, json};

use crate::lobby::address;

/// El número de la aplicación en https://discord.com/developers/applications. No es un secreto.
/// De ahí salen el nombre que se lee y los dibujos de `app/discord`.
const APP: &str = "1586959790045798502";

const HELLO: u32 = 0;
const FRAME: u32 = 1;
const CLOSE: u32 = 2;
const PING: u32 = 3;
const PONG: u32 = 4;
const MAX_REPLY: u32 = 1 << 20;
/// Discord solo atiende unos pocos cambios seguidos.
const SPACING: Duration = Duration::from_secs(4);
/// Cada cuánto se busca Discord si no está, y cada cuánto se comprueba que sigue.
const RETRY: Duration = Duration::from_secs(20);
const REPEAT: Duration = Duration::from_secs(90);
/// Segundos que puede bailar el reloj de la partida sin contarlo de nuevo.
const DRIFT: i64 = 3;

#[derive(Debug, Clone, PartialEq)]
pub enum Doing {
    Menu,
    Analysis,
    Room(Box<Visit>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Visit {
    /// El nombre y el enlace, solo si la sala es pública y no pide contraseña.
    pub public: Option<(String, RoomId)>,
    pub map: String,
    pub team: Team,
    pub people: usize,
    pub places: Option<u8>,
    pub game: Option<Score>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Score {
    pub red: i32,
    pub blue: i32,
    /// Cuándo habría empezado sin parones, en segundos desde 1970. En pausa no corre.
    pub since: Option<i64>,
}

/// Discord no admite textos de una letra ni de más de 128.
fn text(text: &str) -> String {
    let clean: String = text.chars().filter(|c| !c.is_control()).take(120).collect();
    let clean = clean.trim();
    if clean.chars().count() < 2 { format!("{clean}\u{2800}\u{2800}") } else { clean.into() }
}

fn activity(doing: &Doing) -> Value {
    let visit = match doing {
        Doing::Menu => return json!({ "details": t("En el menú"), "assets": { "large_image": "logo" } }),
        Doing::Analysis => {
            return json!({ "details": t("Repasando sus partidas"), "assets": { "large_image": "logo" } });
        }
        Doing::Room(visit) => visit,
    };
    let (image, side) = match visit.team {
        Team::Red => ("rojo", t("En el equipo rojo")),
        Team::Blue => ("azul", t("En el equipo azul")),
        Team::Spectators => ("espectador", t("De espectador")),
    };
    let state = match &visit.game {
        None => t("Esperando a que empiece").into(),
        Some(Score { red, blue, since: Some(_) }) => tr!("Rojo {} - {} Azul", red, blue),
        Some(Score { red, blue, since: None }) => tr!("En pausa, {} - {}", red, blue),
    };
    let mut activity = json!({
        "details": visit.public.as_ref().map_or(t("En una sala privada").into(), |(name, _)| text(name)),
        "state": state,
        "assets": {
            "large_image": "logo", "large_text": text(&visit.map),
            "small_image": image, "small_text": side,
        },
    });
    if let Some(places) = visit.places {
        let places = visit.people.max(places.into());
        activity["party"] = json!({ "id": format!("pdp-{}", std::process::id()), "size": [visit.people, places] });
    }
    if let Some(since) = visit.game.as_ref().and_then(|game| game.since) {
        activity["timestamps"] = json!({ "start": since });
    }
    if let Some((_, room)) = &visit.public {
        activity["buttons"] = json!([{ "label": t("Entrar a la sala"), "url": address(room) }]);
    }
    activity
}

/// Si el reloj de la partida solo ha bailado un poco, es lo mismo que ya se contó.
fn same(old: &Doing, new: &Doing) -> bool {
    let since = |doing: &Doing| match doing {
        Doing::Room(visit) => visit.game.as_ref().and_then(|game| game.since),
        _ => None,
    };
    let (Some(before), Some(now)) = (since(old), since(new)) else { return old == new };
    let mut new = new.clone();
    if let Doing::Room(visit) = &mut new
        && let Some(game) = &mut visit.game
        && (now - before).abs() <= DRIFT
    {
        game.since = Some(before);
    }
    *old == new
}

#[derive(Default)]
pub struct Presence {
    told: Option<Doing>,
    orders: Option<Sender<Option<Value>>>,
}

impl Presence {
    /// Cuenta lo que se hace ahora. Con `None`, se borra del perfil.
    pub fn tell(&mut self, doing: Option<Doing>) {
        let known = match (&self.told, &doing) {
            (Some(old), Some(new)) => same(old, new),
            (old, new) => old.is_none() && new.is_none(),
        };
        if known || APP.is_empty() {
            return;
        }
        let orders = self.orders.get_or_insert_with(|| {
            let (sender, receiver) = mpsc::channel();
            thread::spawn(move || work(&receiver));
            sender
        });
        // Si el hilo ha muerto, solo falta el adorno.
        let _ = orders.send(doing.as_ref().map(activity));
        self.told = doing;
    }
}

fn work(orders: &Receiver<Option<Value>>) {
    let (mut wanted, mut pipe) = (None, None);
    loop {
        let wait = if pipe.is_some() || wanted.is_none() { REPEAT } else { RETRY };
        match orders.recv_timeout(wait) {
            // Solo interesa lo último.
            Ok(order) => wanted = orders.try_iter().last().unwrap_or(order),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        if pipe.is_none() && wanted.is_some() {
            pipe = connect().ok();
        }
        if let Some(open) = &mut pipe
            && (set(open, wanted.as_ref()).is_err() || wanted.is_none())
        {
            // Al cerrar el canal, Discord lo borra del perfil.
            pipe = None;
        }
        thread::sleep(SPACING);
    }
}

/// Discord puede estar en cualquiera de los diez, según cuántos haya abiertos.
fn connect() -> io::Result<File> {
    let open = |n| OpenOptions::new().read(true).write(true).open(format!(r"\\.\pipe\discord-ipc-{n}"));
    let mut pipe = (0..10).find_map(|n| open(n).ok()).ok_or(io::ErrorKind::NotFound)?;
    hello(&mut pipe, APP)?;
    Ok(pipe)
}

fn hello(pipe: &mut (impl Read + Write), app: &str) -> io::Result<Value> {
    send(pipe, HELLO, &json!({ "v": 1, "client_id": app }))?;
    reply(pipe)
}

fn set(pipe: &mut (impl Read + Write), activity: Option<&Value>) -> io::Result<Value> {
    let args = json!({ "pid": std::process::id(), "activity": activity });
    send(pipe, FRAME, &json!({ "cmd": "SET_ACTIVITY", "args": args, "nonce": red::random().to_string() }))?;
    reply(pipe)
}

fn send(pipe: &mut impl Write, kind: u32, body: &Value) -> io::Result<()> {
    let body = body.to_string();
    let mut message = [kind.to_le_bytes(), (body.len() as u32).to_le_bytes()].concat();
    message.extend(body.bytes());
    pipe.write_all(&message)
}

fn reply(pipe: &mut (impl Read + Write)) -> io::Result<Value> {
    loop {
        let mut head = [0; 8];
        pipe.read_exact(&mut head)?;
        let [kind, length] = [0, 4].map(|at| u32::from_le_bytes(std::array::from_fn(|i| head[at + i])));
        if length > MAX_REPLY {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let mut body = vec![0; length as usize];
        pipe.read_exact(&mut body)?;
        let body: Value = serde_json::from_slice(&body)?;
        match kind {
            FRAME => return Ok(body),
            PING => send(pipe, PONG, &body)?,
            CLOSE => return Err(io::Error::other(body["message"].to_string())),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn visit() -> Visit {
        Visit {
            public: Some(("Futsal x4\n".into(), RoomId::parse("abc123DEF_-").unwrap())),
            map: "F".into(),
            team: Team::Blue,
            people: 9,
            places: Some(8),
            game: Some(Score { red: 2, blue: 1, since: Some(1000) }),
        }
    }

    fn room(change: impl FnOnce(&mut Visit)) -> Doing {
        let mut visit = visit();
        change(&mut visit);
        Doing::Room(Box::new(visit))
    }

    #[test]
    fn cuenta_la_sala_el_marcador_y_el_equipo() {
        let shown = activity(&room(|_| {}));
        assert_eq!(shown["details"], "Futsal x4");
        assert_eq!(shown["state"], "Rojo 2 - 1 Azul");
        assert_eq!(shown["assets"]["small_image"], "azul");
        assert_eq!(shown["timestamps"]["start"], 1000);
        // Un mapa de una letra, o más gente que plazas, harían que Discord lo rechazara todo.
        assert!(shown["assets"]["large_text"].as_str().unwrap().chars().count() >= 2);
        assert_eq!(shown["party"]["size"], json!([9, 9]));
        assert_eq!(shown["buttons"][0]["url"], "https://www.haxball.com/play?c=abc123DEF_-");
        let paused = activity(&room(|v| v.game = Some(Score { red: 0, blue: 0, since: None })));
        assert!(paused.get("timestamps").is_none());
    }

    #[test]
    fn de_una_sala_privada_no_se_dice_cual_es() {
        let shown = activity(&room(|v| v.public = None));
        assert_eq!(shown["details"], "En una sala privada");
        assert!(shown.get("buttons").is_none() && !shown.to_string().contains("abc123"));
    }

    #[test]
    fn el_reloj_no_se_cuenta_a_cada_rato() {
        let at = |since| room(|v| v.game.as_mut().unwrap().since = Some(since));
        assert!(same(&at(1000), &at(1002)));
        assert!(!same(&at(1000), &at(1030)));
        assert!(!same(&at(1000), &room(|v| v.game.as_mut().unwrap().red = 3)));
        assert!(!same(&Doing::Menu, &at(1000)) && same(&Doing::Menu, &Doing::Menu));
    }

    /// Un Discord de mentira: lo que responde y lo que se le ha escrito.
    struct Fake(io::Cursor<Vec<u8>>, Vec<u8>);

    impl Read for Fake {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            self.0.read(buffer)
        }
    }

    impl Write for Fake {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.1.write(bytes)
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    fn fake(replies: &[(u32, Value)]) -> Fake {
        let mut bytes = Vec::new();
        replies.iter().for_each(|(kind, body)| send(&mut bytes, *kind, body).unwrap());
        Fake(io::Cursor::new(bytes), Vec::new())
    }

    #[test]
    fn habla_como_espera_discord() {
        let mut pipe = fake(&[(PING, json!({ "a": 1 })), (FRAME, json!({ "evt": "READY" }))]);
        assert_eq!(hello(&mut pipe, "12").unwrap()["evt"], "READY");
        let body = br#"{"client_id":"12","v":1}"#;
        assert_eq!(pipe.1[..8], [0, 0, 0, 0, body.len() as u8, 0, 0, 0]);
        assert_eq!(pipe.1[8..8 + body.len()], body[..]);
        // Y contesta al que pregunta si sigue ahí.
        assert_eq!(pipe.1[8 + body.len()], PONG as u8);
    }

    #[test]
    fn si_discord_se_cierra_o_responde_mal_no_pasa_nada() {
        assert!(set(&mut fake(&[]), None).is_err());
        assert!(set(&mut fake(&[(CLOSE, json!({ "message": "adiós" }))]), None).is_err());
        let mut huge = fake(&[]);
        huge.0 = io::Cursor::new([FRAME.to_le_bytes(), u32::MAX.to_le_bytes()].concat());
        assert!(set(&mut huge, None).is_err());
    }

    #[test]
    #[ignore = "necesita Discord abierto"]
    fn el_discord_de_verdad_responde() {
        let mut pipe = OpenOptions::new().read(true).write(true).open(r"\\.\pipe\discord-ipc-0").unwrap();
        // Con un número que no existe, lo dice y cuelga.
        assert!(hello(&mut pipe, "1").is_err());
        let mut pipe = connect().unwrap();
        // Se ve de verdad en el perfil: sin nombre de sala ni enlace.
        for doing in [Doing::Menu, room(|v| v.public = None)] {
            let answer = set(&mut pipe, Some(&activity(&doing))).unwrap();
            println!("{answer}");
            assert_ne!(answer["evt"], "ERROR");
        }
        assert_ne!(set(&mut pipe, None).unwrap()["evt"], "ERROR");
    }
}
