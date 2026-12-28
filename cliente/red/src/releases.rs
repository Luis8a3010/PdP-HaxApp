//! Las versiones nuevas del programa, publicadas en GitHub: cuál es la última, qué trae, y su descarga comprobada.

use std::{fmt, io::Read, time::Duration};

use idiomas::{Language, t};
use miniz_oxide::inflate::decompress_to_vec_with_limit;
use serde_json::Value;
use sha2::{Digest, Sha256};
use ureq::Agent;

use crate::rooms::tls;

const REPOSITORY: &str = "Luis8a3010/PdP-HaxApp";
const MAX_PAGE: u64 = 1 << 20;
/// El ZIP ocupa unos 9 MB, y el programa unos 21.
const MAX_FILE: u64 = 64 << 20;
const MAX_LINES: usize = 12;
const MAX_LETTERS: usize = 400;

/// Un número como 1.2.0. Nada más: también forma parte de una dirección.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version([u16; 3]);

impl Version {
    pub fn parse(text: &str) -> Option<Self> {
        let mut parts = text.split('.').map(|part| {
            let plain = !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
            plain.then(|| part.parse().ok()).flatten()
        });
        let version = Self([parts.next()??, parts.next()??, parts.next()??]);
        parts.next().is_none().then_some(version)
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let [major, minor, patch] = self.0;
        write!(f, "{major}.{minor}.{patch}")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    Unreachable,
    /// Lo que contestó GitHub no es una versión como las de este programa.
    Invalid,
    /// Lo descargado no es lo que se publicó.
    Damaged,
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(match self {
            Self::Unreachable => t("No se pudo hablar con GitHub. Revisa tu conexión"),
            Self::Invalid => t("GitHub contestó algo que esta versión no entiende"),
            Self::Damaged => t("La descarga llegó mal y se ha tirado. Inténtalo otra vez"),
        })
    }
}

/// De dónde salen las versiones.
#[derive(Clone)]
pub struct Source {
    latest: String,
    files: String,
    secure: bool,
}

impl Default for Source {
    fn default() -> Self {
        Self {
            latest: format!("https://api.github.com/repos/{REPOSITORY}/releases/latest"),
            files: format!("https://github.com/{REPOSITORY}/releases/download"),
            secure: true,
        }
    }
}

/// Una versión publicada.
#[derive(Debug, Clone, PartialEq)]
pub struct Release {
    pub version: Version,
    notes: String,
    /// La suma SHA-256 que GitHub calculó al recibir el archivo.
    sum: String,
}

impl Source {
    /// Un servidor de este PC, para las pruebas.
    pub fn local(origin: &str) -> Self {
        Self { latest: format!("{origin}/latest"), files: format!("{origin}/download"), secure: false }
    }

    fn get(&self, address: &str, wait: Duration) -> Result<ureq::Body, Problem> {
        // Tampoco se sigue una redirección que no vaya cifrada.
        let agent: Agent =
            Agent::config_builder().tls_config(tls()).https_only(self.secure).timeout_global(Some(wait)).build().into();
        let response = agent.get(address).header("User-Agent", "PdP-HaxApp").call();
        response.map(|response| response.into_body()).map_err(|_| Problem::Unreachable)
    }

    /// La última versión publicada. Los borradores no salen.
    pub fn latest(&self) -> Result<Release, Problem> {
        let mut body = self.get(&self.latest, Duration::from_secs(15))?;
        let page = body.with_config().limit(MAX_PAGE).read_to_vec().map_err(|_| Problem::Unreachable)?;
        read(&page).ok_or(Problem::Invalid)
    }

    /// El ZIP de esa versión, ya comprobado. `progress` recibe lo que va descargado, de 0 a 1.
    pub fn download(&self, release: &Release, mut progress: impl FnMut(f32)) -> Result<Vec<u8>, Problem> {
        let address = format!("{}/v{}/{}", self.files, release.version, file(release.version));
        let body = self.get(&address, Duration::from_secs(600))?;
        let whole = body.content_length().filter(|&len| len <= MAX_FILE);
        let mut reader = body.into_reader().take(MAX_FILE);
        let mut zip = Vec::new();
        let mut part = vec![0; 64 << 10];
        loop {
            let len = reader.read(&mut part).map_err(|_| Problem::Unreachable)?;
            if len == 0 {
                break;
            }
            zip.extend_from_slice(&part[..len]);
            progress(whole.map_or(0.0, |whole| (zip.len() as f32 / whole.max(1) as f32).min(1.0)));
        }
        let sum = data_encoding::HEXLOWER.encode(&Sha256::digest(&zip));
        if sum == release.sum { Ok(zip) } else { Err(Problem::Damaged) }
    }
}

fn file(version: Version) -> String {
    format!("PdP-HaxApp-{version}-portable.zip")
}

fn read(page: &[u8]) -> Option<Release> {
    let page: Value = serde_json::from_slice(page).ok()?;
    let version = Version::parse(page["tag_name"].as_str()?.strip_prefix('v')?)?;
    let name = file(version);
    let zip = page["assets"].as_array()?.iter().find(|asset| asset["name"] == *name)?;
    let sum = zip["digest"].as_str()?.strip_prefix("sha256:")?;
    let plain = sum.len() == 64 && sum.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
    plain.then(|| Release { version, notes: page["body"].as_str().unwrap_or_default().into(), sum: sum.into() })
}

impl Release {
    /// Lo que trae, punto por punto, en ese idioma. En las notas cada idioma empieza con su nombre en negrita.
    pub fn improvements(&self, language: Language) -> Vec<String> {
        let start = |line: &str| {
            let names = [
                (Language::Spanish, "**Español"),
                (Language::English, "**English"),
                (Language::Portuguese, "**Português"),
            ];
            names.iter().find(|(_, name)| line.starts_with(name)).map(|(language, _)| *language)
        };
        let mut section = None;
        let mut all = Vec::new();
        for line in self.notes.lines().map(str::trim) {
            section = start(line).or(section);
            if let Some(point) = line.strip_prefix("- ").or(line.strip_prefix("* ")) {
                all.push((section, plain(point)));
            }
        }
        // Unas notas escritas de otra manera se enseñan enteras.
        let known = all.iter().any(|(section, _)| *section == Some(language));
        let own = all.into_iter().filter(|(section, _)| !known || *section == Some(language));
        own.map(|(_, point)| point).filter(|point| !point.is_empty()).take(MAX_LINES).collect()
    }
}

/// Sin las marcas de Markdown: de un enlace queda el texto.
fn plain(line: &str) -> String {
    let mut text = String::new();
    let mut rest = line;
    while let Some((before, after)) = rest.split_once('[') {
        text.push_str(before);
        match after.split_once("](").and_then(|(name, link)| Some((name, link.split_once(')')?.1))) {
            Some((name, after)) => {
                text.push_str(name);
                rest = after;
            }
            None => {
                text.push('[');
                rest = after;
            }
        }
    }
    text.push_str(rest);
    let clean = text.replace("**", "").replace('`', "");
    clean.chars().filter(|c| !c.is_control()).take(MAX_LETTERS).collect::<String>().trim().to_owned()
}

/// Un archivo de dentro del ZIP, por su nombre y sin importar en qué carpeta esté.
pub fn unpack(zip: &[u8], name: &str) -> Option<Vec<u8>> {
    let number = |at: usize, len: usize| {
        let bytes = zip.get(at..at.checked_add(len)?)?;
        Some(bytes.iter().rev().fold(0, |number, &byte| number << 8 | usize::from(byte)))
    };
    let slice = |at: usize, len: usize| zip.get(at..at.checked_add(len)?);
    // El índice va al final, detrás de los archivos.
    let last = zip.len().checked_sub(22)?;
    let end = (last.saturating_sub(1 << 16)..=last).rev().find(|&at| zip[at..].starts_with(b"PK\x05\x06"))?;
    let (count, mut at) = (number(end + 10, 2)?, number(end + 16, 4)?);
    for _ in 0..count {
        if slice(at, 4)? != b"PK\x01\x02" {
            return None;
        }
        let [name_len, extra, comment] = [number(at + 28, 2)?, number(at + 30, 2)?, number(at + 32, 2)?];
        let path = std::str::from_utf8(slice(at + 46, name_len)?).unwrap_or_default();
        if path.rsplit(['/', '\\']).next() != Some(name) {
            at += 46 + name_len + extra + comment;
            continue;
        }
        let (method, packed, size) = (number(at + 10, 2)?, number(at + 20, 4)?, number(at + 24, 4)?);
        let start = number(at + 42, 4)?;
        if slice(start, 4)? != b"PK\x03\x04" || size as u64 > MAX_FILE {
            return None;
        }
        let data = slice(start + 30 + number(start + 26, 2)? + number(start + 28, 2)?, packed)?;
        let content = match method {
            0 => data.to_vec(),
            8 => decompress_to_vec_with_limit(data, size).ok()?,
            _ => return None,
        };
        return (content.len() == size).then_some(content);
    }
    None
}

#[cfg(test)]
mod tests {
    use std::{
        io::Write,
        net::{TcpListener, TcpStream},
        thread,
    };

    use miniz_oxide::deflate::compress_to_vec;

    use super::*;

    const NOTES: &str = "**Español.** Descarga `setup.exe`.\r\n\r\n- **Actualizador:** avisa solo, como dice el [README](../../x.md).\r\n- Dos.\r\n\r\n**English.** Get it.\r\n\r\n- **Updater:** tells you.\r\n\r\n**Português (Brasil).** Baixe.\r\n\r\n- Três.\r\n\r\nPdP HaxApp no es oficial.";

    fn zip(files: &[(&str, &[u8])]) -> Vec<u8> {
        let (mut zip, mut index) = (Vec::new(), Vec::new());
        let two = |n: usize| (n as u16).to_le_bytes();
        let four = |n: usize| (n as u32).to_le_bytes();
        for (name, content) in files {
            let (start, packed) = (zip.len(), compress_to_vec(content, 6));
            zip.extend(b"PK\x03\x04\x14\0\0\0\x08\0\0\0\0\0\0\0\0\0");
            for part in [four(packed.len()), four(content.len())] {
                zip.extend(part);
            }
            zip.extend(two(name.len()));
            zip.extend(two(0));
            zip.extend(name.as_bytes());
            zip.extend(&packed);
            index.extend(b"PK\x01\x02\x14\0\x14\0\0\0\x08\0\0\0\0\0\0\0\0\0");
            for part in [four(packed.len()), four(content.len())] {
                index.extend(part);
            }
            index.extend(two(name.len()));
            index.extend([0; 12]);
            index.extend(four(start));
            index.extend(name.as_bytes());
        }
        let (at, len) = (zip.len(), index.len());
        zip.extend(index);
        zip.extend(b"PK\x05\x06\0\0\0\0");
        zip.extend(two(files.len()));
        zip.extend(two(files.len()));
        zip.extend(four(len));
        zip.extend(four(at));
        zip.extend(two(0));
        zip
    }

    fn page(version: &str, zip: &[u8]) -> Vec<u8> {
        let sum = data_encoding::HEXLOWER.encode(&Sha256::digest(zip));
        let asset = serde_json::json!({ "name": format!("PdP-HaxApp-{version}-portable.zip"), "digest": format!("sha256:{sum}") });
        serde_json::json!({ "tag_name": format!("v{version}"), "body": NOTES, "assets": [{ "name": "x.mp4" }, asset] })
            .to_string()
            .into_bytes()
    }

    /// Contesta a cada petición lo de su dirección.
    fn serve(answers: Vec<(&'static str, Vec<u8>)>) -> Source {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let origin = format!("http://{}", listener.local_addr().unwrap());
        thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream: TcpStream = stream.unwrap();
                let mut request = Vec::new();
                while !request.ends_with(b"\r\n\r\n") {
                    let mut byte = [0];
                    stream.read_exact(&mut byte).unwrap();
                    request.push(byte[0]);
                }
                let request = String::from_utf8(request).unwrap();
                let answer = answers.iter().find(|(path, _)| request.starts_with(&format!("GET {path} ")));
                let (status, body) = answer.map_or(("404 No", &[][..]), |(_, body)| ("200 OK", body));
                let head = format!("HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
                stream.write_all(head.as_bytes()).unwrap();
                stream.write_all(body).unwrap();
            }
        });
        Source::local(&origin)
    }

    #[test]
    fn una_version_es_tres_numeros_y_se_comparan_como_numeros() {
        let version = |text| Version::parse(text);
        assert!(version("1.10.0") > version("1.9.9") && version("2.0.0") > version("1.10.0"));
        assert_eq!(version("1.2.0").unwrap().to_string(), "1.2.0");
        for wrong in
            ["", "1", "1.2", "1.2.3.4", "1.2.x", "v1.2.3", "1.2.+3", "1.2.3-beta", "1..3", "1.2.99999", "../1.2"]
        {
            assert_eq!(version(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn las_novedades_salen_en_el_idioma_elegido_y_sin_marcas() {
        let release = read(&page("1.2.0", b"")).unwrap();
        assert_eq!(release.improvements(Language::Spanish), ["Actualizador: avisa solo, como dice el README.", "Dos."]);
        assert_eq!(release.improvements(Language::English), ["Updater: tells you."]);
        assert_eq!(release.improvements(Language::Portuguese), ["Três."]);
        let other = Release { notes: "- Uno [a\n* Dos\u{7}".into(), ..release.clone() };
        assert_eq!(other.improvements(Language::English), ["Uno [a", "Dos"]);
        let long = Release { notes: "- ñ\n".repeat(500) + &"x".repeat(9000), ..release };
        assert_eq!(long.improvements(Language::Spanish).len(), MAX_LINES);
    }

    #[test]
    fn descarga_la_ultima_version_y_saca_el_programa() {
        let file = zip(&[("PdP HaxApp\\README.txt", b"hola"), ("PdP HaxApp\\PdP HaxApp.exe", &[7; 100_000])]);
        let source =
            serve(vec![("/latest", page("1.2.0", &file)), ("/download/v1.2.0/PdP-HaxApp-1.2.0-portable.zip", file)]);
        let release = source.latest().unwrap();
        let mut seen = 0.0;
        let downloaded = source.download(&release, |part| seen = part).unwrap();
        assert_eq!(seen, 1.0);
        assert_eq!(unpack(&downloaded, "PdP HaxApp.exe").unwrap(), [7; 100_000]);
        assert_eq!(unpack(&downloaded, "README.txt").unwrap(), b"hola");
        assert_eq!(unpack(&downloaded, "otro.exe"), None);
    }

    #[test]
    fn una_descarga_cambiada_no_vale() {
        let file = zip(&[("a.exe", b"bueno")]);
        let source = serve(vec![
            ("/latest", page("1.2.0", &file)),
            ("/download/v1.2.0/PdP-HaxApp-1.2.0-portable.zip", zip(&[("a.exe", b"malo!")])),
        ]);
        let release = source.latest().unwrap();
        assert_eq!(source.download(&release, |_| ()), Err(Problem::Damaged));
    }

    #[test]
    fn lo_que_no_es_una_version_no_se_acepta() {
        for page in [&b""[..], b"{}", b"[]", br#"{"tag_name":"v1.2.0","assets":[]}"#] {
            assert_eq!(read(page), None);
        }
        let page = |from: &str, to: &str| String::from_utf8(page("1.2.0", b"")).unwrap().replace(from, to);
        for (from, to) in
            [("sha256:", "md5:"), ("sha256:", "sha256:zz"), ("v1.2.0", "v../../1.2.0"), ("portable", "otra")]
        {
            assert_eq!(read(page(from, to).as_bytes()), None, "{to}");
        }
        assert_eq!(serve(vec![]).latest(), Err(Problem::Unreachable));
    }

    #[test]
    fn un_zip_roto_no_rompe_nada() {
        let whole = zip(&[("a/b.exe", b"contenido repetido repetido repetido"), ("c.txt", b"x")]);
        for len in 0..whole.len() {
            assert_eq!(unpack(&whole[..len], "b.exe"), None);
        }
        for at in 0..whole.len() {
            for value in [0, 0x7f, 0xff] {
                let mut broken = whole.clone();
                broken[at] = value;
                let _ = unpack(&broken, "b.exe");
            }
        }
    }

    #[test]
    #[ignore = "pide la última versión a GitHub y la descarga"]
    fn la_ultima_de_verdad() {
        let source = Source::default();
        let release = source.latest().unwrap();
        println!("{} {:#?}", release.version, release.improvements(Language::Spanish));
        let zip = source.download(&release, |_| ()).unwrap();
        assert!(unpack(&zip, "PdP HaxApp.exe").unwrap().starts_with(b"MZ"));
    }
}
