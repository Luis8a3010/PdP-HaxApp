//! Qué pantalla toca: la lista de salas, los ajustes, el captcha o la partida.

use std::{
    sync::{Arc, atomic::Ordering},
    time::Duration,
};

use egui::{Align, Align2, Button, Color32, ComboBox, Key, Layout, Margin, RichText, TextEdit, Ui};
use red::{
    hosting::Notice,
    identity::Identity,
    session::{End, Join, Open, Rejection, RoomId, Servers, Session, Status},
    sync::Profile,
};

use crate::{
    Shared,
    captcha::{Captcha, Outcome},
    create::{self, Create},
    lobby::{Choice, Lobby},
    lock,
    options::{Options, title},
    playing::Playing,
    recordings::{self, Saving},
    settings::{self, FrameRate, MAX_NICK, Settings},
    theme,
};

/// Lo necesario para entrar en una sala, o para volver a ella.
#[derive(Clone)]
struct Visit {
    room: RoomId,
    name: String,
    password: Option<String>,
    token: Option<String>,
}

/// A dónde se iba cuando algo falló o hizo falta un captcha.
#[derive(Clone)]
enum Target {
    Visit(Visit),
    /// Crear una sala con esta contraseña.
    Create(String),
    /// La sala propia ya está abierta, pero HaxBall pide otro permiso.
    Renew,
}

#[derive(Clone, Copy, PartialEq)]
enum Tab {
    Rooms,
    Options,
}

/// Por qué se está de vuelta en la lista, y si tiene sentido volver a entrar.
struct Problem {
    text: String,
    retry: bool,
}

pub struct Screen {
    shared: Arc<Shared>,
    settings: Settings,
    tab: Tab,
    lobby: Lobby,
    options: Options,
    problem: Option<Problem>,
    /// La sala que pide contraseña, y lo escrito hasta ahora.
    asking: Option<(Visit, String)>,
    create: Option<Create>,
    captcha: Option<(Captcha, Target)>,
    last: Option<Target>,
    /// Permiso de HaxBall para crear salas. Solo se recuerda mientras el programa está abierto.
    host_token: Option<String>,
    /// Se acaba de conseguir y todavía no se ha probado.
    fresh_token: bool,
    game: Option<Playing>,
    saving: Saving,
}

impl Screen {
    pub fn new(shared: Arc<Shared>, context: &egui::Context) -> Self {
        let trial = shared.trial.is_some();
        let settings = if trial { Settings::default() } else { Settings::load() };
        // Las pruebas no se mezclan con las partidas del jugador.
        let folder = if trial { std::env::temp_dir().join("haxball-prueba") } else { recordings::folder() };
        *lock(&shared.controls) = settings.controls.clone();
        let mut screen = Self {
            shared,
            settings,
            tab: Tab::Rooms,
            lobby: Lobby::default(),
            options: Options::default(),
            problem: None,
            asking: None,
            create: None,
            captcha: None,
            last: None,
            host_token: None,
            fresh_token: false,
            game: None,
            saving: Saving::new(folder),
        };
        if let Some(trial) = screen.shared.trial.clone() {
            screen.settings.profile_mut().nick = "prueba".into();
            if trial.create {
                screen.settings.room_name = "Sala local".into();
                screen.host(String::new());
                return screen;
            }
            screen.enter(Visit { room: trial.room(), name: "Sala local".into(), password: None, token: None });
        } else {
            screen.lobby.refresh(context);
        }
        screen
    }

    /// Si la partida se mueve y hay que dibujar sin parar.
    pub fn animated(&self) -> bool {
        self.game.is_some()
    }

    pub fn fullscreen(&self) -> bool {
        self.settings.fullscreen
    }

    pub fn toggle_fullscreen(&mut self) {
        self.settings.fullscreen = !self.settings.fullscreen;
    }

    pub fn frame_rate(&self) -> FrameRate {
        self.settings.frame_rate
    }

    /// Solo la partida se dibuja con menos resolución: en las listas no hace falta.
    pub fn resolution(&self) -> f32 {
        if self.game.is_some() { self.settings.resolution } else { 1.0 }
    }

    pub fn toggle_recording(&mut self) {
        if let Some(game) = &mut self.game {
            game.toggle_recording();
        }
    }

    pub fn toggle_pause(&self) {
        if let Some(game) = &self.game {
            game.toggle_pause();
        }
    }

    /// Antes de cerrar el programa: nada se queda a medias.
    pub fn quit(&mut self) {
        self.leave(None);
        self.saving.wait();
    }

    fn save(&self) {
        if self.shared.trial.is_none() {
            self.settings.save();
        }
    }

    fn servers(&self) -> Servers {
        self.shared.trial.as_ref().map_or_else(Servers::default, |trial| trial.servers())
    }

    fn profile(&mut self) -> Option<Profile> {
        let profile = self.settings.profile();
        let (nick, avatar) = (profile.nick.trim(), profile.avatar.trim());
        if nick.is_empty() {
            self.problem = Some(Problem { text: "Escribe un nick antes de entrar".into(), retry: false });
            return None;
        }
        Some(Profile {
            name: nick.into(),
            flag: self.lobby.flag().into(),
            avatar: (!avatar.is_empty()).then(|| avatar.into()),
        })
    }

    fn play(&mut self, session: Session, room: Option<RoomId>, name: String, target: Target) -> &mut Playing {
        let session = Arc::new(session);
        self.shared.set_session(Some(Arc::clone(&session)));
        self.shared.typing.store(false, Ordering::Relaxed);
        (self.problem, self.asking, self.create) = (None, None, None);
        self.last = Some(target);
        let maps = self.saving.folder().join("Mapas");
        self.game.insert(Playing::new(session, room, name, maps, &self.settings))
    }

    fn host(&mut self, password: String) {
        let Some(profile) = self.profile() else { return };
        self.save();
        let name = self.settings.room_name.trim().to_owned();
        let session = Session::host(Open {
            notice: Notice {
                name: name.clone(),
                password: (!password.is_empty()).then(|| password.clone()),
                max_players: self.settings.room_players,
                listed: self.settings.room_listed,
                flag: self.lobby.flag().into(),
                place: self.lobby.place(),
            },
            profile,
            servers: self.servers(),
            token: self.host_token.clone(),
            record_matches: self.settings.record_matches,
            extrapolation: self.settings.extrapolation,
        });
        self.play(session, None, name, Target::Create(password));
    }

    fn enter(&mut self, visit: Visit) {
        let Some(profile) = self.profile() else { return };
        self.save();
        let trial = self.shared.trial.is_some();
        let identity = if trial { Ok(Identity::generate()) } else { settings::identity(self.settings.profile().id) };
        let unknown = identity.is_err();
        let session = Session::join(Join {
            room: visit.room.clone(),
            password: visit.password.clone(),
            profile,
            // Mejor entrar con una clave de un solo uso que no poder jugar, pero diciéndolo.
            identity: identity.unwrap_or_else(|_| Identity::generate()),
            servers: self.servers(),
            token: visit.token.clone(),
            record_matches: self.settings.record_matches,
            extrapolation: self.settings.extrapolation,
        });
        let game = self.play(session, Some(visit.room.clone()), visit.name.clone(), Target::Visit(visit));
        if unknown {
            game.chat.say("Windows no dejó leer tu clave: entras con una temporal y la sala no te reconocerá");
        }
    }

    fn leave(&mut self, end: Option<End>) {
        if let Some(mut game) = self.game.take() {
            // También si se cortó la conexión: lo grabado hasta ahí se conserva.
            game.session.stop_recording();
            game.update(&self.settings, &mut self.saving);
        }
        self.shared.set_session(None);
        for busy in [&self.shared.typing, &self.shared.changing, &self.shared.capturing] {
            busy.store(false, Ordering::Relaxed);
        }
        self.save();
        let (Some(end), Some(target)) = (end, self.last.clone()) else { return };
        let text = end.to_string();
        let Target::Visit(mut visit) = target else {
            // Un permiso que ya no vale se cambia por otro. Uno recién sacado, no: sería no acabar nunca.
            if end == End::Rejected(Rejection::Captcha) && !self.fresh_token {
                self.host_token = None;
                self.captcha = Some((Captcha::open_for_host(&self.servers().origin), target));
            } else {
                self.problem = Some(Problem { text, retry: true });
            }
            self.fresh_token = false;
            return;
        };
        match end {
            // Con permiso y todo la sala lo vuelve a pedir: no se insiste solo.
            End::Rejected(Rejection::Captcha) if visit.token.is_none() => {
                let nick = self.settings.profile().nick.trim();
                let captcha = Captcha::open(&self.servers().origin, &visit.room, nick);
                self.captcha = Some((captcha, Target::Visit(visit)));
            }
            End::Rejected(Rejection::WrongPassword) => {
                let typed = visit.password.take().unwrap_or_default();
                let text = if typed.is_empty() { "La sala pide contraseña".into() } else { text };
                self.problem = Some(Problem { text, retry: false });
                visit.token = None;
                self.asking = Some((visit, typed));
            }
            _ => {
                if let Some(Target::Visit(last)) = &mut self.last {
                    last.token = None;
                }
                self.problem = Some(Problem { text, retry: true });
            }
        }
    }

    /// Lo que pasa sin que nadie mire, también con la ventana minimizada.
    pub fn update(&mut self, context: &egui::Context) {
        if let Some(game) = &mut self.game {
            game.update(&self.settings, &mut self.saving);
            if std::mem::take(&mut game.admin.wants_token) && self.captcha.is_none() {
                let site = self.shared.trial.as_ref().map_or_else(Servers::default, |trial| trial.servers()).origin;
                self.captcha = Some((Captcha::open_for_host(&site), Target::Renew));
            }
            if let Status::Ended(end) = game.session.status() {
                self.leave(Some(end));
                self.lobby.refresh(context);
            }
        }
        if let Some((captcha, target)) = &mut self.captcha {
            let problem = match captcha.poll() {
                Outcome::Waiting => {
                    context.request_repaint_after(Duration::from_millis(100));
                    return;
                }
                Outcome::Token(token) => {
                    let target = target.clone();
                    self.captcha = None;
                    return self.go(target, Some(token));
                }
                Outcome::Closed => "No se resolvió el captcha",
                Outcome::Unavailable => {
                    "No se pudo abrir la ventana del captcha. Hace falta Microsoft Edge WebView2, que es gratuito. \
                     Las demás salas funcionan igual"
                }
            };
            self.captcha = None;
            match &mut self.game {
                Some(game) => game.chat.say(problem),
                None => self.problem = Some(Problem { text: problem.into(), retry: true }),
            }
        }
    }

    /// Va a donde se iba, con el permiso nuevo si lo hay.
    fn go(&mut self, target: Target, token: Option<String>) {
        match target {
            Target::Visit(visit) => self.enter(Visit { token: token.or(visit.token), ..visit }),
            Target::Create(password) => {
                self.fresh_token = token.is_some();
                self.host_token = token.or(self.host_token.take());
                self.host(password);
            }
            Target::Renew => {
                if let (Some(game), Some(token)) = (&self.game, token) {
                    self.host_token = Some(token.clone());
                    game.session.announce_again(token);
                }
            }
        }
    }

    pub fn show(&mut self, ui: &mut Ui) {
        self.update(ui.ctx());
        if let Some(game) = &mut self.game {
            if game.session.status() == Status::Playing {
                if game.show(ui, &self.shared, &mut self.settings) {
                    self.leave(None);
                    self.lobby.refresh(ui.ctx());
                }
                return;
            }
            let contacting = game.session.status() == Status::Contacting;
            let text = match (game.session.hosted(), contacting) {
                (Some(_), _) => "Abriendo la sala…",
                (None, true) => "Buscando la sala…",
                (None, false) => "Conectando con el anfitrión…",
            };
            if waiting(ui, text) {
                self.leave(None);
            }
        } else if let Some((_, target)) = &self.captcha {
            let text = if let Target::Visit(_) = target {
                "Esta sala pide un captcha. En la ventana que se ha abierto pulsa Ok y resuélvelo"
            } else {
                "HaxBall pide un captcha para crear salas. Resuélvelo en la ventana que se ha abierto y pulsa el botón \
                 de enviar. La sala se abrirá sola"
            };
            if waiting(ui, text) {
                self.captcha = None;
            }
        } else {
            egui::Frame::new().inner_margin(Margin::same(16)).show(ui, |ui| self.show_home(ui));
        }
    }

    fn show_home(&mut self, ui: &mut Ui) {
        self.tabs(ui);
        ui.add_space(6.0);
        self.show_problem(ui);
        match self.tab {
            Tab::Options => self.options.show(ui, &mut self.settings, &self.shared, false),
            Tab::Rooms => {
                if let Some(choice) = self.lobby.show(ui, &mut self.settings) {
                    self.choose(choice);
                }
            }
        }
        self.ask_password(ui);
        self.ask_room(ui);
    }

    fn ask_room(&mut self, ui: &mut Ui) {
        let Some(create) = &mut self.create else { return };
        match create.show(ui, &mut self.settings) {
            Some(create::Outcome::Open) => {
                let password = std::mem::take(&mut create.password);
                self.create = None;
                self.host(password);
            }
            Some(create::Outcome::Cancel) => self.create = None,
            None => {}
        }
    }

    fn tabs(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            for (tab, name) in [(Tab::Rooms, "Salas"), (Tab::Options, "Ajustes")] {
                let text = RichText::new(name).font(theme::bold(16.0));
                if ui.selectable_label(self.tab == tab, text).clicked() && self.tab != tab {
                    self.tab = tab;
                    self.options.close(&self.shared);
                    self.save();
                    self.lobby.refresh(ui.ctx());
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if self.settings.profiles.len() > 1 {
                    let settings = &mut self.settings;
                    ComboBox::from_id_salt("quien").selected_text(title(settings.profile())).show_ui(ui, |ui| {
                        for (i, profile) in settings.profiles.iter().enumerate() {
                            ui.selectable_value(&mut settings.current, i, title(profile));
                        }
                    });
                } else {
                    let nick = &mut self.settings.profile_mut().nick;
                    ui.add(TextEdit::singleline(nick).char_limit(MAX_NICK).hint_text("Tu nick").desired_width(180.0));
                }
                if self.settings.profile().nick.trim().is_empty() {
                    ui.colored_label(theme::GOLD, "Escribe tu nick para poder entrar");
                } else {
                    ui.weak("Juegas como");
                }
            });
        });
    }

    fn show_problem(&mut self, ui: &mut Ui) {
        let Some(problem) = &self.problem else { return };
        let (mut again, mut dismiss) = (false, false);
        egui::Frame::new().fill(theme::RAISED).corner_radius(6).inner_margin(Margin::symmetric(12, 8)).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(theme::BAD, &problem.text);
                if problem.retry && self.last.is_some() {
                    let visit = matches!(self.last, Some(Target::Visit(_)));
                    again = ui.button(if visit { "Volver a entrar" } else { "Volver a intentarlo" }).clicked();
                }
                dismiss = ui.button("Cerrar aviso").clicked();
            });
        });
        if dismiss {
            self.problem = None;
        }
        if let (true, Some(target)) = (again, self.last.clone()) {
            self.go(target, None);
        }
    }

    fn choose(&mut self, choice: Choice) {
        self.problem = None;
        match choice {
            Choice::Create => {
                if self.settings.room_name.trim().is_empty() {
                    self.settings.room_name = match self.settings.profile().nick.trim() {
                        "" => "Mi sala".into(),
                        nick => format!("Sala de {nick}"),
                    };
                }
                self.create = Some(Create::default());
            }
            Choice::Link(room) => {
                self.enter(Visit { room, name: String::new(), password: None, token: None });
            }
            Choice::Room { id, name, password } => {
                let visit = Visit { room: id, name, password: None, token: None };
                if password {
                    self.asking = Some((visit, String::new()));
                } else {
                    self.enter(visit);
                }
            }
        }
    }

    fn ask_password(&mut self, ui: &mut Ui) {
        let Some((visit, typed)) = &mut self.asking else { return };
        let (mut go, mut cancel) = (false, ui.input(|i| i.key_pressed(Key::Escape)));
        egui::Window::new("Contraseña")
            .title_bar(false)
            .resizable(false)
            .collapsible(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ui.ctx(), |ui| {
                ui.set_width(320.0);
                ui.label(RichText::new(if visit.name.is_empty() { "Sala privada" } else { &visit.name }).strong());
                let label = ui.label("Contraseña");
                let edit = ui
                    .add(TextEdit::singleline(typed).password(true).char_limit(30).desired_width(f32::INFINITY))
                    .labelled_by(label.id);
                if ui.memory(|m| m.focused().is_none()) && !edit.lost_focus() {
                    edit.request_focus();
                }
                go = edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                ui.horizontal(|ui| {
                    let button = Button::new(RichText::new("Entrar").color(Color32::WHITE)).fill(theme::ACCENT);
                    go |= ui.add(button).clicked();
                    cancel |= ui.button("Cancelar").clicked();
                });
            });
        if go && !typed.is_empty() {
            let visit = Visit { password: Some(typed.clone()), ..visit.clone() };
            self.enter(visit);
        } else if cancel {
            (self.asking, self.problem) = (None, None);
        }
    }
}

/// Una espera que se puede cancelar.
fn waiting(ui: &mut Ui, text: &str) -> bool {
    let cancel = ui.vertical_centered(|ui| {
        ui.add_space(ui.available_height() * 0.4);
        ui.spinner();
        ui.label(text);
        ui.add_space(12.0);
        ui.button("Cancelar").clicked()
    });
    cancel.inner
}
