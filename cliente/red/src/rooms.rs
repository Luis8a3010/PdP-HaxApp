//! La lista de salas públicas y la posición aproximada del jugador, según HaxBall.

use idiomas::t;
use std::{fmt, time::Duration};

use nucleo::bytes::{Malformed, Reader};
use serde_json::Value;
use ureq::{
    Agent,
    tls::{RootCerts, TlsConfig, TlsProvider},
};

use crate::session::RoomId;

/// Versión del protocolo con la que se puede entrar en una sala.
pub const VERSION: u16 = 9;
pub(crate) const SERVER: &str = "https://www.haxball.com/rs/api/";
const MAX_BYTES: u64 = 8 << 20;
const MAX_ROOMS: usize = 20_000;
const TIMEOUT: Duration = Duration::from_secs(15);

/// Una sala tal como se anuncia. Todo lo escribe su anfitrión: puede ser mentira.
#[derive(Debug, Clone, PartialEq)]
pub struct Listed {
    pub id: RoomId,
    pub version: u16,
    pub name: String,
    pub flag: String,
    pub place: Place,
    pub password: bool,
    pub players: u8,
    pub max_players: u8,
}

/// Punto del mapa, en grados.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Place {
    pub lat: f32,
    pub lon: f32,
}

impl Place {
    /// Kilómetros en línea recta sobre la Tierra.
    pub fn distance(self, other: Self) -> f64 {
        let rad = |degrees: f32| f64::from(degrees).to_radians();
        let (a, b) = (rad(self.lat), rad(other.lat));
        let half = |angle: f64| (angle / 2.0).sin().powi(2);
        let h = half(b - a) + a.cos() * b.cos() * half(rad(other.lon) - rad(self.lon));
        let distance = 2.0 * 6371.0 * h.clamp(0.0, 1.0).sqrt().asin();
        if distance.is_finite() { distance } else { f64::INFINITY }
    }
}

/// Dónde cree HaxBall que está el jugador. Es lo que la web manda como bandera.
#[derive(Debug, Clone, PartialEq)]
pub struct Location {
    pub place: Place,
    pub flag: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    Unreachable,
    Invalid,
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(match self {
            Self::Unreachable => t("No se pudo pedir la lista de salas. Revisa tu conexión"),
            Self::Invalid => t("HaxBall mandó una lista de salas que esta versión no entiende"),
        })
    }
}

pub fn list() -> Result<Vec<Listed>, Problem> {
    read_list(&get("list")?).map_err(|_| Problem::Invalid)
}

pub fn location() -> Result<Location, Problem> {
    read_location(&get("geo")?).ok_or(Problem::Invalid)
}

/// Los certificados los comprueba Windows, como en el resto de la conexión.
pub(crate) fn tls() -> TlsConfig {
    TlsConfig::builder().provider(TlsProvider::NativeTls).root_certs(RootCerts::PlatformVerifier).build()
}

pub(crate) fn agent() -> Agent {
    Agent::config_builder().tls_config(tls()).timeout_global(Some(TIMEOUT)).build().into()
}

fn get(what: &str) -> Result<Vec<u8>, Problem> {
    let mut response = agent().get(format!("{SERVER}{what}")).call().map_err(|_| Problem::Unreachable)?;
    response.body_mut().with_config().limit(MAX_BYTES).read_to_vec().map_err(|_| Problem::Unreachable)
}

fn read_list(bytes: &[u8]) -> Result<Vec<Listed>, Malformed> {
    let mut r = Reader::new(bytes);
    r.u8()?;
    let mut rooms = Vec::new();
    while !r.is_empty() && rooms.len() < MAX_ROOMS {
        let len = r.u16()?.into();
        let id = r.bytes(len)?;
        let len = r.u16()?.into();
        let data = r.bytes(len)?;
        // Una sala que no se entiende no esconde a las demás.
        if let Some(id) = std::str::from_utf8(id).ok().and_then(RoomId::parse)
            && let Ok(room) = read_room(id, data)
        {
            rooms.push(room);
        }
    }
    Ok(rooms)
}

pub(crate) fn read_room(id: RoomId, data: &[u8]) -> Result<Listed, Malformed> {
    let mut r = Reader::new(data);
    // Esta parte viaja con los bytes al revés que el resto del protocolo.
    let version = r.u16()?.swap_bytes();
    let mut text = |max| {
        let len = r.u8()?.into();
        Ok(clean(&String::from_utf8_lossy(r.bytes(len)?), max))
    };
    let (name, flag) = (text(40)?, text(3)?.to_lowercase());
    let mut degrees = || Ok(f32::from_bits(r.u32()?.swap_bytes()));
    let place = Place { lat: degrees()?, lon: degrees()? };
    Ok(Listed { id, version, name, flag, place, password: r.bool()?, max_players: r.u8()?, players: r.u8()? })
}

/// Un nombre en una sola línea, sin caracteres de control ni de los que cambian el sentido del texto.
fn clean(text: &str, max: usize) -> String {
    let hidden = |c: char| c.is_control() || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}');
    text.chars().map(|c| if hidden(c) { ' ' } else { c }).take(max).collect::<String>().trim().into()
}

fn read_location(bytes: &[u8]) -> Option<Location> {
    let value: Value = serde_json::from_slice(bytes).ok()?;
    let data = &value["data"];
    let degrees = |name: &str| data[name].as_f64().map(|n| n as f32);
    Some(Location {
        place: Place { lat: degrees("lat")?, lon: degrees("lon")? },
        flag: clean(data["code"].as_str()?, 3).to_lowercase(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: &str, name: &[u8]) -> Vec<u8> {
        let mut data = vec![9, 0, name.len() as u8];
        data.extend(name);
        data.extend([2, b'E', b'C']);
        data.extend(f32::to_le_bytes(-2.5));
        data.extend(f32::to_le_bytes(-79.0));
        data.extend([1, 12, 7]);
        let mut bytes = (id.len() as u16).to_be_bytes().to_vec();
        bytes.extend(id.as_bytes());
        bytes.extend((data.len() as u16).to_be_bytes());
        bytes.extend(data);
        bytes
    }

    #[test]
    fn lee_la_lista() {
        let mut bytes = vec![0];
        bytes.extend(entry("abcDEF_-123", "Real Soccer ñ 🙂\n\u{202e}x".as_bytes()));
        bytes.extend(entry("mala sala", b"no"));
        bytes.extend(entry("otrasala123", b"\xff\xfe"));
        let rooms = read_list(&bytes).unwrap();
        assert_eq!(rooms.len(), 2);
        let expected = Listed {
            id: RoomId::parse("abcDEF_-123").unwrap(),
            version: 9,
            name: "Real Soccer ñ 🙂  x".into(),
            flag: "ec".into(),
            place: Place { lat: -2.5, lon: -79.0 },
            password: true,
            players: 7,
            max_players: 12,
        };
        assert_eq!(rooms[0], expected);
    }

    #[test]
    fn una_lista_danada_no_cierra_el_programa() {
        let mut good = vec![0];
        good.extend(entry("abcDEF_-123", b"sala"));
        assert_eq!(read_list(&[]), Err(Malformed));
        assert_eq!(read_list(&[0]), Ok(vec![]));
        for len in 2..good.len() {
            assert_eq!(read_list(&good[..len]), Err(Malformed), "{len}");
        }
        // Un nombre que dice ser más largo de lo que es solo pierde esa sala.
        let mut lying = good.clone();
        lying[18] = 200;
        assert_eq!(read_list(&lying), Ok(vec![]));
    }

    #[test]
    fn distancias() {
        let (quito, bogota) = (Place { lat: -0.18, lon: -78.47 }, Place { lat: 4.71, lon: -74.07 });
        assert!((quito.distance(bogota) - 730.0).abs() < 15.0, "{}", quito.distance(bogota));
        assert_eq!(quito.distance(quito), 0.0);
        assert_eq!(quito.distance(Place { lat: f32::NAN, lon: 0.0 }), f64::INFINITY);
    }

    #[test]
    fn lee_la_posicion() {
        let location = read_location(br#"{"data":{"code":"EC","lat":-2.5,"lon":-79}}"#).unwrap();
        assert_eq!(location, Location { place: Place { lat: -2.5, lon: -79.0 }, flag: "ec".into() });
        assert_eq!(read_location(b"{}"), None);
    }

    #[test]
    #[ignore = "pide la lista pública a HaxBall"]
    fn la_lista_de_verdad() {
        let (rooms, location) = (list().unwrap(), location().unwrap());
        let nearest = rooms.iter().map(|r| r.place.distance(location.place)).fold(f64::INFINITY, f64::min);
        let version = rooms.iter().filter(|r| r.version == VERSION).count();
        println!("{} salas, {version} de esta versión, la más cercana a {nearest:.0} km", rooms.len());
        assert!(rooms.len() > 50 && version > 50);
    }
}
