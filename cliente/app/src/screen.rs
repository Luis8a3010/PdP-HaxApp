//! Las dos pantallas: entrar en una sala y estar dentro.

use std::sync::{Arc, atomic::Ordering};

use egui::{
    Align, Align2, Button, Color32, FontId, Key, Label, Layout, Margin, Rect, RichText, ScrollArea, TextEdit, Ui,
    UiBuilder, pos2, vec2 as size,
};
use nucleo::{
    room::{Room, phase},
    stadium::{Team, vec2},
};
use red::{
    session::{Join, RoomId, Session, Status},
    sync::{Notice, Profile},
};

use crate::{
    Shared,
    camera::Camera,
    field,
    settings::{self, MAX_NICK, Settings, VIEW_WIDTH},
};

const CHAT_HEIGHT: f32 = 132.0;
const CHAT_LINES: usize = 100;
const MAX_CHAT: usize = nucleo::event::MAX_CHAT;

pub struct Screen {
    shared: Arc<Shared>,
    settings: Settings,
    link: String,
    password: String,
    /// Por qué se está de vuelta en la pantalla de entrada.
    problem: Option<String>,
    game: Option<Playing>,
}

/// Lo que solo existe mientras se está en una sala.
struct Playing {
    session: Arc<Session>,
    camera: Camera,
    log: Vec<(String, Color32)>,
    message: String,
    menu: bool,
    confirm_exit: bool,
    banner: Option<(String, Color32, f64)>,
}

impl Screen {
    pub fn new(shared: Arc<Shared>) -> Self {
        let settings = if shared.trial.is_some() { Settings::default() } else { Settings::load() };
        let mut screen =
            Self { shared, settings, link: String::new(), password: String::new(), problem: None, game: None };
        if let Some(trial) = screen.shared.trial.clone() {
            screen.settings.nick = "prueba".into();
            screen.enter(trial.join("prueba"));
        }
        screen
    }

    /// Si la partida se mueve y hay que dibujar sin parar.
    pub fn animated(&self) -> bool {
        self.game.is_some()
    }

    fn enter(&mut self, join: Join) {
        let session = Arc::new(Session::join(join));
        self.shared.set_session(Some(Arc::clone(&session)));
        self.shared.typing.store(false, Ordering::Relaxed);
        self.problem = None;
        self.game = Some(Playing {
            session,
            camera: Camera::default(),
            log: Vec::new(),
            message: String::new(),
            menu: false,
            confirm_exit: false,
            banner: None,
        });
    }

    fn leave(&mut self, problem: Option<String>) {
        self.shared.set_session(None);
        self.game = None;
        self.problem = problem;
        self.save();
    }

    pub fn save(&self) {
        if self.shared.trial.is_none() {
            self.settings.save();
        }
    }

    pub fn show(&mut self, ui: &mut Ui) {
        let Some(game) = &mut self.game else { return self.show_entry(ui) };
        match game.session.status() {
            Status::Ended(end) => {
                self.leave(Some(end.to_string()));
                self.show_entry(ui);
            }
            Status::Playing => {
                if game.show(ui, &self.shared, &mut self.settings) {
                    self.leave(None);
                }
            }
            status => {
                let text = if status == Status::Contacting {
                    "Buscando la sala…"
                } else {
                    "Conectando con el anfitrión…"
                };
                let cancel = ui.vertical_centered(|ui| {
                    ui.add_space(ui.available_height() * 0.4);
                    ui.spinner();
                    ui.label(text);
                    ui.add_space(12.0);
                    ui.button("Cancelar").clicked()
                });
                if cancel.inner {
                    self.leave(None);
                }
            }
        }
    }

    fn show_entry(&mut self, ui: &mut Ui) {
        ui.vertical_centered(|ui| {
            ui.add_space((ui.available_height() * 0.5 - 200.0).max(16.0));
            ui.set_max_width(380.0);
            ui.heading("Entrar en una sala");
            ui.add_space(16.0);
            ui.with_layout(Layout::top_down_justified(Align::Min), |ui| self.entry_form(ui));
        });
    }

    fn entry_form(&mut self, ui: &mut Ui) {
        let field = |ui: &mut Ui, name: &str, edit: TextEdit| {
            let label = ui.label(name);
            let response = ui.add(edit.margin(Margin::symmetric(8, 7))).labelled_by(label.id);
            ui.add_space(8.0);
            response
        };
        let link = field(
            ui,
            "Enlace de la sala",
            TextEdit::singleline(&mut self.link).hint_text("https://www.haxball.com/play?c=…"),
        );
        let nick = field(ui, "Nick", TextEdit::singleline(&mut self.settings.nick).char_limit(MAX_NICK));
        field(ui, "Avatar (opcional, 2 letras)", TextEdit::singleline(&mut self.settings.avatar).char_limit(2));
        let password = field(
            ui,
            "Contraseña (si la sala tiene)",
            TextEdit::singleline(&mut self.password).password(true).char_limit(30),
        );
        if let Some(problem) = &self.problem {
            ui.with_layout(Layout::top_down(Align::Min), |ui| {
                ui.colored_label(Color32::from_rgb(255, 150, 130), problem);
            });
            ui.add_space(8.0);
        }
        let submitted =
            [link, nick, password].iter().any(|r| r.lost_focus()) && ui.input(|i| i.key_pressed(Key::Enter));
        let button = ui.add_sized([ui.available_width(), 36.0], Button::new(RichText::new("Entrar").strong()));
        if submitted || button.clicked() {
            self.submit();
        }
    }

    fn submit(&mut self) {
        let nick = self.settings.nick.trim();
        if nick.is_empty() {
            self.problem = Some("Escribe un nick".into());
            return;
        }
        let Some(room) = RoomId::parse(&self.link) else {
            self.problem = Some("Ese enlace no es de una sala de HaxBall".into());
            return;
        };
        let avatar = self.settings.avatar.trim();
        let profile = Profile {
            name: nick.into(),
            // Sin bandera: elegirla llega con los perfiles.
            flag: "".into(),
            avatar: (!avatar.is_empty()).then(|| avatar.into()),
        };
        let password = Some(self.password.clone()).filter(|p| !p.is_empty());
        self.save();
        self.enter(Join { room, password, profile, identity: settings::identity(), servers: Default::default() });
    }
}

impl Playing {
    /// Devuelve si el jugador quiere salir.
    fn show(&mut self, ui: &mut Ui, shared: &Shared, settings: &mut Settings) -> bool {
        // Sin esto `egui` supone 60 imágenes por segundo al medir el tiempo entre dos.
        ui.ctx().request_repaint();
        // Antes de dibujar el chat: el Esc que lo cierra no debe abrir también el menú.
        let typing = shared.typing.load(Ordering::Relaxed);
        let now = ui.input(|i| i.time);
        for notice in self.session.take_notices() {
            self.note(&notice, now);
        }
        shared.about_to_draw();
        let Some((me, snapshot)) = self.session.snapshot() else { return false };
        let room = snapshot.simulate();

        let full = ui.max_rect();
        let split = (full.bottom() - CHAT_HEIGHT).max(full.top());
        let field_rect = Rect::from_min_max(full.min, pos2(full.right(), split));
        let chat_rect = Rect::from_min_max(pos2(full.left(), split), full.max);

        self.draw_field(ui, &room, me, field_rect, settings, now);
        ui.scope_builder(UiBuilder::new().max_rect(chat_rect.shrink(8.0)), |ui| self.chat(ui, shared));

        if !typing && ui.input(|i| i.key_pressed(Key::Escape)) {
            self.menu = !self.menu;
        }
        if self.menu || room.game.is_none() { self.show_menu(ui, &room, me, field_rect) } else { false }
    }

    fn draw_field(&mut self, ui: &mut Ui, room: &Room, me: i32, rect: Rect, settings: &mut Settings, now: f64) {
        let (wheel, inside) =
            ui.input(|i| (i.smooth_scroll_delta.y, i.pointer.hover_pos().is_some_and(|p| rect.contains(p))));
        if wheel != 0.0 && inside && !self.menu && room.game.is_some() {
            let width = settings.view_width * (-wheel / 400.0).exp();
            settings.view_width = width.clamp(*VIEW_WIDTH.start(), *VIEW_WIDTH.end());
        }
        // El mapa puede limitar cuánto se ve, para que nadie juegue con ventaja.
        let limit = f32::from(room.stadium.max_view_width);
        let width = if limit > 0.0 { settings.view_width.min(limit) } else { settings.view_width };
        let scale = rect.width() / width;
        let view = vec2(f64::from(width), f64::from(rect.height() / scale));
        let seconds = f64::from(ui.input(|i| i.stable_dt.min(0.1)));
        let camera = self.camera.follow(room, me, view, seconds);

        let painter = ui.painter_at(rect);
        field::draw(&painter, room, me, camera, scale);
        field::score(&painter, room);
        let Some(game) = &room.game else { return };
        let (middle, high) = (rect.center(), pos2(rect.center().x, rect.top() + rect.height() * 0.25));
        if game.pause > 0 {
            field::label(&painter, middle, "PAUSA", 44.0, Color32::WHITE);
        } else if let Some((text, color, until)) = &self.banner
            && now < *until
        {
            field::label(&painter, high, text, 40.0, *color);
        } else if game.phase == phase::KICKOFF && room.player(me).is_some_and(|p| p.team == Team::Spectators) {
            field::label(&painter, high, "Saque", 24.0, Color32::from_white_alpha(200));
        }
        let health = self.session.health();
        let fps = 1.0 / ui.input(|i| i.stable_dt).max(0.001);
        let mut text = format!("{:.0} ms · {fps:.0} FPS", health.ping);
        let mut color = Color32::from_white_alpha(170);
        if health.desynced {
            text = format!("Desincronizado · {text}");
            color = Color32::from_rgb(255, 150, 130);
        }
        painter.text(rect.right_top() + size(-10.0, 10.0), Align2::RIGHT_TOP, text, FontId::proportional(13.0), color);
    }

    fn chat(&mut self, ui: &mut Ui, shared: &Shared) {
        ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
            let edit = TextEdit::singleline(&mut self.message)
                .hint_text("Enter para escribir · Esc para equipos y salir")
                .char_limit(MAX_CHAT)
                .desired_width(f32::INFINITY);
            let response = ui.add(edit);
            if response.gained_focus() {
                shared.typing.store(true, Ordering::Relaxed);
            }
            if response.lost_focus() {
                let send = ui.input(|i| i.key_pressed(Key::Enter));
                if send && !self.message.trim().is_empty() {
                    self.session.chat(self.message.trim());
                }
                if send {
                    self.message.clear();
                }
                shared.typing.store(false, Ordering::Relaxed);
            } else if shared.typing.load(Ordering::Relaxed) && !response.has_focus() {
                response.request_focus();
            }
            ui.with_layout(Layout::top_down(Align::Min), |ui| {
                ScrollArea::vertical().stick_to_bottom(true).auto_shrink(false).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    for (text, color) in &self.log {
                        ui.add(Label::new(RichText::new(text).color(*color)).wrap());
                    }
                });
            });
        });
    }

    fn show_menu(&mut self, ui: &mut Ui, room: &Room, me: i32, rect: Rect) -> bool {
        let mut leave = false;
        egui::Window::new("Equipos")
            .title_bar(false)
            .resizable(false)
            .collapsible(false)
            .anchor(Align2::CENTER_CENTER, rect.center() - ui.max_rect().center())
            .show(ui.ctx(), |ui| {
                let name = room.name.as_ref().map(ToString::to_string).unwrap_or_default();
                ui.vertical_centered(|ui| ui.heading(name));
                if room.game.is_none() {
                    ui.vertical_centered(|ui| ui.weak("La partida no ha empezado"));
                }
                ui.add_space(8.0);
                ui.columns(3, |columns| {
                    let teams = [(Team::Red, "Rojo"), (Team::Spectators, "Espectadores"), (Team::Blue, "Azul")];
                    for (ui, (team, name)) in columns.iter_mut().zip(teams) {
                        ui.set_min_width(150.0);
                        self.team(ui, room, me, team, name);
                    }
                });
                ui.add_space(8.0);
                if !room.player(me).is_some_and(|p| p.admin) {
                    if room.teams_locked {
                        ui.weak("Equipos cerrados: solo los cambia un administrador");
                    } else if room.game.is_some() {
                        ui.weak("Con la partida en marcha solo un administrador cambia los equipos");
                    }
                }
                ui.horizontal(|ui| {
                    if room.game.is_some() && ui.button("Volver a la partida").clicked() {
                        self.menu = false;
                    }
                    if !self.confirm_exit {
                        self.confirm_exit = ui.button("Salir de la sala").clicked();
                    } else {
                        ui.label("¿Seguro?");
                        leave = ui.button("Sí, salir").clicked();
                        if ui.button("No").clicked() {
                            self.confirm_exit = false;
                        }
                    }
                });
            });
        leave
    }

    fn team(&self, ui: &mut Ui, room: &Room, me: i32, team: Team, name: &str) {
        let own = room.player(me);
        let free = own.is_some_and(|p| p.admin) || !room.teams_locked && room.game.is_none();
        let allowed = free && own.is_some_and(|p| p.team != team);
        let button = Button::new(RichText::new(name).color(field::team_color(team)).strong());
        if ui.add_enabled(allowed, button.min_size(size(150.0, 30.0))).clicked() {
            self.session.set_team(team);
        }
        ScrollArea::vertical().id_salt(name).max_height(240.0).auto_shrink([false, true]).show(ui, |ui| {
            for player in room.players.iter().filter(|p| p.team == team) {
                let mut text = player.name.as_ref().map(ToString::to_string).unwrap_or_default();
                if player.admin {
                    text.push_str(" ★");
                }
                let mut text = RichText::new(text);
                if player.id == me {
                    text = text.strong();
                }
                ui.add(Label::new(text).truncate());
            }
        });
    }

    fn note(&mut self, notice: &Notice, now: f64) {
        if let Some((text, color)) = line(notice) {
            self.log.push((text, color));
            let extra = self.log.len().saturating_sub(CHAT_LINES);
            self.log.drain(..extra);
        }
        if let Some((text, color)) = banner(notice) {
            self.banner = Some((text, color, now + 2.5));
        }
    }
}

fn team_name(team: Team) -> &'static str {
    match team {
        Team::Red => "rojo",
        Team::Blue => "azul",
        Team::Spectators => "espectadores",
    }
}

fn banner(notice: &Notice) -> Option<(String, Color32)> {
    let (text, team) = match notice {
        Notice::Goal(team) => ("Gol", team),
        Notice::Won(team) => ("Gana", team),
        _ => return None,
    };
    Some((format!("{text} {}", team_name(*team)), field::team_color(*team)))
}

/// Cómo se cuenta cada cosa en el chat.
fn line(notice: &Notice) -> Option<(String, Color32)> {
    let quiet = Color32::from_gray(160);
    let bad = Color32::from_rgb(255, 150, 130);
    Some(match notice {
        Notice::Chat { from, team, text } => (format!("{from}: {text}"), field::team_color(*team)),
        Notice::Announcement { text, color, .. } => (text.clone(), field::rgb(*color)),
        Notice::Joined(name) => (format!("{name} ha entrado"), quiet),
        Notice::Left { name, reason, ban } => match reason {
            None => (format!("{name} ha salido"), quiet),
            Some(reason) => {
                let what = if *ban { "ha sido vetado" } else { "ha sido expulsado" };
                let reason = if reason.is_empty() { String::new() } else { format!(": {reason}") };
                (format!("{name} {what}{reason}"), quiet)
            }
        },
        Notice::Moved { name, team: Team::Spectators } => (format!("{name} pasa a espectadores"), quiet),
        Notice::Moved { name, team } => (format!("{name} pasa al equipo {}", team_name(*team)), quiet),
        Notice::GameStarted => ("Empieza la partida".into(), quiet),
        Notice::GameStopped => ("Partida detenida".into(), quiet),
        Notice::Goal(team) => (format!("Gol del equipo {}", team_name(*team)), field::team_color(*team)),
        Notice::Won(team) => (format!("Gana el equipo {}", team_name(*team)), field::team_color(*team)),
        Notice::Desynced(true) => ("Tu partida ya no coincide con la del anfitrión. Sal y vuelve a entrar".into(), bad),
        Notice::Desynced(false) => ("Tu partida vuelve a coincidir con la del anfitrión".into(), quiet),
    })
}
