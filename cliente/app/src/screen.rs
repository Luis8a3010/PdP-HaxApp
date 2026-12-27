//! Qué pantalla toca: la lista de salas, los ajustes, el captcha o la partida.

use std::{
    sync::{Arc, atomic::Ordering},
    time::Duration,
};

use egui::{Align, Align2, Button, Color32, ComboBox, Key, Layout, Margin, RichText, TextEdit, Ui};
use red::{
    identity::Identity,
    session::{End, Join, Rejection, RoomId, Servers, Session, Status},
    sync::Profile,
};

use crate::{
    Shared,
    captcha::{Captcha, Outcome},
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
    captcha: Option<(Captcha, Visit)>,
    last: Option<Visit>,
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
            captcha: None,
            last: None,
            game: None,
            saving: Saving::new(folder),
        };
        if let Some(trial) = screen.shared.trial.clone() {
            screen.settings.profile_mut().nick = "prueba".into();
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

    fn enter(&mut self, visit: Visit) {
        let nick = self.settings.profile().nick.trim().to_owned();
        if nick.is_empty() {
            self.problem = Some(Problem { text: "Escribe un nick antes de entrar".into(), retry: false });
            return;
        }
        self.save();
        let trial = self.shared.trial.is_some();
        let identity = if trial { Ok(Identity::generate()) } else { settings::identity(self.settings.profile().id) };
        let unknown = identity.is_err();
        let avatar = self.settings.profile().avatar.trim();
        let session = Arc::new(Session::join(Join {
            room: visit.room.clone(),
            password: visit.password.clone(),
            profile: Profile {
                name: nick.as_str().into(),
                flag: self.lobby.flag().into(),
                avatar: (!avatar.is_empty()).then(|| avatar.into()),
            },
            // Mejor entrar con una clave de un solo uso que no poder jugar, pero diciéndolo.
            identity: identity.unwrap_or_else(|_| Identity::generate()),
            servers: self.servers(),
            token: visit.token.clone(),
            record_matches: self.settings.record_matches,
            extrapolation: self.settings.extrapolation,
        }));
        self.shared.set_session(Some(Arc::clone(&session)));
        self.shared.typing.store(false, Ordering::Relaxed);
        let mut game = Playing::new(session, visit.room.clone(), visit.name.clone(), &self.settings);
        if unknown {
            game.chat.say("Windows no dejó leer tu clave: entras con una temporal y la sala no te reconocerá");
        }
        (self.problem, self.asking) = (None, None);
        self.last = Some(visit);
        self.game = Some(game);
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
        let (Some(end), Some(mut visit)) = (end, self.last.clone()) else { return };
        let text = end.to_string();
        match end {
            // Con permiso y todo la sala lo vuelve a pedir: no se insiste solo.
            End::Rejected(Rejection::Captcha) if visit.token.is_none() => {
                let nick = self.settings.profile().nick.trim();
                self.captcha = Some((Captcha::open(&self.servers().origin, &visit.room, nick), visit));
            }
            End::Rejected(Rejection::WrongPassword) => {
                let typed = visit.password.take().unwrap_or_default();
                let text = if typed.is_empty() { "La sala pide contraseña".into() } else { text };
                self.problem = Some(Problem { text, retry: false });
                visit.token = None;
                self.asking = Some((visit, typed));
            }
            _ => {
                if let Some(last) = &mut self.last {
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
            if let Status::Ended(end) = game.session.status() {
                self.leave(Some(end));
                self.lobby.refresh(context);
            }
        }
        if let Some((captcha, visit)) = &mut self.captcha {
            let problem = match captcha.poll() {
                Outcome::Waiting => {
                    context.request_repaint_after(Duration::from_millis(100));
                    return;
                }
                Outcome::Token(token) => {
                    let visit = Visit { token: Some(token), ..visit.clone() };
                    self.captcha = None;
                    return self.enter(visit);
                }
                Outcome::Closed => "No se resolvió el captcha",
                Outcome::Unavailable => {
                    "No se pudo abrir la ventana del captcha. Hace falta Microsoft Edge WebView2, que es gratuito. \
                     Las demás salas funcionan igual"
                }
            };
            self.captcha = None;
            self.problem = Some(Problem { text: problem.into(), retry: true });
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
            let text = if contacting { "Buscando la sala…" } else { "Conectando con el anfitrión…" };
            if waiting(ui, text) {
                self.leave(None);
            }
        } else if self.captcha.is_some() {
            if waiting(ui, "Esta sala pide un captcha. En la ventana que se ha abierto pulsa Ok y resuélvelo") {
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
                    again = ui.button("Volver a entrar").clicked();
                }
                dismiss = ui.button("Cerrar aviso").clicked();
            });
        });
        if dismiss {
            self.problem = None;
        }
        if let (true, Some(visit)) = (again, self.last.clone()) {
            self.enter(visit);
        }
    }

    fn choose(&mut self, choice: Choice) {
        self.problem = None;
        match choice {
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
