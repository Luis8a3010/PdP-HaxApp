//! Lo que se ve y se oye dentro de una sala.

use std::{
    path::PathBuf,
    sync::{Arc, atomic::Ordering},
    time::Instant,
};

use egui::{
    Align2, Button, Color32, CursorIcon, FontId, Key, Label, Rect, RichText, ScrollArea, Sense, Ui, UiBuilder, pos2,
    vec2 as size,
};
use nucleo::{
    event::Action,
    room::{Room, phase},
    stadium::{Team, vec2},
};
use red::{
    session::{RoomId, Session},
    sync::Notice,
};

use crate::{
    Shared,
    admin::Admin,
    camera::Camera,
    chat::{Chat, Entry, Style, mentions},
    field,
    options::Options,
    recordings::Saving,
    settings::{CHAT_HEIGHT, Settings, VIEW_WIDTH},
    sound::{Audio, Sound},
    theme,
};

pub struct Playing {
    pub session: Arc<Session>,
    /// `None` si es propia: su enlace lo sabe la sesión, y puede cambiar.
    room: Option<RoomId>,
    /// El último enlace que se ha contado en el chat.
    announced: Option<RoomId>,
    pub admin: Admin,
    /// Nombre de la sala, para las grabaciones.
    name: String,
    camera: Camera,
    pub chat: Chat,
    audio: Audio,
    menu: bool,
    options: Option<Options>,
    confirm_exit: bool,
    banner: Option<(String, Color32, Instant)>,
    /// Lo que la sala sabe: si se escribe, si se graba sola y la extrapolación.
    told: (bool, bool, i32),
}

impl Playing {
    pub fn new(session: Arc<Session>, room: Option<RoomId>, name: String, maps: PathBuf, settings: &Settings) -> Self {
        Self {
            session,
            room,
            announced: None,
            admin: Admin::new(maps),
            name,
            camera: Camera::default(),
            chat: Chat::default(),
            audio: Audio::open(),
            menu: false,
            options: None,
            confirm_exit: false,
            banner: None,
            told: (false, settings.record_matches, settings.extrapolation),
        }
    }

    /// Lo que hay que atender aunque la ventana esté minimizada.
    pub fn update(&mut self, settings: &Settings, saving: &mut Saving) {
        for notice in self.session.take_notices() {
            self.note(&notice, settings);
        }
        self.announce();
        for recording in self.session.take_recordings() {
            saving.save(recording, &self.name);
        }
        for saved in saving.finished() {
            match saved {
                Ok(file) => self.chat.say(format!("Grabación guardada: {file}")),
                Err(error) => {
                    self.chat.add(format!("No se pudo guardar la grabación: {error}"), theme::BAD, Style::default());
                }
            }
        }
    }

    pub fn toggle_recording(&mut self) {
        if self.session.health().recording {
            self.session.stop_recording();
        } else {
            self.session.start_recording();
            self.chat.say("Grabando. F9 para terminar");
        }
    }

    /// Cuenta en el chat el enlace de la sala propia cuando se abre, y si cambia.
    fn announce(&mut self) {
        let Some(link) = self.session.hosted().and_then(|h| h.room) else { return };
        if self.announced.as_ref() != Some(&link) {
            let text =
                if self.announced.is_some() { "El enlace de tu sala ha cambiado" } else { "Tu sala está abierta" };
            self.chat.say(format!("{text}: {}", address(&link)));
            self.announced = Some(link);
        }
    }

    pub fn toggle_pause(&self) {
        let Some((me, snapshot)) = self.session.snapshot() else { return };
        let room = snapshot.simulate();
        if let Some(game) = &room.game
            && room.player(me).is_some_and(|p| p.admin)
        {
            self.session.command(&Action::Pause(!game.is_paused()));
        }
    }

    /// Devuelve si el jugador quiere salir.
    pub fn show(&mut self, ui: &mut Ui, shared: &Shared, settings: &mut Settings) -> bool {
        // Sin esto `egui` supone 60 imágenes por segundo al medir el tiempo entre dos.
        ui.ctx().request_repaint();
        // Antes de dibujar el chat: el Esc que lo cierra no debe abrir también el menú.
        let was_typing = shared.typing.load(Ordering::Relaxed);
        shared.about_to_draw();
        let Some((me, snapshot)) = self.session.snapshot() else { return false };
        let room = snapshot.simulate();
        if let Some(name) = &room.name {
            self.name = name.to_string();
        }
        self.audio.set(settings.volume, if settings.crowd_sound { excitement(&room) } else { 0.0 });

        let full = ui.max_rect();
        let split = (full.bottom() - settings.chat_height).max(full.top() + full.height() * 0.3);
        let field_rect = Rect::from_min_max(full.min, pos2(full.right(), split));
        let chat_rect = Rect::from_min_max(pos2(full.left(), split), full.max);
        self.draw_field(ui, &room, me, field_rect, settings);
        divider(ui, full, split, settings);

        let mut typing = was_typing;
        let names: Vec<_> = room
            .players
            .iter()
            .filter(|p| p.id != me)
            .filter_map(|p| p.name.as_ref())
            .map(ToString::to_string)
            .collect();
        let builder = UiBuilder::new().max_rect(chat_rect.shrink(8.0));
        let entry = ui.scope_builder(builder, |ui| self.chat.show(ui, &mut typing, &names)).inner;
        if let Some(entry) = entry {
            self.run(entry, &room, me, settings);
        }
        if typing != was_typing {
            shared.typing.store(typing, Ordering::Relaxed);
        }
        self.tell(typing, settings);

        if self.options.is_some() {
            // Mientras se espera una tecla, Esc solo cancela esa espera.
            let waiting = shared.capturing.load(Ordering::Relaxed);
            if !waiting && !was_typing && ui.input(|i| i.key_pressed(Key::Escape))
                || self.show_options(ui, shared, settings)
            {
                self.options.take().unwrap_or_default().close(shared);
                shared.changing.store(false, Ordering::Relaxed);
                if shared.trial.is_none() {
                    settings.save();
                }
            }
            return false;
        }
        let admin = room.player(me).is_some_and(|p| p.admin);
        if !was_typing && ui.input(|i| i.key_pressed(Key::Escape)) {
            if self.admin.busy() {
                self.admin.cancel();
            } else {
                self.menu = !self.menu;
                self.confirm_exit = false;
            }
        }
        if admin {
            self.admin.take_dropped(ui);
        } else {
            self.admin.cancel();
        }
        let leave = (self.menu || room.game.is_none()) && self.show_menu(ui, &room, me, field_rect, shared);
        if let Some(news) = self.admin.windows(ui, &room, &self.session) {
            self.chat.say(news);
        }
        // Mientras se escribe un motivo o se busca un mapa, las teclas no mueven.
        shared.changing.store(self.admin.busy() || self.options.is_some(), Ordering::Relaxed);
        leave
    }

    /// Cuenta a la sala lo que ha cambiado aquí.
    fn tell(&mut self, typing: bool, settings: &Settings) {
        let now = (typing, settings.record_matches, settings.extrapolation);
        if now.0 != self.told.0 {
            self.session.typing(now.0);
        }
        if now.1 != self.told.1 {
            self.session.record_matches(now.1);
        }
        if now.2 != self.told.2 {
            self.session.set_extrapolation(now.2);
        }
        self.told = now;
    }

    fn run(&mut self, entry: Entry, room: &Room, me: i32, settings: &mut Settings) {
        let forbidden = match entry {
            Entry::Admin(_) if !room.player(me).is_some_and(|p| p.admin) => "Eso solo lo puede hacer un administrador",
            Entry::Password(_) | Entry::Captcha(_) | Entry::ClearBans if self.session.hosted().is_none() => {
                "Eso solo lo puede hacer quien creó la sala"
            }
            _ => "",
        };
        if !forbidden.is_empty() {
            return self.chat.say(forbidden);
        }
        match entry {
            Entry::Admin(action) => {
                self.session.command(&action);
                self.chat.say("Hecho");
            }
            Entry::Password(password) => {
                self.session.set_password(password.as_deref());
                self.chat.say(if password.is_some() {
                    "Contraseña cambiada"
                } else {
                    "La sala ya no tiene contraseña"
                });
            }
            Entry::Captcha(wanted) => {
                self.session.set_captcha(wanted);
                self.chat.say(if wanted { "Se pedirá un captcha para entrar" } else { "Ya no se pide captcha" });
            }
            Entry::ClearBans => {
                self.session.clear_bans();
                self.chat.say("Los vetados pueden volver a entrar");
            }
            Entry::SaveMap => self.save_map(room),
            Entry::Say(text) => self.session.chat(&text),
            Entry::Avatar(avatar) => {
                self.session.set_avatar(avatar.as_deref());
                self.chat.say(if avatar.is_some() { "Avatar cambiado" } else { "Avatar quitado" });
                settings.profile_mut().avatar = avatar.unwrap_or_default();
            }
            Entry::Extrapolation(ms) => {
                settings.extrapolation = ms;
                self.chat.say(format!("Extrapolación: {ms} ms"));
            }
            Entry::Explain(text) => self.chat.say(text),
        }
    }

    fn save_map(&mut self, room: &Room) {
        match self.admin.save_map(room) {
            Ok(file) => self.chat.say(format!("Mapa guardado: {file}")),
            Err(problem) => self.chat.add(problem, theme::BAD, Style::default()),
        }
    }

    fn draw_field(&mut self, ui: &mut Ui, room: &Room, me: i32, rect: Rect, settings: &mut Settings) {
        let (wheel, inside) =
            ui.input(|i| (i.smooth_scroll_delta.y, i.pointer.hover_pos().is_some_and(|p| rect.contains(p))));
        if wheel != 0.0 && inside && !self.menu && self.options.is_none() && room.game.is_some() {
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
        self.draw_health(ui, &painter, rect);
        let Some(game) = &room.game else { return };
        let (middle, high) = (rect.center(), pos2(rect.center().x, rect.top() + rect.height() * 0.25));
        if game.pause > 0 {
            field::label(&painter, middle, "PAUSA", 44.0, Color32::WHITE);
        } else if let Some((text, color, until)) = &self.banner
            && Instant::now() < *until
        {
            field::label(&painter, high, text, 40.0, *color);
        } else if game.phase == phase::KICKOFF && room.player(me).is_some_and(|p| p.team == Team::Spectators) {
            field::label(&painter, high, "Saque", 24.0, Color32::from_white_alpha(200));
        }
    }

    fn draw_health(&self, ui: &Ui, painter: &egui::Painter, rect: Rect) {
        let health = self.session.health();
        let fps = 1.0 / ui.input(|i| i.stable_dt).max(0.001);
        let mut text = format!("{:.0} ms · {fps:.0} FPS", health.ping);
        let mut color = Color32::from_white_alpha(170);
        if health.desynced {
            text = format!("Desincronizado · {text}");
            color = theme::BAD;
        }
        let corner = rect.right_top() + size(-10.0, 10.0);
        let drawn = painter.text(corner, Align2::RIGHT_TOP, text, FontId::proportional(13.0), color);
        if health.recording {
            let at = drawn.left_center() - size(12.0, 0.0);
            painter.circle_filled(at, 5.0, Color32::from_rgb(235, 70, 60));
        }
    }

    fn show_options(&mut self, ui: &mut Ui, shared: &Shared, settings: &mut Settings) -> bool {
        let Some(options) = &mut self.options else { return false };
        let mut done = false;
        let screen = ui.max_rect();
        egui::Window::new("Ajustes")
            .collapsible(false)
            .resizable(false)
            .title_bar(false)
            .anchor(Align2::CENTER_CENTER, size(0.0, 0.0))
            .show(ui.ctx(), |ui| {
                ui.set_width((screen.width() - 80.0).min(660.0));
                ui.set_max_height(screen.height() - 90.0);
                ui.horizontal(|ui| {
                    ui.heading("Ajustes");
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        done = ui.button("Listo").clicked();
                    });
                });
                options.show(ui, settings, shared, true);
            });
        done
    }

    fn show_menu(&mut self, ui: &mut Ui, room: &Room, me: i32, rect: Rect, shared: &Shared) -> bool {
        let mut leave = false;
        let admin = room.player(me).is_some_and(|p| p.admin);
        let own = self.session.hosted();
        // Con los mandos de administrador no cabe solo sobre la cancha.
        let screen = ui.max_rect();
        let middle = if admin { screen.center() } else { rect.center() };
        let others = if own.is_some() { 370.0 } else { 330.0 };
        let list = if admin { (screen.height() - others).clamp(50.0, 240.0) } else { 240.0 };
        egui::Window::new("Equipos")
            .title_bar(false)
            .resizable(false)
            .collapsible(false)
            .anchor(Align2::CENTER_CENTER, middle - screen.center())
            // En una ventana pequeña no cabe entero.
            .show(ui.ctx(), |ui| {
                let area = ScrollArea::vertical().max_height(screen.height() - 30.0);
                area.min_scrolled_height(screen.height() - 30.0).show(ui, |ui| {
                    ui.vertical_centered(|ui| ui.heading(&self.name));
                    if room.game.is_none() {
                        ui.vertical_centered(|ui| ui.weak("La partida no ha empezado"));
                    }
                    ui.add_space(8.0);
                    if admin {
                        Admin::team_tools(ui, room, &self.session);
                    }
                    ui.columns(3, |columns| {
                        let teams = [(Team::Red, "Rojo"), (Team::Spectators, "Espectadores"), (Team::Blue, "Azul")];
                        for (ui, (team, name)) in columns.iter_mut().zip(teams) {
                            ui.set_min_width(170.0);
                            self.team(ui, room, me, team, name, list);
                        }
                    });
                    ui.add_space(8.0);
                    if admin {
                        self.admin.game_tools(ui, room, &self.session);
                        self.admin.own_room(ui, &self.session);
                        ui.separator();
                    } else {
                        if room.teams_locked {
                            ui.weak("Equipos cerrados: solo los cambia un administrador");
                        } else if room.game.is_some() {
                            ui.weak("Con la partida en marcha solo un administrador cambia los equipos");
                        }
                    }
                    ui.horizontal(|ui| {
                        if self.confirm_exit {
                            let (question, yes) = if own.is_some() {
                                ("¿Cerrar la sala? Saldrán todos", "Sí, cerrarla")
                            } else {
                                ("¿Salir de la sala?", "Sí, salir")
                            };
                            ui.label(question);
                            leave = ui.button(yes).clicked();
                            if ui.button("No").clicked() {
                                self.confirm_exit = false;
                            }
                            return;
                        }
                        if room.game.is_some() && ui.button("Volver").clicked() {
                            self.menu = false;
                        }
                        let recording = self.session.health().recording;
                        if ui.button(if recording { "Dejar de grabar" } else { "Grabar" }).on_hover_text("F9").clicked()
                        {
                            self.toggle_recording();
                        }
                        let link = self.room.clone().or(own.as_ref().and_then(|h| h.room.clone()));
                        if let Some(link) = link
                            && ui.button("Copiar enlace").clicked()
                        {
                            ui.ctx().copy_text(address(&link));
                            self.chat.say("Enlace de la sala copiado");
                        }
                        if room.stadium.builtin.is_none()
                            && ui.button("Guardar mapa").on_hover_text("En tu carpeta de mapas").clicked()
                        {
                            self.save_map(room);
                        }
                        if ui.button("Ajustes").clicked() {
                            self.options = Some(Options::default());
                            // Las teclas dejan de mover mientras se cambian.
                            shared.changing.store(true, Ordering::Relaxed);
                        }
                        self.confirm_exit =
                            ui.button(if own.is_some() { "Cerrar la sala" } else { "Salir de la sala" }).clicked();
                    });
                });
            });
        leave
    }

    fn team(&mut self, ui: &mut Ui, room: &Room, me: i32, team: Team, name: &str, height: f32) {
        let own = room.player(me);
        let admin = own.is_some_and(|p| p.admin);
        let free = admin || !room.teams_locked && room.game.is_none();
        let allowed = free && own.is_some_and(|p| p.team != team);
        let button = Button::new(RichText::new(name).color(field::team_color(team)).strong());
        if ui.add_enabled(allowed, button.min_size(size(170.0, 30.0))).clicked() {
            self.session.set_team(team);
        }
        let top = ui.min_rect().left_top();
        let mut order = None;
        ScrollArea::vertical().id_salt(name).max_height(height).auto_shrink([false, true]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.spacing_mut().interact_size.y = 24.0;
            for player in room.players.iter().filter(|p| p.team == team) {
                let mut text = player.name.as_ref().map(ToString::to_string).unwrap_or_default();
                if player.admin {
                    text.push_str(" ★");
                }
                let mut text = RichText::new(text);
                if player.id == me {
                    text = text.font(theme::bold(14.5));
                }
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(RichText::new(player.ping.to_string()).small().color(theme::QUIET));
                        let flag = player.flag.as_ref().map(|f| f.to_string().to_uppercase()).unwrap_or_default();
                        ui.label(RichText::new(flag).small().color(theme::QUIET));
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            if !admin {
                                ui.add(Label::new(text).truncate());
                                return;
                            }
                            let label = Label::new(text).truncate().selectable(false);
                            let label = ui.add(label.sense(Sense::click_and_drag()));
                            let label = label.on_hover_cursor(CursorIcon::PointingHand);
                            order = self.admin.player(&label, player, me).or(order.take());
                        });
                    });
                });
            }
        });
        if admin {
            // Las tres columnas valen enteras, también la de un equipo vacío.
            let tallest = (room.players.len() as f32 * 24.0).max(60.0).min(height) + 40.0;
            let column = Rect::from_min_size(top, size(ui.available_width(), tallest));
            // Y miden lo mismo para que la ventana no salte bajo el ratón al mover a alguien.
            ui.add_space((column.bottom() - ui.min_rect().bottom()).max(0.0));
            order = Admin::drop_zone(ui, column, team).or(order);
        }
        if let Some(order) = order {
            self.session.command(&order);
        }
    }

    fn note(&mut self, notice: &Notice, settings: &Settings) {
        let mention = matches!(notice, Notice::Chat { text, .. } if mentions(text, settings.profile().nick.trim()));
        if let Some((text, color, mut style)) = line(notice) {
            style.mention = mention;
            self.chat.add(text, color, style);
        }
        if let Some((text, color)) = banner(notice) {
            self.banner = Some((text, color, Instant::now() + std::time::Duration::from_millis(2500)));
        }
        if let Some(sound) = sound(notice, mention, settings) {
            self.audio.play(sound);
        }
    }
}

fn address(room: &RoomId) -> String {
    format!("https://www.haxball.com/play?c={}", room.as_str())
}

/// La raya entre la cancha y el chat: se arrastra para cambiar su alto.
fn divider(ui: &mut Ui, full: Rect, split: f32, settings: &mut Settings) {
    let rect = Rect::from_min_max(pos2(full.left(), split - 3.0), pos2(full.right(), split + 4.0));
    let response =
        ui.interact(rect, ui.scope_id().with("alto-chat"), Sense::drag()).on_hover_cursor(CursorIcon::ResizeVertical);
    if response.dragged() {
        let height = settings.chat_height - response.drag_delta().y;
        settings.chat_height = height.clamp(*CHAT_HEIGHT.start(), *CHAT_HEIGHT.end());
    }
    let color = if response.hovered() || response.dragged() { theme::ACCENT } else { theme::RAISED };
    ui.painter().hline(full.x_range(), split, (1.5, color));
}

/// Cuánto ruge el público: más cuanto más cerca está la pelota de una portería.
fn excitement(room: &Room) -> f32 {
    let Some(ball) = room.game.as_ref().and_then(|g| g.discs.first()) else { return 0.0 };
    let goals = room.stadium.goals.iter().map(|goal| (goal.p0 + goal.p1) * 0.5);
    let nearest = goals
        .map(|goal| {
            let away = goal - ball.pos;
            away.dot(away).sqrt()
        })
        .fold(f64::INFINITY, f64::min);
    let reach = room.stadium.width.max(1.0) * 0.6;
    let close = (1.0f64 - nearest / reach).clamp(0.0, 1.0) as f32;
    if close.is_finite() { 0.25 + 1.6 * close * close } else { 0.0 }
}

fn sound(notice: &Notice, mention: bool, settings: &Settings) -> Option<Sound> {
    let chat = settings.chat_sound.then_some(Sound::Chat);
    let highlight = if settings.mention_sound { Some(Sound::Mention) } else { chat };
    match notice {
        Notice::Kick => Some(Sound::Kick),
        Notice::Goal(_) => Some(Sound::Goal),
        Notice::Joined(_) => Some(Sound::Join),
        Notice::Left { .. } => Some(Sound::Leave),
        Notice::Chat { .. } => {
            if mention {
                highlight
            } else {
                chat
            }
        }
        // El anuncio dice cómo quiere sonar: 0 nada, 1 normal, 2 llamando la atención.
        Notice::Announcement { sound: 1, .. } => chat,
        Notice::Announcement { sound: 2, .. } => highlight,
        _ => None,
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
fn line(notice: &Notice) -> Option<(String, Color32, Style)> {
    let quiet = theme::QUIET;
    let (text, color) = match notice {
        Notice::Chat { from, team, text } => (format!("{from}: {text}"), field::team_color(*team)),
        Notice::Announcement { text, color, style, .. } => {
            return Some((text.clone(), field::rgb(*color), Style::from_protocol(*style)));
        }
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
        Notice::Paused(true) => ("Partida en pausa".into(), quiet),
        Notice::Paused(false) => ("Sigue la partida".into(), quiet),
        Notice::Goal(team) => (format!("Gol del equipo {}", team_name(*team)), field::team_color(*team)),
        Notice::Won(team) => (format!("Gana el equipo {}", team_name(*team)), field::team_color(*team)),
        Notice::Desynced(true) => {
            ("Tu partida ya no coincide con la del anfitrión. Sal y vuelve a entrar".into(), theme::BAD)
        }
        Notice::Desynced(false) => ("Tu partida vuelve a coincidir con la del anfitrión".into(), quiet),
        Notice::Kick => return None,
    };
    Some((text, color, Style::default()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cada_aviso_suena_como_se_ha_elegido() {
        let chat = Notice::Chat { from: "Ana".into(), team: Team::Red, text: "@Luih".into() };
        let shout = |sound| Notice::Announcement { text: String::new(), color: 0, style: 0, sound };
        let mut settings = Settings::default();
        assert_eq!(sound(&chat, false, &settings), Some(Sound::Chat));
        assert_eq!(sound(&chat, true, &settings), Some(Sound::Mention));
        assert_eq!(
            [0, 1, 2].map(|s| sound(&shout(s), false, &settings)),
            [None, Some(Sound::Chat), Some(Sound::Mention)]
        );
        settings.mention_sound = false;
        assert_eq!(sound(&chat, true, &settings), Some(Sound::Chat));
        settings.chat_sound = false;
        assert_eq!(sound(&chat, true, &settings), None);
        assert_eq!(sound(&Notice::Kick, false, &settings), Some(Sound::Kick));
    }
}
