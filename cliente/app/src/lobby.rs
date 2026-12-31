//! La lista de salas públicas.

mod clean;
mod saved;

use idiomas::{t, tr};
use std::{
    cmp::Ordering,
    sync::mpsc::{self, Receiver, TryRecvError},
    thread,
    time::{Duration, Instant},
};

use egui::{
    Align, Align2, Color32, FontId, Key, Layout, Rect, RichText, Role, ScrollArea, Sense, TextEdit, Ui,
    UiBuilder, WidgetInfo, WidgetText, pos2, vec2 as size,
};
use red::{
    rooms::{self, Listed, Location, Place, Problem, VERSION},
    session::RoomId,
};

pub use saved::address;

use crate::{
    chat::{plain, readable},
    flags,
    settings::{LastRoom, Order, Settings},
    theme,
};

const ROW: f32 = 30.0;
/// El ancho de la columna de botones.
const SIDE: f32 = 170.0;
/// HaxBall no renueva la lista más a menudo.
const REFRESH: Duration = Duration::from_secs(10);

type Fetched = (Result<Vec<Listed>, Problem>, Option<Location>);

/// Lo que el jugador quiere hacer.
pub enum Choice {
    Room {
        id: RoomId,
        name: String,
        password: bool,
    },
    Link(RoomId),
    Create,
    /// Abrir una sala con esta contraseña.
    Host(String),
    Options,
    /// Se ha salido de los ajustes: toca guardarlos.
    Saved,
    /// Ha cambiado un ajuste fuera de ellos.
    Keep,
    Nick,
    Analysis,
    Skins,
    Board,
    Grounds,
    Music,
    Quit,
}

/// Una sala con lo que hace falta para buscarla y ordenarla.
struct Row {
    room: Listed,
    distance: f64,
    search: String,
    /// El nombre como se enseña.
    title: String,
}

fn title(name: &str) -> String {
    let clean = readable(name);
    if clean.trim().is_empty() { name.into() } else { clean.trim().into() }
}

#[derive(Default)]
pub struct Lobby {
    rows: Vec<Row>,
    location: Option<Location>,
    loading: Option<Receiver<Fetched>>,
    problem: Option<String>,
    updated: Option<Instant>,
    search: String,
    selected: Option<RoomId>,
    /// Solo lo ofrece el menú limpio, y no se guarda.
    only_favorites: bool,
    /// El enlace que se está escribiendo, y si no valía.
    link: Option<(String, bool)>,
    saved: saved::Saved,
    /// Se estaba escribiendo en algún sitio: ese Enter no es para entrar en la sala elegida.
    writing: bool,
    /// Cuánto se ha bajado en la lista del menú limpio.
    scrolled: f32,
}

impl Lobby {
    /// Pide la lista otra vez, si la que hay ya es vieja.
    pub fn refresh(&mut self, context: &egui::Context) {
        if self.loading.is_some() || self.updated.is_some_and(|at| at.elapsed() < REFRESH) {
            return;
        }
        let (sender, receiver) = mpsc::channel();
        let context = context.clone();
        let known = self.location.clone();
        thread::spawn(move || {
            let location = thread::spawn(move || known.or_else(|| rooms::location().ok()));
            let list = rooms::list();
            let _ = sender.send((list, location.join().ok().flatten()));
            context.request_repaint();
        });
        self.loading = Some(receiver);
    }

    pub fn listed(&self, id: &RoomId) -> Option<&Listed> {
        self.rows.iter().map(|row| &row.room).find(|room| room.id == *id)
    }

    pub fn place(&self) -> Place {
        self.location.as_ref().map_or(Place { lat: 0.0, lon: 0.0 }, |l| l.place)
    }

    pub fn flag(&self) -> &str {
        self.location.as_ref().map_or("", |l| &l.flag)
    }

    fn receive(&mut self) {
        let Some(loading) = &self.loading else { return };
        match loading.try_recv() {
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => {}
            Ok((list, location)) => {
                self.location = location;
                match list {
                    Ok(list) => self.set(list),
                    Err(problem) => self.problem = Some(problem.to_string()),
                }
            }
        }
        self.loading = None;
    }

    fn set(&mut self, list: Vec<Listed>) {
        let place = self.location.as_ref().map(|l| l.place);
        let row = |room: Listed| Row {
            distance: place.map_or(f64::INFINITY, |place| place.distance(room.place)),
            search: plain(&room.name),
            title: title(&room.name),
            room,
        };
        self.rows = list.into_iter().map(row).collect();
        self.problem = None;
        self.updated = Some(Instant::now());
    }

    /// Las salas que se enseñan, en orden.
    fn visible(&self, settings: &Settings) -> Vec<&Row> {
        let words = plain(&self.search);
        let words: Vec<_> = words.split_whitespace().collect();
        let mut rows: Vec<_> = self
            .rows
            .iter()
            .filter(|row| {
                let room = &row.room;
                (!settings.only_free || room.players < room.max_players)
                    && (!settings.only_open || !room.password)
                    && (!self.only_favorites || settings.favorites.contains(&room.name))
                    && words.iter().all(|word| row.search.contains(word))
            })
            .collect();
        let favorite = |row: &Row| settings.favorites.contains(&row.room.name);
        rows.sort_by_cached_key(|row| !favorite(row));
        let favorites = rows.iter().take_while(|row| favorite(row)).count();
        let order = |a: &&Row, b: &&Row| -> Ordering {
            let nearest = a.distance.total_cmp(&b.distance);
            match settings.order {
                Order::Distance => nearest.then(b.room.players.cmp(&a.room.players)),
                Order::Players => b.room.players.cmp(&a.room.players).then(nearest),
                Order::Name => a.search.cmp(&b.search).then(nearest),
            }
        };
        let (first, rest) = rows.split_at_mut(favorites);
        first.sort_by(order);
        rest.sort_by(order);
        rows
    }

    /// La última sala, si sigue en la lista. Al volver a abrirla cambia de identificador, pero no de nombre.
    fn find_last(&self, last: &LastRoom) -> Option<&Row> {
        let same = self.rows.iter().filter(|r| !last.name.is_empty() && r.room.name == last.name);
        self.rows
            .iter()
            .find(|r| r.room.id == last.id)
            .or_else(|| same.min_by(|a, b| a.distance.total_cmp(&b.distance)))
    }

    /// La más cercana con gente, sitio y la puerta abierta.
    fn suggestion(&self) -> Option<&Row> {
        let open = |r: &&Row| {
            let room = &r.room;
            room.version == VERSION && !room.password && (1..room.max_players).contains(&room.players)
        };
        self.rows.iter().filter(open).min_by(|a, b| a.distance.total_cmp(&b.distance))
    }

    /// Entrar en una sala de la lista, si se puede.
    fn enter(&self, id: &RoomId) -> Option<Choice> {
        let room = &self.rows.iter().find(|r| r.room.id == *id)?.room;
        let choice = || Choice::Room { id: room.id.clone(), name: room.name.clone(), password: room.password };
        (room.version == VERSION).then(choice)
    }

    fn enter_pressed(&self, ui: &Ui) -> bool {
        ui.input(|i| i.key_pressed(Key::Enter)) && !self.writing && self.link.is_none() && !self.saved.open
    }

    /// Hace cuánto se pidió la lista.
    fn ago(&self) -> Option<String> {
        let ago = self.updated?.elapsed().as_secs();
        Some(if ago < 60 { format!("{ago} s") } else { format!("{} min", ago / 60) })
    }

    pub fn show(&mut self, ui: &mut Ui, settings: &mut Settings) -> Option<Choice> {
        self.receive();
        self.only_favorites = false;
        let mut choice = heading(ui, settings);
        ui.add_space(10.0);
        let mut area = ui.available_rect_before_wrap();
        if let (Some(problem), false) = (&self.problem, self.rows.is_empty()) {
            ui.colored_label(theme::BAD, problem);
            area.min.y += 26.0;
        }
        let left = area.with_max_x(area.right() - SIDE - 20.0);
        let mut opened = ui.scope_builder(UiBuilder::new().max_rect(left), |ui| self.table(ui, settings)).inner;
        let side = area.with_min_x(area.right() - SIDE);
        let mut top = side.top();
        // En ventanas bajas se encogen, para que quepan todos.
        let share = (side.height() / 290.0).min(1.0);
        let mut place = |tall: f32, gap: f32| {
            let rect = Rect::from_min_size(pos2(side.left(), top), size(SIDE, tall * share));
            top += (tall + gap) * share;
            rect
        };
        let chosen = self.rows.iter().find(|r| Some(&r.room.id) == self.selected.as_ref());
        let usable = chosen.is_some_and(|r| r.room.version == VERSION);
        if theme::button(ui, place(44.0, 8.0), t("Entrar"), theme::MAIN, usable).clicked()
            || self.enter_pressed(ui) && usable
        {
            opened = self.selected.clone();
        }
        let old = self.updated.is_none_or(|at| at.elapsed() >= REFRESH);
        let ready = self.loading.is_none() && old;
        if theme::button(ui, place(32.0, 22.0), t("Actualizar"), theme::RAISED, ready).clicked() {
            self.refresh(ui.ctx());
        }
        if theme::button(ui, place(32.0, 8.0), t("Crear sala"), theme::RAISED, true).clicked() {
            choice = Some(Choice::Create);
        }
        if theme::button(ui, place(32.0, 8.0), t("Entrar por enlace"), theme::RAISED, true).clicked() {
            self.link = Some((String::new(), false));
        }
        if theme::button(ui, place(32.0, 8.0), t("Salas guardadas"), theme::RAISED, true).clicked() {
            self.saved.open = true;
        }
        let state = if self.loading.is_some() {
            t("Actualizando…").into()
        } else {
            ui.ctx().request_repaint_after(Duration::from_secs(1));
            let ago = self.ago().map(|ago| tr!(", hace {}", ago)).unwrap_or_default();
            tr!("{} salas", self.visible(settings).len()) + &ago
        };
        let font = FontId::proportional(13.0);
        ui.painter().text(side.right_bottom(), Align2::RIGHT_BOTTOM, state, font, theme::QUIET);
        self.writing = ui.memory(|m| m.focused().is_some());
        choice = opened.and_then(|id| self.enter(&id)).or(choice);
        choice = self.ask_link(ui).or(choice);
        choice = self.show_saved_box(ui, settings).or(choice);
        if self.ask_saved(ui, settings) { choice.or(Some(Choice::Keep)) } else { choice }
    }

    /// Los filtros y la tabla. Devuelve la sala que se abre con doble clic.
    fn table(&mut self, ui: &mut Ui, settings: &mut Settings) -> Option<RoomId> {
        let filters = ui.max_rect().with_max_y(ui.max_rect().top() + 32.0);
        ui.scope_builder(UiBuilder::new().max_rect(filters), |ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.checkbox(&mut settings.only_open, t("Sin contraseña"));
                ui.checkbox(&mut settings.only_free, t("Con sitio"));
                ui.add_space(4.0);
                let search = TextEdit::singleline(&mut self.search).hint_text(t("Buscar por nombre"));
                let search = search.align(Align2::LEFT_CENTER).margin(egui::Margin::symmetric(12, 6));
                ui.add_sized([ui.available_width(), 32.0], search);
            });
        });
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.add_space(8.0);
        header(ui, settings);
        let table = ui.available_height().max(ROW * 2.0);
        let area = ui.available_rect_before_wrap();
        ui.painter().rect_filled(area, 5.0, theme::DARK);
        // Las órdenes de cada fila se aplican al final, cuando ya no se está recorriendo la lista.
        let (mut clicked, mut opened, mut starred) = (None, None, None);
        let rows = self.visible(settings);
        let area = ScrollArea::vertical().auto_shrink(false).max_height(table).min_scrolled_height(table);
        area.show_rows(ui, ROW, rows.len(), |ui, range| {
            for (i, row) in rows.iter().enumerate().take(range.end).skip(range.start) {
                let favorite = settings.favorites.contains(&row.room.name);
                let selected = self.selected.as_ref() == Some(&row.room.id);
                match draw_row(ui, row, theme::STRIPES[i % 2], selected, favorite) {
                    Some(Click::Star) => starred = Some(row.room.name.clone()),
                    Some(Click::Select) => clicked = Some(row.room.id.clone()),
                    Some(Click::Open) => opened = Some(row.room.id.clone()),
                    None => {}
                }
            }
            if rows.is_empty() {
                ui.add_space(24.0);
                ui.vertical_centered(|ui| self.empty(ui));
            }
        });
        self.selected = opened.clone().or(clicked).or(self.selected.take());
        if let Some(name) = starred {
            star(settings, name);
        }
        opened
    }

    fn empty(&self, ui: &mut Ui) {
        if self.loading.is_some() {
            ui.weak(t("Pidiendo la lista de salas…"));
        } else if self.rows.is_empty() {
            ui.weak(self.problem.as_deref().unwrap_or(t("No hay salas abiertas")));
        } else {
            ui.weak(t("Ninguna sala cumple esos filtros"));
        }
    }

    fn ask_link(&mut self, ui: &mut Ui) -> Option<Choice> {
        let (text, problem) = self.link.as_mut()?;
        let (mut go, mut keep, mut cancel) = (false, false, ui.input(|i| i.key_pressed(Key::Escape)));
        theme::dialog(ui, t("Entrar por enlace"), 360.0, |ui| {
            go = link_box(ui, text, problem, true);
            ui.horizontal(|ui| {
                go |= ui.button(t("Entrar")).clicked();
                keep = ui.button(t("Guardar")).on_hover_text(t("En tus salas guardadas")).clicked();
                cancel |= ui.button(t("Cancelar")).clicked();
            });
        });
        let room = go.then(|| RoomId::parse(text)).flatten();
        *problem |= go && room.is_none();
        if keep {
            let link = std::mem::take(text);
            self.keep_link(link);
        }
        if keep || cancel || room.is_some() {
            self.link = None;
        }
        room.map(Choice::Link)
    }
}

/// La caja del enlace y su aviso. `grab` le pone el cursor. Devuelve si se pulsó Enter.
fn link_box(ui: &mut Ui, text: &mut String, problem: &mut bool, grab: bool) -> bool {
    let edit = TextEdit::singleline(text).hint_text("https://www.haxball.com/play?c=…");
    let edit = ui.add(edit.desired_width(f32::INFINITY));
    *problem &= !edit.changed();
    let go = if grab { theme::focus(ui, &edit) } else { edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) };
    if *problem {
        ui.colored_label(theme::BAD, t("Ese enlace no es de una sala de HaxBall"));
    }
    go
}

/// Pone o quita una sala de las favoritas.
fn star(settings: &mut Settings, name: String) {
    match settings.favorites.iter().position(|f| *f == name) {
        Some(at) => drop(settings.favorites.remove(at)),
        None => settings.favorites.push(name),
    }
}

enum Click {
    Select,
    Open,
    Star,
}

/// Los apartados del menú clásico, y quién juega.
fn heading(ui: &mut Ui, settings: &Settings) -> Option<Choice> {
    let (rect, _) = ui.allocate_exact_size(size(ui.available_width(), 58.0), Sense::hover());
    ui.painter().hline(rect.x_range(), rect.bottom(), (1.0, theme::EDGE));
    let mut choice = None;

    let profile = settings.profile();
    let nick = crate::clean::clipped(ui, &profile.nick, theme::bold(14.5), theme::TEXT, 130.0);
    let own = Rect::from_min_max(pos2(rect.right() - nick.size().x - 40.0, rect.top() + 12.0), rect.max - size(0.0, 10.0));
    let response = ui.interact(own, ui.scope_id().with("nick"), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, tr!("Cambiar nick: {}", profile.nick)));
    let color = if response.hovered() { theme::GOLD } else { theme::TEXT };
    let at = pos2(own.left(), own.center().y - nick.size().y / 2.0);
    ui.painter().galley_with_override_text_color(at, nick, color);
    let letters = crate::clean::avatar(&profile.nick, &profile.avatar);
    crate::clean::disc(ui.painter(), pos2(own.right() - 14.0, own.center().y), 14.0, crate::clean::RED, letters);
    let hand = egui::CursorIcon::PointingHand;
    if response.on_hover_cursor(hand).on_hover_text(t("Cambiar nick")).clicked() {
        choice = Some(Choice::Nick);
    }

    let tabs = [
        (t("Salas"), None),
        (t("Ajustes"), Some(Choice::Options)),
        (t("Skins"), Some(Choice::Skins)),
        (t("Marcador"), Some(Choice::Board)),
        (t("Estadios"), Some(Choice::Grounds)),
        (t("Música"), Some(Choice::Music)),
        (t("Análisis"), Some(Choice::Analysis)),
    ];
    let free = own.left() - rect.left() - 12.0;
    let widths = |ui: &Ui, points: f32| {
        let each = |(name, _): &(&str, _)| {
            ui.painter().layout_no_wrap((*name).into(), theme::bold(points), theme::TEXT).size().x
        };
        tabs.iter().map(each).collect::<Vec<_>>()
    };
    // En ventanas estrechas se juntan, y si aún no caben, con la letra menor.
    let points = [14.5, 13.0, 11.5].into_iter().find(|points| widths(ui, *points).iter().sum::<f32>() + 56.0 < free);
    let points = points.unwrap_or(10.5);
    let widths = widths(ui, points);
    let gap = ((free - widths.iter().sum::<f32>()) / tabs.len() as f32).clamp(4.0, 28.0);
    let mut left = rect.left();
    for ((name, go), wide) in tabs.into_iter().zip(widths) {
        let tab = Rect::from_x_y_ranges(left..=left + wide + gap, rect.bottom() - 38.0..=rect.bottom());
        left = tab.right();
        let here = go.is_none();
        let response = ui.interact(tab, ui.scope_id().with(name), Sense::click());
        response.widget_info(|| WidgetInfo::selected(Role::Button, true, here, name));
        let lit = here || response.hovered() || response.has_focus();
        let color = if lit { theme::TEXT } else { Color32::from_rgb(0xb7, 0xc3, 0xcb) };
        ui.painter().text(tab.center() - size(0.0, 1.0), Align2::CENTER_CENTER, name, theme::bold(points), color);
        if lit {
            let line = tab.with_min_y(tab.bottom() - 3.0);
            ui.painter().rect_filled(line, 0.0, if here { theme::LINE } else { theme::HOVER });
        }
        if response.on_hover_cursor(hand).clicked() {
            choice = go.or(choice);
        }
    }
    choice
}

/// Dónde está cada columna por la derecha: jugadores, clave, país y distancia. Las tres primeras, por su centro.
/// En una tabla estrecha el país no sale, para que quepa el nombre.
fn columns(width: f32) -> [f32; 4] {
    if width < 500.0 { [178.0, 118.0, f32::NAN, 16.0] } else { [262.0, 192.0, 133.0, 16.0] }
}

fn header(ui: &mut Ui, settings: &mut Settings) {
    let (rect, _) = ui.allocate_exact_size(size(ui.available_width(), 30.0), Sense::hover());
    let y = rect.center().y;
    let places = columns(rect.width());
    let mut column = |x: f32, align: Align2, text: &str, order: Option<Order>| {
        let sorted = order == Some(settings.order);
        let color = if sorted { theme::TEXT } else { theme::QUIET };
        let text = if sorted { format!("{text} ▾") } else { text.to_owned() };
        let drawn = ui.painter().text(pos2(x, y), align, &text, theme::bold(13.0), color);
        if let Some(order) = order {
            let response = ui.interact(drawn.expand2(size(6.0, 5.0)), ui.scope_id().with(&text), Sense::click());
            response.widget_info(|| WidgetInfo::labeled(Role::Button, true, tr!("Ordenar por {}", text)));
            if response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                settings.order = order;
            }
        }
    };
    let right = rect.right();
    column(rect.left() + 40.0, Align2::LEFT_CENTER, t("Nombre"), Some(Order::Name));
    column(right - places[0], Align2::CENTER_CENTER, t("Jugadores"), Some(Order::Players));
    column(right - places[1], Align2::CENTER_CENTER, t("Clave"), None);
    if places[2].is_finite() {
        column(right - places[2], Align2::CENTER_CENTER, t("País"), None);
    }
    column(right - places[3], Align2::RIGHT_CENTER, t("Distancia"), Some(Order::Distance));
}

fn draw_row(ui: &mut Ui, row: &Row, back: Color32, selected: bool, favorite: bool) -> Option<Click> {
    let room = &row.room;
    let (rect, _) = ui.allocate_exact_size(size(ui.available_width(), ROW), Sense::hover());
    let response = ui.interact(rect, ui.scope_id().with(room.id.as_str()), Sense::click());
    let (compatible, full) = (room.version == VERSION, room.players >= room.max_players);
    let count = format!("{}/{}", room.players, room.max_players);
    response.widget_info(|| {
        WidgetInfo::selected(Role::ListBoxOption, compatible, selected, format!("{} {count}", room.name))
    });
    let fill = if selected {
        theme::SELECTED
    } else if response.hovered() {
        theme::ROW_HOVER
    } else {
        back
    };
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    painter.rect_filled(rect, 0.0, fill);
    let (y, right, places) = (rect.center().y, rect.right(), columns(rect.width()));
    let strong = if compatible { theme::TEXT } else { theme::QUIET };
    let font = FontId::proportional(14.5);
    let title = if selected { theme::bold(14.5) } else { font.clone() };

    let star_rect = Rect::from_center_size(pos2(rect.left() + 21.0, y), size(30.0, ROW));
    let star = ui.interact(star_rect, ui.scope_id().with((room.id.as_str(), "favorita")), Sense::click());
    star.widget_info(|| WidgetInfo::selected(Role::CheckBox, true, favorite, t("Favorita")));
    let star_color =
        if favorite { theme::GOLD } else { Color32::from_white_alpha(if star.hovered() { 150 } else { 50 }) };
    painter.text(star_rect.center(), Align2::CENTER_CENTER, if favorite { "★" } else { "☆" }, font.clone(), star_color);

    let name_width = (right - places[0] - rect.left() - 76.0).max(20.0);
    let name = WidgetText::from(RichText::new(&row.title).font(title.clone()).color(strong));
    let name = name.into_galley(ui, Some(egui::TextWrapMode::Truncate), name_width, title);
    painter.galley(pos2(rect.left() + 40.0, y - name.size().y / 2.0), name, strong);

    let cell = |x: f32, align, text: &str, color| {
        painter.text(pos2(right - x, y), align, text, font.clone(), color);
    };
    let count_color = if full { theme::BAD } else { strong };
    cell(places[0], Align2::CENTER_CENTER, &count, count_color);
    let access = match (compatible, room.password) {
        (false, _) => t("Otra vers."),
        (true, true) => t("Sí"),
        (true, false) => t("No"),
    };
    cell(places[1], Align2::CENTER_CENTER, access, theme::QUIET);
    match flags::text(&room.flag) {
        _ if places[2].is_nan() => {}
        Some(flag) => {
            let drawn = painter.text(pos2(right - places[2], y), Align2::CENTER_CENTER, flag, theme::flag(), strong);
            if ui.rect_contains_pointer(drawn.expand(4.0)) {
                response.show_tooltip_text(clean::country(&room.flag));
            }
        }
        None => cell(places[2], Align2::CENTER_CENTER, &room.flag.to_uppercase(), theme::QUIET),
    }
    let distance = if row.distance.is_finite() { format!("{:.0} km", row.distance) } else { "—".into() };
    cell(places[3], Align2::RIGHT_CENTER, &distance, theme::QUIET);

    if star.clicked() {
        Some(Click::Star)
    } else if response.double_clicked() {
        Some(Click::Open)
    } else {
        response.clicked().then_some(Click::Select)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::SavedRoom;

    fn lobby() -> Lobby {
        let room = |id: &str, name: &str, lon, players, password| Listed {
            id: RoomId::parse(id).unwrap(),
            version: VERSION,
            name: name.into(),
            flag: "ec".into(),
            place: Place { lat: 0.0, lon },
            password,
            players,
            max_players: 10,
        };
        let mut lobby = Lobby {
            location: Some(Location { place: Place { lat: 0.0, lon: 0.0 }, flag: "ec".into() }),
            ..Lobby::default()
        };
        lobby.set(vec![
            room("sala-lejos", "Fútbol LEJOS", 50.0, 9, false),
            room("sala-cerca", "Real Soccer cerca", 1.0, 2, false),
            room("sala-llena", "Real Soccer llena", 5.0, 10, false),
            room("sala-clave", "Entreno", 2.0, 4, true),
        ]);
        lobby
    }

    fn names(lobby: &Lobby, settings: &Settings) -> Vec<String> {
        lobby.visible(settings).iter().map(|r| r.room.name.split(' ').next_back().unwrap().into()).collect()
    }

    #[test]
    fn ordena_y_pone_antes_las_favoritas() {
        let (lobby, mut settings) = (lobby(), Settings::default());
        assert_eq!(names(&lobby, &settings), ["cerca", "Entreno", "llena", "LEJOS"]);
        settings.order = Order::Players;
        assert_eq!(names(&lobby, &settings), ["llena", "LEJOS", "Entreno", "cerca"]);
        settings.favorites = vec!["Entreno".into(), "Real Soccer cerca".into()];
        assert_eq!(names(&lobby, &settings), ["Entreno", "cerca", "llena", "LEJOS"]);
        settings.order = Order::Name;
        assert_eq!(names(&lobby, &settings), ["Entreno", "cerca", "LEJOS", "llena"]);
    }

    #[test]
    fn el_nombre_se_ensena_con_sus_banderas() {
        assert_eq!(title("🇪🇨\u{3164} Futsal ⚽"), "🇪🇨  Futsal ⚽");
        assert_eq!(title("  "), "  ");
    }

    #[test]
    fn encuentra_la_ultima_sala_aunque_cambie_de_enlace() {
        let lobby = lobby();
        let last = |id: &str, name: &str| LastRoom { id: RoomId::parse(id).unwrap(), name: name.into(), ping: None };
        let found = |last| lobby.find_last(&last).map(|row| row.room.id.as_str().to_owned());
        assert_eq!(found(last("sala-clave", "otro nombre")).as_deref(), Some("sala-clave"));
        assert_eq!(found(last("sala-vieja", "Entreno")).as_deref(), Some("sala-clave"));
        assert_eq!(found(last("sala-vieja", "cerrada")), None);
        // De una sala sin nombre no se sabe cuál era.
        assert_eq!(found(last("sala-vieja", "")), None);
    }

    #[test]
    fn propone_la_sala_con_gente_mas_cercana() {
        let mut lobby = lobby();
        assert_eq!(lobby.suggestion().map(|r| r.room.id.as_str()), Some("sala-cerca"));
        // Ni la llena ni la que pide contraseña.
        lobby.rows.retain(|r| r.room.id.as_str() != "sala-cerca");
        assert_eq!(lobby.suggestion().map(|r| r.room.id.as_str()), Some("sala-lejos"));
        lobby.rows[0].room.players = 0;
        assert_eq!(lobby.suggestion().map(|r| r.room.id.as_str()), None);
    }

    #[test]
    fn sin_conexion_no_se_da_por_cerrada_la_ultima_sala() {
        let last = LastRoom { id: RoomId::parse("AAAAAAAAAAA").unwrap(), name: "Futsal".into(), ping: None };
        let settings = Settings { last_room: Some(last), ..Settings::default() };
        let mut lobby = Lobby { problem: Some("Sin conexión".into()), ..Lobby::default() };
        assert_eq!(lobby.featured(&settings).detail, "Sin conexión");
        lobby.problem = None;
        assert!(lobby.featured(&settings).detail.contains("Ya no está"));
    }

    #[test]
    fn se_pueden_ver_solo_las_favoritas() {
        let (mut lobby, mut settings) = (lobby(), Settings::default());
        settings.favorites = vec!["Entreno".into()];
        assert_eq!(lobby.visible(&settings).len(), 4);
        lobby.only_favorites = true;
        assert_eq!(names(&lobby, &settings), ["Entreno"]);
    }

    #[test]
    fn una_sala_guardada_dice_si_esta_en_la_lista() {
        let mut lobby = lobby();
        let saved = |id: &str| SavedRoom { id: RoomId::parse(id).unwrap(), name: "mía".into() };
        assert_eq!(lobby.state(&saved("sala-clave")), "🇪🇨 Ecuador, 4 de 10 jugadores");
        assert_eq!(lobby.state(&saved("sala-oculta")), "No sale en la lista pública");
        // Se entra igual, y si pide contraseña se pregunta antes.
        let asks = |id| matches!(lobby.visit(&saved(id)), Choice::Room { password: true, .. });
        assert!(asks("sala-clave") && !asks("sala-cerca") && !asks("sala-oculta"));
        // Sin lista no se dice nada.
        lobby = Lobby::default();
        assert_eq!(lobby.state(&saved("sala-oculta")), "");
    }

    #[test]
    fn filtra_y_busca_sin_tildes_ni_mayusculas() {
        let (mut lobby, mut settings) = (lobby(), Settings::default());
        settings.only_free = true;
        assert_eq!(names(&lobby, &settings), ["cerca", "Entreno", "LEJOS"]);
        settings.only_open = true;
        assert_eq!(names(&lobby, &settings), ["cerca", "LEJOS"]);
        lobby.search = "futbol lejos".into();
        assert_eq!(names(&lobby, &settings), ["LEJOS"]);
        lobby.search = "SOCCER real".into();
        assert_eq!(names(&lobby, &settings), ["cerca"]);
    }
}
