//! El menú de dentro de la sala, con el aspecto del menú principal que se haya elegido.

use egui::{Area, Color32, Order, Response, Role, WidgetInfo, WidgetText};

use super::*;
use crate::{brush, clean::word, maps, settings::Menu};

/// Lo que se puede hacer con la sala, esté quien esté.
#[derive(Clone, Copy)]
enum Errand {
    Record,
    Keep,
    Link,
    Options,
    Leave,
    Stay,
    Exit,
}

struct Item {
    errand: Errand,
    text: &'static str,
    tip: &'static str,
    enabled: bool,
}

const TEAMS: [(Team, &str); 3] = [(Team::Red, "Rojo"), (Team::Spectators, "Espectadores"), (Team::Blue, "Azul")];

/// El cuadro clásico: lo que mide, y su columna de botones.
const BOX: egui::Vec2 = size(880.0, 532.0);
const SIDE: f32 = 150.0;

/// Un trozo de la ventana con sus propias cosas dentro.
fn place<R>(ui: &mut Ui, rect: Rect, layout: Layout, content: impl FnOnce(&mut Ui) -> R) -> R {
    ui.scope_builder(UiBuilder::new().max_rect(rect).layout(layout), content).inner
}

/// Oscurece la cancha detrás del menú moderno. Por debajo de `edge` se va aclarando. El estadio visto desde fuera
/// (`whole`) se deja ver algo más.
pub fn veil(painter: &egui::Painter, full: Rect, edge: f32, whole: bool) {
    let [dark, middle, light] =
        [if whole { 178 } else { 240 }, 160, 112].map(|alpha| Color32::from_rgba_unmultiplied(0x0b, 0x12, 0x10, alpha));
    let split = (edge + 30.0).min(full.bottom());
    painter.rect_filled(full.with_max_y(edge), 0.0, dark);
    painter.add(brush::fade(Rect::from_x_y_ranges(full.x_range(), edge..=split), [dark, middle], true));
    painter.add(brush::fade(full.with_min_y(split), [middle, light], true));
}

/// Las columnas del menú moderno: de qué ancho y cada cuánto.
fn columns(width: f32) -> (f32, f32) {
    let column = ((width - 48.0) / 3.0).min(300.0);
    (column, (width - column) / 2.0)
}

impl Playing {
    /// Devuelve si se quiere salir de la sala.
    pub(super) fn show_menu(
        &mut self,
        ui: &mut Ui,
        room: &Room,
        me: i32,
        clear: Rect,
        settings: &mut Settings,
        song: Option<&Song>,
    ) -> bool {
        // Deja ver el chat, menos en una ventana tan pequeña que no cabría.
        let area = if clear.height() < LOW { ui.max_rect() } else { clear };
        let items = self.items(settings);
        let errand = Area::new(Id::unique("sala")).order(Order::Middle).fixed_pos(area.min).show(ui.ctx(), |ui| {
            ui.set_clip_rect(area);
            match settings.menu {
                Menu::Clean => {
                    clean::dress(ui);
                    ui.set_min_size(area.size());
                    if area != clear {
                        ui.painter().rect_filled(area, 0.0, Color32::from_rgb(0x0b, 0x12, 0x10));
                    }
                    self.show_modern(ui, room, me, area, &items, song)
                }
                Menu::Classic => self.show_classic(ui, room, me, area, &items, song),
            }
        });
        if room.player(me).is_some_and(|p| p.admin) {
            Admin::show_dragged(ui);
        }
        errand.inner.is_some_and(|errand| self.follow(errand, ui, settings))
    }

    fn items(&self, settings: &Settings) -> Vec<Item> {
        let own = self.session.hosted();
        let item = |errand, text, tip| Item { errand, text, tip, enabled: true };
        if self.confirm_exit {
            let text = if own.is_some() { t("Sí, cerrarla") } else { t("Sí, salir") };
            return vec![item(Errand::Exit, text, ""), item(Errand::Stay, t("No"), "")];
        }
        let text = if self.session.health().recording { t("● Grabando") } else { t("● Grabar") };
        let mut items = vec![item(Errand::Record, text, "F9")];
        // El enlace de una sala propia cambia cada vez: no sirve guardarlo.
        if let Some(room) = &self.room {
            let saved = settings.is_saved(room);
            let text = if saved { t("★ Guardada") } else { t("☆ Guardar sala") };
            let tip = t("En tus salas guardadas, para volver aunque no salga en la lista");
            items.push(Item { enabled: !saved, ..item(Errand::Keep, text, tip) });
        }
        if self.link().is_some() {
            items.push(item(Errand::Link, t("Copiar enlace"), t("Copia el enlace de la sala")));
        }
        items.push(item(Errand::Options, t("Ajustes"), ""));
        items.push(item(Errand::Leave, if own.is_some() { t("Cerrar sala") } else { t("Salir") }, ""));
        items
    }

    fn link(&self) -> Option<RoomId> {
        self.room.clone().or(self.session.hosted().and_then(|h| h.room))
    }

    fn question(&self) -> &'static str {
        if self.session.hosted().is_some() { t("¿Cerrar la sala? Saldrán todos") } else { t("¿Salir de la sala?") }
    }

    fn follow(&mut self, errand: Errand, ui: &Ui, settings: &mut Settings) -> bool {
        match errand {
            Errand::Record => self.toggle_recording(),
            Errand::Keep => {
                if let Some(room) = &self.room {
                    settings.keep_room(None, room.clone(), &readable(&self.name));
                    self.chat.say(t("Sala guardada. Está con tus salas guardadas"));
                }
            }
            Errand::Link => {
                if let Some(link) = self.link() {
                    ui.ctx().copy_text(address(&link));
                    self.chat.say(t("Enlace de la sala copiado"));
                }
            }
            Errand::Options => self.options = Some(Options::default()),
            Errand::Leave => self.confirm_exit = true,
            Errand::Stay => self.confirm_exit = false,
            Errand::Exit => return true,
        }
        false
    }

    /// Por qué no puede cambiarse de equipo quien no administra.
    fn why_not(room: &Room) -> Option<String> {
        let why = if room.teams_locked {
            t("Los equipos están cerrados")
        } else if room.game.is_some() {
            t("Hay partida en marcha")
        } else {
            return None;
        };
        Some(tr!("{}: solo un administrador te cambia de equipo", why))
    }

    fn show_modern(
        &mut self,
        ui: &mut Ui,
        room: &Room,
        me: i32,
        area: Rect,
        items: &[Item],
        song: Option<&Song>,
    ) -> Option<Errand> {
        let mut errand = None;
        let admin = room.player(me).is_some_and(|p| p.admin);
        let margin = (area.width() * 0.056).clamp(16.0, 72.0);
        let inner = area.shrink2(size(margin, 0.0));
        let tall = area.height() >= 460.0;

        let line = area.top() + if tall { 26.0 } else { 24.0 };
        let mut left = inner.left();
        let top = Rect::from_min_max(pos2(left, line - 18.0), pos2(inner.right(), line + 18.0));
        let words = place(ui, top, Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = if area.width() < 900.0 { 14.0 } else { 26.0 };
            for item in items.iter().rev() {
                if self.word(ui, item).clicked() {
                    errand = Some(item.errand);
                }
            }
            if self.confirm_exit {
                ui.label(RichText::new(self.question()).font(clean::text(15.5)).color(clean::QUIET));
            }
            ui.min_rect().left()
        });
        // Sin partida no hay a dónde volver.
        if room.game.is_some() {
            let name = place(ui, top.with_max_x(words - 20.0), Layout::default(), |ui| {
                clean::back(ui, pos2(left, line), &readable(&self.name))
            });
            if name {
                (self.menu, self.confirm_exit) = (false, false);
            }
        } else {
            let name =
                clean::clipped(ui, readable(&self.name), clean::strong(17.0), Color32::WHITE, words - 20.0 - left);
            ui.painter().galley(pos2(left, line - name.size().y / 2.0), name, Color32::WHITE);
        }

        // Lo de abajo se reparte de abajo arriba, y a los equipos les queda lo demás.
        let mut bottom = area.bottom() - if tall { 18.0 } else { 10.0 };
        let mut slot = |height: f32, gap: f32| {
            let rect = Rect::from_min_max(pos2(inner.left(), bottom - height), pos2(inner.right(), bottom));
            bottom -= height + gap;
            rect
        };
        if tall && let Some(game) = &room.game {
            let pause = if game.is_paused() { t("Seguir") } else { t("Pausa") };
            let keys = [("Esc", t("Volver al juego")), ("P", pause)];
            clean::foot(ui, slot(27.0, 24.0), &keys[..if admin { 2 } else { 1 }]);
        }
        let low = slot(46.0, if tall { 22.0 } else { 8.0 });
        self.modern_limits(ui, room, admin, low);

        let tools = slot(28.0, 6.0);
        if admin {
            place(ui, tools, Layout::left_to_right(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = if area.width() < 900.0 { 18.0 } else { 26.0 };
                ui.label(RichText::new(t("Equipos")).font(clean::text(15.5)).color(clean::DIM));
                for (text, tip, orders) in Admin::team_orders(room, false) {
                    if word(ui, text, true, clean::text(15.5)).on_hover_text(tip).clicked() {
                        orders.iter().for_each(|order| self.session.command(order));
                    }
                }
            });
        } else if let Some(why) = Self::why_not(room) {
            let why = clean::clipped(ui, why, clean::text(15.5), clean::QUIET, tools.width());
            ui.painter().galley(pos2(tools.left(), tools.center().y - why.size().y / 2.0), why, clean::QUIET);
        }
        if Admin::problem(&self.session).is_some() {
            let rect = slot(30.0, 4.0);
            place(ui, rect, Layout::left_to_right(Align::Center), |ui| self.admin.show_problem(ui, &self.session));
        }
        if let Some(song) = song {
            place(ui, slot(34.0, 4.0), Layout::default(), |ui| view::strip(ui, song, &self.music));
        }

        let head = line + if tall { 46.0 } else { 26.0 };
        let (width, step) = columns(inner.width());
        let count = |team| room.players.iter().filter(|p| p.team == team).count();
        let most = TEAMS.iter().map(|(team, _)| count(*team)).max().unwrap_or(0).max(1);
        let list = Rect::from_min_max(pos2(0.0, head + 36.0), pos2(0.0, bottom - 6.0));
        // Con mucha gente las filas se juntan antes de tener que desplazarse.
        let row = (list.height() / most as f32).clamp(32.0, 42.0);
        for (team, name) in TEAMS {
            let color = match team {
                Team::Red => Color32::from_rgb(0xf0, 0x70, 0x5c),
                Team::Blue => Color32::from_rgb(0x7b, 0xa6, 0xee),
                Team::Spectators => Color32::WHITE,
            };
            let title = Rect::from_min_size(pos2(left, head), size(width, 30.0));
            let mut end = title.right();
            if self.may_join(room, me, team) {
                end = place(ui, title, Layout::right_to_left(Align::Center), |ui| {
                    let join = word(ui, t("Unirme"), true, clean::text(15.0));
                    if join.clicked() {
                        self.session.set_team(team);
                    }
                    join.rect.left() - 10.0
                });
            }
            let points = if width < 260.0 { 13.0 } else { 19.0 };
            let galley = clean::clipped(ui, t(name).to_uppercase(), clean::wide(points), color, end - left);
            let after = left + galley.size().x + 8.0;
            ui.painter().galley(pos2(left, title.center().y - galley.size().y / 2.0), galley, color);
            let font = clean::wide(points * 0.8);
            let number = ui.painter().layout_no_wrap(count(team).to_string(), font, color.gamma_multiply(0.6));
            if after + number.size().x <= end {
                ui.painter().galley(pos2(after, title.center().y - number.size().y / 2.0), number, color);
            }
            let rect = Rect::from_x_y_ranges(left - 6.0..=left + width + 6.0, list.y_range());
            self.players(ui, room, me, team, rect, row, Menu::Clean);
            left += step;
        }
        errand
    }

    /// Lo de arriba a la derecha, como texto.
    fn word(&self, ui: &mut Ui, item: &Item) -> Response {
        ui.add_enabled_ui(item.enabled, |ui| {
            let mut painter = ui.painter().clone();
            let color = match item.errand {
                Errand::Record if self.session.health().recording => Color32::from_rgb(0xff, 0x6e, 0x60),
                Errand::Leave | Errand::Exit => clean::BAD,
                _ => clean::QUIET,
            };
            let galley = painter.layout_no_wrap(item.text.into(), clean::text(15.5), Color32::PLACEHOLDER);
            let (rect, response) = ui.allocate_exact_size(size(galley.size().x, 28.0), Sense::click());
            response.widget_info(|| WidgetInfo::labeled(Role::Button, item.enabled, item.text));
            if !item.enabled {
                painter.multiply_opacity(0.6);
            }
            let color = if response.hovered() || response.has_focus() { Color32::WHITE } else { color };
            painter.galley(pos2(rect.left(), rect.center().y - galley.size().y / 2.0), galley, color);
            let response = response.on_hover_cursor(CursorIcon::PointingHand);
            if item.tip.is_empty() { response } else { response.on_hover_text(item.tip) }
        })
        .inner
    }

    /// Tiempo, goles y estadio a la izquierda; empezar, parar y pausar a la derecha.
    fn modern_limits(&mut self, ui: &mut Ui, room: &Room, admin: bool, rect: Rect) {
        let mut end = rect.right();
        if admin {
            end = place(ui, rect, Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 22.0;
                for (i, (text, tip, order)) in Admin::match_orders(room, false).into_iter().enumerate() {
                    let pressed =
                        if i == 0 { clean::primary(ui, text) } else { word(ui, text, true, clean::text(15.5)) };
                    if pressed.on_hover_text(tip).clicked() {
                        self.session.command(&order);
                    }
                }
                ui.min_rect().left() - 20.0
            });
        }
        let free = admin && room.game.is_none();
        let mut save = false;
        place(ui, rect.with_max_x(end), Layout::left_to_right(Align::Center), |ui| {
            let gap = if rect.width() < 900.0 { 20.0 } else { 40.0 };
            ui.spacing_mut().item_spacing.x = gap;
            let cell = |ui: &mut Ui, name: &str, content: &mut dyn FnMut(&mut Ui)| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing = size(12.0, 0.0);
                    ui.label(RichText::new(name).font(clean::text(14.0)).color(clean::DIM));
                    content(ui);
                });
            };
            for limit in Admin::limits(room) {
                cell(ui, limit.name, &mut |ui| {
                    let text = limit.text(limit.now);
                    let Some(response) = value(ui, &text, free) else { return };
                    clean::popup(&response, |ui| limit.list(ui, &self.session));
                });
            }
            let hosted = self.session.hosted();
            // Lo que ocupa la contraseña, para que el nombre del estadio no la empuje fuera.
            let keep = if hosted.is_some() { 150.0 + gap } else { 0.0 };
            cell(ui, t("Estadio"), &mut |ui| {
                ui.spacing_mut().interact_size.y = 0.0;
                ui.horizontal(|ui| {
                    let own = room.stadium.builtin.is_none();
                    let tools = if own { 65.0 } else { 0.0 } + if free { 60.0 } else { 0.0 };
                    let width = (ui.available_width() - keep - tools).max(40.0);
                    let name =
                        clean::clipped(ui, maps::name(&room.stadium), clean::strong(16.5), Color32::WHITE, width);
                    ui.label(name);
                    if free && link(ui, t("Elegir")).clicked() {
                        self.admin.pick_map();
                    }
                    let tip = t("En tu carpeta de mapas");
                    save = own && link(ui, t("Guardar")).on_hover_text(tip).clicked();
                });
            });
            if let Some(hosted) = hosted {
                cell(ui, t("Contraseña"), &mut |ui| {
                    let text = hosted.password.as_deref().unwrap_or(t("Sin contraseña"));
                    let text: String = text.chars().take(14).collect();
                    let Some(response) = value(ui, &text, true) else { return };
                    clean::popup(&response, |ui| self.admin.own_menu(ui, &self.session));
                });
            }
        });
        if save {
            self.save_map(room);
        }
    }

    fn show_classic(
        &mut self,
        ui: &mut Ui,
        room: &Room,
        me: i32,
        area: Rect,
        items: &[Item],
        song: Option<&Song>,
    ) -> Option<Errand> {
        let mut errand = None;
        let admin = room.player(me).is_some_and(|p| p.admin);
        let hosted = self.session.hosted().is_some();
        let rect = Rect::from_center_size(area.center(), BOX.min(area.shrink(6.0).size()));
        ui.allocate_rect(rect, Sense::hover());
        ui.painter().rect_filled(rect, 5.0, theme::BACKGROUND);
        let inner = rect.shrink2(size(14.0, 10.0));

        let title = inner.with_max_y(inner.top() + 28.0);
        let count = room.players.len();
        let detail = match &room.game {
            Some(game) => tr!("Jugadores: {}, rojo {} - {} azul", count, game.red, game.blue),
            None => tr!("Jugadores: {}", count),
        };
        let detail = clean::clipped(ui, detail, theme::bold(14.0), theme::QUIET, title.width() * 0.5);
        let split = title.right() - detail.size().x;
        let name =
            clean::clipped(ui, readable(&self.name), theme::bold(19.0), theme::TEXT, split - 14.0 - title.left());
        for (galley, x, color) in [(name, title.left(), theme::TEXT), (detail, split, theme::QUIET)] {
            ui.painter().galley(pos2(x, title.center().y - galley.size().y / 2.0), galley, color);
        }
        let line = Rect::from_min_size(pos2(inner.left(), title.bottom() + 4.0), size(inner.width(), 3.0));
        ui.painter().rect_filled(line, 0.0, theme::LINE);

        let mut body = inner.with_min_y(line.bottom() + 12.0);
        if let Some(song) = song {
            place(ui, body.with_max_y(body.top() + 34.0), Layout::default(), |ui| view::strip(ui, song, &self.music));
            body.min.y += 40.0;
        }
        let side = body.with_min_x(body.right() - SIDE);
        self.classic_buttons(ui, room, admin, side, items, &mut errand);

        let mut table = body.with_max_x(side.left() - 10.0);
        if hosted {
            let problem = Admin::problem(&self.session).is_some();
            let split = table.bottom() - if problem { 68.0 } else { 34.0 };
            place(ui, table.with_min_y(split + 6.0), Layout::default(), |ui| {
                self.admin.show_problem(ui, &self.session);
                self.admin.own_room(ui, &self.session);
            });
            table.max.y = split;
        }
        ui.painter().rect_filled(table, 0.0, theme::DARK);
        let split = table.bottom() - 38.0;
        ui.painter().hline(table.x_range(), split, (1.0, theme::RAISED));
        self.classic_limits(ui, room, admin, table.with_min_y(split).shrink2(size(10.0, 4.0)));
        table.max.y = split;

        let width = table.width() / 3.0;
        for (i, (team, name)) in TEAMS.into_iter().enumerate() {
            let left = table.left() + width * i as f32;
            let column = Rect::from_x_y_ranges(left..=left + width, table.y_range());
            let color = theme::team(team);
            let head = column.with_max_y(column.top() + 28.0);
            let mut end = head.right() - 10.0;
            if self.may_join(room, me, team) {
                end = place(ui, head.shrink2(size(10.0, 0.0)), Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().button_padding = size(4.0, 0.0);
                    let text = RichText::new(t("Unirme")).size(13.5).color(theme::QUIET);
                    let join = ui.add(Button::new(text).frame_when_inactive(false));
                    if join.clicked() {
                        self.session.set_team(team);
                    }
                    join.rect.left() - 6.0
                });
            }
            let text = format!("{} ({})", t(name), room.players.iter().filter(|p| p.team == team).count());
            let galley = clean::clipped(ui, text, theme::bold(14.0), color, end - head.left() - 10.0);
            ui.painter().galley(pos2(head.left() + 10.0, head.center().y - galley.size().y / 2.0), galley, color);
            ui.painter().hline(head.x_range(), head.bottom() + 1.0, (2.0, color));
            if i > 0 {
                ui.painter().vline(head.left(), column.y_range(), (1.0, theme::RAISED.gamma_multiply(0.4)));
            }
            self.players(ui, room, me, team, column.with_min_y(head.bottom() + 2.0), 27.0, Menu::Classic);
        }
        errand
    }

    /// La columna de la derecha: la partida arriba y la sala abajo.
    fn classic_buttons(
        &mut self,
        ui: &mut Ui,
        room: &Room,
        admin: bool,
        rect: Rect,
        items: &[Item],
        errand: &mut Option<Errand>,
    ) {
        let (matches, teams) =
            if admin { (Admin::match_orders(room, true), Admin::team_orders(room, true)) } else { Default::default() };
        let count = (matches.len() + teams.len() + items.len() + usize::from(self.confirm_exit)) as f32;
        // En ventanas bajas se encogen, para que quepan todos.
        let height = ((rect.height() - 14.0) / (count * 1.2)).min(31.0);
        let button = |ui: &mut Ui, enabled: bool, text: RichText, tip: &str| {
            let button = Button::new(text).truncate();
            let response = ui.add_enabled_ui(enabled, |ui| ui.add_sized([SIDE, height], button)).inner;
            if tip.is_empty() { response } else { response.on_hover_text(tip) }.clicked()
        };
        let squeeze = |ui: &mut Ui| {
            ui.spacing_mut().item_spacing.y = height / 5.0;
            (ui.spacing_mut().button_padding.y, ui.spacing_mut().interact_size.y) = (0.0, height);
        };
        place(ui, rect, Layout::top_down(Align::Center), |ui| {
            squeeze(ui);
            for (text, tip, order) in &matches {
                if button(ui, true, RichText::new(*text), tip) {
                    self.session.command(order);
                }
            }
            ui.add_space(8.0);
            for (text, tip, orders) in &teams {
                if button(ui, true, RichText::new(*text), tip) {
                    orders.iter().for_each(|order| self.session.command(order));
                }
            }
            if !admin && let Some(why) = Self::why_not(room) {
                ui.weak(why);
            }
        });
        place(ui, rect, Layout::bottom_up(Align::Center), |ui| {
            squeeze(ui);
            for item in items.iter().rev() {
                let mut text = RichText::new(item.text);
                if matches!(item.errand, Errand::Record) && self.session.health().recording {
                    text = text.color(Color32::from_rgb(255, 130, 120));
                }
                if button(ui, item.enabled, text, item.tip) {
                    *errand = Some(item.errand);
                }
            }
            if self.confirm_exit {
                ui.label(self.question());
            }
        });
    }

    fn classic_limits(&mut self, ui: &mut Ui, room: &Room, admin: bool, rect: Rect) {
        let free = admin && room.game.is_none();
        let wide = rect.width() > 600.0;
        let mut save = false;
        place(ui, rect, Layout::left_to_right(Align::Center), |ui| {
            for (i, limit) in Admin::limits(room).into_iter().enumerate() {
                // Los minutos ya lo dicen en su unidad.
                if wide || i > 0 {
                    ui.label(RichText::new(limit.name).color(theme::QUIET));
                }
                ui.add_enabled_ui(free, |ui| limit.combo(ui, &self.session));
            }
            if wide {
                ui.label(RichText::new(t("Estadio")).color(theme::QUIET));
            }
            let own = room.stadium.builtin.is_none();
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if admin && ui.add_enabled(free, Button::new(t("Elegir"))).clicked() {
                    self.admin.pick_map();
                }
                save = own && ui.button(t("Guardar")).on_hover_text(t("En tu carpeta de mapas")).clicked();
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    let color = if own { theme::GOLD } else { theme::TEXT };
                    ui.add(Label::new(RichText::new(maps::name(&room.stadium)).color(color)).truncate());
                });
            });
        });
        if save {
            self.save_map(room);
        }
    }

    fn may_join(&self, room: &Room, me: i32, team: Team) -> bool {
        room.player(me).is_some_and(|p| p.team != team && (p.admin || !room.teams_locked && room.game.is_none()))
    }

    /// Los de un equipo. Si no caben, se desplazan.
    #[allow(clippy::too_many_arguments)]
    fn players(&mut self, ui: &mut Ui, room: &Room, me: i32, team: Team, rect: Rect, height: f32, menu: Menu) {
        let admin = room.player(me).is_some_and(|p| p.admin);
        let mut order = None;
        place(ui, rect, Layout::top_down(Align::Min), |ui| {
            ScrollArea::vertical().id_salt(team as u8).auto_shrink(false).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                for player in room.players.iter().filter(|p| p.team == team) {
                    order = self.row(ui, player, me, admin, height, menu).or(order.take());
                }
            });
        });
        if admin {
            order = Admin::drop_zone(ui, rect, team).or(order);
        }
        if let Some(order) = order {
            self.session.command(&order);
        }
    }

    /// Un jugador de la lista: país, nombre y ping. Los administradores van en dorado.
    fn row(&mut self, ui: &mut Ui, player: &Player, me: i32, admin: bool, height: f32, menu: Menu) -> Option<Action> {
        let (rect, _) = ui.allocate_exact_size(size(ui.available_width(), height), Sense::hover());
        // Se coge por cualquier sitio de la fila.
        let sense = if admin { Sense::click_and_drag() } else { Sense::hover() };
        let response = ui.interact(rect, ui.scope_id().with(player.id), sense);
        let name = player.name.as_ref().map(|name| readable(&name.to_string())).unwrap_or_default();
        response.widget_info(|| WidgetInfo::labeled(if admin { Role::Button } else { Role::Label }, true, &name));
        let order = admin.then(|| self.admin.player(&response, player, me, menu == Menu::Clean)).flatten();
        if !ui.is_rect_visible(rect) {
            return order;
        }
        let modern = menu == Menu::Clean;
        let mut painter = ui.painter().clone();
        // El que se arrastra deja su hueco apagado.
        if Admin::dragged(ui.ctx()) == Some(player.id) {
            painter.multiply_opacity(0.3);
        }
        let own = player.id == me;
        let hovered = response.hovered() && !Admin::is_dragging(ui.ctx());
        let (radius, back) = if modern {
            (height / 2.0, Color32::from_white_alpha(if own { 22 } else { 12 }))
        } else {
            (0.0, if own { theme::SELECTED } else { theme::ROW_HOVER.gamma_multiply(0.6) })
        };
        if own || hovered {
            painter.rect_filled(rect, radius, back);
        }
        let mut x = rect.left() + if modern { 6.0 } else { 10.0 };
        let middle = rect.center().y;
        if modern {
            let fill = match player.team {
                Team::Red => clean::RED,
                Team::Blue => clean::BLUE,
                Team::Spectators => Color32::from_rgb(0x6d, 0x76, 0x72),
            };
            let avatar = player.room_avatar.as_ref().or(player.avatar.as_ref()).map(ToString::to_string);
            let avatar = avatar.unwrap_or_default();
            clean::disc(&painter, pos2(x + 14.0, middle), 13.0, fill, clean::avatar(name.trim(), &avatar));
            x += 38.0;
        }
        if let Some(flag) = player.flag.as_ref().map(ToString::to_string) {
            let (text, font, color) = match flags::text(&flag) {
                Some(flag) => (flag, theme::flag(), Color32::WHITE),
                None => (flag.to_uppercase(), egui::FontId::proportional(11.0), theme::QUIET),
            };
            let lift = if modern { 1.5 } else { 0.0 };
            painter.text(pos2(x, middle - lift), Align2::LEFT_CENTER, text, font, color);
        }
        x += if modern { 30.0 } else { 28.0 };
        let (font, small, gold) = if modern {
            (clean::strong(16.5), clean::text(14.5), clean::GOLD)
        } else if own {
            (theme::bold(14.5), egui::FontId::proportional(13.0), theme::GOLD)
        } else {
            (egui::FontId::proportional(14.5), egui::FontId::proportional(13.0), theme::GOLD)
        };
        let quiet = if modern { clean::DIM } else { theme::QUIET };
        let right = pos2(rect.right() - if modern { 14.0 } else { 10.0 }, middle);
        let ping = painter.text(right, Align2::RIGHT_CENTER, player.ping, small, quiet);
        let color = if player.admin { gold } else { theme::TEXT };
        let name = WidgetText::from(RichText::new(name).font(font.clone()).color(color));
        let width = (ping.left() - 8.0 - x).max(10.0);
        let name = name.into_galley(ui, Some(egui::TextWrapMode::Truncate), width, font);
        painter.galley(pos2(x, middle - name.size().y / 2.0), name, color);
        order
    }

    /// El marcador se dibuja encima del velo, y los rótulos no hacen falta.
    pub(super) fn is_veiled(&self, room: &Room, clear: Rect, settings: &Settings) -> bool {
        let open = self.menu || room.game.is_none();
        open && self.options.is_none() && settings.menu == Menu::Clean && clear.height() >= LOW
    }
}

/// Una palabra que se pulsa, a la altura de un texto normal.
fn link(ui: &mut Ui, text: &str) -> Response {
    let text = RichText::new(text).font(clean::text(15.0)).color(clean::QUIET);
    ui.add(Label::new(text).sense(Sense::click())).on_hover_cursor(CursorIcon::PointingHand)
}

/// Un valor que se puede cambiar, con su flecha. Devuelve dónde se pulsa, si se puede.
fn value(ui: &mut Ui, text: &str, free: bool) -> Option<Response> {
    if !free {
        ui.label(RichText::new(text).font(clean::strong(16.5)).color(Color32::WHITE));
        return None;
    }
    let galley = ui.painter().layout_no_wrap(text.to_owned(), clean::strong(16.5), Color32::WHITE);
    let (rect, response) = ui.allocate_exact_size(galley.size() + size(18.0, 0.0), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::ComboBox, true, text));
    ui.painter().galley(rect.min, galley, Color32::WHITE);
    let tip = rect.right_center() + size(-5.0, 3.0);
    let color = if response.hovered() { Color32::WHITE } else { clean::QUIET };
    let arrow = vec![tip + size(-5.0, -5.0), tip + size(5.0, -5.0), tip];
    ui.painter().add(egui::Shape::convex_polygon(arrow, color, egui::Stroke::NONE));
    Some(response.on_hover_cursor(CursorIcon::PointingHand))
}
