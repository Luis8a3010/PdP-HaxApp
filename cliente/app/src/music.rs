//! La música: lo que suena en otros programas y las canciones de una carpeta propia. Todo va en un
//! hilo aparte, porque Windows y los archivos pueden tardar.

pub mod deck;
mod duck;
mod programs;
pub mod view;

use idiomas::t;
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        mpsc::{self, Receiver, RecvTimeoutError, Sender},
    },
    thread,
    time::{Duration, Instant},
};

pub use deck::Track;
use deck::{Deck, Failure};
use duck::Duck;
use egui::{TextureFilter, TextureHandle, TextureOptions};
use programs::{Heard, Windows};
use serde_json::{Value, json};

use crate::{
    lock,
    settings::{flag, number},
    skin,
};

/// Qué se enseña en la partida.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Show {
    /// Unos segundos, al cambiar de canción.
    Notice,
    Always,
    Never,
}

const SHOWS: [(Show, &str, &str); 3] =
    [(Show::Notice, "aviso", "Al cambiar"), (Show::Always, "fija", "Siempre"), (Show::Never, "nunca", "Nunca")];

/// Lo que se elige de la música.
#[derive(Debug, Clone, PartialEq)]
pub struct Taste {
    pub show: Show,
    /// Baja en los goles.
    pub duck: bool,
    /// De las canciones de la carpeta.
    pub volume: f32,
    pub folder: Option<PathBuf>,
}

impl Default for Taste {
    fn default() -> Self {
        Self { show: Show::Notice, duck: true, volume: 0.6, folder: None }
    }
}

impl Taste {
    pub fn read(value: &Value) -> Self {
        let mut taste = Self::default();
        if let Some((show, ..)) = SHOWS.iter().find(|(_, name, _)| value["en_partida"] == *name) {
            taste.show = *show;
        }
        flag(&value["baja_en_goles"], &mut taste.duck);
        number(&value["volumen"], &mut taste.volume, &(0.0..=1.0));
        taste.folder = value["carpeta"].as_str().map(PathBuf::from).filter(|path| path.is_absolute());
        taste
    }

    pub fn write(&self) -> Value {
        json!({
            "en_partida": SHOWS[self.show as usize].1,
            "baja_en_goles": self.duck,
            "volumen": self.volume,
            "carpeta": self.folder.as_ref().and_then(|folder| folder.to_str()),
        })
    }
}

/// Lo que se puede hacer con una tecla.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Press {
    Pause,
    Next,
    Previous,
}

/// La canción que suena, o la última si está en pausa.
#[derive(Clone)]
pub struct Song {
    pub title: String,
    pub artist: String,
    /// En qué programa, si se conoce.
    pub from: Option<&'static str>,
    pub cover: Option<TextureHandle>,
    pub playing: bool,
    pub length: Option<f64>,
    pub previous: bool,
    pub next: bool,
    /// Nada si Windows no deja cambiarlo.
    pub volume: Option<f32>,
    /// Es de la carpeta propia.
    pub own: bool,
    position: f64,
    at: Instant,
}

impl Song {
    pub fn position(&self) -> f64 {
        let since = if self.playing { self.at.elapsed().as_secs_f64() } else { 0.0 };
        (self.position + since).min(self.length.unwrap_or(f64::MAX))
    }
}

/// Lo que se sabe ahora mismo.
#[derive(Clone, Default)]
pub struct Now {
    pub song: Option<Song>,
    /// Sube cada vez que empieza otra canción.
    pub changes: u64,
    pub tracks: Arc<Vec<Track>>,
    /// La de la carpeta que está puesta.
    pub current: Option<PathBuf>,
    /// Se está leyendo la carpeta.
    pub reading: bool,
    pub problem: Option<&'static str>,
}

enum Order {
    Press(Press),
    Play(PathBuf),
    Folder(Option<PathBuf>),
    /// Lo leído de la carpeta hasta ahora, y si ya es todo.
    Read(u64, Vec<Track>, bool),
    Volume(f32),
    Goal,
    Close,
}

/// Quien manda en la música, desde cualquier hilo.
#[derive(Default)]
pub struct Music {
    orders: Mutex<Option<Sender<Order>>>,
    /// Avisa de que el hilo ha terminado.
    done: Mutex<Option<Receiver<()>>>,
    now: Arc<Mutex<Arc<Now>>>,
}

impl Music {
    /// Empieza a escuchar. En `notes` se apuntan los volúmenes por devolver: sin ella no se toca ninguno ajeno.
    pub fn start(&self, context: &egui::Context, taste: &Taste, notes: Option<PathBuf>) {
        let (sender, orders) = mpsc::channel();
        let (finished, done) = mpsc::channel();
        *lock(&self.orders) = Some(sender.clone());
        *lock(&self.done) = Some(done);
        let (context, now, volume) = (context.clone(), Arc::clone(&self.now), taste.volume);
        thread::spawn(move || {
            let duck = Duck::new(notes.as_deref());
            Player::new(Windows::new(), context, now, sender, duck, volume).run(&orders);
            let _ = finished.send(());
        });
    }

    pub fn now(&self) -> Arc<Now> {
        Arc::clone(&lock(&self.now))
    }

    fn send(&self, order: Order) {
        if let Some(orders) = &*lock(&self.orders) {
            let _ = orders.send(order);
        }
    }

    pub fn press(&self, press: Press) {
        self.send(Order::Press(press));
    }

    pub fn goal(&self) {
        self.send(Order::Goal);
    }

    pub fn volume(&self, volume: f32) {
        self.send(Order::Volume(volume));
    }

    pub fn play(&self, path: &Path) {
        self.send(Order::Play(path.to_owned()));
    }

    /// Lee la carpeta de canciones.
    pub fn read(&self, folder: Option<&Path>) {
        self.send(Order::Folder(folder.map(Path::to_owned)));
    }

    /// Antes de cerrar el programa: los volúmenes vuelven a su sitio.
    pub fn close(&self) {
        self.send(Order::Close);
        if let Some(done) = lock(&self.done).take() {
            // Si otro programa no contesta, se sale igual: lo que falte queda apuntado.
            let _ = done.recv_timeout(Duration::from_millis(1500));
        }
    }
}

/// Lo que suena en otros programas. Las pruebas usan uno de mentira.
trait Outside: duck::Volumes {
    fn heard(&mut self) -> Option<Heard>;
    fn cover(&self) -> Option<Vec<u8>>;
    fn press(&self, press: Press);
    fn pause(&self);
    fn refresh(&mut self);
    fn voices(&self, source: &str) -> Vec<String>;
}

impl Outside for Windows {
    fn heard(&mut self) -> Option<Heard> {
        self.heard()
    }
    fn cover(&self) -> Option<Vec<u8>> {
        self.cover()
    }
    fn press(&self, press: Press) {
        self.press(press);
    }
    fn pause(&self) {
        self.pause();
    }
    fn refresh(&mut self) {
        self.refresh();
    }
    fn voices(&self, source: &str) -> Vec<String> {
        self.voices(source)
    }
}

/// Cada cuánto se pregunta a Windows qué suena.
const POLL: Duration = Duration::from_millis(1000);
/// Tras una orden, para que se vea enseguida.
const SOON: Duration = Duration::from_millis(150);
/// Un paso del cambio de volumen.
const STEP: Duration = Duration::from_millis(30);
/// Cada cuánto se mira si ha acabado la canción de la carpeta.
const END: Duration = Duration::from_millis(100);
/// Cada cuánto se mira si hay programas nuevos con sonido.
const REFRESH: Duration = Duration::from_secs(5);
/// La portada puede llegar más tarde que el título.
const COVER_TRIES: u8 = 4;

struct Player<O> {
    outside: O,
    context: egui::Context,
    now: Arc<Mutex<Arc<Now>>>,
    orders: Sender<Order>,
    duck: Duck,
    volume: f32,
    heard: Option<Heard>,
    voices: Vec<String>,
    refreshed: Option<Instant>,
    /// Sonaba algo fuera la última vez que se miró.
    outside_playing: bool,
    deck: Option<Deck>,
    tracks: Arc<Vec<Track>>,
    current: Option<PathBuf>,
    /// Lo que cuenta de sí misma, aunque la carpeta ya sea otra.
    track: Track,
    /// Qué lectura de la carpeta vale: las anteriores se descartan.
    reading: u64,
    still_reading: bool,
    /// Portada de lo de fuera y de lo propio, y cuántas veces más se busca la primera.
    covers: [Option<TextureHandle>; 2],
    tries: u8,
    cover_size: usize,
    /// La última canción que sonó, para saber si cambia.
    last: (String, String),
    changes: u64,
    problem: Option<&'static str>,
}

impl<O: Outside> Player<O> {
    fn new(
        outside: O,
        context: egui::Context,
        now: Arc<Mutex<Arc<Now>>>,
        orders: Sender<Order>,
        duck: Duck,
        volume: f32,
    ) -> Self {
        Self {
            outside,
            context,
            now,
            orders,
            duck,
            volume,
            heard: None,
            voices: Vec::new(),
            refreshed: None,
            outside_playing: false,
            deck: None,
            tracks: Arc::default(),
            current: None,
            track: Track::default(),
            reading: 0,
            still_reading: false,
            covers: [None, None],
            tries: 0,
            cover_size: 0,
            last: Default::default(),
            changes: 0,
            problem: None,
        }
    }

    fn run(mut self, orders: &Receiver<Order>) {
        let mut next = Instant::now();
        loop {
            let now = Instant::now();
            if now >= next {
                self.poll(now);
                next = now + POLL;
            }
            if self.follow() {
                self.publish();
            }
            let most = match (self.duck.is_active(), self.own_playing()) {
                (true, _) => STEP,
                (_, true) => END,
                _ => POLL,
            };
            let wait = next.saturating_duration_since(now).min(most);
            match orders.recv_timeout(wait) {
                Ok(Order::Close) | Err(RecvTimeoutError::Disconnected) => break,
                Ok(order) => {
                    let soon = matches!(order, Order::Press(_) | Order::Play(_));
                    self.obey(order);
                    self.publish();
                    if soon {
                        next = Instant::now() + SOON;
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
            }
            if self.duck.is_active() {
                self.duck.step(Instant::now(), &mut self.outside);
                self.set_gain();
            }
        }
        self.duck.stop(&mut self.outside);
    }

    fn own_playing(&self) -> bool {
        self.deck.as_ref().is_some_and(Deck::is_playing)
    }

    /// Si lo que se enseña y se maneja es de la carpeta.
    fn is_own(&self) -> bool {
        self.deck.is_some() && (self.own_playing() || !self.heard.as_ref().is_some_and(|heard| heard.playing))
    }

    fn set_gain(&self) {
        if let Some(deck) = &self.deck {
            deck.set_gain(self.volume * self.duck.level());
        }
    }

    fn poll(&mut self, now: Instant) {
        let before = self.heard.take();
        self.heard = self.outside.heard();
        let playing = self.heard.as_ref().is_some_and(|heard| heard.playing);
        // Suena lo último que se puso, nunca dos cosas a la vez.
        if playing
            && !self.outside_playing
            && let Some(deck) = &mut self.deck
        {
            deck.play(false);
        }
        self.outside_playing = playing;

        let name = |heard: &Option<Heard>| {
            heard.as_ref().map(|h| (h.source.clone(), h.title.clone(), h.artist.clone())).unwrap_or_default()
        };
        let (old, new) = (name(&before), name(&self.heard));
        if old != new {
            (self.tries, self.cover_size, self.covers[0]) = (COVER_TRIES, 0, None);
        }
        if self.tries > 0 && self.heard.is_some() {
            self.tries -= 1;
            // Una distinta de la que había sustituye a la que llegó antes de tiempo.
            if let Some(bytes) = self.outside.cover().filter(|bytes| bytes.len() != self.cover_size) {
                self.cover_size = bytes.len();
                self.covers[0] = self.picture(&bytes);
            }
        }
        let another = self.voices.is_empty() && playing || old.0 != new.0;
        if another || self.duck.owes() || self.refreshed.is_none_or(|at| now - at > REFRESH) {
            self.refreshed = Some(now);
            if self.heard.is_some() || self.duck.owes() {
                self.outside.refresh();
            }
            self.duck.settle(&mut self.outside);
        }
        self.voices = if new.0.is_empty() { Vec::new() } else { self.outside.voices(&new.0) };
        self.publish();
    }

    fn picture(&self, bytes: &[u8]) -> Option<TextureHandle> {
        let image = skin::cover(bytes)?;
        let options = TextureOptions { mipmap_mode: Some(TextureFilter::Linear), ..TextureOptions::LINEAR };
        Some(self.context.load_texture("portada", image, options))
    }

    /// Pasa a la siguiente al acabar una, y busca otra salida si se quitan los auriculares.
    /// Devuelve si ha cambiado algo.
    fn follow(&mut self) -> bool {
        let Some(deck) = &self.deck else { return false };
        if deck.is_over() {
            if deck.was_silent() {
                self.spoil();
            }
            self.skip(1);
            return true;
        }
        let Some(path) = self.current.clone().filter(|_| deck.is_lost()) else { return false };
        let (at, playing) = (deck.position(), deck.is_playing());
        self.open(&path, at);
        if let Some(deck) = self.deck.as_mut().filter(|_| !playing) {
            deck.play(false);
        }
        true
    }

    /// Apunta que la canción puesta no se puede leer.
    fn spoil(&mut self) {
        let current = self.current.clone();
        if let Some(track) =
            Arc::make_mut(&mut self.tracks).iter_mut().find(|track| Some(&track.path) == current.as_ref())
        {
            track.broken = true;
        }
    }

    /// Pone una canción de la carpeta. Falso si ese archivo no se puede leer.
    fn open(&mut self, path: &Path, from: f64) -> bool {
        // La de antes deja libre la salida.
        self.deck = None;
        self.problem = None;
        self.current = Some(path.to_owned());
        match Deck::open(path, from, self.volume * self.duck.level()) {
            Ok(deck) => {
                if from == 0.0 {
                    let (track, cover) = deck::describe(path, true);
                    self.track = track;
                    self.covers[1] = cover.and_then(|bytes| self.picture(&bytes));
                }
                self.deck = Some(deck);
                self.hush();
                true
            }
            Err(Failure::Device) => {
                self.problem = Some(t("No hay ninguna salida de sonido"));
                true
            }
            Err(Failure::File) => {
                self.spoil();
                false
            }
        }
    }

    /// Calla lo de fuera cuando empieza lo propio.
    fn hush(&mut self) {
        if self.heard.as_ref().is_some_and(|heard| heard.playing) {
            self.outside.pause();
            // Tarda un poco en callarse, y eso no es que haya empezado ahora.
            self.outside_playing = true;
        }
    }

    /// La siguiente o la anterior que se pueda leer.
    fn skip(&mut self, step: isize) {
        let count = self.tracks.len();
        let mut at = self.tracks.iter().position(|track| Some(&track.path) == self.current.as_ref());
        for _ in 0..count {
            let next = at.map_or(0, |at| (at as isize + step).rem_euclid(count as isize) as usize);
            at = Some(next);
            let track = &self.tracks[next];
            if !track.broken && self.open(&track.path.clone(), 0.0) {
                return;
            }
        }
        self.deck = None;
        self.current = None;
        self.problem = (count > 0).then_some(t("No se pudo leer ninguna canción de la carpeta"));
    }

    fn obey(&mut self, order: Order) {
        match order {
            Order::Press(press) if self.is_own() => match press {
                Press::Pause => {
                    let playing = !self.own_playing();
                    if let Some(deck) = &mut self.deck {
                        deck.play(playing);
                    }
                    if playing {
                        self.hush();
                    }
                }
                Press::Next => self.skip(1),
                // Como en cualquier reproductor: primero vuelve al principio.
                Press::Previous => match self.current.clone() {
                    Some(path) if self.deck.as_ref().is_some_and(|deck| deck.position() > 3.0) => {
                        self.open(&path, 0.0);
                    }
                    _ => self.skip(-1),
                },
            },
            Order::Press(press) if self.heard.is_some() => self.outside.press(press),
            Order::Press(_) => self.skip(1),
            Order::Play(path) => {
                self.open(&path, 0.0);
            }
            Order::Folder(folder) => self.read(folder),
            Order::Read(reading, tracks, last) if reading == self.reading => {
                (self.tracks, self.still_reading) = (Arc::new(tracks), !last);
            }
            Order::Volume(volume) if self.is_own() => {
                self.volume = volume;
                self.set_gain();
            }
            Order::Volume(volume) => {
                for id in &self.voices {
                    self.outside.set(id, volume);
                }
            }
            Order::Goal => {
                let playing = self.heard.as_ref().is_some_and(|heard| heard.playing);
                let voices = if playing { self.voices.as_slice() } else { &[] };
                if playing || self.own_playing() {
                    self.duck.goal(Instant::now(), voices, &mut self.outside);
                }
            }
            Order::Read(..) | Order::Close => {}
        }
    }

    /// Lee la carpeta en otro hilo. Lo que había sigue hasta que haya algo nuevo.
    fn read(&mut self, folder: Option<PathBuf>) {
        self.reading += 1;
        let Some(folder) = folder else {
            (self.tracks, self.still_reading) = (Arc::default(), false);
            return;
        };
        self.still_reading = true;
        let (orders, reading) = (self.orders.clone(), self.reading);
        let fresh = self.tracks.iter().all(|track| !track.path.starts_with(&folder));
        thread::spawn(move || {
            let mut tracks = Vec::new();
            for path in deck::find(&folder) {
                tracks.push(deck::describe(&path, false).0);
                // La primera vez se van viendo según se leen.
                if fresh
                    && tracks.len().is_multiple_of(50)
                    && orders.send(Order::Read(reading, tracks.clone(), false)).is_err()
                {
                    return;
                }
            }
            let _ = orders.send(Order::Read(reading, tracks, true));
        });
    }

    fn song(&mut self) -> Option<Song> {
        if self.is_own() {
            let deck = self.deck.as_ref()?;
            let track = self.track.clone();
            return Some(Song {
                title: track.title,
                artist: track.artist,
                from: None,
                cover: self.covers[1].clone(),
                playing: deck.is_playing(),
                length: track.length,
                previous: true,
                next: true,
                volume: Some(self.volume),
                own: true,
                position: deck.position(),
                at: Instant::now(),
            });
        }
        let volume = self.voices.first().and_then(|id| self.outside.get(id));
        let heard = self.heard.as_ref()?;
        Some(Song {
            title: deck::clean(&heard.title),
            artist: deck::clean(&heard.artist),
            from: programs::name(&heard.source),
            cover: self.covers[0].clone(),
            playing: heard.playing,
            length: heard.length,
            previous: heard.previous,
            next: heard.next,
            volume,
            own: false,
            position: heard.position,
            at: Instant::now(),
        })
    }

    /// Cuenta cómo está todo, y pide otra imagen si se ve distinto.
    fn publish(&mut self) {
        let song = self.song();
        if let Some(song) = song.as_ref().filter(|song| song.playing) {
            let name = (song.title.clone(), song.artist.clone());
            if name != self.last {
                self.last = name;
                self.changes += 1;
            }
        }
        let seen = |song: &Option<Song>| {
            song.as_ref().map(|song| {
                let cover = song.cover.as_ref().map(TextureHandle::id);
                (song.title.clone(), song.artist.clone(), cover, song.playing, song.volume)
            })
        };
        let now = Now {
            song,
            changes: self.changes,
            tracks: Arc::clone(&self.tracks),
            current: self.current.clone(),
            reading: self.still_reading,
            problem: self.problem,
        };
        let before = std::mem::replace(&mut *lock(&self.now), Arc::new(now.clone()));
        if seen(&before.song) != seen(&now.song)
            || !Arc::ptr_eq(&before.tracks, &now.tracks)
            || (before.reading, before.problem) != (now.reading, now.problem)
        {
            self.context.request_repaint();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{cell::RefCell, collections::HashMap, rc::Rc};

    use super::*;

    #[derive(Default)]
    struct State {
        heard: Option<Heard>,
        volumes: HashMap<String, f32>,
        orders: Vec<Press>,
        pauses: usize,
    }

    #[derive(Clone, Default)]
    struct Fake(Rc<RefCell<State>>);

    impl duck::Volumes for Fake {
        fn get(&mut self, id: &str) -> Option<f32> {
            self.0.borrow().volumes.get(id).copied()
        }
        fn set(&mut self, id: &str, volume: f32) -> bool {
            self.0.borrow_mut().volumes.insert(id.into(), volume).is_some()
        }
    }

    impl Outside for Fake {
        fn heard(&mut self) -> Option<Heard> {
            self.0.borrow().heard.clone()
        }
        fn cover(&self) -> Option<Vec<u8>> {
            None
        }
        fn press(&self, press: Press) {
            self.0.borrow_mut().orders.push(press);
        }
        fn pause(&self) {
            self.0.borrow_mut().pauses += 1;
        }
        fn refresh(&mut self) {}
        fn voices(&self, source: &str) -> Vec<String> {
            vec![source.to_owned()]
        }
    }

    fn player(fake: &Fake) -> (Player<Fake>, Receiver<Order>) {
        let (sender, orders) = mpsc::channel();
        let now = Arc::default();
        (Player::new(fake.clone(), egui::Context::default(), now, sender, Duck::new(None), 0.5), orders)
    }

    fn song(title: &str, playing: bool) -> Option<Heard> {
        Some(Heard { source: "Spotify.exe".into(), title: title.into(), playing, ..Heard::default() })
    }

    #[test]
    fn avisa_solo_al_cambiar_de_cancion() {
        let fake = Fake::default();
        let (mut player, _orders) = player(&fake);
        let mut see = |heard| {
            fake.0.borrow_mut().heard = heard;
            player.poll(Instant::now());
            let now = lock(&player.now).clone();
            (now.changes, now.song.as_ref().map(|song| song.title.clone()))
        };
        assert_eq!(see(None), (0, None));
        assert_eq!(see(song("Una", false)), (0, Some("Una".into())), "en pausa no se anuncia");
        assert_eq!(see(song("Una", true)), (1, Some("Una".into())));
        assert_eq!(see(song("Una", false)).0, 1);
        assert_eq!(see(song("Una", true)).0, 1);
        assert_eq!(see(song("Otra\n\u{202E}rara", true)), (2, Some("Otrarara".into())));
        assert_eq!(see(song(&"a".repeat(5000), true)).1.map(|title| title.len()), Some(deck::MAX_TITLE));
    }

    #[test]
    fn las_ordenes_van_al_programa_que_suena() {
        let fake = Fake::default();
        fake.0.borrow_mut().heard = song("Una", true);
        fake.0.borrow_mut().volumes.insert("Spotify.exe".into(), 0.8);
        let (mut player, _orders) = player(&fake);
        player.poll(Instant::now());
        assert_eq!(lock(&player.now).song.as_ref().and_then(|song| song.volume), Some(0.8));
        for press in [Press::Next, Press::Pause, Press::Previous] {
            player.obey(Order::Press(press));
        }
        player.obey(Order::Volume(0.4));
        assert_eq!(fake.0.borrow().orders, [Press::Next, Press::Pause, Press::Previous]);
        assert_eq!((fake.0.borrow().volumes["Spotify.exe"], player.volume), (0.4, 0.5));
    }

    #[test]
    fn una_carpeta_sin_nada_que_se_pueda_leer_no_da_vueltas() {
        let (mut player, orders) = player(&Fake::default());
        let folder = std::env::temp_dir().join(format!("haxball-nada-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        for name in ["a.mp3", "b.ogg"] {
            std::fs::write(folder.join(name), b"nada").unwrap();
        }
        player.obey(Order::Folder(Some(folder.clone())));
        player.obey(orders.recv_timeout(Duration::from_secs(5)).unwrap());
        assert!(player.tracks.len() == 2 && !player.still_reading);
        player.obey(Order::Press(Press::Pause));
        assert!(player.deck.is_none() && player.problem.is_some());
        // Lo que llega de una lectura anterior ya no vale.
        player.obey(Order::Folder(None));
        player.obey(Order::Read(1, vec![Track::default()], true));
        assert!(player.tracks.is_empty());
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn los_gustos_se_guardan_y_lo_raro_se_ignora() {
        let taste = Taste { show: Show::Never, duck: false, volume: 0.25, folder: Some(r"C:\Musica".into()) };
        assert_eq!(Taste::read(&taste.write()), taste);
        let odd = json!({ "en_partida": 3, "volumen": 70, "carpeta": "..\\x", "baja_en_goles": "no" });
        assert_eq!(Taste::read(&odd), Taste { volume: 1.0, ..Taste::default() });
    }
}
