//! La lista de salas públicas.

use std::{
    cmp::Ordering,
    sync::mpsc::{self, Receiver, TryRecvError},
    thread,
    time::{Duration, Instant},
};

use egui::{
    Align, Align2, Button, Color32, FontId, Key, Layout, Rect, RichText, Role, ScrollArea, Sense, TextEdit, Ui,
    WidgetInfo, WidgetText, pos2, vec2 as size,
};
use red::{
    rooms::{self, Listed, Location, Place, Problem, VERSION},
    session::RoomId,
};

use crate::{
    chat::plain,
    settings::{Order, Settings},
    theme,
};

const ROW: f32 = 30.0;
/// HaxBall no renueva la lista más a menudo.
const REFRESH: Duration = Duration::from_secs(10);

type Fetched = (Result<Vec<Listed>, Problem>, Option<Location>);

/// Lo que el jugador quiere hacer.
pub enum Choice {
    Room { id: RoomId, name: String, password: bool },
    Link(RoomId),
    Create,
}

/// Una sala con lo que hace falta para buscarla y ordenarla.
struct Row {
    room: Listed,
    distance: f64,
    search: String,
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
    link: String,
    link_problem: bool,
    /// Se estaba escribiendo en algún sitio: ese Enter no es para entrar en la sala elegida.
    writing: bool,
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

    pub fn show(&mut self, ui: &mut Ui, settings: &mut Settings) -> Option<Choice> {
        self.receive();
        let mut choice = None;
        self.filters(ui, settings);
        let rows = self.visible(settings);
        let shown = rows.len();
        let players: u32 = rows.iter().map(|r| u32::from(r.room.players)).sum();

        let below = 44.0 + if self.link_problem { 22.0 } else { 0.0 };
        let table = (ui.available_height() - below - 56.0).max(ROW * 2.0);
        header(ui, settings);
        // Las órdenes de cada fila se aplican al final, cuando ya no se está recorriendo la lista.
        let (mut clicked, mut opened, mut starred) = (None, None, None);
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let area = ScrollArea::vertical().auto_shrink(false).max_height(table).min_scrolled_height(table);
            area.show_rows(ui, ROW, shown, |ui, range| {
                for (i, row) in range.clone().zip(&rows[range]) {
                    let favorite = settings.favorites.contains(&row.room.name);
                    let selected = self.selected.as_ref() == Some(&row.room.id);
                    match draw_row(ui, row, i % 2 == 1, selected, favorite) {
                        Some(Click::Star) => starred = Some(row.room.name.clone()),
                        Some(Click::Select) => clicked = Some(row.room.id.clone()),
                        Some(Click::Open) => opened = Some(row.room.id.clone()),
                        None => {}
                    }
                }
                if shown == 0 {
                    ui.add_space(24.0);
                    ui.vertical_centered(|ui| self.empty(ui));
                }
            });
        });
        ui.add_space(6.0);
        let enter_key = ui.input(|i| i.key_pressed(Key::Enter)) && !self.writing;
        let chosen = rows.iter().find(|r| Some(&r.room.id) == self.selected.as_ref());
        let usable = chosen.is_some_and(|r| r.room.version == VERSION);
        ui.horizontal(|ui| {
            let button = Button::new(RichText::new("Entrar").color(Color32::WHITE)).fill(theme::ACCENT);
            if ui.add_enabled(usable, button.min_size(size(110.0, 32.0))).clicked() || enter_key && usable {
                opened = self.selected.clone();
            }
            let create = ui.add(Button::new("Crear sala").min_size(size(110.0, 32.0))).clicked();
            ui.label(RichText::new(format!("{shown} salas · {players} jugadores")).color(theme::QUIET));
            choice = self.link_box(ui).or(create.then_some(Choice::Create));
        });
        if self.link_problem {
            ui.colored_label(theme::BAD, "Ese enlace no es de una sala de HaxBall");
        }
        self.writing = ui.memory(|m| m.focused().is_some());
        if let Some(row) = opened.and_then(|id| self.rows.iter().find(|r| r.room.id == id))
            && row.room.version == VERSION
        {
            let room = &row.room;
            choice = Some(Choice::Room { id: room.id.clone(), name: room.name.clone(), password: room.password });
            clicked = Some(room.id.clone());
        }
        self.selected = clicked.or(self.selected.take());
        if let Some(name) = starred {
            match settings.favorites.iter().position(|f| *f == name) {
                Some(at) => drop(settings.favorites.remove(at)),
                None => settings.favorites.push(name),
            }
        }
        choice
    }

    fn filters(&mut self, ui: &mut Ui, settings: &mut Settings) {
        ui.horizontal(|ui| {
            ui.add(TextEdit::singleline(&mut self.search).hint_text("Buscar sala").desired_width(240.0));
            ui.checkbox(&mut settings.only_free, "Con sitio");
            ui.checkbox(&mut settings.only_open, "Sin contraseña");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let old = self.updated.is_none_or(|at| at.elapsed() >= REFRESH);
                if self.loading.is_some() {
                    ui.spinner();
                } else if ui.add_enabled(old, Button::new("Actualizar")).clicked() {
                    self.refresh(ui.ctx());
                }
                if let Some(at) = self.updated {
                    let ago = at.elapsed().as_secs();
                    let ago = if ago < 60 { format!("hace {ago} s") } else { format!("hace {} min", ago / 60) };
                    ui.label(RichText::new(ago).color(theme::QUIET).small());
                    ui.ctx().request_repaint_after(Duration::from_secs(1));
                }
            });
        });
        if !self.rows.is_empty()
            && let Some(problem) = &self.problem
        {
            ui.colored_label(theme::BAD, problem);
        }
    }

    fn empty(&self, ui: &mut Ui) {
        if self.loading.is_some() {
            ui.weak("Pidiendo la lista de salas…");
        } else if self.rows.is_empty() {
            ui.weak(self.problem.as_deref().unwrap_or("No hay salas abiertas"));
        } else {
            ui.weak("Ninguna sala cumple esos filtros");
        }
    }

    fn link_box(&mut self, ui: &mut Ui) -> Option<Choice> {
        let mut choice = None;
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let button = ui.button("Entrar por enlace");
            let edit = TextEdit::singleline(&mut self.link).hint_text("https://www.haxball.com/play?c=…");
            let response = ui.add(edit.desired_width(260.0));
            if response.changed() {
                self.link_problem = false;
            }
            if button.clicked() || response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                let room = RoomId::parse(&self.link);
                self.link_problem = room.is_none();
                choice = room.map(Choice::Link);
            }
        });
        choice
    }
}

enum Click {
    Select,
    Open,
    Star,
}

/// Dónde empieza cada columna por la derecha: jugadores, clave, país y distancia.
const COLUMNS: [f32; 4] = [330.0, 240.0, 160.0, 16.0];

fn header(ui: &mut Ui, settings: &mut Settings) {
    let (rect, _) = ui.allocate_exact_size(size(ui.available_width(), 26.0), Sense::hover());
    let y = rect.center().y;
    let mut column = |x: f32, align: Align2, text: &str, order: Option<Order>| {
        let sorted = order == Some(settings.order);
        let color = if sorted { theme::TEXT } else { theme::QUIET };
        let text = if sorted { format!("{text} ▾") } else { text.to_owned() };
        let drawn = ui.painter().text(pos2(x, y), align, &text, FontId::proportional(12.5), color);
        if let Some(order) = order {
            let response = ui.interact(drawn.expand2(size(6.0, 5.0)), ui.scope_id().with(&text), Sense::click());
            response.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("Ordenar por {text}")));
            if response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                settings.order = order;
            }
        }
    };
    let right = rect.right();
    column(rect.left() + 40.0, Align2::LEFT_CENTER, "Sala", Some(Order::Name));
    column(right - COLUMNS[0], Align2::LEFT_CENTER, "Jugadores", Some(Order::Players));
    column(right - COLUMNS[1], Align2::LEFT_CENTER, "Acceso", None);
    column(right - COLUMNS[2], Align2::LEFT_CENTER, "País", None);
    column(right - COLUMNS[3], Align2::RIGHT_CENTER, "Distancia", Some(Order::Distance));
}

fn draw_row(ui: &mut Ui, row: &Row, odd: bool, selected: bool, favorite: bool) -> Option<Click> {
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
        theme::HOVER
    } else if odd {
        theme::RAISED.gamma_multiply(0.6)
    } else {
        Color32::TRANSPARENT
    };
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    painter.rect_filled(rect, 4.0, fill);
    let (y, right) = (rect.center().y, rect.right());
    let strong = if compatible { theme::TEXT } else { theme::QUIET };
    let font = FontId::proportional(14.5);

    let star_rect = Rect::from_center_size(pos2(rect.left() + 18.0, y), size(28.0, ROW));
    let star = ui.interact(star_rect, ui.scope_id().with((room.id.as_str(), "favorita")), Sense::click());
    star.widget_info(|| WidgetInfo::selected(Role::CheckBox, true, favorite, "Favorita"));
    let star_color =
        if favorite { theme::GOLD } else { Color32::from_white_alpha(if star.hovered() { 150 } else { 50 }) };
    painter.text(star_rect.center(), Align2::CENTER_CENTER, if favorite { "★" } else { "☆" }, font.clone(), star_color);

    let name_width = (right - COLUMNS[0] - rect.left() - 52.0).max(20.0);
    let name = WidgetText::from(RichText::new(&room.name).font(font.clone()).color(strong));
    let name = name.into_galley(ui, Some(egui::TextWrapMode::Truncate), name_width, font.clone());
    painter.galley(pos2(rect.left() + 40.0, y - name.size().y / 2.0), name, strong);

    let cell = |x: f32, align, text: &str, color| {
        painter.text(pos2(right - x, y), align, text, font.clone(), color);
    };
    let count_color = if full { theme::BAD } else { strong };
    cell(COLUMNS[0], Align2::LEFT_CENTER, &count, count_color);
    let access = match (compatible, room.password) {
        (false, _) => "Otra versión",
        (true, true) => "Contraseña",
        (true, false) => "",
    };
    cell(COLUMNS[1], Align2::LEFT_CENTER, access, theme::QUIET);
    cell(COLUMNS[2], Align2::LEFT_CENTER, &room.flag.to_uppercase(), theme::QUIET);
    let distance = if row.distance.is_finite() { format!("{:.0} km", row.distance) } else { "—".into() };
    cell(COLUMNS[3], Align2::RIGHT_CENTER, &distance, theme::QUIET);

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
