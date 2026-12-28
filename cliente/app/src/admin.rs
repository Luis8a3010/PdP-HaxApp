//! Lo que puede hacer un administrador, en su sala o en la de otro.

use idiomas::{t, tr};
use std::path::PathBuf;

use egui::{
    Align2, Button, Color32, ComboBox, Context, CursorIcon, DragAndDrop, Id, LayerId, Order, Popup, Rect, Response,
    RichText, StrokeKind, TextEdit, Ui, Vec2, WidgetText, epaint::Shadow, pos2, vec2,
};
use nucleo::{
    event::{Action, MAX_REASON},
    room::{Player, Room},
    stadium::Team,
};
use red::session::{Rejection, Session};

use crate::{
    chat::readable,
    clean,
    create::password_box,
    flags,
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
struct Dragged {
    id: i32,
    name: String,
    flag: Option<String>,
    color: Color32,
    /// Lo que mide su fila, y por dónde se ha cogido.
    row: Vec2,
    grab: Vec2,
    /// Con el aspecto del menú moderno.
    clean: bool,
}

/// Un límite de la partida, y lo que lo cambia.
#[derive(Clone, Copy)]
pub struct Limit {
    pub name: &'static str,
    unit: &'static str,
    pub now: i32,
    action: fn(i32) -> Action,
}

impl Limit {
    pub fn text(&self, limit: i32) -> String {
        if limit == 0 { t("Sin límite").into() } else { format!("{limit}{}", self.unit) }
    }

    pub fn list(&self, ui: &mut Ui, session: &Session) {
        egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
            for limit in LIMITS {
                if ui.selectable_label(limit == self.now, self.text(limit)).clicked() && limit != self.now {
                    session.command(&(self.action)(limit));
                }
            }
        });
    }

    pub fn combo(&self, ui: &mut Ui, session: &Session) {
        let combo = ComboBox::from_id_salt(self.name).selected_text(self.text(self.now)).width(84.0);
        combo.show_ui(ui, |ui| self.list(ui, session));
    }
}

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

    pub fn pick_map(&mut self) -> &mut Maps {
        self.maps.get_or_insert_with(|| Maps::new(self.folder.clone()))
    }

    /// Lo que mueve a todos a la vez: su nombre, su explicación y lo que manda.
    pub fn team_orders(room: &Room, long: bool) -> Vec<(&'static str, &'static str, Vec<Action>)> {
        let lock = if room.teams_locked {
            let text = if long { t("Abrir equipos") } else { t("Abrir") };
            (text, t("Los equipos están cerrados: que cada uno elija el suyo"))
        } else {
            let text = if long { t("Cerrar equipos") } else { t("Cerrar") };
            (text, t("Que nadie cambie de equipo por su cuenta"))
        };
        let playing = room.players.iter().filter(|p| p.team != Team::Spectators);
        let empty = playing.map(|p| Action::SetTeam { player: p.id, team: Team::Spectators });
        vec![
            (t("Auto"), t("Manda al primer espectador a cada equipo"), vec![Action::AutoTeams]),
            (t("Al azar"), t("Mezcla a quienes están en los equipos"), shuffle(room)),
            (lock.0, lock.1, vec![Action::LockTeams(!room.teams_locked)]),
            (t("Vaciar"), t("Pasa a todos a espectadores"), empty.collect()),
        ]
    }

    /// Lo que se puede hacer con un jugador: arrastrarlo o abrir su menú.
    pub fn player(&mut self, response: &Response, player: &Player, me: i32, clean: bool) -> Option<Action> {
        let name = player.name.as_ref().map(ToString::to_string).unwrap_or_default();
        if response.drag_started_by(egui::PointerButton::Primary) {
            let grabbed = response.ctx.input(|i| i.pointer.press_origin()).unwrap_or(response.rect.center());
            response.dnd_set_drag_payload(Dragged {
                id: player.id,
                name: readable(&name),
                flag: player.flag.as_ref().and_then(|flag| flags::text(&flag.to_string())),
                color: if player.admin { theme::GOLD } else { theme::TEXT },
                row: response.rect.size(),
                grab: grabbed - response.rect.min,
                clean,
            });
        }
        if response.hovered() && !Self::is_dragging(&response.ctx) {
            response.ctx.set_cursor_icon(CursorIcon::Grab);
        }
        let mut order = None;
        let content = |ui: &mut Ui| {
            for (team, text) in
                [(Team::Red, t("Al rojo")), (Team::Spectators, t("A espectadores")), (Team::Blue, t("Al azul"))]
            {
                let text = RichText::new(text).color(theme::team(team));
                if ui.add_enabled(player.team != team, Button::new(text)).clicked() {
                    order = Some(Action::SetTeam { player: player.id, team });
                }
            }
            // Quien creó la sala manda siempre, y nadie se echa a sí mismo.
            if player.id == 0 || player.id == me {
                return;
            }
            ui.separator();
            let text = if player.admin { t("Quitar administrador") } else { t("Hacer administrador") };
            if ui.button(text).clicked() {
                order = Some(Action::SetAdmin { player: player.id, admin: !player.admin });
            }
            if ui.button(t("Expulsar…")).clicked() {
                let removal = Removal { player: player.id, name: name.clone(), reason: String::new(), ban: false };
                self.removal = Some(removal);
            }
        };
        if response.secondary_clicked() {
            Popup::open_id(&response.ctx, Popup::default_response_id(response));
        }
        if clean {
            clean::popup(response, content);
        } else {
            Popup::menu(response).show(content);
        }
        order
    }

    /// El jugador que se está arrastrando.
    pub fn dragged(context: &Context) -> Option<i32> {
        DragAndDrop::payload::<Dragged>(context).map(|dragged| dragged.id)
    }

    pub fn is_dragging(context: &Context) -> bool {
        DragAndDrop::has_payload_of_type::<Dragged>(context)
    }

    /// Si se suelta a un jugador en esta columna, cambia de equipo. Mientras se arrastra, se ilumina.
    pub fn drop_zone(ui: &Ui, column: Rect, team: Team) -> Option<Action> {
        let dragging = Self::is_dragging(ui.ctx());
        let over = dragging && ui.input(|i| i.pointer.interact_pos().is_some_and(|p| column.contains(p)));
        let id = ui.scope_id().with(("destino", team as u8));
        let ready = ui.ctx().animate_bool_with_time(id, dragging, 0.12);
        let lit = ui.ctx().animate_bool_with_time(id.with("encima"), over, 0.1);
        if ready > 0.0 {
            let clean = DragAndDrop::payload::<Dragged>(ui.ctx()).is_some_and(|dragged| dragged.clean);
            let radius = if clean { 21.0 } else { 6.0 };
            let color = theme::team(team);
            ui.painter().rect_filled(column, radius, color.gamma_multiply(0.04 * ready + 0.14 * lit));
            let edge = (1.0 + lit, color.gamma_multiply(0.35 * ready + 0.65 * lit));
            ui.painter().rect_stroke(column, radius, edge, StrokeKind::Outside);
        }
        if !over || !ui.input(|i| i.pointer.any_released()) {
            return None;
        }
        let dragged = DragAndDrop::take_payload::<Dragged>(ui.ctx())?;
        Some(Action::SetTeam { player: dragged.id, team })
    }

    /// La ficha del jugador que se arrastra, pegada al ratón por donde se cogió.
    pub fn show_dragged(ui: &Ui) {
        let Some(dragged) = DragAndDrop::payload::<Dragged>(ui.ctx()) else { return };
        let Some(pointer) = ui.input(|i| i.pointer.interact_pos()) else { return };
        ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
        let painter = ui.ctx().layer_painter(LayerId::new(Order::Tooltip, Id::unique("arrastrado")));
        let font = if dragged.clean { clean::strong(16.5) } else { theme::bold(14.5) };
        let name = WidgetText::from(RichText::new(&dragged.name).font(font.clone()).color(dragged.color));
        let name = name.into_galley(ui, Some(egui::TextWrapMode::Truncate), (dragged.row.x - 44.0).max(40.0), font);
        let chip = vec2(name.size().x + 48.0, dragged.row.y + 6.0);
        // La ficha es más corta que la fila: que el ratón no se quede fuera de ella.
        let grab = vec2(dragged.grab.x.min(chip.x - 8.0), dragged.grab.y + 3.0);
        let rect = Rect::from_min_size(pointer - grab, chip);
        let shadow = Shadow { offset: [0, 5], blur: 14, spread: 0, color: Color32::from_black_alpha(130) };
        let (radius, fill, edge) =
            if dragged.clean { (24.0, clean::GLASS, clean::GLASS_HOVER) } else { (8.0, theme::RAISED, theme::HOVER) };
        painter.add(shadow.as_shape(rect, radius));
        painter.rect(rect, radius, fill, (1.0, edge), StrokeKind::Inside);
        if let Some(flag) = &dragged.flag {
            let at = rect.left_center() + vec2(9.0, 0.0);
            painter.text(at, Align2::LEFT_CENTER, flag, theme::flag(), Color32::WHITE);
        }
        painter.galley(pos2(rect.left() + 36.0, rect.center().y - name.size().y / 2.0), name, dragged.color);
    }

    /// Los dos límites de la partida.
    pub fn limits(room: &Room) -> [Limit; 2] {
        [
            Limit { name: t("Tiempo"), unit: " min", now: room.time_limit, action: Action::TimeLimit },
            Limit { name: t("Goles"), unit: "", now: room.score_limit, action: Action::ScoreLimit },
        ]
    }

    /// Empezar o parar, y pausar. Con `symbols`, como en los botones de la web.
    pub fn match_orders(room: &Room, symbols: bool) -> Vec<(&'static str, &'static str, Action)> {
        let Some(game) = &room.game else {
            let text = if symbols { t("▶  Empezar partida") } else { t("Empezar partida") };
            return vec![(text, "", Action::StartGame)];
        };
        let paused = game.is_paused();
        vec![
            (if symbols { t("■  Parar partida") } else { t("Parar partida") }, "", Action::StopGame),
            (if paused { t("Seguir") } else { t("Pausa") }, "P", Action::Pause(!paused)),
        ]
    }

    /// Lo que le pasa a la sala propia con HaxBall.
    pub fn problem(session: &Session) -> Option<Rejection> {
        session.hosted()?.problem
    }

    pub fn show_problem(&mut self, ui: &mut Ui, session: &Session) {
        let Some(problem) = Self::problem(session) else { return };
        let captcha = problem == Rejection::Captcha;
        let text = if captcha {
            t("HaxBall pide otro captcha para que entre gente nueva")
        } else {
            t("Sin conexión con HaxBall: los de dentro siguen jugando. Reintentando…")
        };
        ui.horizontal(|ui| {
            ui.colored_label(theme::GOLD, text);
            if captcha && ui.button(t("Resolverlo")).clicked() {
                self.wants_token = true;
            }
        });
    }

    /// Lo que solo puede cambiar quien creó la sala, en una fila.
    pub fn own_room(&mut self, ui: &mut Ui, session: &Session) {
        let Some(hosted) = session.hosted() else { return };
        ui.horizontal(|ui| {
            let text = hosted.password.as_ref().map_or(t("Sin contraseña").into(), |p| tr!("Contraseña: {}", p));
            ui.label(text);
            if ui.button(t("Cambiar")).clicked() {
                self.password = Some(hosted.password.clone().unwrap_or_default());
            }
            self.door(ui, session, hosted.captcha);
        });
    }

    /// Lo mismo en un menú.
    pub fn own_menu(&mut self, ui: &mut Ui, session: &Session) {
        let Some(hosted) = session.hosted() else { return };
        if ui.button(t("Cambiar contraseña")).clicked() {
            self.password = Some(hosted.password.clone().unwrap_or_default());
        }
        self.door(ui, session, hosted.captcha);
    }

    fn door(&self, ui: &mut Ui, session: &Session, mut captcha: bool) {
        let tip = t("Quien entre tendrá que resolver un captcha. Sirve contra los bots");
        if ui.checkbox(&mut captcha, t("Pedir captcha")).on_hover_text(tip).clicked() {
            session.set_captcha(captcha);
        }
        if ui.button(t("Perdonar vetos")).on_hover_text(t("Los vetados podrán volver a entrar")).clicked() {
            session.clear_bans();
        }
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
        theme::dialog(ui, t("Expulsar"), 340.0, |ui| {
            ui.label(RichText::new(readable(&removal.name)).strong());
            let label = ui.label(t("Motivo (lo verán todos)"));
            let edit = TextEdit::singleline(&mut removal.reason).char_limit(MAX_REASON).hint_text(t("Sin motivo"));
            let edit = ui.add(edit.desired_width(f32::INFINITY)).labelled_by(label.id);
            go = theme::focus(ui, &edit);
            ui.checkbox(&mut removal.ban, t("Vetar: no podrá volver a entrar"));
            ui.horizontal(|ui| {
                go |= ui.button(if removal.ban { t("Vetar") } else { t("Expulsar") }).clicked();
                cancel = ui.button(t("Cancelar")).clicked();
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
        theme::dialog(ui, t("Cambiar contraseña"), 340.0, |ui| {
            let edit = password_box(ui, password);
            go = theme::focus(ui, &edit);
            ui.weak(t("Los que ya están dentro se quedan"));
            ui.horizontal(|ui| {
                go |= ui.button(t("Guardar")).clicked();
                cancel = ui.button(t("Cancelar")).clicked();
            });
        });
        let news = go.then(|| {
            let password = (!password.is_empty()).then_some(password.as_str());
            session.set_password(password);
            if password.is_some() { t("Contraseña cambiada") } else { t("La sala ya no tiene contraseña") }.to_owned()
        });
        if go || cancel {
            self.password = None;
        }
        news
    }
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
                    orders.extend(admin.player(&label, room.player(3).unwrap(), 0, false));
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
        assert_eq!(Admin::dragged(&context), Some(3));
        frame(vec![press(target, false)]);
        assert!(matches!(orders[..], [Action::SetTeam { player: 3, team: Team::Blue }]), "{orders:?}");
        assert!(!Admin::is_dragging(&context));
    }
}
