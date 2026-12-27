//! Canales de datos WebRTC sobre un puerto UDP.

use std::{
    io,
    net::{IpAddr, Ipv4Addr, SocketAddr, SocketAddrV4, ToSocketAddrs, UdpSocket},
    sync::Arc,
    time::{Duration, Instant},
};

use str0m::{
    Candidate, Event, Input, Output, Rtc,
    change::{SdpAnswer, SdpOffer, SdpPendingOffer},
    channel::{ChannelConfig, ChannelId, Reliability},
    config::CryptoProvider,
    net::{Protocol, Receive},
};

use crate::sync::Channel;

/// Los tres canales de HaxBall, en el orden de `Channel`.
const CHANNELS: [(&str, bool, Reliability); 3] = [
    ("c1", true, Reliability::Reliable),
    ("c2", false, Reliability::Reliable),
    ("c3", false, Reliability::MaxRetransmits { retransmits: 0 }),
];

fn channel_config(id: usize) -> ChannelConfig {
    let (label, ordered, reliability) = CHANNELS[id];
    ChannelConfig { label: label.into(), ordered, reliability, negotiated: Some(id as u16), protocol: String::new() }
}

const PUBLIC_ADDRESS_WAIT: Duration = Duration::from_millis(1000);

#[derive(Debug)]
pub struct Lost;

pub struct Transport {
    rtc: Rtc,
    pending: Option<SdpPendingOffer>,
    socket: Arc<UdpSocket>,
    local: SocketAddr,
    channels: [ChannelId; 3],
    open: usize,
    received: Vec<Vec<u8>>,
}

impl Transport {
    /// Prepara la oferta. Devuelve el SDP y los candidatos que se pueden enseñar al anfitrión.
    pub fn new(stun: Option<&str>) -> io::Result<(Self, String, Vec<String>)> {
        let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))?;
        let local = SocketAddr::new(outgoing_address()?, socket.local_addr()?.port());
        let public = stun.and_then(|server| public_address(&socket, server));

        let mut rtc = new_rtc();
        let mut api = rtc.sdp_api();
        let channels = std::array::from_fn(|id| api.add_channel_with_config(channel_config(id)));
        // El SDP se crea antes de añadir los candidatos: así no lleva direcciones.
        let (offer, pending) = api.apply().ok_or(io::ErrorKind::Other)?;
        let sdp = offer.to_sdp_string();

        let invalid = |_| io::Error::from(io::ErrorKind::AddrNotAvailable);
        rtc.add_local_candidate(Candidate::host(local, "udp").map_err(invalid)?);
        // Como en la web, solo se enseña la dirección pública. La del PC en su red no sale de aquí:
        // un anfitrión de la misma red la descubre cuando le llega nuestro primer paquete.
        let mut shown = Vec::new();
        if let Some(public) = public
            && let Ok(candidate) = Candidate::server_reflexive(public, local, "udp")
        {
            shown.push(candidate.to_sdp_string());
            rtc.add_local_candidate(candidate);
        }
        let transport = Self {
            rtc,
            pending: Some(pending),
            socket: Arc::new(socket),
            local,
            channels,
            open: 0,
            received: Vec::new(),
        };
        Ok((transport, sdp, shown))
    }

    /// Responde a la oferta de un jugador, por el puerto que comparten todos los de la sala.
    /// La dirección del PC en su red solo se enseña a los vecinos.
    pub fn answer(port: &Port, offer: &str, neighbour: bool) -> Result<(Self, String, Vec<String>), Lost> {
        let offer = SdpOffer::from_sdp_string(offer).map_err(|_| Lost)?;
        let mut rtc = new_rtc();
        let sdp = rtc.sdp_api().accept_offer(offer).map_err(|_| Lost)?.to_sdp_string();
        let mut api = rtc.direct_api();
        let channels = std::array::from_fn(|id| api.create_data_channel(channel_config(id)));
        let mut shown = Vec::new();
        let host = Candidate::host(port.local, "udp").map_err(|_| Lost)?;
        if neighbour {
            shown.push(host.to_sdp_string());
        }
        rtc.add_local_candidate(host);
        if let Some(public) = port.public
            && let Ok(candidate) = Candidate::server_reflexive(public, port.local, "udp")
        {
            shown.push(candidate.to_sdp_string());
            rtc.add_local_candidate(candidate);
        }
        let transport = Self {
            rtc,
            pending: None,
            socket: Arc::clone(&port.socket),
            local: port.local,
            channels,
            open: 0,
            received: Vec::new(),
        };
        Ok((transport, sdp, shown))
    }

    pub fn socket(&self) -> Arc<UdpSocket> {
        Arc::clone(&self.socket)
    }

    pub fn accept_answer(&mut self, sdp: &str) -> Result<(), Lost> {
        let answer = SdpAnswer::from_sdp_string(sdp).map_err(|_| Lost)?;
        let Some(pending) = self.pending.take() else {
            return Ok(());
        };
        self.rtc.sdp_api().accept_answer(pending, answer).map_err(|_| Lost)
    }

    /// Añade una dirección del anfitrión.
    pub fn add_candidate(&mut self, candidate: Candidate) {
        self.rtc.add_remote_candidate(candidate);
    }

    pub fn is_open(&self) -> bool {
        self.open == CHANNELS.len()
    }

    /// Devuelve si el paquete era para esta conexión.
    pub fn receive(&mut self, from: SocketAddr, bytes: &[u8]) -> Result<bool, Lost> {
        // Cualquiera puede mandar basura a un puerto UDP: lo que no se entiende se ignora.
        let Ok(receive) = Receive::new(Protocol::Udp, from, self.local, bytes) else {
            return Ok(false);
        };
        let input = Input::Receive(Instant::now(), receive);
        let ours = self.rtc.accepts(&input);
        if ours {
            self.rtc.handle_input(input).map_err(|_| Lost)?;
        }
        Ok(ours)
    }

    pub fn send(&mut self, channel: Channel, bytes: &[u8]) -> Result<(), Lost> {
        let sent = self.rtc.channel(self.channels[channel as usize]).ok_or(Lost)?.write(true, bytes);
        if sent.map_err(|_| Lost)? { Ok(()) } else { Err(Lost) }
    }

    /// Envía lo pendiente y devuelve cuándo hay que volver a llamar.
    pub fn poll(&mut self) -> Result<Instant, Lost> {
        self.rtc.handle_input(Input::Timeout(Instant::now())).map_err(|_| Lost)?;
        loop {
            match self.rtc.poll_output().map_err(|_| Lost)? {
                Output::Timeout(when) => {
                    return if self.rtc.is_alive() { Ok(when) } else { Err(Lost) };
                }
                Output::Transmit(packet) => {
                    // Un paquete perdido es normal en UDP: ya se repetirá si hace falta.
                    let _ = self.socket.send_to(&packet.contents, packet.destination);
                }
                Output::Event(Event::ChannelOpen(..)) => self.open += 1,
                Output::Event(Event::ChannelData(data)) => self.received.push(data.data),
                Output::Event(Event::ChannelClose(_)) => return Err(Lost),
                Output::Event(_) => {}
            }
        }
    }

    pub fn take_received(&mut self) -> Vec<Vec<u8>> {
        std::mem::take(&mut self.received)
    }

    /// Avisa al anfitrión de que nos vamos, para no quedar como un jugador colgado.
    pub fn close(&mut self) {
        let _ = self.rtc.close();
        let _ = self.poll();
    }
}

/// El puerto UDP de una sala propia, y cómo se ve desde fuera.
pub struct Port {
    socket: Arc<UdpSocket>,
    local: SocketAddr,
    public: Option<SocketAddr>,
    /// Servidor que dice cómo se ve, y la pregunta pendiente.
    stun: Option<SocketAddr>,
    question: [u8; 12],
}

impl Port {
    pub fn open(stun: Option<&str>) -> io::Result<Self> {
        let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))?;
        let local = SocketAddr::new(outgoing_address()?, socket.local_addr()?.port());
        let public = stun.and_then(|server| public_address(&socket, server));
        let stun = stun.and_then(|s| s.to_socket_addrs().ok()?.find(SocketAddr::is_ipv4));
        Ok(Self { socket: Arc::new(socket), local, public, stun, question: [0; 12] })
    }

    pub fn socket(&self) -> Arc<UdpSocket> {
        Arc::clone(&self.socket)
    }

    /// Vuelve a preguntar cómo se ve el puerto. De paso, el router no lo olvida.
    pub fn ask(&mut self) {
        if let Some(server) = self.stun
            && getrandom::fill(&mut self.question).is_ok()
        {
            let _ = self.socket.send_to(&stun_request(self.question), server);
        }
    }

    /// Mira si un paquete es la respuesta a esa pregunta.
    pub fn learn(&mut self, from: SocketAddr, bytes: &[u8]) -> bool {
        let ours = self.stun == Some(from);
        if ours && let Some(public) = parse_stun(bytes, self.question) {
            self.public = Some(SocketAddr::V4(public));
        }
        ours
    }

    /// Si quien se conecta desde esa dirección está en esta misma red o en este mismo PC.
    pub fn is_neighbour(&self, address: &[u8]) -> bool {
        let Ok(address) = <[u8; 4]>::try_from(address).map(Ipv4Addr::from) else { return false };
        address.is_loopback() || self.public.is_some_and(|public| public.ip() == IpAddr::V4(address))
    }
}

fn new_rtc() -> Rtc {
    Rtc::builder().clear_codecs().set_crypto_provider(crypto()).build(Instant::now())
}

fn crypto() -> Arc<CryptoProvider> {
    Arc::new(str0m::crypto::from_feature_flags())
}

/// Lee una dirección tal como la mandan los navegadores y los bots.
pub fn read_candidate(text: &str) -> Option<Candidate> {
    Candidate::from_sdp_string(text.strip_prefix("a=").unwrap_or(text)).ok()
}

/// Lee una dirección, si sirve. Puede tardar: a veces hay que buscar un nombre en la red.
pub fn parse_candidate(text: &str) -> Option<Candidate> {
    if let Some(candidate) = read_candidate(text) {
        return Some(candidate).filter(|c| c.addr().is_ipv4());
    }
    // Los navegadores esconden la dirección local tras un nombre `.local`, que Windows sabe buscar.
    let mut parts: Vec<&str> = text.split(' ').collect();
    let (name, port) = (*parts.get(4)?, parts.get(5)?.parse().ok()?);
    if !name.ends_with(".local") {
        return None;
    }
    let address = (name, port).to_socket_addrs().ok()?.find(SocketAddr::is_ipv4)?.ip().to_string();
    parts[4] = &address;
    read_candidate(&parts.join(" "))
}

/// Dirección de este PC en la red por la que sale a internet. No se envía nada.
fn outgoing_address() -> io::Result<IpAddr> {
    let probe = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))?;
    probe.connect((Ipv4Addr::new(192, 0, 2, 1), 9))?;
    Ok(probe.local_addr()?.ip())
}

/// Pregunta a un servidor STUN con qué dirección pública nos ve.
fn public_address(socket: &UdpSocket, server: &str) -> Option<SocketAddr> {
    let server = server.to_socket_addrs().ok()?.find(SocketAddr::is_ipv4)?;
    let mut id = [0; 12];
    getrandom::fill(&mut id).ok()?;
    let request = stun_request(id);
    let deadline = Instant::now() + PUBLIC_ADDRESS_WAIT;
    let mut buffer = [0; 1500];
    socket.set_read_timeout(Some(Duration::from_millis(250))).ok()?;
    while Instant::now() < deadline {
        socket.send_to(&request, server).ok()?;
        if let Ok((len, from)) = socket.recv_from(&mut buffer)
            && from == server
            && let Some(address) = parse_stun(&buffer[..len], id)
        {
            return Some(SocketAddr::V4(address));
        }
    }
    None
}

const STUN_COOKIE: [u8; 4] = [0x21, 0x12, 0xa4, 0x42];

fn stun_request(id: [u8; 12]) -> [u8; 20] {
    let mut request = [0; 20];
    request[1] = 1;
    request[4..8].copy_from_slice(&STUN_COOKIE);
    request[8..].copy_from_slice(&id);
    request
}

fn parse_stun(message: &[u8], id: [u8; 12]) -> Option<SocketAddrV4> {
    let (header, mut attributes) = message.split_at_checked(20)?;
    if header[..2] != [1, 1] || header[4..8] != STUN_COOKIE || header[8..] != id {
        return None;
    }
    while let Some((head, rest)) = attributes.split_at_checked(4) {
        let (kind, len) = (u16::from_be_bytes([head[0], head[1]]), usize::from(u16::from_be_bytes([head[2], head[3]])));
        // XOR-MAPPED-ADDRESS en IPv4.
        if let (0x20, Some(&[_, 1, p0, p1, a, b, c, d])) = (kind, rest.first_chunk()) {
            let k = STUN_COOKIE;
            let address = Ipv4Addr::new(a ^ k[0], b ^ k[1], c ^ k[2], d ^ k[3]);
            return Some(SocketAddrV4::new(address, u16::from_be_bytes([p0 ^ k[0], p1 ^ k[1]])));
        }
        attributes = rest.get(len.next_multiple_of(4)..)?;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_oferta_no_lleva_la_direccion_del_pc() {
        let (transport, sdp, shown) = Transport::new(None).unwrap();
        assert!(!sdp.contains("a=candidate"), "{sdp}");
        assert!(!sdp.contains(&transport.local.ip().to_string()), "{sdp}");
        assert_eq!(shown, Vec::<String>::new());
        assert!(sdp.contains("webrtc-datachannel"));
    }

    #[test]
    fn ignora_direcciones_que_no_sirven() {
        let line = |address: &str| format!("candidate:1 1 udp 2122260223 {address} 5000 typ host generation 0");
        for good in [line("10.0.0.7"), format!("a={}", line("10.0.0.7")), line("10.0.0.7").replace("udp", "UDP")] {
            assert_eq!(parse_candidate(&good).unwrap().addr(), "10.0.0.7:5000".parse().unwrap(), "{good}");
        }
        for bad in ["::1", "ejemplo.com", "no-existe-aqui.local"] {
            assert!(parse_candidate(&line(bad)).is_none(), "{bad}");
        }
        for bad in ["", "candidate:", "a b c d e.local f", "a b c d e.local 70000"] {
            assert!(parse_candidate(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn entiende_la_respuesta_stun() {
        let id = [7; 12];
        let mut message = vec![1, 1, 0, 20];
        message.extend(STUN_COOKIE);
        message.extend(id);
        message.extend([0x80, 0x22, 0, 3, b'a', b'b', b'c', 0]);
        message.extend([0, 0x20, 0, 8, 0, 1, 0x21 ^ 0x1f, 0x12 ^ 0x90, 0x21 ^ 203, 0x12, 0xa4 ^ 113, 0x42 ^ 9]);
        assert_eq!(parse_stun(&message, id), Some("203.0.113.9:8080".parse().unwrap()));
        assert_eq!(parse_stun(&message, [8; 12]), None);
        for len in 0..message.len() {
            assert_eq!(parse_stun(&message[..len], id), None);
        }
    }
}
