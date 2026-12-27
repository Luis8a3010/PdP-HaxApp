//! El servidor de HaxBall solo presenta a los dos PC: se le entrega nuestra oferta WebRTC, la
//! pasa al anfitrión y devuelve su respuesta. La partida ya no pasa por él.

use std::{
    io,
    net::{TcpStream, ToSocketAddrs},
    time::Duration,
};

use nucleo::bytes::{Malformed, Reader, Text, Writer};
use serde_json::{Value, json};
use tungstenite::{
    Error, Message, WebSocket, client::ClientRequestBuilder, http::Uri, protocol::WebSocketConfig,
    stream::MaybeTlsStream,
};

use crate::{
    rooms,
    session::{Rejection, RoomId, Servers},
};

const TIMEOUT: Duration = Duration::from_secs(10);
/// Cada cuánto se mira si hay que dejar de esperar.
const POLL: Duration = Duration::from_millis(100);
const MAX_MESSAGE: usize = 1 << 20;
const MAX_CANDIDATES: usize = 40;

pub struct Offer {
    pub sdp: String,
    /// Candidatos ICE, en texto.
    pub candidates: Vec<String>,
    pub password: Option<String>,
    /// Pide al anfitrión que espere antes de responder; ayuda con algunos routers.
    pub reverse: bool,
}

#[derive(Debug, PartialEq)]
pub enum Reply {
    Answer { sdp: String, candidates: Vec<String> },
    Candidate(String),
}

/// Lo que manda el servidor a quien tiene una sala.
#[derive(Debug, PartialEq)]
pub enum FromServer {
    /// Alguien quiere entrar. Sin oferta si no hay quien la entienda.
    Offer {
        client: u32,
        conn: Vec<u8>,
        offer: Option<IncomingOffer>,
    },
    Candidate {
        client: u32,
        candidate: String,
    },
    /// El enlace de la sala.
    Link(RoomId),
    /// Permiso para volver a anunciarla si se corta la conexión.
    Token(String),
}

#[derive(Debug, PartialEq)]
pub struct IncomingOffer {
    pub sdp: String,
    pub candidates: Vec<String>,
    pub password: Option<String>,
    pub reverse: bool,
    pub version: Option<u16>,
}

pub enum ToServer {
    Answer { client: u32, sdp: String, candidates: Vec<String> },
    Reject { client: u32, code: u16 },
    Listing(Vec<u8>),
    Captcha(bool),
    Alive,
}

type Socket = WebSocket<MaybeTlsStream<TcpStream>>;

fn open(address: &str, servers: &Servers) -> Result<Socket, Rejection> {
    let uri: Uri = address.parse().map_err(|_| Rejection::Unreachable)?;
    let host = uri.host().ok_or(Rejection::Unreachable)?;
    let port = uri.port_u16().unwrap_or(if uri.scheme_str() == Some("wss") { 443 } else { 80 });
    let stream = (host, port)
        .to_socket_addrs()
        .map_err(|_| Rejection::Unreachable)?
        .find_map(|address| TcpStream::connect_timeout(&address, TIMEOUT).ok())
        .ok_or(Rejection::Unreachable)?;
    let prepared = stream
        .set_read_timeout(Some(TIMEOUT))
        .and_then(|()| stream.set_write_timeout(Some(TIMEOUT)))
        .and_then(|()| stream.set_nodelay(true));
    prepared.map_err(|_| Rejection::Unreachable)?;
    let request = ClientRequestBuilder::new(uri).with_header("Origin", servers.origin.clone());
    let config = WebSocketConfig::default().max_message_size(Some(MAX_MESSAGE)).max_frame_size(Some(MAX_MESSAGE));
    let (socket, _) =
        tungstenite::client_tls_with_config(request, stream, Some(config), None).map_err(|_| Rejection::Unreachable)?;
    let tcp = match socket.get_ref() {
        MaybeTlsStream::Plain(tcp) => tcp,
        MaybeTlsStream::NativeTls(tls) => tls.get_ref(),
        _ => return Err(Rejection::Unreachable),
    };
    tcp.set_read_timeout(Some(POLL)).map_err(|_| Rejection::Unreachable)?;
    Ok(socket)
}

/// Espera un momento por el siguiente mensaje. `None` si todavía no hay.
fn read(socket: &mut Socket) -> Result<Option<Vec<u8>>, Rejection> {
    match socket.read() {
        Ok(Message::Binary(bytes)) => Ok(Some(bytes.to_vec())),
        Ok(Message::Close(frame)) => Err(Rejection::from_code(frame.map_or(0, |f| f.code.into()))),
        Ok(_) => Ok(None),
        Err(Error::Io(e)) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut) => Ok(None),
        Err(_) => Err(Rejection::Unreachable),
    }
}

fn close(mut socket: Socket) {
    let _ = socket.close(None);
    let _ = socket.flush();
}

/// La conexión de quien quiere entrar en una sala.
pub struct Signaling {
    socket: Socket,
}

impl Signaling {
    pub fn connect(servers: &Servers, room: &RoomId, token: Option<&str>, offer: &Offer) -> Result<Self, Rejection> {
        let mut socket = open(&address(servers, room, token), servers)?;
        socket.send(Message::binary(encode_offer(offer))).map_err(|_| Rejection::Unreachable)?;
        // No habrá más candidatos.
        socket.send(Message::binary(vec![0])).map_err(|_| Rejection::Unreachable)?;
        Ok(Self { socket })
    }

    pub fn poll(&mut self) -> Result<Option<Reply>, Rejection> {
        match read(&mut self.socket)? {
            Some(bytes) => decode_reply(&bytes).map_err(|_| Rejection::Unreachable),
            None => Ok(None),
        }
    }

    pub fn close(self) {
        close(self.socket);
    }
}

/// La conexión de quien tiene una sala abierta.
pub struct HostSignaling {
    socket: Socket,
}

impl HostSignaling {
    /// Pide permiso para abrir la sala y se conecta. `Captcha` si antes hay que resolver uno.
    pub fn open(servers: &Servers, token: &str) -> Result<Self, Rejection> {
        let mut response = rooms::agent()
            .post(format!("{}host", servers.api))
            .send_form([("token", token), ("rcr", "")])
            .map_err(|_| Rejection::Unreachable)?;
        let body = response.body_mut().with_config().limit(MAX_MESSAGE as u64).read_to_vec();
        let address = read_permission(&body.map_err(|_| Rejection::Unreachable)?, servers)?;
        Ok(Self { socket: open(&address, servers)? })
    }

    pub fn poll(&mut self) -> Result<Option<FromServer>, Rejection> {
        // Un mensaje que no se entiende no debe tumbar la sala.
        Ok(read(&mut self.socket)?.and_then(|bytes| decode_from_server(&bytes).ok().flatten()))
    }

    pub fn send(&mut self, message: &ToServer) -> Result<(), Rejection> {
        for bytes in encode_to_server(message) {
            self.socket.send(Message::binary(bytes)).map_err(|_| Rejection::Unreachable)?;
        }
        Ok(())
    }

    pub fn close(self) {
        close(self.socket);
    }
}

/// Saca de la respuesta de HaxBall la dirección a la que hay que conectarse.
fn read_permission(body: &[u8], servers: &Servers) -> Result<String, Rejection> {
    let value: Value = serde_json::from_slice(body).map_err(|_| Rejection::Unreachable)?;
    let data = &value["data"];
    match data["action"].as_str() {
        Some("recaptcha") => Err(Rejection::Captcha),
        Some("connect") => {
            let (url, token) = data["url"].as_str().zip(data["token"].as_str()).ok_or(Rejection::Unreachable)?;
            // La sala se anuncia siempre por una conexión cifrada, salvo en las pruebas.
            if !url.starts_with("wss://") && !url.starts_with(&servers.signaling) {
                return Err(Rejection::Unreachable);
            }
            Ok(format!("{url}?token={token}"))
        }
        _ => Err(Rejection::Unreachable),
    }
}

fn decode_from_server(message: &[u8]) -> Result<Option<FromServer>, Malformed> {
    let mut r = Reader::new(message);
    Ok(match r.u8()? {
        1 => {
            let client = r.u32()?;
            let len = r.u8()?.into();
            let conn = r.bytes(len)?.to_vec();
            Some(FromServer::Offer { client, conn, offer: decode_offer(r.rest()).ok() })
        }
        4 => {
            let client = r.u32()?;
            let content = inflate(r.rest())?;
            let candidate = json(&mut Reader::new(&content))?["candidate"].as_str().map(str::to_owned);
            candidate.map(|candidate| FromServer::Candidate { client, candidate })
        }
        5 => {
            let len = r.u8()?.into();
            std::str::from_utf8(r.bytes(len)?).ok().and_then(RoomId::parse).map(FromServer::Link)
        }
        6 => std::str::from_utf8(r.rest()).ok().map(|token| FromServer::Token(token.into())),
        _ => None,
    })
}

fn inflate(bytes: &[u8]) -> Result<Vec<u8>, Malformed> {
    const MAX_OFFER: usize = 51_200;
    miniz_oxide::inflate::decompress_to_vec_with_limit(bytes, MAX_OFFER).map_err(|_| Malformed)
}

fn json(r: &mut Reader) -> Result<Value, Malformed> {
    serde_json::from_str(&r.text()?.to_string()).map_err(|_| Malformed)
}

fn decode_offer(compressed: &[u8]) -> Result<IncomingOffer, Malformed> {
    let content = inflate(compressed)?;
    let mut r = Reader::new(&content);
    let (reverse, sdp) = (r.bool()?, r.text()?.to_string());
    let list = json(&mut r)?;
    let candidates = list.as_array().ok_or(Malformed)?.iter().take(MAX_CANDIDATES);
    let candidates = candidates.filter_map(|c| c["candidate"].as_str().map(str::to_owned)).collect();
    let version = r.u16().ok();
    let password = r.optional_text().ok().flatten().map(|p| p.to_string());
    Ok(IncomingOffer { sdp, candidates, password, reverse, version })
}

fn encode_to_server(message: &ToServer) -> Vec<Vec<u8>> {
    let to = |kind: u8, client: &u32| [&[kind], client.to_be_bytes().as_slice()].concat();
    match message {
        ToServer::Answer { client, sdp, candidates } => {
            let mut w = Writer::default();
            w.text(&sdp.as_str().into());
            let candidates: Vec<_> = candidates.iter().map(|c| candidate_json(c)).collect();
            w.text(&Value::from(candidates).to_string().as_str().into());
            let mut answer = to(1, client);
            answer.extend(miniz_oxide::deflate::compress_to_vec(&w.into_bytes(), 6));
            // Con la respuesta van todas las direcciones: por nuestra parte no hay más que hablar.
            vec![answer, to(0, client)]
        }
        ToServer::Reject { client, code } => vec![[to(0, client), code.to_be_bytes().to_vec()].concat()],
        ToServer::Listing(info) => vec![[&[7], info.as_slice()].concat()],
        ToServer::Captcha(wanted) => vec![vec![9, (*wanted).into()]],
        ToServer::Alive => vec![vec![8]],
    }
}

fn address(servers: &Servers, room: &RoomId, token: Option<&str>) -> String {
    let mut address = format!("{}client?id={}", servers.signaling, room.as_str());
    // El permiso viene de una página web: solo pasa si no puede cambiar el resto de la dirección.
    let safe = |t: &&str| t.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.~".contains(&b));
    if let Some(token) = token.filter(safe) {
        address.push_str("&token=");
        address.push_str(token);
    }
    address
}

fn candidate_json(candidate: &str) -> Value {
    json!({ "candidate": candidate, "sdpMid": "0", "sdpMLineIndex": 0 })
}

fn encode_offer(offer: &Offer) -> Vec<u8> {
    let mut w = Writer::default();
    w.bool(offer.reverse);
    w.text(&offer.sdp.as_str().into());
    let candidates: Vec<_> = offer.candidates.iter().map(|c| candidate_json(c)).collect();
    w.text(&Value::from(candidates).to_string().as_str().into());
    w.u16(rooms::VERSION);
    w.optional_text(offer.password.as_deref().map(Text::from).as_ref());
    let mut message = vec![1];
    message.extend(miniz_oxide::deflate::compress_to_vec(&w.into_bytes(), 6));
    message
}

fn decode_reply(message: &[u8]) -> Result<Option<Reply>, Malformed> {
    let (&kind, compressed) = message.split_first().ok_or(Malformed)?;
    if !matches!(kind, 1 | 4) {
        return Ok(None);
    }
    let content = miniz_oxide::inflate::decompress_to_vec_with_limit(compressed, MAX_MESSAGE).map_err(|_| Malformed)?;
    let mut r = Reader::new(&content);
    let sdp = if kind == 1 { r.text()?.to_string() } else { String::new() };
    let value: Value = serde_json::from_str(&r.text()?.to_string()).map_err(|_| Malformed)?;
    let text = |value: &Value| value["candidate"].as_str().map(str::to_owned);
    Ok(if kind == 1 {
        let candidates = value.as_array().ok_or(Malformed)?.iter().filter_map(text).collect();
        Some(Reply::Answer { sdp, candidates })
    } else {
        text(&value).map(Reply::Candidate)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reply(kind: u8, texts: &[&str]) -> Vec<u8> {
        let mut w = Writer::default();
        texts.iter().for_each(|&t| w.text(&t.into()));
        let mut message = vec![kind];
        message.extend(miniz_oxide::deflate::compress_to_vec(&w.into_bytes(), 6));
        message
    }

    #[test]
    fn entiende_las_respuestas_del_servidor() {
        let answer = reply(1, &["v=0", r#"[{"candidate":"candidate:1","sdpMid":"0"},{"otro":1}]"#]);
        let expected = Reply::Answer { sdp: "v=0".into(), candidates: vec!["candidate:1".into()] };
        assert_eq!(decode_reply(&answer), Ok(Some(expected)));
        let candidate = reply(4, &[r#"{"candidate":"candidate:2"}"#]);
        assert_eq!(decode_reply(&candidate), Ok(Some(Reply::Candidate("candidate:2".into()))));
        assert_eq!(decode_reply(&[9, 1, 2]), Ok(None));
    }

    #[test]
    fn el_permiso_del_captcha_va_en_la_direccion() {
        let (servers, room) = (Servers::default(), RoomId::parse("abcDEF_-123").unwrap());
        let plain = "wss://p2p.haxball.com/client?id=abcDEF_-123";
        assert_eq!(address(&servers, &room, None), plain);
        assert_eq!(address(&servers, &room, Some("a1.B_-")), format!("{plain}&token=a1.B_-"));
        assert_eq!(address(&servers, &room, Some("a&id=otra")), plain);
    }

    #[test]
    fn entiende_a_quien_quiere_entrar() {
        let offer = Offer {
            sdp: "v=0".into(),
            candidates: vec!["candidate:1".into()],
            password: Some("clave ñ".into()),
            reverse: true,
        };
        let sent = encode_offer(&offer);
        let message = [&[1, 0, 0, 1, 2, 2, 9, 8], &sent[1..]].concat();
        let expected = IncomingOffer {
            sdp: "v=0".into(),
            candidates: vec!["candidate:1".into()],
            password: Some("clave ñ".into()),
            reverse: true,
            version: Some(9),
        };
        let read = decode_from_server(&message);
        assert_eq!(read, Ok(Some(FromServer::Offer { client: 258, conn: vec![9, 8], offer: Some(expected) })));
        let broken = [1, 0, 0, 0, 5, 1, 7, 99, 99];
        assert_eq!(decode_from_server(&broken), Ok(Some(FromServer::Offer { client: 5, conn: vec![7], offer: None })));
        for len in 0..8 {
            assert_eq!(decode_from_server(&message[..len]), Err(Malformed), "{len}");
        }
    }

    #[test]
    fn el_permiso_para_abrir_la_sala_puede_pedir_un_captcha() {
        let servers = Servers::default();
        let read = |text: &str| read_permission(text.as_bytes(), &servers);
        let good = r#"{"data":{"action":"connect","url":"wss://p2p.haxball.com/host","token":"a.B"}}"#;
        assert_eq!(read(good), Ok("wss://p2p.haxball.com/host?token=a.B".into()));
        assert_eq!(read(r#"{"data":{"action":"recaptcha","sitekey":"x"}}"#), Err(Rejection::Captcha));
        for bad in ["", "{}", r#"{"data":{"action":"connect"}}"#, &good.replace("wss:", "ws:")] {
            assert_eq!(read(bad), Err(Rejection::Unreachable), "{bad}");
        }
    }

    #[test]
    fn rechaza_respuestas_danadas() {
        for message in
            [vec![], vec![1], vec![1, 255, 3], reply(1, &["v=0"]), reply(1, &["v=0", "{}"]), reply(4, &["{"])]
        {
            assert_eq!(decode_reply(&message), Err(Malformed));
        }
    }
}
