//! El vestuario: elegir una skin, hacerse una propia y el avatar.

use std::time::{SystemTime, UNIX_EPOCH};

use egui::{
    Align, Align2, Color32, CornerRadius, Id, Key, Layout, Painter, Pos2, Rect, Response, RichText, Role, ScrollArea,
    Sense, Stroke, StrokeKind, TextEdit, Ui, UiBuilder, WidgetInfo, pos2, vec2 as size,
};
use idiomas::{t, tr};
use nucleo::stadium::Team;

use crate::{
    clean::{self, Plan, QUIET, strong, tapped, text, word},
    dresser::{EDIT, moved, number, shown},
    field, lettering,
    look::Rgb,
    settings::Settings,
    skin::{self, Design, MADE, MAX_NUMBER, Wear, Worn},
};

/// Los colores que se ofrecen para el fondo, para el detalle y para el número.
const GROUNDS: [Rgb; 7] = [
    [0x14, 0x22, 0x46], [0xee, 0xf0, 0xee], [0x26, 0x2b, 0x30], [0xc8, 0x21, 0x2f], [0x1c, 0x7a, 0x45],
    [0x7a, 0x1a, 0x35], [0xe8, 0xc1, 0x3c],
];
const DETAILS: [Rgb; 7] = [
    [0xe3, 0xc2, 0x6b], [0xee, 0xf0, 0xee], [0xc8, 0x21, 0x2f], [0x4a, 0x80, 0xd9], [0x1c, 0x7a, 0x45],
    [0xd6, 0x5c, 0x96], [0x26, 0x2b, 0x30],
];
const INKS: [Rgb; 3] = [[0xff, 0xff, 0xff], [0x12, 0x16, 0x16], [0xe3, 0xc2, 0x6b]];
/// Sin colores: para enseñar solo el dibujo.
const PLAIN: [Rgb; 2] = [[0xe8, 0xeb, 0xe9], [0x6f, 0x7a, 0x75]];

const NUMBERS: [&str; 10] = ["1", "2", "3", "4", "5", "6", "7", "8", "9", "10"];
const LETTERS: [&str; 8] = ["GK", "DF", "MC", "DL", "PJ", "LH", "XD", "GG"];
const EMOJIS: [&str; 8] = ["⚽", "🔥", "👑", "😎", "🐐", "⚡", "🎯", "💀"];

#[derive(Default)]
pub struct Locker {
    /// La skin que se está mirando, que puede no ser la que se lleva.
    wear: Option<Wear>,
    /// La que se está haciendo.
    draft: Option<Wear>,
    /// El avatar que se está probando.
    letters: Option<String>,
    /// Se está cambiando la letra en vez de elegir.
    lettering: bool,
}

/// Un trozo de la ventana con sus cosas.
fn place<R>(ui: &mut Ui, rect: Rect, layout: Layout, content: impl FnOnce(&mut Ui) -> R) -> R {
    ui.scope_builder(UiBuilder::new().max_rect(rect).layout(layout), content).inner
}

fn scroll(ui: &mut Ui, name: &str, content: impl FnOnce(&mut Ui)) {
    ScrollArea::vertical().id_salt(name).auto_shrink(false).show(ui, |ui| {
        ui.set_max_width(ui.available_width() - 12.0);
        content(ui);
    });
}

/// Los colores de siempre, en círculos, y uno más para elegir otro.
pub fn swatches(ui: &mut Ui, value: &mut Rgb, ready: &[Rgb], name: &str) -> bool {
    let before = *value;
    for (i, shown) in ready.iter().enumerate() {
        let (rect, response) = ui.allocate_exact_size(size(28.0, 30.0), Sense::click());
        let on = value == shown;
        response.widget_info(|| WidgetInfo::selected(Role::Button, true, on, format!("{name} {}", i + 1)));
        let color = Color32::from_rgb(shown[0], shown[1], shown[2]);
        let radius = if response.hovered() { 13.0 } else { 12.0 };
        ui.painter().circle(rect.center(), radius, color, Stroke::new(1.0, Color32::from_white_alpha(80)));
        if on || response.has_focus() {
            ui.painter().circle_stroke(rect.center(), 15.0, Stroke::new(2.0, Color32::WHITE));
        }
        if response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            *value = *shown;
        }
    }
    ui.scope(|ui| {
        ui.spacing_mut().interact_size = size(26.0, 24.0);
        ui.push_id(name, |ui| ui.color_edit_button_srgb(value).on_hover_text(t("Otro color")));
    });
    *value != before
}

/// Un hueco que se pulsa. El elegido lleva un marco blanco.
pub fn tile(ui: &Ui, rect: Rect, id: Id, name: &str, chosen: bool) -> Response {
    let response = ui.interact(rect, id, Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, chosen, name));
    let light = match () {
        () if chosen => 34,
        () if response.hovered() => 26,
        () => 13,
    };
    ui.painter().rect_filled(rect, 14.0, Color32::from_white_alpha(light));
    if chosen || response.has_focus() {
        let edge = Color32::from_white_alpha(if chosen { 255 } else { 120 });
        ui.painter().rect_stroke(rect, 14.0, (2.0, edge), StrokeKind::Inside);
    }
    // Al moverse con las flechas, la lista sigue a la elegida.
    let arrows = [Key::ArrowUp, Key::ArrowDown, Key::ArrowLeft, Key::ArrowRight];
    if chosen && ui.input(|i| arrows.iter().any(|key| i.key_pressed(*key))) {
        ui.scroll_to_rect(rect, None);
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Un trozo de cancha, para ver cómo queda una ficha.
fn pitch(painter: &Painter, rect: Rect) {
    const STRIPES: usize = 8;
    let wide = rect.width() / STRIPES as f32;
    for i in 0..STRIPES {
        let left = rect.left() + wide * i as f32;
        let stripe = Rect::from_x_y_ranges(left..=left + wide + 0.5, rect.y_range());
        let mut corner = CornerRadius::ZERO;
        if i == 0 {
            (corner.nw, corner.sw) = (16, 16);
        } else if i == STRIPES - 1 {
            (corner.ne, corner.se) = (16, 16);
        }
        let color = [Color32::from_rgb(0x5b, 0x94, 0x4c), Color32::from_rgb(0x66, 0x9e, 0x55)][i % 2];
        painter.rect_filled(stripe, corner, color);
    }
}

/// Una ficha con su nombre debajo, como en la partida.
fn token(painter: &Painter, center: Pos2, radius: f32, name: &str, draw: impl FnOnce(&Painter)) {
    painter.circle_filled(center + size(0.0, radius * 0.12), radius * 1.06, Color32::from_black_alpha(46));
    draw(painter);
    for (shift, color) in [(1.0, Color32::from_black_alpha(170)), (0.0, Color32::WHITE)] {
        let at = center + size(0.0, radius + 14.0 + shift);
        painter.text(at, Align2::CENTER_CENTER, name, strong(12.5), color);
    }
}

fn chance() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |time| time.as_nanos() as u64 / 100)
}

/// Un diseño y dos colores distintos, al azar.
fn at_random(all: &[Design], mut seed: u64) -> Wear {
    let mut pick = |count: usize| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (seed >> 33) as usize % count
    };
    let mut wear = Wear::new(all[pick(all.len())]);
    wear.colors[0] = GROUNDS[pick(GROUNDS.len())];
    let rest: Vec<_> = DETAILS.into_iter().filter(|color| *color != wear.colors[0]).collect();
    wear.colors[1] = rest[pick(rest.len())];
    wear
}

/// Los dibujos a los que se les puede poner cualquier color.
fn drawable() -> Vec<Design> {
    skin::DESIGNS.iter().map(|(design, ..)| *design).filter(|design| *design != Design::Picture).collect()
}

/// Sin repetidos: el color de serie puede ser uno de los de siempre.
fn different(first: Rgb, rest: &[Rgb]) -> Vec<Rgb> {
    let mut all = vec![first];
    all.extend(rest.iter().filter(|color| **color != first));
    all.truncate(4);
    all
}

fn is_free(wear: &Wear) -> bool {
    wear.design != Design::Picture
}

impl Locker {
    pub fn close(&mut self) {
        *self = Self::default();
    }

    // --- Elegir ---------------------------------------------------------------------------------

    /// Las de una familia.
    pub fn gallery(
        &mut self,
        ui: &mut Ui,
        plan: &Plan,
        settings: &mut Settings,
        keys: bool,
        all: &[Design],
    ) {
        // Lo que se lleva sale elegido al entrar en su apartado.
        if self.wear.as_ref().is_none_or(|wear| !all.contains(&wear.design)) {
            let own = settings.wardrobe.own.clone().filter(|wear| all.contains(&wear.design));
            self.wear = Some(own.unwrap_or_else(|| Wear::new(all[0])));
        }
        let whole = plan.side.map_or(plan.main, |side| plan.main.union(side));
        let shown_beside = whole.width() >= 860.0;
        let area = if shown_beside { whole.with_min_x(whole.left() + whole.width() * 0.335) } else { whole };
        if shown_beside && let Some(wear) = &self.wear {
            let center = pos2((whole.left() + area.left() - 30.0) / 2.0, whole.center().y);
            let radius = (whole.width() * 0.13).min(whole.height() * 0.36);
            let red = field::team_color(settings.look(), Team::Red);
            skin::disc(ui.painter(), center, radius, red, &shown(wear, settings), &settings.look().letters.number);
        }
        place(ui, area.with_max_y(area.top() + 42.0), Layout::right_to_left(Align::Center), |ui| {
            self.head(ui, settings);
        });
        let foot = area.with_min_y(area.bottom() - 38.0);
        self.extras(ui, foot, settings, keys);
        let middle = Rect::from_min_max(pos2(area.left(), area.top() + 58.0), pos2(area.right(), foot.top() - 12.0));
        if self.lettering && let Some(wear) = &mut self.wear {
            place(ui, middle, Layout::default(), |ui| {
                scroll(ui, "letra", |ui| {
                    let ink = wear.ink.get_or_insert(settings.look().letters.number);
                    lettering::edit(ui, ink, true, true);
                });
            });
        } else {
            place(ui, middle, Layout::default(), |ui| self.grid(ui, all, settings, keys));
        }
        if keys && tapped(ui, Key::Enter) {
            settings.wardrobe.own.clone_from(&self.wear);
        }
    }

    /// El nombre, sus colores y ponérsela.
    fn head(&mut self, ui: &mut Ui, settings: &mut Settings) {
        let Some(wear) = &mut self.wear else { return };
        ui.spacing_mut().item_spacing.x = 6.0;
        let used = settings.wardrobe.own.as_ref() == Some(wear);
        let button = if used { t("En uso") } else { t("Usar") };
        if ui.add_enabled_ui(!used, |ui| clean::primary(ui, button)).inner.clicked() {
            settings.wardrobe.own = Some(wear.clone());
        }
        let roomy = ui.available_width() > 560.0;
        if is_free(wear) && roomy {
            let ready = wear.design.colors();
            for (i, rest, name) in [(1, &DETAILS, t("Detalle")), (0, &GROUNDS, t("Fondo"))] {
                ui.add_space(14.0);
                let colors = different(ready[i], rest);
                let wide = 34.0 * colors.len() as f32 + 32.0;
                ui.allocate_ui_with_layout(size(wide, 32.0), Layout::left_to_right(Align::Center), |ui| {
                    swatches(ui, &mut wear.colors[i], &colors, name);
                });
                ui.label(RichText::new(name).font(text(13.5)).color(QUIET));
            }
        }
        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
            let name = wear.design.name().to_uppercase();
            let name = clean::clipped(ui, name, clean::wide(20.0), Color32::WHITE, ui.available_width() - 10.0);
            ui.label(name);
        });
    }

    /// El número y la letra, debajo de todo.
    fn extras(&mut self, ui: &mut Ui, rect: Rect, settings: &mut Settings, keys: bool) {
        let Some(wear) = &mut self.wear else { return };
        let id = Id::unique("numero-skin");
        if keys && tapped(ui, Key::N) {
            wear.numbered = true;
            ui.memory_mut(|m| m.request_focus(id));
            // La tecla que lleva a la caja no se escribe en ella.
            ui.input_mut(|i| i.events.retain(|e| !matches!(e, egui::Event::Text(_))));
        }
        place(ui, rect, Layout::left_to_right(Align::Center), |ui| {
            clean::switch(ui, &mut wear.numbered, t("Con número"));
            ui.label(RichText::new(t("Con número")).font(text(14.0)));
            if wear.numbered {
                let hint = settings.profiles[settings.current].clone();
                let edit = TextEdit::singleline(&mut settings.wardrobe.number).char_limit(MAX_NUMBER);
                let edit = edit.id(id).hint_text(clean::avatar(&hint.nick, &hint.avatar)).margin(EDIT);
                ui.add(edit.desired_width(64.0))
                    .widget_info(|| WidgetInfo::labeled(Role::TextInput, true, t("Número")));
                ui.add_space(8.0);
                if word(ui, t("Letra del número"), self.lettering, strong(14.0)).clicked() {
                    self.lettering = !self.lettering;
                }
                if self.lettering && wear.ink.is_some() {
                    ui.add_space(8.0);
                    if word(ui, t("La de siempre"), false, strong(14.0)).clicked() {
                        (wear.ink, self.lettering) = (None, false);
                    }
                }
            } else {
                self.lettering = false;
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if settings.wardrobe.own.is_some() && word(ui, t("Quitar skin"), false, strong(14.0)).clicked() {
                    settings.wardrobe.own = None;
                }
                ui.add_space(12.0);
                if ui.available_width() > 110.0 {
                    ui.label(RichText::new(t("Solo la ves tú.")).font(text(13.5)).color(QUIET));
                }
            });
        });
    }

    fn grid(&mut self, ui: &mut Ui, all: &[Design], settings: &Settings, keys: bool) {
        const GAP: f32 = 12.0;
        let across = (((ui.available_width() - 12.0 + GAP) / 118.0) as usize).clamp(3, 8);
        let mut at = self.wear.as_ref().and_then(|wear| all.iter().position(|d| *d == wear.design)).unwrap_or(0);
        let before = at;
        if keys {
            at = moved(ui, at, all.len(), across);
        }
        scroll(ui, "skins", |ui| {
            let width = (ui.available_width() - GAP * (across - 1) as f32) / across as f32;
            let high = (width * 1.12).clamp(108.0, 140.0);
            let lines = all.len().div_ceil(across) as f32;
            let whole = size(ui.available_width(), lines * (high + GAP) - GAP);
            let (whole, _) = ui.allocate_exact_size(whole, Sense::hover());
            let red = field::team_color(settings.look(), Team::Red);
            let radius = ((high - 52.0) / 2.0).min(width * 0.36);
            for (i, design) in all.iter().enumerate() {
                let corner = size((i % across) as f32 * (width + GAP), (i / across) as f32 * (high + GAP));
                let rect = Rect::from_min_size(whole.min + corner, size(width, high));
                let response = tile(ui, rect, ui.scope_id().with(("skin", i)), design.name(), i == at);
                if !ui.is_rect_visible(rect) {
                    continue;
                }
                let own = settings.wardrobe.own.clone().filter(|wear| wear.design == *design);
                // La que se mira, con los colores que se le hayan puesto.
                let seen = self.wear.clone().filter(|wear| i == before && wear.design == *design);
                let wear = seen.or(own).unwrap_or_else(|| Wear::new(*design));
                let center = pos2(rect.center().x, rect.top() + radius + 13.0);
                let number = &settings.look().letters.number;
                skin::disc(ui.painter(), center, radius, red, &shown(&wear, settings), number);
                let on = i == at || response.hovered();
                let color = if on { Color32::WHITE } else { QUIET };
                let font = if i == at { strong(13.0) } else { text(13.0) };
                let name = clean::clipped(ui, design.name(), font, color, width - 10.0);
                let line = pos2(rect.center().x - name.size().x / 2.0, rect.bottom() - 16.0 - name.size().y / 2.0);
                ui.painter().galley(line, name, color);
                if response.clicked() {
                    at = i;
                }
            }
        });
        if at != before {
            let own = settings.wardrobe.own.clone().filter(|wear| wear.design == all[at]);
            self.wear = Some(own.unwrap_or_else(|| Wear::new(all[at])));
            self.lettering = false;
        }
    }

    // --- Hacerse una ----------------------------------------------------------------------------

    pub fn workshop(&mut self, ui: &mut Ui, plan: &Plan, settings: &mut Settings, keys: bool) {
        let all = drawable();
        if self.draft.is_none() {
            let own = settings.wardrobe.own.clone().filter(is_free);
            self.draft = Some(own.or_else(|| settings.wardrobe.made.first().cloned()).unwrap_or_else(|| Wear {
                colors: [GROUNDS[0], DETAILS[0]],
                ..Wear::new(Design::Sash)
            }));
        }
        let Some(mut wear) = self.draft.take() else { return };
        let whole = plan.side.map_or(plan.main, |side| plan.main.union(side));
        let roomy = whole.width() >= 1000.0;
        let left = whole.with_max_x(whole.left() + if roomy { 264.0 } else { whole.width() * 0.4 });
        let right = whole.with_min_x(if roomy { whole.right() - 330.0 } else { left.right() + 24.0 });
        let mut at = all.iter().position(|design| *design == wear.design).unwrap_or(0);
        let before = at;
        if keys {
            at = moved(ui, at, all.len(), 3);
        }
        place(ui, left, Layout::default(), |ui| {
            ui.label(RichText::new(t("Dibujo")).font(strong(15.0)));
            scroll(ui, "dibujos", |ui| {
                let gap = 10.0;
                let side = (ui.available_width() - gap * 2.0) / 3.0;
                let lines = all.len().div_ceil(3) as f32;
                let whole = size(ui.available_width(), lines * (side + gap) - gap);
                let (whole, _) = ui.allocate_exact_size(whole, Sense::hover());
                for (i, design) in all.iter().enumerate() {
                    let corner = size((i % 3) as f32 * (side + gap), (i / 3) as f32 * (side + gap));
                    let rect = Rect::from_min_size(whole.min + corner, size(side, side));
                    let response = tile(ui, rect, ui.scope_id().with(("dibujo", i)), design.name(), i == at);
                    if ui.is_rect_visible(rect) {
                        let (center, radius) = (rect.center(), side * 0.33);
                        let mono = Wear { colors: PLAIN, ..Wear::new(*design) };
                        skin::face(ui.painter(), &mono, false, |at| center + at * radius);
                        ui.painter().circle_stroke(center, radius, (1.5, Color32::from_rgb(0x3b, 0x45, 0x41)));
                    }
                    if response.on_hover_text(design.name()).clicked() {
                        at = i;
                    }
                }
            });
        });
        if at != before {
            wear.design = all[at];
        }
        if roomy {
            let middle = Rect::from_x_y_ranges(left.right() + 36.0..=right.left() - 36.0, whole.y_range());
            Self::preview(ui.painter(), middle, &wear, settings);
        }
        let mut save = keys && tapped(ui, Key::Enter);
        let back = ui.painter().add(egui::Shape::Noop);
        let inside = right.shrink2(size(24.0, 20.0));
        let shown = place(ui, inside, Layout::default(), |ui| {
            if !roomy {
                let high = (inside.height() * 0.3).clamp(70.0, 130.0);
                let (rect, _) = ui.allocate_exact_size(size(ui.available_width(), high), Sense::hover());
                Self::big(ui.painter(), rect.center(), high / 2.0 - 4.0, &wear, settings);
            }
            ScrollArea::vertical().id_salt("colores").show(ui, |ui| save |= self.colors(ui, &mut wear, settings, &all));
            ui.min_rect()
        });
        let high = (shown.height() + 40.0).min(right.height());
        ui.painter().set(back, clean::panel_shape(right.with_max_y(right.top() + high)));
        if save {
            let made = &mut settings.wardrobe.made;
            made.retain(|other| *other != wear);
            made.insert(0, wear.clone());
            made.truncate(MADE);
            settings.wardrobe.own = Some(wear.clone());
        }
        self.draft = Some(wear);
    }

    fn big(painter: &Painter, center: Pos2, radius: f32, wear: &Wear, settings: &Settings) {
        let red = field::team_color(settings.look(), Team::Red);
        skin::disc(painter, center, radius, red, &shown(wear, settings), &settings.look().letters.number);
    }

    /// La skin en grande, y debajo en la cancha con los demás.
    fn preview(painter: &Painter, rect: Rect, wear: &Wear, settings: &Settings) {
        let high = (rect.height() * 0.36).clamp(100.0, 160.0);
        let field = rect.with_min_y(rect.bottom() - high);
        let free = rect.with_max_y(field.top() - 20.0);
        Self::big(painter, free.center(), (free.height() / 2.0 - 2.0).min(130.0), wear, settings);
        pitch(painter, field);
        let teams = [Team::Red, Team::Blue].map(|team| field::team_color(settings.look(), team));
        let radius = high * 0.16;
        let at = |x: f32, y: f32| field.lerp_inside(size(x, y));
        let nick = &settings.profile().nick;
        let number_ink = &settings.look().letters.number;
        for (x, y, team, name) in [(0.17, 0.36, 0, nick.as_str()), (0.84, 0.5, 1, t("Si vas azul"))] {
            let center = at(x, y);
            token(painter, center, radius, name, |painter| {
                skin::disc(painter, center, radius, teams[team], &shown(wear, settings), number_ink);
            });
        }
        for (x, y, team, name, number) in [(0.4, 0.52, 0, "Muro", "7"), (0.63, 0.3, 1, "Zurdo", "4")] {
            let center = at(x, y);
            token(painter, center, radius, name, |painter| clean::disc(painter, center, radius, teams[team], number));
        }
    }

    /// Los colores, el número y las guardadas. Devuelve si se guarda.
    fn colors(&mut self, ui: &mut Ui, wear: &mut Wear, settings: &mut Settings, all: &[Design]) -> bool {
        let title = |ui: &mut Ui, text: &str| ui.label(RichText::new(text).font(strong(14.0)));
        ui.spacing_mut().item_spacing = size(5.0, 8.0);
        for (i, ready, name) in [(0, &GROUNDS, t("Fondo")), (1, &DETAILS, t("Detalle"))] {
            title(ui, name);
            ui.horizontal(|ui| swatches(ui, &mut wear.colors[i], ready, name));
            ui.add_space(6.0);
        }
        ui.horizontal(|ui| {
            title(ui, t("Número"));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                clean::switch(ui, &mut wear.numbered, t("Con número"))
            });
        });
        if wear.numbered {
            ui.horizontal(|ui| {
                let hint = number(settings).to_owned();
                let edit = TextEdit::singleline(&mut settings.wardrobe.number).char_limit(MAX_NUMBER);
                let edit = ui.add(edit.hint_text(hint).margin(EDIT).desired_width(72.0));
                edit.widget_info(|| WidgetInfo::labeled(Role::TextInput, true, t("Número")));
                ui.add_space(8.0);
                let mut ink = wear.ink(&settings.look().letters.number);
                let mut color = ink.color.unwrap_or(INKS[0]);
                if swatches(ui, &mut color, &INKS, t("Color del número")) {
                    ink.color = Some(color);
                    wear.ink = Some(ink);
                }
            });
        }
        ui.add_space(10.0);
        let mut save = false;
        ui.horizontal(|ui| {
            save = clean::primary(ui, t("Guardar y usar")).clicked();
            ui.add_space(6.0);
            if ui.button(t("Al azar")).clicked() {
                *wear = Wear { numbered: wear.numbered, ink: wear.ink, ..at_random(all, chance()) };
            }
        });
        if !settings.wardrobe.made.is_empty() {
            ui.add_space(10.0);
            title(ui, t("Tus skins"));
            let mut forget = None;
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = size(8.0, 8.0);
                for (i, made) in settings.wardrobe.made.iter().enumerate() {
                    let (rect, response) = ui.allocate_exact_size(size(44.0, 44.0), Sense::click());
                    let name = tr!("Skin {}", i + 1);
                    response.widget_info(|| WidgetInfo::selected(Role::Button, true, made == wear, name.as_str()));
                    Self::big(ui.painter(), rect.center(), 20.0, made, settings);
                    if made == wear {
                        ui.painter().circle_stroke(rect.center(), 23.0, (2.0, Color32::WHITE));
                    }
                    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
                    if response.clicked() {
                        *wear = made.clone();
                    }
                    if response.on_hover_text(t("Clic derecho para borrarla")).secondary_clicked() {
                        forget = Some(i);
                    }
                }
            });
            if let Some(at) = forget {
                settings.wardrobe.made.remove(at);
            }
        }
        save
    }

    // --- El avatar ------------------------------------------------------------------------------

    pub fn avatar(&mut self, ui: &mut Ui, plan: &Plan, settings: &mut Settings, keys: bool) {
        let mut letters = self.letters.take().unwrap_or_else(|| settings.profile().avatar.trim().to_owned());
        let whole = plan.side.map_or(plan.main, |side| plan.main.union(side));
        let roomy = whole.width() >= 900.0;
        let (left, right) = if roomy {
            (whole.with_max_x(whole.left() + whole.width() * 0.405), whole.with_min_x(whole.right() - whole.width() * 0.55))
        } else {
            (whole.with_max_y(whole.top() + 116.0), whole.with_min_y(whole.top() + 128.0))
        };
        let mut field = left;
        if roomy {
            place(ui, left, Layout::default(), |ui| clean::headline(ui, t("Lo que se ve en tu disco"), 19.0));
            field.min.y += 46.0;
            field.max.y = field.top() + (left.height() - 110.0).clamp(120.0, 250.0);
        }
        self.discs(ui.painter(), field, &letters, settings);
        if roomy {
            let under = left.with_min_y(field.bottom() + 16.0);
            place(ui, under, Layout::default(), |ui| {
                ui.label(
                    RichText::new(t("Los demás ven este avatar en la sala. La skin solo la ves tú."))
                        .font(text(14.0))
                        .color(QUIET),
                );
            });
        }
        let inner = if roomy { right.shrink2(size(30.0, 24.0)) } else { right };
        let back = ui.painter().add(egui::Shape::Noop);
        let mut save = keys && tapped(ui, Key::Enter);
        let shown = place(ui, inner, Layout::default(), |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            ui.horizontal(|ui| {
                let used = letters.trim() == settings.profile().avatar.trim();
                let wide = theme_width(ui, t("Usar")).max(theme_width(ui, t("En uso")));
                let edit = TextEdit::singleline(&mut letters).char_limit(2).margin(EDIT);
                let profile = settings.profile();
                let edit = edit.hint_text(clean::avatar(&profile.nick, "")).font(strong(16.0));
                let edit = ui.add(edit.desired_width(ui.available_width() - wide - 28.0));
                edit.widget_info(|| WidgetInfo::labeled(Role::TextInput, true, t("Avatar")));
                save |= edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                let name = if used { t("En uso") } else { t("Usar") };
                save |= ui.add_enabled_ui(!used, |ui| clean::primary(ui, name)).inner.clicked();
            });
            ScrollArea::vertical().id_salt("avatares").show(ui, |ui| {
                for (name, all) in [(t("Números"), &NUMBERS[..]), (t("Iniciales"), &LETTERS[..]), (t("Emojis"), &EMOJIS[..])] {
                    ui.add_space(10.0);
                    ui.label(RichText::new(name).font(strong(14.0)));
                    let gap = 10.0;
                    let wide = (ui.available_width() - gap * (all.len() - 1) as f32) / all.len() as f32;
                    let (line, _) = ui.allocate_exact_size(size(ui.available_width(), 42.0), Sense::hover());
                    for (i, letter) in all.iter().enumerate() {
                        let corner = line.min + size((wide + gap) * i as f32, 0.0);
                        let rect = Rect::from_min_size(corner, size(wide, 42.0));
                        let on = letters.trim() == *letter;
                        let response = ui.interact(rect, ui.scope_id().with(("avatar", *letter)), Sense::click());
                        response.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, on, *letter));
                        let light = if response.hovered() || response.has_focus() { 50 } else { 26 };
                        let (fill, ink) =
                            if on { (Color32::WHITE, clean::INK) } else { (Color32::from_white_alpha(light), Color32::WHITE) };
                        ui.painter().rect_filled(rect, 12.0, fill);
                        ui.painter().text(rect.center(), Align2::CENTER_CENTER, *letter, strong(15.0), ink);
                        if response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            letters = (*letter).to_owned();
                        }
                    }
                }
            });
            ui.min_rect()
        });
        if roomy {
            let high = (shown.height() + 52.0).min(right.height());
            ui.painter().set(back, clean::panel_shape(right.with_max_y(right.top() + high)));
        }
        if save {
            letters = letters.trim().to_owned();
            settings.profile_mut().avatar.clone_from(&letters);
            // Si la skin tenía su número, que no diga otra cosa.
            settings.wardrobe.number.clear();
        }
        self.letters = Some(letters);
    }

    fn discs(&self, painter: &Painter, field: Rect, letters: &str, settings: &Settings) {
        pitch(painter, field);
        let nick = &settings.profile().nick;
        let letters = clean::avatar(nick, letters);
        let radius = (field.height() * 0.16).clamp(20.0, 40.0);
        let own = settings.wardrobe.own.as_ref().filter(|wear| wear.numbered);
        for (x, team, name) in [(0.25, Team::Red, nick.as_str()), (0.75, Team::Blue, t("Si vas azul"))] {
            let center = field.lerp_inside(size(x, 0.46));
            let color = field::team_color(settings.look(), team);
            token(painter, center, radius, name, |painter| match own {
                Some(wear) => {
                    let worn = Worn { wear, letters: letters.to_owned() };
                    skin::disc(painter, center, radius, color, &worn, &settings.look().letters.number);
                }
                None => clean::disc(painter, center, radius, color, letters),
            });
        }
    }
}

fn theme_width(ui: &Ui, text: &str) -> f32 {
    ui.painter().layout_no_wrap(text.into(), strong(15.0), Color32::WHITE).size().x + 34.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn una_skin_al_azar_se_distingue() {
        let all = drawable();
        for seed in 0..500 {
            let wear = at_random(&all, seed);
            assert!(wear.colors[0] != wear.colors[1] && is_free(&wear), "{wear:?}");
        }
    }

    #[test]
    fn los_avatares_ofrecidos_caben() {
        for letters in NUMBERS.iter().chain(&LETTERS).chain(&EMOJIS) {
            assert!(letters.chars().count() <= 2, "{letters}");
        }
    }
}
