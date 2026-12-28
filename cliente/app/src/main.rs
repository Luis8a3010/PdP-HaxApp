//! Ventana del cliente. El hilo principal atiende a Windows y manda las teclas a la sala sin
//! esperar al dibujo, que va en otro hilo.
#![windows_subsystem = "windows"]

mod admin;
mod analysis;
mod arena;
mod backdrop;
mod board;
mod brush;
mod camera;
mod captcha;
mod chat;
mod checkup;
mod clean;
mod create;
mod crowd;
mod dates;
mod discord;
mod dresser;
mod emoji;
mod encore;
mod field;
mod film;
mod flags;
mod gl;
mod grounds;
mod hud;
mod keys;
mod lettering;
mod library;
mod lobby;
mod look;
mod maps;
mod menu;
mod monitor;
mod motion;
mod music;
mod options;
mod originals;
mod pilot;
mod playing;
mod recordings;
mod render;
mod screen;
mod settings;
mod skin;
mod sound;
mod system;
mod theme;
mod update;

use idiomas::t;
use std::{
    panic::{self, AssertUnwindSafe, catch_unwind},
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Sender},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use checkup::{Boost, Drawing};
use red::{
    releases::Source,
    session::{RoomId, Servers, Session},
};
use winit::{
    application::ApplicationHandler,
    dpi::{LogicalSize, PhysicalSize},
    event::{ElementState, Ime, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy},
    keyboard::{KeyCode, PhysicalKey},
    platform::windows::{EventLoopBuilderExtWindows, IconExtWindows, WindowAttributesExtWindows},
    window::{Icon, Window, WindowId},
};

use keys::{Controls, Keys};
use music::Music;
use render::{Message, Meter, percentile};

/// Cómo se llama el programa.
const NAME: &str = "PdP HaxApp";

/// Entrar directamente en una sala de este PC, sin leer ni guardar nada. Solo para pruebas:
///   pdp-haxapp --prueba PUERTO [SEGUNDOS] [--crear] [--clasica]
/// Con segundos, pulsa teclas sola, escribe las medidas y se cierra. Con --crear, la sala es propia.
#[derive(Clone)]
pub struct Trial {
    port: u16,
    seconds: Option<u64>,
    pub create: bool,
    /// Con la jugabilidad clásica.
    pub classic: bool,
}

impl Trial {
    fn from_args(args: impl Iterator<Item = String>) -> Option<Self> {
        let args: Vec<_> = args.collect();
        let mut after = args.iter().skip_while(|a| *a != "--prueba").skip(1);
        Some(Self {
            port: after.next()?.parse().ok()?,
            seconds: after.next().and_then(|s| s.parse().ok()),
            create: args.iter().any(|a| a == "--crear"),
            classic: args.iter().any(|a| a == "--clasica"),
        })
    }

    pub fn room(&self) -> RoomId {
        RoomId::parse("salalocal01").expect("identificador válido")
    }

    pub fn servers(&self) -> Servers {
        Servers {
            signaling: format!("ws://127.0.0.1:{}/", self.port),
            api: format!("http://127.0.0.1:{}/api/", self.port),
            origin: format!("http://127.0.0.1:{}", self.port),
            stun: None,
            ..Servers::default()
        }
    }
}

/// Lo que comparten la ventana y el dibujo.
pub struct Shared {
    session: Mutex<Option<Arc<Session>>>,
    /// El jugador escribe en el chat: las teclas no mueven.
    pub typing: AtomicBool,
    /// Tiene abiertos los ajustes dentro de la sala: tampoco mueven.
    pub changing: AtomicBool,
    pub hidden: AtomicBool,
    pub controls: Mutex<Controls>,
    /// Los ajustes esperan una tecla, y la que se pulsó.
    pub capturing: AtomicBool,
    pub captured: Mutex<Option<KeyCode>>,
    /// Las teclas de jugar que se tienen pulsadas, y los octavos de vuelta que lleva dados la cámara.
    steer: Mutex<(i32, u8)>,
    pub trial: Option<Trial>,
    /// Lo escrito por otros programas, como el panel de emoticonos.
    written: Mutex<String>,
    pub drawing: Mutex<Drawing>,
    pub boost: Mutex<Boost>,
    pub music: Arc<Music>,
    pub originals: originals::Originals,
    pub updates: update::Updates,
    meter: Mutex<Meter>,
}

pub fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Shared {
    fn session(&self) -> Option<Arc<Session>> {
        lock(&self.session).clone()
    }

    /// Manda a la sala lo que se tiene pulsado, girado con la cámara. Cada hilo cuenta lo suyo.
    pub fn steer(&self, held: Option<i32>, eighths: Option<u8>) {
        let mut steer = lock(&self.steer);
        let old = keys::turned(steer.0, steer.1);
        *steer = (held.unwrap_or(steer.0), eighths.unwrap_or(steer.1));
        let new = keys::turned(steer.0, steer.1);
        if new != old
            && let Some(session) = self.session()
        {
            session.set_input(new);
        }
    }

    pub fn set_session(&self, session: Option<Arc<Session>>) {
        *lock(&self.session) = session;
    }

    fn measuring(&self) -> bool {
        self.trial.as_ref().is_some_and(|t| t.seconds.is_some())
    }

    pub fn about_to_draw(&self) {
        if self.measuring() {
            lock(&self.meter).about_to_draw();
        }
    }

    pub fn drawn(&self) {
        if self.measuring() {
            lock(&self.meter).drawn(Instant::now());
        }
    }
}

struct App {
    shared: Arc<Shared>,
    keys: Keys,
    /// Está pulsado Ctrl.
    ctrl: bool,
    window: Option<Arc<Window>>,
    render: Option<(Sender<Message>, JoinHandle<()>)>,
    problem: Arc<Mutex<Option<String>>>,
    proxy: EventLoopProxy<()>,
    start: Instant,
    next_key: Instant,
    right: bool,
}

impl App {
    fn send_input(&self, input: Option<i32>) {
        if input.is_some() {
            if self.shared.measuring() {
                lock(&self.shared.meter).key(Instant::now());
            }
            self.shared.steer(input, None);
        }
    }

    fn tell(&self, message: Message) {
        if let Some((messages, _)) = &self.render {
            let _ = messages.send(message);
        }
    }

    fn release_all(&mut self) {
        let input = self.keys.release_all();
        self.send_input(input);
    }

    /// Atiende las teclas de juego. Devuelve si la interfaz también debe ver el evento.
    fn key(&mut self, key: PhysicalKey, state: ElementState, repeat: bool) -> bool {
        let shared = Arc::clone(&self.shared);
        let typing = shared.typing.load(Ordering::Relaxed) || shared.changing.load(Ordering::Relaxed);
        let playing = shared.session().is_some();
        let PhysicalKey::Code(code) = key else { return typing || !playing };
        if state == ElementState::Released {
            // Aunque se esté escribiendo: la tecla pudo pulsarse antes de abrir el chat.
            let input = self.keys.change(&lock(&shared.controls), code, false);
            self.send_input(input);
            return true;
        }
        if shared.capturing.load(Ordering::Relaxed) {
            if !repeat {
                *lock(&shared.captured) = Some(code);
                shared.capturing.store(false, Ordering::Relaxed);
                self.tell(Message::Wake);
            }
            return false;
        }
        if matches!(code, KeyCode::F11 | KeyCode::F9) {
            if !repeat {
                self.tell(if code == KeyCode::F11 { Message::Fullscreen } else { Message::Record });
            }
            return false;
        }
        // Una letra solo vale jugando: en los demás sitios puede estar escribiéndose.
        if let Some(press) = lock(&shared.controls).press(code)
            && (keys::is_function(code) || playing && !typing)
        {
            if !repeat {
                shared.music.press(press);
            }
            return false;
        }
        if typing || !playing {
            return true;
        }
        // Como en la web, Tab también vale, salvo que ya sirva para otra cosa.
        let tab = code == KeyCode::Tab && lock(&shared.controls).is_free(code);
        match code {
            _ if tab || matches!(code, KeyCode::Enter | KeyCode::NumpadEnter) => {
                if !repeat {
                    shared.typing.store(true, Ordering::Relaxed);
                    self.release_all();
                }
                false
            }
            KeyCode::Escape => true,
            // Como en la web, salvo que esa tecla ya sirva para otra cosa.
            KeyCode::KeyP if lock(&shared.controls).is_free(code) => {
                if !repeat {
                    self.tell(Message::Pause);
                }
                false
            }
            _ if let Some(number) = keys::zoom(code)
                && lock(&shared.controls).is_free(code) =>
            {
                self.tell(Message::Camera(number));
                false
            }
            _ if let Some(sight) = lock(&shared.controls).sight(code) => {
                if !repeat {
                    self.tell(Message::Sight(sight));
                }
                false
            }
            // El resto no llega a la interfaz: el espacio, por ejemplo, pulsaría un botón.
            _ => {
                let controls = lock(&shared.controls);
                let input = self.keys.change(&controls, code, true);
                self.send_input(input);
                if !repeat && let (Some(text), Some(session)) = (controls.message(code), shared.session()) {
                    session.chat(text);
                }
                // Ctrl también patea, pero copiar lo elegido en el chat no estorba al juego.
                self.ctrl && code == KeyCode::KeyC
            }
        }
    }

    fn close(&mut self, event_loop: &ActiveEventLoop) {
        // Salir de la sala antes de cerrar, para no quedar en ella como un jugador colgado.
        if let Some((messages, thread)) = self.render.take() {
            let _ = messages.send(Message::Quit);
            let _ = thread.join();
        }
        self.shared.set_session(None);
        event_loop.exit();
    }

    /// Modo de medida: pulsa teclas a intervalos irregulares y al final escribe el resultado.
    fn measure(&mut self, event_loop: &ActiveEventLoop, seconds: u64) {
        if self.start.elapsed() > Duration::from_secs(seconds) {
            let meter = lock(&self.shared.meter);
            let total: f64 = meter.frames.iter().sum();
            let health = self.shared.session().map(|s| s.health()).unwrap_or_default();
            println!(
                "{}",
                serde_json::json!({
                    "primera_imagen_ms": meter.first_frame.map(|at| (at - self.start).as_secs_f64() * 1000.0),
                    "fps": meter.frames.len() as f64 * 1000.0 / total.max(1.0),
                    "imagen_ms_p99": percentile(&meter.frames, 0.99),
                    "tecla_a_imagen_ms": percentile(&meter.delays, 0.5),
                    "tecla_a_imagen_ms_p99": percentile(&meter.delays, 0.99),
                    "teclas": meter.delays.len(),
                    "comprobaciones": health.checks,
                    "desincronizada": health.desynced,
                })
            );
            drop(meter);
            return self.close(event_loop);
        }
        let now = Instant::now();
        if now >= self.next_key {
            self.right = !self.right;
            let codes = [KeyCode::KeyD, KeyCode::KeyA];
            let (press, release) = if self.right { (codes[0], codes[1]) } else { (codes[1], codes[0]) };
            self.key(PhysicalKey::Code(press), ElementState::Pressed, false);
            self.key(PhysicalKey::Code(release), ElementState::Released, false);
            // 97 ms no es múltiplo de ninguna frecuencia de pantalla habitual.
            self.next_key = now + Duration::from_millis(97);
        }
        event_loop.set_control_flow(ControlFlow::WaitUntil(self.next_key));
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        // El 1 es el icono que `build.rs` mete en el programa. Sin él, Windows pone el suyo.
        let icon = |side| Icon::from_resource(1, Some(PhysicalSize::new(side, side))).ok();
        let attributes = Window::default_attributes()
            .with_title(NAME)
            .with_window_icon(icon(32))
            .with_taskbar_icon(icon(256))
            .with_inner_size(LogicalSize::new(1280.0, 720.0))
            .with_min_inner_size(LogicalSize::new(640.0, 420.0))
            // Aparece con la primera imagen, sin un parpadeo blanco.
            .with_visible(false);
        let opened = event_loop.create_window(attributes).map_err(|e| e.to_string()).and_then(|window| {
            let target = gl::Target::new(&window).map_err(|e| e.to_string())?;
            Ok((Arc::new(window), target))
        });
        let (window, target) = match opened {
            Ok(opened) => opened,
            Err(problem) => {
                *lock(&self.problem) = Some(problem);
                return event_loop.exit();
            }
        };
        let (sender, messages) = mpsc::channel();
        let (thread_window, shared) = (Arc::clone(&window), Arc::clone(&self.shared));
        let (problem, proxy) = (Arc::clone(&self.problem), self.proxy.clone());
        let thread = thread::spawn(move || {
            // Sin esto, un fallo aquí dejaría la ventana congelada y nadie sabría por qué.
            let drawn = catch_unwind(AssertUnwindSafe(|| render::run(&thread_window, target, shared, &messages)));
            let broken = t("El programa falló al dibujar y se ha cerrado. Queda apuntado en diagnostico.txt");
            if let Err(error) = drawn.unwrap_or_else(|_| Err(broken.into())) {
                *lock(&problem) = Some(error);
            }
            // Haya fallado o se haya elegido salir, sin dibujo no queda nada que hacer.
            let _ = proxy.send_event(());
        });
        self.window = Some(window);
        self.render = Some((sender, thread));
    }

    /// El dibujo ha terminado.
    fn user_event(&mut self, event_loop: &ActiveEventLoop, (): ()) {
        self.close(event_loop);
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let forward = match &event {
            WindowEvent::CloseRequested => return self.close(event_loop),
            // Al volver con Alt+Tab, Windows da por pulsado el Tab: abriría el chat.
            WindowEvent::KeyboardInput { event, is_synthetic: true, .. } if event.state == ElementState::Pressed => {
                false
            }
            WindowEvent::KeyboardInput { event, .. } => self.key(event.physical_key, event.state, event.repeat),
            WindowEvent::ModifiersChanged(modifiers) => {
                self.ctrl = modifiers.state().control_key();
                true
            }
            WindowEvent::Focused(false) => {
                self.release_all();
                true
            }
            WindowEvent::Occluded(hidden) => {
                self.shared.hidden.store(*hidden, Ordering::Relaxed);
                true
            }
            _ => true,
        };
        if forward {
            self.tell(Message::Window(event));
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let written = std::mem::take(&mut *lock(&self.shared.written));
        // Jugando, sin el chat abierto, no hay dónde escribirlo.
        if !written.is_empty() && (self.shared.typing.load(Ordering::Relaxed) || self.shared.session().is_none()) {
            self.tell(Message::Window(WindowEvent::Ime(Ime::Commit(written))));
        }
        // Sin hilo de dibujo ya se está cerrando.
        if let (Some(seconds), true) = (self.shared.trial.as_ref().and_then(|t| t.seconds), self.render.is_some()) {
            self.measure(event_loop, seconds);
        }
    }
}

/// Apunta cada fallo del programa, además de lo que se haga con él.
fn log_failures() {
    let before = panic::take_hook();
    panic::set_hook(Box::new(move |failure| {
        if let Some(folder) = settings::folder() {
            let _ = recordings::log(&folder, &format!("versión {}\n{failure}\n", env!("CARGO_PKG_VERSION")));
        }
        before(failure);
    }));
}

fn main() {
    let start = Instant::now();
    log_failures();
    let problem = Arc::new(Mutex::new(None));
    let trial = Trial::from_args(std::env::args());
    let updates = trial.as_ref().map(|trial| update::Updates::new(Source::local(&trial.servers().origin)));
    update::tidy();
    let shared = Arc::new(Shared {
        session: Mutex::new(None),
        typing: AtomicBool::new(false),
        changing: AtomicBool::new(false),
        hidden: AtomicBool::new(false),
        controls: Mutex::default(),
        capturing: AtomicBool::new(false),
        captured: Mutex::default(),
        steer: Mutex::default(),
        trial,
        written: Mutex::default(),
        drawing: Mutex::default(),
        boost: Mutex::default(),
        music: Arc::default(),
        originals: Default::default(),
        updates: updates.unwrap_or_default(),
        meter: Mutex::default(),
    });
    if let Some(folder) = settings::folder() {
        lock(&shared.boost).recover(&folder);
    }
    let boosted = Arc::clone(&shared);
    let mut typed = system::Typed::default();
    let written = Arc::clone(&shared);
    let mut builder = EventLoop::builder();
    builder.with_msg_hook(move |message| {
        // `winit` pasa aquí cada mensaje según lo saca de la cola.
        let text = system::typed(&mut typed, message);
        if let Some(text) = &text {
            lock(&written.written).push_str(text);
        }
        text.is_some()
    });
    let result = builder.build().and_then(|event_loop| {
        let mut app = App {
            shared,
            keys: Keys::default(),
            ctrl: false,
            window: None,
            render: None,
            problem: Arc::clone(&problem),
            proxy: event_loop.create_proxy(),
            start,
            next_key: start,
            right: false,
        };
        event_loop.run_app(&mut app)
    });
    boosted.music.close();
    lock(&boosted.boost).stop();
    if let Some(exe) = boosted.updates.ready() {
        // Si no se abre, la versión nueva sale la próxima vez que lo abra el jugador.
        let _ = std::process::Command::new(exe).args(std::env::args_os().skip(1)).spawn();
    }
    let problem = lock(&problem).take().or(result.err().map(|e| e.to_string()));
    if let Some(problem) = problem {
        system::error(&problem);
        std::process::exit(1);
    }
}
