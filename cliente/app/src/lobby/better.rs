//! El menú mejorado: la última sala en portada, tarjetas de salas y accesos.

use egui::{
    Align, Align2, Button, Color32, ComboBox, CornerRadius, FontId, Galley, Id, Layout, Margin, Painter, Rect,
    Response, RichText, Role, ScrollArea, Sense, Shape, Stroke, StrokeKind, TextEdit, TextWrapMode, Ui, UiBuilder,
    Vec2, WidgetInfo, WidgetText, pos2, vec2 as size,
};
use red::rooms::VERSION;
use std::{sync::Arc, time::Duration};

use super::{Choice, Click, Lobby, REFRESH, Row, star, title};
use crate::{
    hero::{Hero, Me, NIGHT, fade},
    settings::{Order, Settings},
    theme,
};

const CARD: Color32 = Color32::from_rgb(0x18, 0x25, 0x34);
const CARD_HOVER: Color32 = Color32::from_rgb(0x1e, 0x2e, 0x40);
const CHIP: Color32 = Color32::from_rgb(0x1b, 0x29, 0x38);
const FREE: Color32 = Color32::from_rgb(0x2b, 0x3c, 0x4e);
const LIGHT: Color32 = Color32::from_rgb(0xdf, 0xe8, 0xf1);
const SOFT: Color32 = Color32::from_rgb(0xa9, 0xb8, 0xc7);
const RED: Color32 = Color32::from_rgb(0xe5, 0x6e, 0x56);
const BLUE: Color32 = Color32::from_rgb(0x56, 0x89, 0xe5);
const GREEN: Color32 = Color32::from_rgb(0x6f, 0xc0, 0x8d);
/// Lo que se lee sobre el rojo.
const INK: Color32 = Color32::from_rgb(0x1d, 0x08, 0x03);

const CARD_HEIGHT: f32 = 58.0;
const GAP: f32 = 10.0;

const ORDERS: [(Order, &str); 3] =
    [(Order::Distance, "Más cerca"), (Order::Players, "Más gente"), (Order::Name, "Por nombre")];

/// Dibuja un acceso en su tarjeta.
type Drawing = fn(&Painter, Rect, Color32);

/// Cómo se reparte la ventana.
#[derive(Debug)]
struct Plan {
    hero: Rect,
    rooms: Rect,
    actions: Rect,
    /// Los accesos van en columna a la derecha. Si no caben, en fila bajo la portada.
    side: bool,
    columns: usize,
}

fn plan(area: Rect) -> Plan {
    let side = area.width() >= 900.0 && area.height() >= 560.0;
    let hero = area.with_max_y(area.top() + (area.height() * 0.36).clamp(112.0, 360.0));
    let margin = if side { 28.0 } else { 14.0 };
    let below = Rect::from_min_max(
        pos2(area.left() + margin, hero.bottom() + GAP),
        area.max - size(margin, if side { 20.0 } else { GAP }),
    );
    let (rooms, actions) = if side {
        let split = below.right() - 250.0;
        (below.with_max_x(split - 24.0), below.with_min_x(split))
    } else {
        let split = below.top() + 36.0;
        (below.with_min_y(split + GAP), below.with_max_y(split))
    };
    let columns = ((rooms.width() + GAP) / 300.0).floor().clamp(1.0, 4.0) as usize;
    Plan { hero, rooms, actions, side, columns }
}

/// Las fichas de una sala que caben en ese ancho: cuántas, cuántas de color y cada cuánto van.
fn seats(players: u8, max: u8, width: f32) -> (usize, usize, f32) {
    // Con más plazas que estas, cada ficha vale por varias.
    const MOST: usize = 40;
    let (players, max) = (usize::from(players.min(max)), usize::from(max));
    let shown = max.min(MOST);
    let taken = if max > MOST { (players * MOST).div_ceil(max) } else { players };
    (shown, taken, (width / shown.max(1) as f32).min(12.0))
}

fn kilometers(row: &Row) -> Option<String> {
    row.distance.is_finite().then(|| format!("{:.0} km", row.distance))
}

/// Lo que se enseña en portada.
struct Featured {
    title: String,
    detail: String,
    button: Option<(&'static str, Choice)>,
}

fn clipped(ui: &Ui, text: impl Into<String>, font: FontId, color: Color32, width: f32) -> Arc<Galley> {
    let text = WidgetText::from(RichText::new(text).font(font.clone()).color(color));
    text.into_galley(ui, Some(TextWrapMode::Truncate), width.max(10.0), font)
}

fn chip(ui: &mut Ui, on: bool, text: &str) -> Response {
    let (fill, color) = if on { (LIGHT, NIGHT) } else { (CHIP, SOFT) };
    let text = RichText::new(text).size(13.0).color(color);
    let response = ui.add(Button::new(text).fill(fill).corner_radius(99).selected(on));
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn main_button(text: &str, points: f32) -> Button<'_> {
    Button::new(RichText::new(text).font(theme::headline(points)).color(INK)).fill(RED).corner_radius(8)
}

impl Lobby {
    pub fn show_better(&mut self, ui: &mut Ui, settings: &mut Settings, hero: &mut Hero) -> Option<Choice> {
        self.receive();
        ui.visuals_mut().extreme_bg_color = CHIP;
        ui.visuals_mut().selection.bg_fill = LIGHT;
        ui.visuals_mut().selection.stroke.color = NIGHT;
        let area = ui.max_rect();
        ui.painter().rect_filled(area, 0.0, NIGHT);
        let plan = plan(area);
        let mut choice = self.cover(ui, settings, hero, plan.hero);
        let inside = |ui: &mut Ui, rect| ui.new_child(UiBuilder::new().max_rect(rect));
        choice = self.actions(&mut inside(ui, plan.actions), plan.side).or(choice);
        choice = self.rooms(&mut inside(ui, plan.rooms), settings, plan.columns).or(choice);
        if self.enter_pressed(ui) {
            choice = self.selected.as_ref().and_then(|id| self.enter(id)).or(choice);
        }
        self.writing = ui.memory(|m| m.focused().is_some());
        self.ask_link(ui).or(choice)
    }

    fn featured(&self, settings: &Settings) -> Featured {
        let inside = |row: &Row| {
            let room = &row.room;
            let away = kilometers(row).map(|km| format!(", a {km}")).unwrap_or_default();
            format!("{} de {} dentro{away}", room.players, room.max_players)
        };
        if let Some(last) = &settings.last_room {
            if let Some(row) = self.find_last(last) {
                let state = match (self.enter(&row.room.id), row.room.players >= row.room.max_players) {
                    (None, _) => "Ahora usa otra versión de HaxBall".into(),
                    (_, true) => format!("Está llena: {}", inside(row)),
                    _ => format!("Hay {}", inside(row)),
                };
                return Featured {
                    title: row.title.clone(),
                    detail: format!("La última sala donde jugaste. {state}."),
                    button: self.enter(&row.room.id).map(|choice| ("Volver a entrar", choice)),
                };
            }
            let known =
                if self.updated.is_some() { "No está en la lista pública" } else { "Buscándola en la lista…" };
            let title = if last.name.is_empty() { "Sala privada".into() } else { title(&last.name) };
            return Featured {
                title,
                detail: format!("La última sala donde jugaste. {known}"),
                button: Some(("Volver a entrar", Choice::Link(last.id.clone()))),
            };
        }
        if let Some(row) = self.suggestion() {
            return Featured {
                title: row.title.clone(),
                detail: format!("La sala con gente más cercana. Hay {}.", inside(row)),
                button: self.enter(&row.room.id).map(|choice| ("Entrar", choice)),
            };
        }
        let detail = if self.loading.is_some() {
            "Pidiendo la lista de salas…"
        } else {
            "Crea una sala o entra con un enlace"
        };
        Featured { title: "A jugar".into(), detail: detail.into(), button: None }
    }

    fn cover(&mut self, ui: &mut Ui, settings: &Settings, hero: &mut Hero, rect: Rect) -> Option<Choice> {
        let mut choice = None;
        let (margin, height) = (if rect.width() < 900.0 { 14.0 } else { 28.0 }, rect.height());
        let picture = rect.with_min_x(rect.left() + rect.width() * 0.26);
        let profile = settings.profile();
        hero.play(ui.painter(), picture, &Me::new(&profile.nick, &profile.avatar));
        let across = |from: f32, to: f32| {
            Rect::from_x_y_ranges(rect.left() + rect.width() * from..=rect.left() + rect.width() * to, rect.y_range())
        };
        let middle = NIGHT.gamma_multiply(0.75);
        for (part, colors) in
            [(across(0.26, 0.45), [NIGHT, middle]), (across(0.45, 0.7), [middle, Color32::TRANSPARENT])]
        {
            ui.painter().add(Shape::mesh(fade(part, colors, false)));
        }
        let floor = rect.with_min_y(rect.bottom() - height * 0.26);
        ui.painter().add(Shape::mesh(fade(floor, [Color32::TRANSPARENT, NIGHT], true)));

        let top = Rect::from_min_size(rect.min + size(margin, 10.0), size(rect.width() - 2.0 * margin, 38.0));
        ui.scope_builder(UiBuilder::new().max_rect(top), |ui| {
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                let tab = |text: &str, color| RichText::new(text).font(theme::bold(15.0)).color(color);
                ui.add(Button::new(tab("Jugar", NIGHT)).fill(Color32::WHITE).corner_radius(99).sense(Sense::hover()));
                let options = Button::new(tab("Ajustes", LIGHT)).fill(Color32::TRANSPARENT).corner_radius(99);
                if ui.add(options).clicked() {
                    choice = Some(Choice::Options);
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if me(ui, &profile.nick, &profile.avatar).clicked() {
                        choice = Some(Choice::Nick);
                    }
                });
            });
        });

        let featured = self.featured(settings);
        let grow = (height / 260.0).clamp(0.6, 1.25);
        let button_height = (44.0 * grow).max(32.0);
        let button_top = rect.bottom() - (18.0 * grow) - button_height;
        let width = rect.width() * if rect.width() < 900.0 { 0.8 } else { 0.55 };
        let detail =
            clipped(ui, featured.detail, FontId::proportional(14.5), Color32::from_rgb(0xb9, 0xc6, 0xd4), width);
        let title = clipped(ui, featured.title, theme::headline(38.0 * grow), Color32::WHITE, width);
        let left = rect.left() + margin;
        let detail_at = pos2(left, button_top - 12.0 * grow - detail.size().y);
        let title_at = pos2(left, detail_at.y - 2.0 - title.size().y);
        ui.painter().galley(title_at, title, Color32::WHITE);
        ui.painter().galley(detail_at, detail, Color32::WHITE);
        if let Some((text, target)) = featured.button {
            let place = Rect::from_min_size(pos2(left, button_top), size(170.0 * grow.max(0.85), button_height));
            if ui.put(place, main_button(text, (18.0 * grow).max(15.0))).clicked() {
                choice = Some(target);
            }
        }
        choice
    }

    fn actions(&mut self, ui: &mut Ui, side: bool) -> Option<Choice> {
        let area = ui.max_rect();
        let mut choice = None;
        let actions: [(&str, &str, Color32, Drawing); 3] = [
            ("Crear sala", "Tus mapas y reglas", GREEN, pitch),
            ("Entrar por enlace", "Pega la dirección", BLUE, link),
            ("Grabaciones", "Abre su carpeta", RED, tape),
        ];
        for (i, (name, help, color, drawing)) in actions.into_iter().enumerate() {
            let step = i as f32;
            let rect = if side {
                let height = ((area.height() - 2.0 * GAP) / 3.0).min(130.0);
                Rect::from_min_size(area.min + size(0.0, step * (height + GAP)), size(area.width(), height))
            } else {
                let width = (area.width() - 2.0 * GAP) / 3.0;
                Rect::from_min_size(area.min + size(step * (width + GAP), 0.0), size(width, area.height()))
            };
            let response = ui.interact(rect, ui.scope_id().with(name), Sense::click());
            response.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
            ui.painter().rect_filled(rect, 9.0, if response.hovered() { CARD_HOVER } else { CARD });
            if side {
                let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
                drawing(&painter, rect, color);
                let title = clipped(ui, name, theme::headline(19.0), Color32::WHITE, rect.width() - 100.0);
                let middle = rect.left_center() + size(18.0, 0.0);
                painter.galley(middle - size(0.0, title.size().y), title, Color32::WHITE);
                painter.text(middle + size(0.0, 3.0), Align2::LEFT_TOP, help, FontId::proportional(13.0), SOFT);
            } else {
                let dot = rect.left_center() + size(14.0, 0.0);
                ui.painter().circle_filled(dot, 4.0, color);
                let title = clipped(ui, name, theme::headline(15.0), Color32::WHITE, rect.width() - 34.0);
                let at = pos2(rect.left() + 26.0, rect.center().y - title.size().y / 2.0);
                ui.painter().galley(at, title, Color32::WHITE);
            }
            outline(ui, &response, rect);
            if response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                match i {
                    0 => choice = Some(Choice::Create),
                    1 => self.link = Some((String::new(), false)),
                    _ => choice = Some(Choice::Recordings),
                }
            }
        }
        choice
    }

    fn rooms(&mut self, ui: &mut Ui, settings: &mut Settings, columns: usize) -> Option<Choice> {
        self.filters(ui, settings);
        ui.add_space(2.0);
        let (mut clicked, mut opened, mut starred) = (None, None, None);
        let rows = self.visible(settings);
        ui.spacing_mut().item_spacing.y = GAP;
        let area = ScrollArea::vertical().auto_shrink(false);
        area.show_rows(ui, CARD_HEIGHT, rows.len().div_ceil(columns), |ui, range| {
            for line in range {
                let (whole, _) = ui.allocate_exact_size(size(ui.available_width() - 6.0, CARD_HEIGHT), Sense::hover());
                let width = (whole.width() - GAP * (columns - 1) as f32) / columns as f32;
                for (i, row) in rows.iter().skip(line * columns).take(columns).enumerate() {
                    let corner = whole.min + size((width + GAP) * i as f32, 0.0);
                    let rect = Rect::from_min_size(corner, size(width, CARD_HEIGHT));
                    let selected = self.selected.as_ref() == Some(&row.room.id);
                    match card(ui, rect, row, selected, settings.favorites.contains(&row.room.name)) {
                        Some(Click::Star) => starred = Some(row.room.name.clone()),
                        Some(Click::Select) => clicked = Some(row.room.id.clone()),
                        Some(Click::Open) => opened = Some(row.room.id.clone()),
                        None => {}
                    }
                }
            }
            if rows.is_empty() {
                ui.add_space(24.0);
                ui.vertical_centered(|ui| self.empty(ui));
            }
        });
        if let Some(name) = starred {
            star(settings, name);
        }
        let choice = opened.as_ref().and_then(|id| self.enter(id));
        self.selected = opened.or(clicked).or(self.selected.take());
        choice
    }

    fn filters(&mut self, ui: &mut Ui, settings: &mut Settings) {
        ui.spacing_mut().item_spacing = size(6.0, 6.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Salas abiertas").font(theme::headline(20.0)).color(Color32::WHITE));
            let old = self.updated.is_none_or(|at| at.elapsed() >= REFRESH);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if self.loading.is_some() {
                    ui.add(egui::Spinner::new().size(16.0).color(SOFT));
                } else if ui.add_enabled_ui(old, |ui| chip(ui, false, "Actualizar")).inner.clicked() {
                    self.refresh(ui.ctx());
                }
                let shown = self.visible(settings).len();
                let text = match (&self.problem, self.ago()) {
                    (Some(problem), _) => problem.clone(),
                    (None, Some(ago)) if shown == 1 => format!("1 sala, hace {ago}"),
                    (None, Some(ago)) => format!("{shown} salas, hace {ago}"),
                    _ => String::new(),
                };
                let color = if self.problem.is_some() { theme::BAD } else { SOFT };
                ui.add(egui::Label::new(RichText::new(text).size(13.0).color(color)).truncate());
                ui.ctx().request_repaint_after(Duration::from_secs(1));
            });
        });
        ui.horizontal(|ui| {
            let width = (ui.available_width() - 400.0).clamp(90.0, 260.0);
            let search = TextEdit::singleline(&mut self.search).hint_text("Buscar").margin(Margin::symmetric(12, 5));
            ui.scope(|ui| {
                let widgets = &mut ui.visuals_mut().widgets;
                for widget in [&mut widgets.inactive, &mut widgets.hovered, &mut widgets.active] {
                    widget.corner_radius = CornerRadius::same(14);
                }
                ui.add(search.desired_width(width));
            });
            for (on, text) in [
                (&mut settings.only_free, "Con sitio"),
                (&mut settings.only_open, "Sin clave"),
                (&mut self.only_favorites, "Favoritas"),
            ] {
                if chip(ui, *on, text).clicked() {
                    *on = !*on;
                }
            }
            let name = ORDERS.iter().find(|(order, _)| *order == settings.order).map_or("", |(_, name)| name);
            let widgets = &mut ui.visuals_mut().widgets;
            widgets.inactive.weak_bg_fill = CHIP;
            for widget in [&mut widgets.inactive, &mut widgets.hovered, &mut widgets.active, &mut widgets.open] {
                widget.corner_radius = CornerRadius::same(14);
            }
            ComboBox::from_id_salt("orden").width(110.0).selected_text(RichText::new(name).size(13.0)).show_ui(
                ui,
                |ui| {
                    for (order, name) in ORDERS {
                        ui.selectable_value(&mut settings.order, order, name);
                    }
                },
            );
        });
    }
}

/// El nick y el avatar, arriba a la derecha. Sirve para cambiarlos.
fn me(ui: &mut Ui, nick: &str, avatar: &str) -> Response {
    let name = clipped(ui, nick, theme::bold(15.0), Color32::WHITE, 180.0);
    let (rect, response) = ui.allocate_exact_size(size(name.size().x + 64.0, 36.0), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("Cambiar nick: {nick}")));
    let fill = if response.hovered() { CARD_HOVER } else { NIGHT.gamma_multiply(0.85) };
    ui.painter().rect_filled(rect, 18.0, fill);
    ui.painter().galley(pos2(rect.left() + 16.0, rect.center().y - name.size().y / 2.0), name, Color32::WHITE);
    let center = pos2(rect.right() - 19.0, rect.center().y);
    ui.painter().circle(center, 14.0, RED, Stroke::new(2.0, Color32::BLACK));
    let avatar = Me::new(nick, avatar).avatar;
    ui.painter().text(center, Align2::CENTER_CENTER, avatar, theme::bold(13.0), Color32::WHITE);
    response.on_hover_text("Cambiar nick").on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Señala dónde está el teclado.
fn outline(ui: &Ui, response: &Response, rect: Rect) {
    if response.has_focus() {
        ui.painter().rect_stroke(rect, 9.0, Stroke::new(1.5, Color32::WHITE), StrokeKind::Inside);
    }
}

fn card(ui: &mut Ui, rect: Rect, row: &Row, selected: bool, favorite: bool) -> Option<Click> {
    let room = &row.room;
    let id = Id::unique((room.id.as_str(), "tarjeta"));
    let response = ui.interact(rect, id, Sense::click());
    let compatible = room.version == VERSION;
    let count = format!("{}/{}", room.players, room.max_players);
    response.widget_info(|| {
        WidgetInfo::selected(Role::ListBoxOption, compatible, selected, format!("{} {count}", room.name))
    });
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    let hovered = ui.rect_contains_pointer(rect);
    painter.rect_filled(rect, 9.0, if hovered || selected { CARD_HOVER } else { CARD });
    if selected {
        painter.rect_stroke(rect, 9.0, Stroke::new(1.5, LIGHT), StrokeKind::Inside);
    }
    outline(ui, &response, rect);
    let (up, down) = (rect.top() + 20.0, rect.bottom() - 17.0);
    let (left, mut right) = (rect.left() + 12.0, rect.right() - 14.0);

    // Lo de la derecha deja su sitio al botón en la elegida.
    let mut open = false;
    if selected && compatible {
        let button = Rect::from_center_size(pos2(rect.right() - 45.0, rect.center().y), size(70.0, 32.0));
        // En un hueco aparte: no debe empujar las tarjetas de debajo.
        let mut inside = ui.new_child(UiBuilder::new().max_rect(button));
        open = inside.put(button, main_button("Entrar", 15.0)).clicked();
        right = button.left() - 10.0;
    } else {
        let far = kilometers(row).unwrap_or_default();
        let lock = if room.password { "Con clave" } else { "" };
        let lock = if compatible { lock } else { "Otra versión" };
        let country = room.flag.to_uppercase();
        let parts = [lock, &country].into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join(", ");
        let font = FontId::proportional(13.0);
        let a = painter.text(pos2(right, up), Align2::RIGHT_CENTER, far, font.clone(), SOFT);
        let b = painter.text(pos2(right, down), Align2::RIGHT_CENTER, parts, font, SOFT);
        right = a.left().min(b.left()) - 10.0;
    }

    let place = Rect::from_center_size(pos2(left + 7.0, up), size(26.0, 28.0));
    let mark = ui.interact(place, id.with("favorita"), Sense::click());
    mark.widget_info(|| WidgetInfo::selected(Role::CheckBox, true, favorite, "Favorita"));
    let (symbol, color) = match (favorite, mark.hovered()) {
        (true, _) => ("★", theme::GOLD),
        (_, true) => ("☆", LIGHT),
        _ => ("☆", FREE),
    };
    painter.text(place.center(), Align2::CENTER_CENTER, symbol, FontId::proportional(15.0), color);

    let strong = if compatible { Color32::WHITE } else { SOFT };
    let name = clipped(ui, &row.title, theme::bold(14.5), strong, right - left - 20.0);
    painter.galley(pos2(left + 20.0, up - name.size().y / 2.0), name, strong);
    let full = room.players >= room.max_players;
    let color = if full { theme::BAD } else { SOFT };
    let number = painter.layout_no_wrap(count, FontId::proportional(13.0), color);
    let (shown, taken, step) = seats(room.players, room.max_players, right - left - number.size().x - 10.0);
    for i in 0..shown {
        let color = if i >= taken { FREE } else { [RED, BLUE][i % 2] };
        painter.circle_filled(pos2(left + step * (i as f32 + 0.5), down), step * 0.375, color);
    }
    let after = pos2(left + step * shown as f32 + 6.0, down - number.size().y / 2.0);
    painter.galley(after, number, color);

    if mark.clicked() {
        Some(Click::Star)
    } else if open || response.double_clicked() {
        Some(Click::Open)
    } else {
        response.clicked().then_some(Click::Select)
    }
}

/// Media cancha, con el centro a la vista.
fn pitch(painter: &Painter, rect: Rect, color: Color32) {
    let stroke = Stroke::new(3.0, color);
    let (middle, tall) = (rect.right_center() - size(22.0, 0.0), rect.height() * 0.31);
    let field = Rect::from_min_max(middle - size(52.0, tall), middle + size(90.0, tall));
    painter.rect_stroke(field, 0.0, stroke, StrokeKind::Middle);
    painter.vline(middle.x, field.y_range(), stroke);
    painter.circle_stroke(middle, tall * 0.5, stroke);
}

/// Dos discos unidos.
fn link(painter: &Painter, rect: Rect, color: Color32) {
    let stroke = Stroke::new(3.0, color);
    let right = rect.right_center() - size(18.0, 0.0);
    let left = right - size(36.0, 0.0);
    painter.circle_stroke(left, 14.0, stroke);
    painter.circle_stroke(right, 14.0, stroke);
    painter.line_segment([left + size(7.0, 0.0), right - size(7.0, 0.0)], stroke);
}

/// Una pantalla con la flecha de reproducir.
fn tape(painter: &Painter, rect: Rect, color: Color32) {
    let stroke = Stroke::new(3.0, color);
    let center = rect.right_center() - size(28.0, 0.0);
    painter.rect_stroke(Rect::from_center_size(center, size(84.0, 50.0)), 8.0, stroke, StrokeKind::Middle);
    let arrow = [Vec2::new(-7.0, -11.0), Vec2::new(12.0, 0.0), Vec2::new(-7.0, 11.0)].map(|p| center + p);
    painter.add(Shape::convex_polygon(arrow.to_vec(), Color32::WHITE.gamma_multiply(0.85), Stroke::NONE));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn todo_cabe_en_cualquier_ventana() {
        for (width, height) in [(640.0, 420.0), (800.0, 600.0), (1100.0, 720.0), (1920.0, 1080.0), (3840.0, 1600.0)] {
            let area = Rect::from_min_size(pos2(0.0, 0.0), size(width, height));
            let plan = plan(area);
            for part in [plan.hero, plan.rooms, plan.actions] {
                assert!(area.contains_rect(part) && part.is_positive(), "{area}: {plan:?}");
            }
            assert!(!plan.rooms.intersects(plan.actions) && !plan.hero.intersects(plan.rooms), "{plan:?}");
            // Filtros y al menos una tarjeta entera.
            assert!(plan.rooms.height() >= 70.0 + CARD_HEIGHT, "{plan:?}");
            let card = (plan.rooms.width() + GAP) / plan.columns as f32 - GAP;
            assert!(card >= 285.0, "{card}: {plan:?}");
        }
    }

    #[test]
    fn una_ficha_por_plaza_hasta_donde_cabe() {
        assert_eq!(seats(9, 14, 300.0), (14, 9, 12.0));
        assert_eq!(seats(0, 0, 300.0), (0, 0, 12.0));
        assert_eq!(seats(30, 30, 180.0), (30, 30, 6.0));
        // Lo que manda la lista no siempre cuadra.
        assert_eq!(seats(200, 10, 300.0).1, 10);
        assert_eq!(seats(255, 255, 200.0), (40, 40, 5.0));
        assert_eq!(seats(1, 255, 200.0), (40, 1, 5.0));
    }
}
