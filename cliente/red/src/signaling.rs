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

use crate::session::{Rejection, RoomId, Servers};

const PROTOCOL_VERSION: u16 = 9;
const TIMEOUT: Duration = Duration::from_secs(10);
/// Cada cuánto se mira si hay que dejar de esperar.
const POLL: Duration = Duration::from_millis(100);
const MAX_MESSAGE: usize = 1 << 20;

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

pub struct Signaling {
    socket: WebSocket<MaybeTlsStream<TcpStream>>,
}

impl Signaling {
    pub fn connect(servers: &Servers, room: &RoomId, token: Option<&str>, offer: &Offer) -> Result<Self, Rejection> {
        let uri: Uri = address(servers, room, token).parse().map_err(|_| Rejection::Unreachable)?;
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
        let (mut socket, _) = tungstenite::client_tls_with_config(request, stream, Some(config), None)
            .map_err(|_| Rejection::Unreachable)?;
        socket.send(Message::binary(encode_offer(offer))).map_err(|_| Rejection::Unreachable)?;
        // No habrá más candidatos.
        socket.send(Message::binary(vec![0])).map_err(|_| Rejection::Unreachable)?;
        let tcp = match socket.get_ref() {
            MaybeTlsStream::Plain(tcp) => tcp,
            MaybeTlsStream::NativeTls(tls) => tls.get_ref(),
            _ => return Err(Rejection::Unreachable),
        };
        tcp.set_read_timeout(Some(POLL)).map_err(|_| Rejection::Unreachable)?;
        Ok(Self { socket })
    }

    /// Espera un momento por el siguiente mensaje. `None` si todavía no hay.
    pub fn poll(&mut self) -> Result<Option<Reply>, Rejection> {
        match self.socket.read() {
            Ok(Message::Binary(bytes)) => decode_reply(&bytes).map_err(|_| Rejection::Unreachable),
            Ok(Message::Close(frame)) => Err(Rejection::from_code(frame.map_or(0, |f| f.code.into()))),
            Ok(_) => Ok(None),
            Err(Error::Io(e)) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut) => Ok(None),
            Err(_) => Err(Rejection::Unreachable),
        }
    }

    pub fn close(mut self) {
        let _ = self.socket.close(None);
        let _ = self.socket.flush();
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
    w.u16(PROTOCOL_VERSION);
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
    fn rechaza_respuestas_danadas() {
        for message in
            [vec![], vec![1], vec![1, 255, 3], reply(1, &["v=0"]), reply(1, &["v=0", "{}"]), reply(4, &["{"])]
        {
            assert_eq!(decode_reply(&message), Err(Malformed));
        }
    }
}
