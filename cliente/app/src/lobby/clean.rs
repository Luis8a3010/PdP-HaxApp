//! Las salas en el menú limpio: la lista, el detalle de la elegida y entrar con un enlace.

use idiomas::{t, tr};
use std::time::Duration;

use egui::{
    Align, Color32, Key, Layout, Rect, Response, RichText, Role, ScrollArea, Sense, TextEdit, Ui, UiBuilder,
    WidgetInfo, pos2, vec2 as size,
};
use red::{rooms::VERSION, session::RoomId};

use super::{Choice, Click, Lobby, REFRESH, Row, link_box, star, title};
use crate::{
    clean::{self, BAD, BLUE, DIM, GOLD, Plan, QUIET, RED, clipped, strong, tapped, text, word},
    flags,
    settings::{Order, Settings},
};

const ROW: f32 = 72.0;
const ORDERS: [(Order, &str); 3] =
    [(Order::Distance, "Más cerca"), (Order::Players, "Más gente"), (Order::Name, "Por nombre")];

/// Los países que más salen en la lista. Del resto se enseñan las siglas.
const COUNTRIES: [(&str, &str); 62] = [
    ("ar", "Argentina"),
    ("at", "Austria"),
    ("au", "Australia"),
    ("ba", "Bosnia"),
    ("be", "Bélgica"),
    ("bg", "Bulgaria"),
    ("bo", "Bolivia"),
    ("br", "Brasil"),
    ("ca", "Canadá"),
    ("ch", "Suiza"),
    ("cl", "Chile"),
    ("co", "Colombia"),
    ("cr", "Costa Rica"),
    ("cu", "Cuba"),
    ("cz", "Chequia"),
    ("de", "Alemania"),
    ("dk", "Dinamarca"),
    ("do", "República Dominicana"),
    ("dz", "Argelia"),
    ("ec", "Ecuador"),
    ("ee", "Estonia"),
    ("eg", "Egipto"),
    ("es", "España"),
    ("fi", "Finlandia"),
    ("fr", "Francia"),
    ("gb", "Reino Unido"),
    ("gr", "Grecia"),
    ("gt", "Guatemala"),
    ("hn", "Honduras"),
    ("hr", "Croacia"),
    ("hu", "Hungría"),
    ("ie", "Irlanda"),
    ("il", "Israel"),
    ("it", "Italia"),
    ("jp", "Japón"),
    ("kr", "Corea del Sur"),
    ("lt", "Lituania"),
    ("lv", "Letonia"),
    ("ma", "Marruecos"),
    ("mk", "Macedonia del Norte"),
    ("mx", "México"),
    ("ni", "Nicaragua"),
    ("nl", "Países Bajos"),
    ("no", "Noruega"),
    ("pa", "Panamá"),
    ("pe", "Perú"),
    ("pl", "Polonia"),
    ("pr", "Puerto Rico"),
    ("pt", "Portugal"),
    ("py", "Paraguay"),
    ("ro", "Rumanía"),
    ("rs", "Serbia"),
    ("ru", "Rusia"),
    ("se", "Suecia"),
    ("si", "Eslovenia"),
    ("sk", "Eslovaquia"),
    ("sv", "El Salvador"),
    ("tr", "Turquía"),
    ("ua", "Ucrania"),
    ("us", "Estados Unidos"),
    ("uy", "Uruguay"),
    ("ve", "Venezuela"),
];

pub fn country(flag: &str) -> String {
    let flag = flag.trim().to_lowercase();
    COUNTRIES.iter().find(|(code, _)| *code == flag).map_or_else(|| flag.to_uppercase(), |(_, name)| t(name).into())
}

/// El país con su bandera delante, si la hay.
pub fn flagged(flag: &str) -> String {
    let name = country(flag);
    flags::text(flag).map_or_else(|| name.clone(), |picture| format!("{picture} {name}"))
}

fn kilometers(row: &Row) -> Option<String> {
    row.distance.is_finite().then(|| format!("{:.0} km", row.distance))
}

/// País y distancia, lo que se sepa.
fn whereabouts(row: &Row) -> String {
    match (flagged(&row.room.flag), kilometers(row)) {
        (country, None) => country,
        (country, Some(km)) if country.is_empty() => tr!("a {}", km),
        (country, Some(km)) => tr!("{}, a {}", country, km),
    }
}

/// Lo que se enseña de Jugar en el menú principal.
pub struct Featured {
    pub title: String,
    pub detail: String,
    pub button: Option<(&'static str, Choice)>,
}

impl Lobby {
    pub fn featured(&mut self, settings: &Settings) -> Featured {
        self.receive();
        let open = self.rows.iter().filter(|r| r.room.version == VERSION).count();
        let count =
            if open == 0 { String::new() } else { format!("\n{}", tr!("Hay {} salas abiertas ahora mismo.", open)) };
        let inside = |row: &Row| {
            let place = whereabouts(row);
            let place = if place.is_empty() { place } else { format!(", {place}") };
            tr!("{} de {} jugadores{}.{}", row.room.players, row.room.max_players, place, count)
        };
        if let Some(last) = &settings.last_room {
            if let Some(row) = self.find_last(last) {
                let full = row.room.players >= row.room.max_players;
                let choice = self.enter(&row.room.id);
                let state = match (&choice, full) {
                    (None, _) => t("Ahora usa otra versión de HaxBall."),
                    (_, true) => t("Está llena:"),
                    _ => "",
                };
                return Featured {
                    title: tr!("Vuelve a {}", row.title),
                    detail: format!("{state} {}", inside(row)).trim_start().to_owned(),
                    button: choice.map(|choice| (t("Volver a entrar"), choice)),
                };
            }
            let known = if self.loading.is_some() {
                t("Buscándola en la lista…")
            } else if let (Some(problem), true) = (&self.problem, self.rows.is_empty()) {
                problem
            } else {
                t("Ya no está en la lista pública, pero puede seguir abierta.")
            };
            let name = if last.name.is_empty() { t("la sala privada").into() } else { title(&last.name) };
            return Featured {
                title: tr!("Vuelve a {}", name),
                detail: format!("{known}{count}"),
                button: Some((t("Volver a entrar"), Choice::Link(last.id.clone()))),
            };
        }
        if let Some(row) = self.suggestion() {
            return Featured {
                title: row.title.clone(),
                detail: tr!("La sala con gente más cercana: {}", inside(row)),
                button: self.enter(&row.room.id).map(|choice| (t("Entrar a jugar"), choice)),
            };
        }
        let detail = match (&self.problem, self.loading.is_some()) {
            (_, true) => t("Pidiendo la lista de salas…"),
            (Some(problem), _) => problem,
            _ => t("Crea una sala o entra con un enlace."),
        };
        Featured { title: t("A jugar").into(), detail: detail.into(), button: None }
    }

    /// La lista y la sala elegida. `keys` dice si el teclado es para ella.
    pub fn show_rooms(
        &mut self,
        ui: &mut Ui,
        plan: &Plan,
        settings: &mut Settings,
        favorites: bool,
        keys: bool,
    ) -> Option<Choice> {
        self.receive();
        self.only_favorites = favorites;
        ui.scope_builder(UiBuilder::new().max_rect(plan.top), |ui| {
            let edit = TextEdit::singleline(&mut self.search).hint_text(t("Buscar por nombre"));
            let edit = edit.margin(egui::Margin::symmetric(18, 10)).desired_width(plan.top.width());
            ui.add(edit).widget_info(|| WidgetInfo::labeled(Role::TextInput, true, t("Buscar")));
        });
        let filters = plan.main.with_max_y(plan.main.top() + 28.0);
        ui.scope_builder(UiBuilder::new().max_rect(filters), |ui| filters_row(ui, settings));

        let ids: Vec<_> = self.visible(settings).iter().map(|r| r.room.id.clone()).collect();
        // Siempre hay una elegida, para que Enter y el detalle tengan de quién hablar.
        let mut at = ids.iter().position(|id| Some(id) == self.selected.as_ref()).unwrap_or(0);
        let list = plan.main.with_min_y(filters.bottom() + 10.0);
        let mut follow = false;
        if keys && !ids.is_empty() {
            let pressed = |key| ui.input(|i| i.key_pressed(key));
            let before = at;
            at = (at + usize::from(pressed(Key::ArrowDown))).min(ids.len() - 1);
            at = at.saturating_sub(usize::from(pressed(Key::ArrowUp)));
            follow = at != before;
        }
        self.selected = ids.get(at).cloned();
        let click = self.list(ui, list, settings, plan.side.is_none(), follow.then_some(at));
        let mut opened = None;
        match click {
            Some((Click::Star, id)) => self.toggle_star(settings, &id),
            Some((Click::Select, id)) => self.selected = Some(id),
            Some((Click::Open, id)) => opened = Some(id),
            None => {}
        }
        if let (Some(side), Some(id)) = (plan.side, self.selected.clone()) {
            match ui.scope_builder(UiBuilder::new().max_rect(side), |ui| self.detail(ui, settings, &id)).inner {
                Some(Click::Star) => self.toggle_star(settings, &id),
                Some(_) => opened = Some(id),
                None => {}
            }
        }
        if keys && tapped(ui, Key::Enter) {
            opened = self.selected.clone();
        }
        if let (true, Some(id)) = (keys && tapped(ui, Key::F), self.selected.clone()) {
            self.toggle_star(settings, &id);
        }
        self.status(ui, plan, ids.len());
        opened.and_then(|id| self.enter(&id))
    }

    fn toggle_star(&self, settings: &mut Settings, id: &RoomId) {
        if let Some(row) = self.rows.iter().find(|r| r.room.id == *id) {
            star(settings, row.room.name.clone());
        }
    }

    /// Cuántas salas hay y cómo pedirlas otra vez, abajo a la derecha.
    fn status(&mut self, ui: &mut Ui, plan: &Plan, shown: usize) {
        let area = plan.foot.with_min_x(plan.foot.right() - if plan.narrow { 190.0 } else { 420.0 });
        ui.scope_builder(UiBuilder::new().max_rect(area.with_max_y(area.top() + 28.0)), |ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let old = self.updated.is_none_or(|at| at.elapsed() >= REFRESH);
                if self.loading.is_some() {
                    ui.add(egui::Spinner::new().size(18.0).color(QUIET));
                } else if ui.add_enabled_ui(old, |ui| word(ui, t("Actualizar"), old, strong(15.5))).inner.clicked() {
                    self.refresh(ui.ctx());
                }
                ui.add_space(6.0);
                let (news, color) = match (&self.problem, self.ago()) {
                    // Sin salas, el problema ya sale en el sitio de la lista.
                    (Some(_), _) if self.rows.is_empty() => (String::new(), QUIET),
                    (Some(problem), _) => (problem.clone(), BAD),
                    (None, Some(_)) if plan.narrow => (String::new(), QUIET),
                    (None, Some(ago)) if shown == 1 => (tr!("1 sala, hace {}", ago), QUIET),
                    (None, Some(ago)) => (tr!("{} salas, hace {}", shown, ago), QUIET),
                    _ => (String::new(), QUIET),
                };
                ui.add(egui::Label::new(RichText::new(news).font(text(15.5)).color(color)).truncate());
                ui.ctx().request_repaint_after(Duration::from_secs(1));
            });
        });
    }

    /// Las filas. `alone` pone el botón de entrar en la elegida, porque no hay detalle al lado.
    fn list(
        &mut self,
        ui: &mut Ui,
        area: Rect,
        settings: &Settings,
        alone: bool,
        follow: Option<usize>,
    ) -> Option<(Click, RoomId)> {
        let mut click = None;
        let rows = self.visible(settings);
        let mut scroll = ScrollArea::vertical().id_salt("salas").auto_shrink(false);
        if let Some(at) = follow {
            let top = ROW * at as f32;
            scroll = scroll.vertical_scroll_offset(self.scrolled.clamp((top + ROW - area.height()).max(0.0), top));
        }
        let output = ui.scope_builder(UiBuilder::new().max_rect(area), |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            scroll.show_rows(ui, ROW, rows.len(), |ui, range| {
                for row in &rows[range] {
                    let chosen = self.selected.as_ref() == Some(&row.room.id);
                    let favorite = settings.favorites.contains(&row.room.name);
                    if let Some(what) = draw(ui, row, chosen, favorite, alone) {
                        click = Some((what, row.room.id.clone()));
                    }
                }
                if rows.is_empty() {
                    ui.add_space(20.0);
                    if self.only_favorites && !self.rows.is_empty() && self.search.is_empty() {
                        ui.weak(t("Ninguna de tus favoritas está abierta. Se marcan con la estrella de la lista."));
                    } else {
                        self.empty(ui);
                    }
                }
            })
        });
        self.scrolled = output.inner.state.clamped_offset().y;
        click
    }

    /// La sala elegida, a la derecha.
    fn detail(&self, ui: &mut Ui, settings: &Settings, id: &RoomId) -> Option<Click> {
        let row = self.rows.iter().find(|r| r.room.id == *id)?;
        let room = &row.room;
        let mut click = None;
        clean::figure(ui, &room.players.to_string(), &tr!("de {}", room.max_players));
        let (shown, taken, step) = seats(room.players, room.max_players, ui.available_width());
        let lines = shown.div_ceil(((ui.available_width() / step) as usize).max(1));
        let (dots, _) = ui.allocate_exact_size(size(ui.available_width(), step * lines.max(1) as f32), Sense::hover());
        let each = shown.div_ceil(lines.max(1)).max(1);
        for i in 0..shown {
            let color = if i >= taken { Color32::from_white_alpha(70) } else { [BLUE, RED][i % 2] };
            let place = size((i % each) as f32 + 0.5, (i / each) as f32 + 0.5) * step;
            ui.painter().circle_filled(dots.min + place, step * 0.34, color);
        }
        ui.add_space(6.0);
        let compatible = room.version == VERSION;
        let last = settings.last_room.as_ref().filter(|last| last.name == room.name).and_then(|last| last.ping);
        let ping = last.map(|ping| tr!("La última vez tuviste {} ms", ping));
        let place = whereabouts(row);
        let lines = [
            (!place.is_empty()).then_some((place, QUIET)),
            ping.map(|ping| (ping, QUIET)),
            Some((if room.password { t("Pide contraseña") } else { t("Sin contraseña") }.into(), QUIET)),
            (room.players >= room.max_players).then(|| (t("Está llena").into(), BAD)),
            (!compatible).then(|| (t("Usa otra versión de HaxBall").into(), BAD)),
        ];
        ui.spacing_mut().item_spacing.y = 5.0;
        for (line, color) in lines.into_iter().flatten() {
            ui.label(RichText::new(line).font(text(16.5)).color(color));
        }
        let favorite = settings.favorites.contains(&room.name);
        let mark = if favorite { t("★ En tus favoritas") } else { t("☆ Añadir a favoritas") };
        if word(ui, mark, favorite, text(16.5)).clicked() {
            click = Some(Click::Star);
        }
        ui.add_space(14.0);
        if compatible && clean::primary(ui, t("Entrar a jugar")).clicked() {
            click = Some(Click::Open);
        }
        click
    }

    /// Entrar en una sala con su enlace.
    pub fn show_link(&mut self, ui: &mut Ui) -> Option<Choice> {
        // El cursor se pone solo al llegar: si volviera siempre, Esc no saldría de aquí.
        let grab = self.link.is_none();
        let (typed, problem) = self.link.get_or_insert_default();
        ui.label(t("Pega el enlace que te pasaron. También vale para salas que no salen en la lista."));
        ui.add_space(4.0);
        let mut go = link_box(ui, typed, problem, grab);
        ui.add_space(8.0);
        go |= clean::primary(ui, t("Entrar")).clicked();
        ui.add_space(6.0);
        let keep = word(ui, t("Guardar en mis salas"), false, text(16.5)).clicked().then(|| typed.clone());
        let room = go.then(|| RoomId::parse(typed)).flatten();
        *problem |= go && room.is_none();
        if let Some(link) = keep {
            self.keep_link(link);
        }
        room.map(Choice::Link)
    }

    /// Al salir del apartado del enlace se olvida lo escrito.
    pub fn forget_link(&mut self) {
        self.link = None;
    }
}

/// Las fichas de una sala: cuántas, cuántas de color y cada cuánto van. Pueden ocupar dos filas.
fn seats(players: u8, max: u8, width: f32) -> (usize, usize, f32) {
    // Con más plazas que estas, cada ficha vale por varias.
    const MOST: usize = 40;
    let (players, max) = (usize::from(players.min(max)), usize::from(max));
    let shown = max.min(MOST);
    let taken = if max > MOST { (players * MOST).div_ceil(max) } else { players };
    (shown, taken, (width / shown.clamp(1, 20) as f32).min(18.0))
}

fn filters_row(ui: &mut Ui, settings: &mut Settings) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 16.0;
        for (order, name) in ORDERS {
            let name = t(name);
            if word(ui, name, settings.order == order, text(15.5)).clicked() {
                settings.order = order;
            }
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            for (on, name) in [(&mut settings.only_open, t("Sin clave")), (&mut settings.only_free, t("Con sitio"))] {
                if check(ui, *on, name).clicked() {
                    *on = !*on;
                }
            }
        });
    });
}

/// Un filtro: un punto encendido o apagado delante de su nombre.
fn check(ui: &mut Ui, on: bool, name: &str) -> Response {
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let response = word(ui, name, on, text(15.5));
        let (dot, _) = ui.allocate_exact_size(size(10.0, 28.0), Sense::hover());
        if on {
            ui.painter().circle_filled(dot.center(), 4.5, RED);
        } else {
            ui.painter().circle_stroke(dot.center(), 4.0, (1.3, DIM));
        }
        response
    })
    .inner
}

fn draw(ui: &mut Ui, row: &Row, chosen: bool, favorite: bool, alone: bool) -> Option<Click> {
    let room = &row.room;
    let (rect, _) = ui.allocate_exact_size(size(ui.available_width() - 8.0, ROW), Sense::hover());
    let id = ui.scope_id().with(room.id.as_str());
    let response = ui.interact(rect, id, Sense::click());
    let compatible = room.version == VERSION;
    response.widget_info(|| {
        let text = format!("{} {}/{}", room.name, room.players, room.max_players);
        WidgetInfo::selected(Role::ListBoxOption, compatible, chosen, text)
    });
    let painter = ui.painter().with_clip_rect(rect.expand(4.0).intersect(ui.clip_rect()));
    let hovered = ui.rect_contains_pointer(rect);
    let bright = compatible && (chosen || hovered);
    let color = if bright { Color32::WHITE } else { QUIET };
    let middle = rect.center().y;

    let place = Rect::from_center_size(pos2(rect.left() + 9.0, middle), size(26.0, 40.0));
    let mark = ui.interact(place, id.with("favorita"), Sense::click());
    mark.widget_info(|| WidgetInfo::selected(Role::CheckBox, true, favorite, t("Favorita")));
    let tone = if favorite { GOLD } else { Color32::from_white_alpha(if mark.hovered() { 230 } else { 60 }) };
    let symbol = if favorite { "★" } else { "☆" };
    painter.text(place.center(), egui::Align2::CENTER_CENTER, symbol, text(17.0), tone);

    let mut right = rect.right();
    let mut open = false;
    if chosen && alone && compatible {
        let button = Rect::from_min_max(pos2(right - 96.0, middle - 19.0), pos2(right, middle + 19.0));
        // En un hueco aparte: no debe empujar las filas de debajo.
        let mut inside = ui.new_child(UiBuilder::new().max_rect(button));
        let label = RichText::new(t("Entrar")).font(strong(15.5)).color(clean::INK);
        open = inside.put(button, egui::Button::new(label).fill(Color32::WHITE).corner_radius(19)).clicked();
    } else {
        let far = kilometers(row).unwrap_or_default();
        painter.text(pos2(right, middle), egui::Align2::RIGHT_CENTER, far, text(16.5), color);
    }
    right -= 102.0;
    let full = room.players >= room.max_players;
    let count = tr!("{} de {}", room.players, room.max_players);
    let tone = if full { BAD } else { color };
    let count = painter.text(pos2(right, middle), egui::Align2::RIGHT_CENTER, count, text(16.5), tone);
    right = count.left() - 14.0;

    let left = rect.left() + 28.0;
    // La elegida crece todo lo que se pueda sin que se corte su nombre.
    let letters: &[f32] = if chosen { &[23.0, 20.5, 18.0] } else { &[18.0] };
    let mut names = letters.iter().map(|&letter| clipped(ui, &row.title, strong(letter), color, right - left));
    let name =
        names.find(|name| !name.elided).unwrap_or_else(|| clipped(ui, &row.title, strong(18.0), color, right - left));
    let mut about = flagged(&room.flag);
    for (when, what) in [(room.password, t("con contraseña")), (!compatible, t("otra versión de HaxBall"))] {
        if when {
            about = if about.is_empty() { what.into() } else { format!("{about}, {what}") };
        }
    }
    let about = clipped(ui, about, text(15.0), if bright { QUIET } else { DIM }, right - left);
    let top = middle - (name.size().y + about.size().y) / 2.0;
    let under = top + name.size().y;
    painter.galley(pos2(left, top), name, color);
    painter.galley(pos2(left, under), about, QUIET);
    if response.has_focus() {
        painter.rect_stroke(rect, 12.0, (2.0, Color32::WHITE), egui::StrokeKind::Inside);
    }

    if mark.clicked() {
        Some(Click::Star)
    } else if open || response.double_clicked() {
        Some(Click::Open)
    } else {
        response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked().then_some(Click::Select)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn una_ficha_por_plaza_hasta_donde_cabe() {
        assert_eq!(seats(9, 14, 262.0), (14, 9, 18.0));
        assert_eq!(seats(0, 0, 262.0), (0, 0, 18.0));
        assert_eq!(seats(30, 30, 200.0), (30, 30, 10.0));
        // Lo que manda la lista no siempre cuadra.
        assert_eq!(seats(200, 10, 300.0).1, 10);
        assert_eq!(seats(255, 255, 200.0), (40, 40, 10.0));
        assert_eq!(seats(1, 255, 200.0), (40, 1, 10.0));
    }

    #[test]
    fn los_paises_salen_con_su_nombre() {
        assert_eq!((country("EC"), country("zz"), country("")), ("Ecuador".into(), "ZZ".into(), String::new()));
        assert!(COUNTRIES.is_sorted());
        assert_eq!((flagged("EC"), flagged("zz")), ("🇪🇨 Ecuador".into(), "ZZ".into()));
        assert!(COUNTRIES.iter().all(|(code, _)| flags::text(code).is_some()));
    }
}
