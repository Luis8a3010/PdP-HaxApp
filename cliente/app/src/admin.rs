//! Lo que puede hacer un administrador, en su sala o en la de otro.

use std::path::PathBuf;

use egui::{Align2, Button, Color32, ComboBox, Key, Popup, Response, RichText, TextEdit, Ui};
use nucleo::{
    event::{Action, MAX_REASON},
    room::{Player, Room},
    stadium::Team,
};
use red::session::{Rejection, Session};

use crate::{
    create::password_box,
    field,
    maps::{self, Maps, Picked},
    theme,
};

/// Los límites que ofrece la web. 0 es sin límite.
const LIMITS: std::ops::RangeInclusive<i32> = 0..=14;

/// Una expulsión a medio decidir.
struct Removal {
    player: i32,
    name: String,
    reason: String,
    ban: bool,
}

pub struct Admin {
    folder: PathBuf,
    removal: Option<Removal>,
    maps: Option<Maps>,
    /// La contraseña que se está escribiendo.
    password: Option<String>,
    /// Hay que pedir a HaxBall otro permiso para la sala.
    pub wants_token: bool,
}

/// Un jugador que se está arrastrando a otro equipo.
struct Dragged(i32);

impl Admin {
    pub fn new(folder: PathBuf) -> Self {
        Self { folder, removal: None, maps: None, password: None, wants_token: false }
    }

    /// Hay algo abierto donde se escribe: las teclas no mueven al jugador.
    pub fn busy(&self) -> bool {
        self.removal.is_some() || self.maps.is_some() || self.password.is_some()
    }

    pub fn cancel(&mut self) {
        (self.removal, self.maps, self.password) = (None, None, None);
    }

    pub fn save_map(&self, room: &Room) -> Result<String, String> {
        maps::save(&self.folder, &room.stadium)
    }

    /// Los archivos que se sueltan sobre la ventana.
    pub fn take_dropped(&mut self, ui: &Ui) {
        if let Some(path) = ui.input(|i| i.raw.dropped_files.first().map(|f| f.path().to_owned())) {
            self.pick_map().open(path);
        }
    }

    fn pick_map(&mut self) -> &mut Maps {
        self.maps.get_or_insert_with(|| Maps::new(self.folder.clone()))
    }

    pub fn team_tools(ui: &mut Ui, room: &Room, session: &Session) {
        ui.horizontal(|ui| {
            let auto = ui.button("Automático").on_hover_text("Manda al primer espectador a cada equipo");
            if auto.clicked() {
                session.command(&Action::AutoTeams);
            }
            if ui.button("Al azar").on_hover_text("Mezcla a quienes están en los equipos").clicked() {
                shuffle(room).iter().for_each(|action| session.command(action));
            }
            if ui.button("Vaciar").on_hover_text("Pasa a todos a espectadores").clicked() {
                for player in room.players.iter().filter(|p| p.team != Team::Spectators) {
                    session.command(&Action::SetTeam { player: player.id, team: Team::Spectators });
                }
            }
            let mut locked = room.teams_locked;
            if ui.checkbox(&mut locked, "Equipos cerrados").clicked() {
                session.command(&Action::LockTeams(locked));
            }
        });
    }

    /// Lo que se puede hacer con un jugador: arrastrarlo o abrir su menú.
    pub fn player(&mut self, response: &Response, player: &Player, me: i32) -> Option<Action> {
        response.dnd_set_drag_payload(Dragged(player.id));
        let name = player.name.as_ref().map(ToString::to_string).unwrap_or_default();
        let mut order = None;
        let content = |ui: &mut Ui| {
            for (team, text) in [(Team::Red, "Al rojo"), (Team::Spectators, "A espectadores"), (Team::Blue, "Al azul")]
            {
                let text = RichText::new(text).color(field::team_color(team));
                if ui.add_enabled(player.team != team, Button::new(text)).clicked() {
                    order = Some(Action::SetTeam { player: player.id, team });
                }
            }
            // Quien creó la sala manda siempre, y nadie se echa a sí mismo.
            if player.id == 0 || player.id == me {
                return;
            }
            ui.separator();
            let text = if player.admin { "Quitar administrador" } else { "Hacer administrador" };
            if ui.button(text).clicked() {
                order = Some(Action::SetAdmin { player: player.id, admin: !player.admin });
            }
            if ui.button("Expulsar…").clicked() {
                let removal = Removal { player: player.id, name: name.clone(), reason: String::new(), ban: false };
                self.removal = Some(removal);
            }
        };
        if response.secondary_clicked() {
            Popup::open_id(&response.ctx, Popup::default_response_id(response));
        }
        Popup::menu(response).show(content);
        order
    }

    /// Si se suelta a un jugador en esta columna, cambia de equipo.
    pub fn drop_zone(ui: &Ui, column: egui::Rect, team: Team) -> Option<Action> {
        let over = ui.input(|i| i.pointer.interact_pos().is_some_and(|p| column.contains(p)));
        if !over || !egui::DragAndDrop::has_payload_of_type::<Dragged>(ui.ctx()) {
            return None;
        }
        ui.painter().rect_stroke(column, 6.0, (1.5, theme::ACCENT), egui::StrokeKind::Outside);
        if !ui.input(|i| i.pointer.any_released()) {
            return None;
        }
        let dragged = egui::DragAndDrop::take_payload::<Dragged>(ui.ctx())?;
        Some(Action::SetTeam { player: dragged.0, team })
    }

    pub fn game_tools(&mut self, ui: &mut Ui, room: &Room, session: &Session) {
        let stopped = room.game.is_none();
        ui.horizontal(|ui| {
            for (name, unit, now, action) in [
                ("Tiempo", " min", room.time_limit, Action::TimeLimit as fn(i32) -> Action),
                ("Goles", "", room.score_limit, Action::ScoreLimit),
            ] {
                let text = |limit| if limit == 0 { "Sin límite".into() } else { format!("{limit}{unit}") };
                ui.label(name);
                ui.add_enabled_ui(stopped, |ui| {
                    ComboBox::from_id_salt(name).selected_text(text(now)).width(92.0).show_ui(ui, |ui| {
                        for limit in LIMITS {
                            if ui.selectable_label(limit == now, text(limit)).clicked() && limit != now {
                                session.command(&action(limit));
                            }
                        }
                    });
                });
            }
        });
        ui.horizontal(|ui| {
            ui.label("Mapa");
            ui.add(egui::Label::new(RichText::new(maps::name(&room.stadium)).strong()).truncate());
        });
        ui.horizontal(|ui| {
            let big = |text: &str| Button::new(RichText::new(text).color(Color32::WHITE)).fill(theme::ACCENT);
            match &room.game {
                None => {
                    if ui.add(big("Empezar partida")).clicked() {
                        session.command(&Action::StartGame);
                    }
                }
                Some(game) => {
                    let paused = game.is_paused();
                    let text = if paused { "Seguir" } else { "Pausar" };
                    if ui.add(big(text)).on_hover_text("P").clicked() {
                        session.command(&Action::Pause(!paused));
                    }
                    if ui.button("Parar partida").clicked() {
                        session.command(&Action::StopGame);
                    }
                }
            }
            if ui.add_enabled(stopped, Button::new("Elegir mapa…")).clicked() {
                self.pick_map();
            }
        });
    }

    /// Lo que solo puede cambiar quien creó la sala.
    pub fn own_room(&mut self, ui: &mut Ui, session: &Session) {
        let Some(hosted) = session.hosted() else { return };
        if let Some(problem) = hosted.problem {
            let text = if problem == Rejection::Captcha {
                "HaxBall pide otro captcha para que entre gente nueva"
            } else {
                "Sin conexión con HaxBall: los de dentro siguen jugando. Reintentando…"
            };
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(theme::GOLD, text);
                if problem == Rejection::Captcha && ui.button("Resolverlo").clicked() {
                    self.wants_token = true;
                }
            });
        }
        ui.horizontal(|ui| {
            let text = hosted.password.as_ref().map_or("Sin contraseña".into(), |p| format!("Contraseña: {p}"));
            ui.label(text);
            if ui.button("Cambiar").clicked() {
                self.password = Some(hosted.password.clone().unwrap_or_default());
            }
            let mut captcha = hosted.captcha;
            let tip = "Quien entre tendrá que resolver un captcha. Sirve contra los bots";
            if ui.checkbox(&mut captcha, "Pedir captcha").on_hover_text(tip).clicked() {
                session.set_captcha(captcha);
            }
            if ui.button("Perdonar vetos").on_hover_text("Los vetados podrán volver a entrar").clicked() {
                session.clear_bans();
            }
        });
    }

    /// Las ventanas que se abren encima. Devuelve lo que haya que contar en el chat.
    pub fn windows(&mut self, ui: &mut Ui, room: &Room, session: &Session) -> Option<String> {
        if let Some(maps) = &mut self.maps {
            match maps.show(ui, room.game.is_some()) {
                Some(Picked::Use(stadium)) => {
                    session.command(&Action::SetStadium(stadium));
                    self.maps = None;
                }
                Some(Picked::Close) => self.maps = None,
                None => {}
            }
        }
        self.show_removal(ui, room, session);
        self.show_password(ui, session)
    }

    fn show_removal(&mut self, ui: &mut Ui, room: &Room, session: &Session) {
        let Some(removal) = &mut self.removal else { return };
        // Se fue por su cuenta mientras se decidía.
        if room.player(removal.player).is_none() {
            self.removal = None;
            return;
        }
        let (mut go, mut cancel) = (false, false);
        dialog(ui, "Expulsar", |ui| {
            ui.label(RichText::new(format!("Expulsar a {}", removal.name)).strong());
            let label = ui.label("Motivo (lo verán todos)");
            let edit = TextEdit::singleline(&mut removal.reason).char_limit(MAX_REASON).hint_text("Sin motivo");
            let edit = ui.add(edit.desired_width(f32::INFINITY)).labelled_by(label.id);
            go = focus(ui, &edit);
            ui.checkbox(&mut removal.ban, "Vetar: no podrá volver a entrar");
            ui.horizontal(|ui| {
                go |= ui.button(if removal.ban { "Vetar" } else { "Expulsar" }).clicked();
                cancel = ui.button("Cancelar").clicked();
            });
        });
        if go {
            let reason = removal.reason.trim();
            let reason = (!reason.is_empty()).then(|| reason.into());
            session.command(&Action::Kick { player: removal.player, reason, ban: removal.ban });
        }
        if go || cancel {
            self.removal = None;
        }
    }

    fn show_password(&mut self, ui: &mut Ui, session: &Session) -> Option<String> {
        let password = self.password.as_mut()?;
        let (mut go, mut cancel) = (false, false);
        dialog(ui, "Cambiar contraseña", |ui| {
            let edit = password_box(ui, password);
            go = focus(ui, &edit);
            ui.weak("Los que ya están dentro se quedan");
            ui.horizontal(|ui| {
                go |= ui.button("Guardar").clicked();
                cancel = ui.button("Cancelar").clicked();
            });
        });
        let news = go.then(|| {
            let password = (!password.is_empty()).then_some(password.as_str());
            session.set_password(password);
            if password.is_some() { "Contraseña cambiada" } else { "La sala ya no tiene contraseña" }.to_owned()
        });
        if go || cancel {
            self.password = None;
        }
        news
    }
}

fn dialog(ui: &mut Ui, name: &str, content: impl FnOnce(&mut Ui)) {
    egui::Window::new(name)
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
        .show(ui.ctx(), |ui| {
            ui.set_width(340.0);
            content(ui);
        });
}

/// Pone el cursor en la única caja de la ventana. Devuelve si se pulsó Enter en ella.
fn focus(ui: &Ui, edit: &Response) -> bool {
    if ui.memory(|m| m.focused().is_none()) && !edit.lost_focus() {
        edit.request_focus();
    }
    edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))
}

/// Reparte otra vez a quienes juegan. Si no juega nadie, a todos.
fn shuffle(room: &Room) -> Vec<Action> {
    let mut players: Vec<_> = room.players.iter().filter(|p| p.team != Team::Spectators).collect();
    if players.is_empty() {
        players = room.players.iter().collect();
    }
    // Un orden al azar, y los equipos por turnos: nunca se llevan más de uno.
    let mut players: Vec<_> = players.into_iter().map(|p| (red::random(), p)).collect();
    players.sort_by_key(|(order, _)| *order);
    let teams = [Team::Red, Team::Blue].into_iter().cycle();
    let moves = players.iter().zip(teams).filter(|((_, p), team)| p.team != *team);
    moves.map(|((_, p), team)| Action::SetTeam { player: p.id, team }).collect()
}

#[cfg(test)]
mod tests {
    use nucleo::event::Event;

    use super::*;

    #[test]
    fn al_azar_deja_equipos_iguales_y_no_toca_a_los_espectadores() {
        let mut room = Room::new("".into());
        let mut apply = |action| room.apply(Event { by: 0, action }, &mut ());
        for id in 1..=7 {
            apply(Action::Join { id, name: None, flag: None, avatar: None });
        }
        let count = |room: &Room, team| room.players.iter().filter(|p| p.team == team).count();
        for action in shuffle(&room) {
            room.apply(Event { by: 0, action }, &mut ());
        }
        assert_eq!((count(&room, Team::Red), count(&room, Team::Blue)), (4, 3));
        room.apply(Event { by: 0, action: Action::SetTeam { player: 7, team: Team::Spectators } }, &mut ());
        for action in shuffle(&room) {
            room.apply(Event { by: 0, action }, &mut ());
        }
        assert_eq!((count(&room, Team::Red), count(&room, Team::Blue)), (3, 3));
        assert_eq!(room.player(7).unwrap().team, Team::Spectators);
    }

    #[test]
    fn se_arrastra_a_un_jugador_a_otra_columna() {
        let context = egui::Context::default();
        let mut room = Room::new("".into());
        room.apply(Event { by: 0, action: Action::Join { id: 3, name: None, flag: None, avatar: None } }, &mut ());
        let mut admin = Admin::new(PathBuf::new());
        let mut orders = Vec::new();
        let mut frame = |events| {
            let input = egui::RawInput { events, ..Default::default() };
            let mut output = context.run_ui(input, |ui| {
                ui.columns(2, |columns| {
                    let label = egui::Label::new("jugador").sense(egui::Sense::click_and_drag());
                    let label = columns[0].add(label);
                    orders.extend(admin.player(&label, room.player(3).unwrap(), 0));
                    let column = egui::Rect::from_min_size(columns[1].max_rect().min, egui::vec2(100.0, 100.0));
                    orders.extend(Admin::drop_zone(&columns[1], column, Team::Blue));
                });
            });
            output.textures_delta.clear();
        };
        let target = context.content_rect().center_top() + egui::vec2(60.0, 40.0);
        let from = egui::pos2(20.0, 12.0);
        let press = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        frame(vec![]);
        frame(vec![egui::Event::PointerMoved(from)]);
        frame(vec![press(from, true)]);
        frame(vec![egui::Event::PointerMoved(target)]);
        frame(vec![]);
        frame(vec![press(target, false)]);
        assert!(matches!(orders[..], [Action::SetTeam { player: 3, team: Team::Blue }]), "{orders:?}");
    }
}
