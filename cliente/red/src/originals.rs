//! Los sonidos y las texturas de HaxBall. No van con el programa: se piden a su web cuando el jugador los quiere, como hace el
//! navegador al abrir el juego.

use std::fmt;

use idiomas::t;
use miniz_oxide::inflate::decompress_to_vec_with_limit;

use crate::rooms::agent;

const SITE: &str = "https://www.haxball.com/";
const MAX_PAGE: u64 = 1 << 20;
const MAX_PACK: u64 = 8 << 20;
const MAX_SOUND: usize = 8 << 20;

/// Cómo se llaman dentro del paquete del juego.
pub const NAMES: [&str; 7] =
    ["kick.wav", "goal.wav", "chat.wav", "highlight.wav", "join.wav", "leave.wav", "crowd.ogg"];

/// El suelo de las canchas y el globo de quien escribe.
pub const PICTURES: [&str; 4] = ["grass.png", "concrete.png", "concrete2.png", "typing.png"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    Unreachable,
    /// La web ha cambiado y ya no están donde estaban.
    Missing,
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(match self {
            Self::Unreachable => t("No se pudieron descargar de haxball.com. Revisa tu conexión"),
            Self::Missing => t("HaxBall ha cambiado de sitio sus sonidos y no se encuentran"),
        })
    }
}

/// Los siete sonidos, en el orden de `NAMES`.
pub fn fetch() -> Result<Vec<Vec<u8>>, Problem> {
    from_pack("sounds", &NAMES)
}

/// Las texturas, en el orden de `PICTURES`.
pub fn fetch_pictures() -> Result<Vec<Vec<u8>>, Problem> {
    from_pack("images", &PICTURES)
}

fn from_pack(folder: &str, names: &[&str]) -> Result<Vec<Vec<u8>>, Problem> {
    let page = get("play", MAX_PAGE)?;
    let pack = pack_of(&String::from_utf8_lossy(&page)).ok_or(Problem::Missing)?;
    let pack = get(&pack, MAX_PACK)?;
    names.iter().map(|name| unpack(&pack, &format!("{folder}/{name}"))).collect::<Option<_>>().ok_or(Problem::Missing)
}

fn get(path: &str, max: u64) -> Result<Vec<u8>, Problem> {
    let mut response = agent().get(format!("{SITE}{path}")).call().map_err(|_| Problem::Unreachable)?;
    response.body_mut().with_config().limit(max).read_to_vec().map_err(|_| Problem::Unreachable)
}

/// Dónde está el paquete del juego, que cambia con cada versión. Al lado de la página que lo abre.
fn pack_of(page: &str) -> Option<String> {
    let mut quoted = page.split(['"', '\'']);
    let game = quoted.find_map(|text| text.strip_suffix("/g/game.html"))?;
    // Siempre dentro de la misma web.
    let plain = |c: char| c.is_ascii_alphanumeric() || matches!(c, '/' | '_' | '-' | '.');
    let safe = game.len() < 200 && game.chars().all(plain) && !game.starts_with('/') && !game.contains("..");
    safe.then(|| format!("{game}/g/res.dat"))
}

fn number(bytes: &[u8], at: usize, len: usize) -> Option<usize> {
    let bytes = bytes.get(at..at.checked_add(len)?)?;
    Some(bytes.iter().rev().fold(0, |all, byte| all << 8 | usize::from(*byte)))
}

/// Saca un archivo de un ZIP. Solo lo que hace falta para este: sin claves ni partes.
fn unpack(zip: &[u8], wanted: &str) -> Option<Vec<u8>> {
    // El índice se busca por el final, donde puede haber un comentario de hasta 64 KB.
    let end = zip.len().checked_sub(22)?;
    let end = (end.saturating_sub(1 << 16)..=end).rev().find(|&at| zip[at..].starts_with(b"PK\x05\x06"))?;
    let (count, mut at) = (number(zip, end + 10, 2)?, number(zip, end + 16, 4)?);
    for _ in 0..count {
        if !zip.get(at..)?.starts_with(b"PK\x01\x02") {
            return None;
        }
        let sizes = [28, 30, 32].map(|offset| number(zip, at + offset, 2));
        let [Some(name), Some(extra), Some(comment)] = sizes else { return None };
        if zip.get(at + 46..at + 46 + name)? != wanted.as_bytes() {
            at += 46 + name + extra + comment;
            continue;
        }
        let (method, packed, from) = (number(zip, at + 10, 2)?, number(zip, at + 20, 4)?, number(zip, at + 42, 4)?);
        let from = from + 30 + number(zip, from + 26, 2)? + number(zip, from + 28, 2)?;
        let content = zip.get(from..from.checked_add(packed)?)?;
        return match method {
            0 => Some(content.to_vec()),
            8 => decompress_to_vec_with_limit(content, MAX_SOUND).ok(),
            _ => None,
        };
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Un ZIP con esos archivos, uno guardado tal cual y el siguiente comprimido, por turnos.
    fn zip(files: &[(&str, &[u8])]) -> Vec<u8> {
        let (mut all, mut index) = (Vec::new(), Vec::new());
        for (i, (name, content)) in files.iter().enumerate() {
            let packed = if i % 2 == 0 { content.to_vec() } else { miniz_oxide::deflate::compress_to_vec(content, 6) };
            let mut about = vec![20, 0, 0, 0, if i % 2 == 0 { 0 } else { 8 }, 0, 0, 0, 0, 0, 0, 0, 0, 0];
            about.extend((packed.len() as u32).to_le_bytes());
            about.extend((content.len() as u32).to_le_bytes());
            about.extend((name.len() as u16).to_le_bytes());
            index.extend(b"PK\x01\x02\x14\x00");
            index.extend(&about);
            index.extend([3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
            index.extend((all.len() as u32).to_le_bytes());
            index.extend(name.as_bytes());
            index.extend([7; 3]);
            all.extend(b"PK\x03\x04");
            all.extend(&about);
            all.extend([2, 0]);
            all.extend(name.as_bytes());
            all.extend([9; 2]);
            all.extend(packed);
        }
        let from = all.len() as u32;
        all.extend(&index);
        all.extend(b"PK\x05\x06\0\0\0\0");
        all.extend([(files.len() as u16).to_le_bytes(); 2].concat());
        all.extend((index.len() as u32).to_le_bytes());
        all.extend(from.to_le_bytes());
        all.extend([0, 0]);
        all
    }

    #[test]
    fn saca_cada_sonido_del_paquete() {
        let long = b"hola ".repeat(500);
        let pack = zip(&[("images/a.png", b"no"), ("sounds/kick.wav", &long), ("sounds/goal.wav", b"gol")]);
        assert_eq!(unpack(&pack, "sounds/kick.wav"), Some(long));
        assert_eq!(unpack(&pack, "sounds/goal.wav").as_deref(), Some(&b"gol"[..]));
        assert_eq!(unpack(&pack, "sounds/otro.wav"), None);
    }

    #[test]
    fn un_paquete_danado_no_cierra_el_programa() {
        let pack = zip(&[("a", b"no"), ("sounds/kick.wav", &[5; 300])]);
        for len in 0..pack.len() {
            assert_eq!(unpack(&pack[..len], "sounds/kick.wav"), None, "{len}");
        }
        for at in 0..pack.len() {
            let mut odd = pack.clone();
            odd[at] ^= 0xff;
            let _ = unpack(&odd, "sounds/kick.wav");
        }
    }

    #[test]
    fn el_paquete_solo_se_busca_en_la_misma_web() {
        let page = |src: &str| format!(r#"<a href="/x"></a><iframe src="{src}" id="g"></iframe>"#);
        let found = pack_of(&page("Ab3/__cache_static__/g/game.html"));
        assert_eq!(found.as_deref(), Some("Ab3/__cache_static__/g/res.dat"));
        for src in ["https://otra.web/g/game.html", "//otra.web/g/game.html", "../x/g/game.html", "a@b/g/game.html", ""]
        {
            assert_eq!(pack_of(&page(src)), None, "{src}");
        }
    }

    #[test]
    #[ignore = "pide los sonidos a HaxBall"]
    fn los_sonidos_de_verdad() {
        for (name, bytes) in NAMES.iter().zip(fetch().unwrap()) {
            println!("{name}: {} bytes, {:?}", bytes.len(), bytes.get(..44.min(bytes.len())));
            assert!(bytes.starts_with(if name.ends_with("wav") { b"RIFF" } else { b"OggS" }));
        }
        assert!(fetch_pictures().unwrap().iter().all(|bytes| bytes.starts_with(b"\x89PNG")));
    }
}
