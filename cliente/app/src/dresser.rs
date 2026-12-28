//! Las pantallas Skins y Marcador.

use idiomas::{t, tr};
use std::{
    sync::mpsc::{self, Receiver, TryRecvError},
    thread,
};

use egui::{
    Align2, Color32, ComboBox, Id, Key, Margin, Painter, Rect, RichText, Role, ScrollArea, Sense, Slider, TextEdit, Ui,
    UiBuilder, WidgetInfo, pos2, vec2 as size,
};
use nucleo::{
    event::{Action, Event},
    room::{Room, phase},
    stadium::Team,
};

use crate::{
    board::{self, Board, Facts, MAX_NAME, NAMES, PLACES, SIZE, STYLES, Style, Tick},
    clean::{self, BAD, DIM, Plan, QUIET, choice, row, slider, strong, tapped, text, toggle, word},
    field, hud, lettering,
    look::Rgb,
    settings::{self, Settings},
    skin::{self, DESIGNS, Design, Family, MAX_NUMBER, Wear, Worn},
};

pub const SKIN_TABS: [&str; 5] = ["Camisetas", "Materiales", "Escudos", "Tu imagen", "Equipos"];
pub const BOARD_TABS: [&str; 4] = ["Todos", "Ligas", "Propios", "Nombres"];
const FAMILIES: [Family; 4] = [Family::Shirts, Family::Materials, Family::Crests, Family::Picture];
const EDIT: Margin = Margin::symmetric(14, 8);

#[derive(Default)]
pub struct Dresser {
    pub skin_tab: usize,
    pub board_tab: usize,
    /// La skin que se está mirando, que puede no ser la que se lleva.
    wear: Option<Wear>,
    style: Option<Style>,
    picking: Option<Receiver<Option<Result<(), &'static str>>>>,
    problem: Option<&'static str>,
    sample: Option<Room>,
}

/// Lo que se escribe en una ficha de muestra.
fn number(settings: &Settings) -> &str {
    let number = settings.wardrobe.number.trim();
    let profile = settings.profile();
    if number.is_empty() { clean::avatar(&profile.nick, &profile.avatar) } else { number }
}

fn shown<'a>(wear: &'a Wear, settings: &Settings) -> Worn<'a> {
    let letters = if wear.numbered { number(settings).to_owned() } else { String::new() };
    Worn { wear, letters }
}

/// La skin que se lleva, en grande. Sin ninguna, la ficha de siempre.
pub fn draw_skin(painter: &Painter, center: egui::Pos2, radius: f32, settings: &Settings) {
    let red = field::team_color(settings.look(), Team::Red);
    match &settings.wardrobe.own {
        Some(wear) => skin::disc(painter, center, radius, red, &shown(wear, settings), &settings.look().letters.number),
        None => clean::disc(painter, center, radius, red, number(settings)),
    }
}

/// Un marcador de muestra en medio de `rect`, tan grande como quepa hasta `most`.
pub fn draw_board(painter: &Painter, rect: Rect, style: Style, settings: &Settings, most: f32) {
    let natural = board::natural(style);
    let scale = most.min(rect.width() / natural.x).min(rect.height() / natural.y);
    let teams = [Team::Red, Team::Blue].map(|team| field::team_color(settings.look(), team));
    let facts = Facts { goals: [2, 1], clock: "03:42".into(), tick: Tick::Normal, title: "Real Soccer" };
    let at = rect.center() - natural * scale / 2.0;
    board::draw(painter, at, scale, style, &settings.board, teams, &facts);
}

fn sample() -> Room {
    let mut room = Room::new("".into());
    for action in [
        Action::Join { id: 1, name: Some("Luih".into()), flag: None, avatar: None },
        Action::SetTeam { player: 1, team: Team::Red },
        Action::StartGame,
    ] {
        room.apply(Event { by: 0, action }, &mut ());
    }
    if let Some(game) = &mut room.game {
        (game.red, game.blue, game.time, game.phase) = (2, 1, 222.0, phase::PLAYING);
    }
    room.time_limit = 0;
    room
}

impl Dresser {
    /// Al salir se olvida lo que se miraba sin llegar a usarlo.
    pub fn close(&mut self) {
        (self.wear, self.style, self.problem) = (None, None, None);
    }

    // --- Skins ----------------------------------------------------------------------------------

    pub fn skins(&mut self, ui: &mut Ui, plan: &Plan, settings: &mut Settings, keys: bool) {
        self.receive(ui.ctx());
        if self.skin_tab == 4 {
            ui.scope_builder(UiBuilder::new().max_rect(plan.main), |ui| {
                scroll(ui, "equipos", |ui| teams(ui, settings))
            });
            if let Some(side) = plan.side {
                show_teams(ui.painter(), side, settings);
            }
            return;
        }
        let family = FAMILIES[self.skin_tab];
        let all: Vec<_> = DESIGNS.iter().filter(|(.., f, _)| *f == family).map(|(design, ..)| *design).collect();
        // Lo que se lleva sale elegido al entrar en su apartado.
        if self.wear.as_ref().is_none_or(|wear| wear.design.family() != family) {
            let own = settings.wardrobe.own.clone().filter(|wear| wear.design.family() == family);
            self.wear = Some(own.unwrap_or_else(|| Wear::new(all[0])));
        }
        let ready = family != Family::Picture || skin::has_picture(ui.ctx());
        let mut at = self.wear.as_ref().and_then(|wear| all.iter().position(|d| *d == wear.design)).unwrap_or(0);
        if keys {
            at = moved(ui, at, all.len(), 3);
        }
        let mut wanted = None;
        ui.scope_builder(UiBuilder::new().max_rect(plan.main), |ui| {
            scroll(ui, "skins", |ui| {
                if family == Family::Picture {
                    self.picture(ui, settings, ready);
                } else {
                    wanted = grid(ui, &all, at, settings);
                }
                if plan.side.is_none() && ready {
                    ui.add_space(12.0);
                    self.detail(ui, settings, keys, false);
                }
            });
        });
        let picked = wanted.unwrap_or(at);
        if self.wear.as_ref().is_none_or(|wear| wear.design != all[picked]) {
            let own = settings.wardrobe.own.clone().filter(|wear| wear.design == all[picked]);
            self.wear = Some(own.unwrap_or_else(|| Wear::new(all[picked])));
        }
        if let Some(side) = plan.side.filter(|_| ready) {
            ui.scope_builder(UiBuilder::new().max_rect(side), |ui| {
                scroll(ui, "detalle", |ui| self.detail(ui, settings, keys, true));
            });
        }
        if keys && ready && tapped(ui, Key::Enter) {
            settings.wardrobe.own.clone_from(&self.wear);
        }
    }

    /// La skin elegida: cómo queda, sus colores y ponérsela.
    fn detail(&mut self, ui: &mut Ui, settings: &mut Settings, keys: bool, large: bool) {
        let Some(wear) = &mut self.wear else { return };
        if large {
            let (rect, _) = ui.allocate_exact_size(size(ui.available_width(), 154.0), Sense::hover());
            let red = field::team_color(settings.look(), Team::Red);
            skin::disc(ui.painter(), rect.center(), 71.0, red, &shown(wear, settings), &settings.look().letters.number);
        }
        let name = wear.design.name();
        clean::headline(ui, name, 23.0);
        if wear.design != Design::Picture {
            let [ground, detail] = wear.design.colors();
            let mut grounds = vec![ground];
            grounds.extend([[0x1d, 0x21, 0x24], [0x17, 0x31, 0x5f], [0x5c, 0x16, 0x27], [0xec, 0xee, 0xec]]);
            let mut details = vec![detail];
            details.extend([[0xe5, 0x53, 0x3d], [0xd8, 0xb4, 0x6a], [0xec, 0xee, 0xec], [0x6f, 0x9b, 0xe6]]);
            clean::color(ui, &mut wear.colors[0], &different(grounds), t("Fondo"));
            clean::color(ui, &mut wear.colors[1], &different(details), t("Detalle"));
        }
        let id = Id::unique("numero-skin");
        if keys && tapped(ui, Key::N) {
            wear.numbered = true;
            ui.memory_mut(|m| m.request_focus(id));
            // La tecla que lleva a la caja no se escribe en ella.
            ui.input_mut(|i| i.events.retain(|e| !matches!(e, egui::Event::Text(_))));
        }
        toggle(ui, &mut wear.numbered, t("Con número"), "");
        if wear.numbered {
            row(ui, t("Número"), "", 84.0, |ui| {
                let edit = TextEdit::singleline(&mut settings.wardrobe.number).char_limit(MAX_NUMBER);
                let edit = edit.id(id).hint_text(number_hint(&settings.profiles[settings.current])).margin(EDIT);
                ui.add(edit.desired_width(84.0))
                    .widget_info(|| WidgetInfo::labeled(Role::TextInput, true, t("Número")));
            });
            let mut own = wear.ink.is_some();
            let help = t("Si no, se escribe como en Ajustes, Letras");
            toggle(ui, &mut own, t("Letra propia en esta skin"), help);
            if own != wear.ink.is_some() {
                wear.ink = own.then(|| wear.ink(&settings.look().letters.number));
            }
            if let Some(ink) = &mut wear.ink {
                ui.push_id("letra-skin", |ui| lettering::edit(ui, ink, true, true));
            }
        }
        ui.add_space(4.0);
        let used = settings.wardrobe.own.as_ref() == Some(wear);
        ui.horizontal(|ui| {
            let text = if used {
                t("En uso").to_owned()
            } else {
                if wear.design == Design::Picture { t("Usar tu imagen").into() } else { tr!("Usar {}", name) }
            };
            if ui.add_enabled_ui(!used, |ui| clean::primary(ui, &text)).inner.clicked() {
                settings.wardrobe.own = Some(wear.clone());
            }
            if settings.wardrobe.own.is_some() && word(ui, t("Quitar"), false, strong(16.0)).clicked() {
                settings.wardrobe.own = None;
            }
        });
        ui.weak(t("Solo la ves tú."));
    }

    fn picture(&mut self, ui: &mut Ui, settings: &Settings, ready: bool) {
        let (rect, _) = ui.allocate_exact_size(size(ui.available_width(), 250.0), Sense::hover());
        let center = pos2(rect.left() + 120.0, rect.center().y);
        let red = field::team_color(settings.look(), Team::Red);
        let wear = Wear { numbered: false, ..Wear::new(Design::Picture) };
        if ready {
            skin::disc(ui.painter(), center, 112.0, red, &shown(&wear, settings), &settings.look().letters.number);
        } else {
            ui.painter().circle(center, 112.0, Color32::from_black_alpha(110), (3.0, DIM));
            ui.painter().text(center, Align2::CENTER_CENTER, t("Sin imagen"), text(17.0), QUIET);
        }
        ui.label(
            RichText::new(t("PNG o JPG de hasta 25 MB. Se usa el centro, y la original no se toca.")).color(QUIET),
        );
        ui.add_space(6.0);
        let waiting = self.picking.is_some();
        let label = if ready { t("Cambiar imagen") } else { t("Elegir imagen") };
        if ui.add_enabled_ui(!waiting, |ui| clean::primary(ui, label)).inner.clicked() {
            self.pick(ui.ctx());
        }
        if let Some(problem) = self.problem {
            ui.colored_label(BAD, problem);
        }
    }

    /// El cuadro de Windows y la lectura van aparte, para que la ventana siga viva.
    fn pick(&mut self, context: &egui::Context) {
        let Some(folder) = settings::folder() else {
            self.problem = Some(t("No hay dónde guardar la imagen"));
            return;
        };
        let (sender, receiver) = mpsc::channel();
        let context = context.clone();
        thread::spawn(move || {
            let dialog = rfd::FileDialog::new().set_title(t("Elegir una imagen"));
            let file = dialog.add_filter(t("Imágenes"), &["png", "jpg", "jpeg"]).pick_file();
            let _ = sender.send(file.map(|file| skin::import(&file, &folder)));
            context.request_repaint();
        });
        (self.picking, self.problem) = (Some(receiver), None);
    }

    fn receive(&mut self, context: &egui::Context) {
        let Some(receiver) = &self.picking else { return };
        match receiver.try_recv() {
            Err(TryRecvError::Empty) => return,
            Ok(Some(Ok(()))) => skin::forget_picture(context),
            Ok(Some(Err(problem))) => self.problem = Some(problem),
            Ok(None) => {}
            Err(TryRecvError::Disconnected) => self.problem = Some(t("No se pudo leer la imagen")),
        }
        self.picking = None;
    }

    // --- Marcador -------------------------------------------------------------------------------

    pub fn boards(&mut self, ui: &mut Ui, plan: &Plan, settings: &mut Settings, keys: bool) {
        let all: Vec<_> = STYLES
            .iter()
            .map(|(style, ..)| *style)
            .filter(|style| match self.board_tab {
                1 => style.is_league(),
                2 => !style.is_league(),
                _ => true,
            })
            .collect();
        let names = self.board_tab == 3;
        let mut style = self.style.unwrap_or(settings.board.style);
        if !all.contains(&style) {
            style = all[0];
        }
        if keys && !names {
            let at = all.iter().position(|s| *s == style).unwrap_or(0);
            style = all[moved(ui, at, all.len(), 2)];
        }
        let top = plan.main.with_max_y(plan.main.top() + 124.0);
        self.board(ui, top.shrink2(size(0.0, 6.0)), style, settings, 1.38);
        let mut wanted = None;
        let below = plan.main.with_min_y(top.bottom() + 8.0);
        ui.scope_builder(UiBuilder::new().max_rect(below), |ui| {
            scroll(ui, ("marcadores", self.board_tab), |ui| {
                if names {
                    let help = tr!("Hasta {} letras. Vacío, {} y {}", MAX_NAME, t(NAMES[0]), t(NAMES[1]));
                    for (i, name) in [t("Equipo rojo"), t("Equipo azul")].into_iter().enumerate() {
                        row(ui, name, if i == 0 { &help } else { "" }, 150.0, |ui| {
                            let edit = TextEdit::singleline(&mut settings.board.names[i]).hint_text(t(NAMES[i]));
                            let edit = ui.add(edit.char_limit(MAX_NAME).margin(EDIT).desired_width(150.0));
                            edit.widget_info(|| WidgetInfo::labeled(Role::TextInput, true, name));
                        });
                    }
                    ui.weak(t("Los usan todos los marcadores menos Por defecto, que no lleva nombres."));
                } else {
                    wanted = self.styles(ui, &all, style, settings);
                }
                if plan.side.is_none() {
                    ui.add_space(12.0);
                    adjust(ui, wanted.unwrap_or(style), settings);
                }
            });
        });
        let style = wanted.unwrap_or(style);
        if let Some(side) = plan.side {
            ui.scope_builder(UiBuilder::new().max_rect(side), |ui| {
                scroll(ui, "ajustes-marcador", |ui| adjust(ui, style, settings));
            });
        }
        if keys && tapped(ui, Key::Enter) {
            settings.board.style = style;
        }
        self.style = Some(style);
    }

    /// Un marcador de muestra. El de siempre lo dibuja la partida, a su tamaño.
    fn board(&mut self, ui: &Ui, rect: Rect, style: Style, settings: &Settings, most: f32) {
        if style != Style::Original {
            return draw_board(ui.painter(), rect, style, settings, most);
        }
        let room = self.sample.get_or_insert_with(sample);
        let bar = Rect::from_center_size(rect.center(), size(252.0, 40.0));
        let painter = ui.painter_at(bar.intersect(ui.clip_rect()));
        if ui.clip_rect().contains_rect(bar) {
            let board = Board { style, ..settings.board.clone() };
            hud::score(&painter, room, settings.mode, settings.look(), &board);
        }
    }

    fn styles(&mut self, ui: &mut Ui, all: &[Style], chosen: Style, settings: &Settings) -> Option<Style> {
        const GAP: f32 = 16.0;
        const HIGH: f32 = 104.0;
        let mut clicked = None;
        let width = (ui.available_width() - GAP) / 2.0;
        let lines = all.len().div_ceil(2) as f32;
        let (whole, _) = ui.allocate_exact_size(size(ui.available_width(), lines * HIGH), Sense::hover());
        for (i, style) in all.iter().enumerate() {
            let corner = whole.min + size((i % 2) as f32 * (width + GAP), (i / 2) as f32 * HIGH);
            let rect = Rect::from_min_size(corner, size(width, HIGH - 8.0));
            let (response, on) = tile(ui, rect, style.name(), *style == chosen);
            if ui.is_rect_visible(rect) {
                self.board(ui, rect.with_max_y(rect.bottom() - 28.0).shrink(5.0), *style, settings, 0.66);
                name(ui.painter(), pos2(rect.center().x, rect.bottom() - 14.0), style.name(), on);
            }
            if response.clicked() {
                clicked = Some(*style);
            }
        }
        clicked
    }
}

fn number_hint(profile: &settings::Profile) -> String {
    clean::avatar(&profile.nick, &profile.avatar).to_owned()
}

/// Sin repetidos: el color de serie puede ser uno de los de siempre.
fn different(colors: Vec<Rgb>) -> Vec<Rgb> {
    let mut all: Vec<Rgb> = Vec::new();
    for color in colors {
        if !all.contains(&color) {
            all.push(color);
        }
    }
    all.truncate(4);
    all
}

fn scroll(ui: &mut Ui, name: impl std::hash::Hash + std::fmt::Debug, content: impl FnOnce(&mut Ui)) {
    ScrollArea::vertical().id_salt(name).auto_shrink(false).show(ui, |ui| {
        ui.set_max_width(ui.available_width() - 14.0);
        ui.spacing_mut().item_spacing.y = 6.0;
        content(ui);
    });
}

/// Moverse por una cuadrícula con las flechas.
pub fn moved(ui: &Ui, at: usize, count: usize, across: usize) -> usize {
    let pressed = |key| ui.input(|i| i.key_pressed(key));
    let after = |step| if at + step < count { at + step } else { at };
    if pressed(Key::ArrowRight) {
        after(1)
    } else if pressed(Key::ArrowDown) {
        after(across)
    } else if pressed(Key::ArrowLeft) {
        at.saturating_sub(1)
    } else if pressed(Key::ArrowUp) {
        at.checked_sub(across).unwrap_or(at)
    } else {
        at
    }
}

/// El hueco de una opción de la cuadrícula. Devuelve si se destaca.
fn tile(ui: &Ui, rect: Rect, name: &str, chosen: bool) -> (egui::Response, bool) {
    let response = ui.interact(rect, ui.scope_id().with(name), Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, chosen, name));
    if chosen || response.has_focus() {
        ui.painter().rect_filled(rect, 18.0, Color32::from_white_alpha(if chosen { 30 } else { 16 }));
    }
    // Al moverse con las flechas, la lista sigue a la elegida.
    let arrows = [Key::ArrowUp, Key::ArrowDown, Key::ArrowLeft, Key::ArrowRight];
    if chosen && ui.input(|i| arrows.iter().any(|key| i.key_pressed(*key))) {
        ui.scroll_to_rect(rect, None);
    }
    let on = chosen || response.hovered();
    (response.on_hover_cursor(egui::CursorIcon::PointingHand), on)
}

fn name(painter: &Painter, at: egui::Pos2, name: &str, on: bool) {
    let color = if on { Color32::WHITE } else { QUIET };
    painter.text(at, Align2::CENTER_CENTER, name, if on { strong(15.5) } else { text(15.5) }, color);
}

fn grid(ui: &mut Ui, all: &[Design], at: usize, settings: &Settings) -> Option<usize> {
    let across = 3;
    let width = (ui.available_width() / across as f32).min(190.0);
    let high = (width * 0.96).clamp(120.0, 172.0);
    let lines = all.len().div_ceil(across) as f32;
    let (whole, _) = ui.allocate_exact_size(size(ui.available_width(), lines * high), Sense::hover());
    let red = field::team_color(settings.look(), Team::Red);
    let mut clicked = None;
    for (i, design) in all.iter().enumerate() {
        let corner = whole.min + size((i % across) as f32 * width, (i / across) as f32 * high);
        let rect = Rect::from_min_size(corner, size(width, high)).shrink(3.0);
        let (response, on) = tile(ui, rect, design.name(), i == at);
        let radius = rect.height() * 0.345;
        let own = settings.wardrobe.own.clone().filter(|wear| wear.design == *design);
        let wear = own.unwrap_or_else(|| Wear::new(*design));
        let center = pos2(rect.center().x, rect.top() + radius + 8.0);
        skin::disc(ui.painter(), center, radius, red, &shown(&wear, settings), &settings.look().letters.number);
        name(ui.painter(), pos2(rect.center().x, rect.bottom() - 15.0), design.name(), on);
        if response.clicked() {
            clicked = Some(i);
        }
    }
    clicked
}

/// Vestir a los dos equipos.
fn teams(ui: &mut Ui, settings: &mut Settings) {
    let picture = skin::has_picture(ui.ctx());
    let wardrobe = &mut settings.wardrobe;
    let help = t("Todos los jugadores llevan la de su equipo, y tú la tuya. Solo lo ves tú");
    toggle(ui, &mut wardrobe.dress_teams, t("Vestir a los dos equipos"), help);
    if wardrobe.dress_teams {
        for (i, title) in [t("Equipo rojo"), t("Equipo azul")].into_iter().enumerate() {
            let wear = &mut wardrobe.teams[i];
            row(ui, title, "", 190.0, |ui| {
                let list = ComboBox::from_id_salt(title).selected_text(wear.design.name()).width(190.0);
                list.show_ui(ui, |ui| {
                    for (design, _, name, family, _) in DESIGNS {
                        let name = t(name);
                        let ready = family != Family::Picture || picture;
                        if ready && ui.selectable_label(wear.design == design, name).clicked() {
                            *wear = Wear { numbered: true, ..Wear::new(design) };
                        }
                    }
                });
            });
            if wear.design != Design::Picture {
                let [ground, detail] = wear.design.colors();
                clean::color(
                    ui,
                    &mut wear.colors[0],
                    &different(vec![ground, [0x1d, 0x21, 0x24], [0xec, 0xee, 0xec]]),
                    t("Fondo"),
                );
                clean::color(
                    ui,
                    &mut wear.colors[1],
                    &different(vec![detail, [0xe5, 0x53, 0x3d], [0xd8, 0xb4, 0x6a]]),
                    t("Detalle"),
                );
            }
            ui.add_space(8.0);
        }
    }
    let help = t("Hay salas que visten a los equipos o cambian los avatares. Apagado, se ve lo que ponga la sala");
    toggle(ui, &mut wardrobe.over_room, t("Mostrar mis skins siempre"), help);
}

fn show_teams(painter: &Painter, side: Rect, settings: &Settings) {
    let wardrobe = &settings.wardrobe;
    for (i, team) in [Team::Red, Team::Blue].into_iter().enumerate() {
        let center = pos2(side.center().x, side.top() + 100.0 + 200.0 * i as f32);
        let color = field::team_color(settings.look(), team);
        if wardrobe.dress_teams {
            let letters = if wardrobe.teams[i].numbered { "7" } else { "" };
            skin::disc(
                painter,
                center,
                78.0,
                color,
                &Worn { wear: &wardrobe.teams[i], letters: letters.into() },
                &settings.look().letters.number,
            );
        } else {
            clean::disc(painter, center, 78.0, color, "7");
        }
    }
}

/// Lo que se cambia del marcador, y ponerlo.
fn adjust(ui: &mut Ui, style: Style, settings: &mut Settings) {
    clean::headline(ui, style.name(), 23.0);
    let look = [settings.look().red, settings.look().blue];
    let board: &mut Board = &mut settings.board;
    if style != Style::Original {
        let ready = [
            [look[0], [0x8e, 0x1f, 0x2f], [0xe0, 0x86, 0x2f], [0xec, 0xee, 0xec]],
            [look[1], [0x1c, 0x35, 0x68], [0x1f, 0x7a, 0x5a], [0x14, 0x18, 0x1a]],
        ];
        for (i, title) in [t("Color rojo"), t("Color azul")].into_iter().enumerate() {
            let mut color = board.colors[i].unwrap_or(look[i]);
            clean::color(ui, &mut color, &ready[i], title);
            // El del equipo no se apunta: si cambia en Gráficos, cambia aquí.
            board.colors[i] = (color != look[i]).then_some(color);
        }
        let percent = |v: f64, _: std::ops::RangeInclusive<usize>| format!("{:.0} %", v * 100.0);
        slider(ui, Slider::new(&mut board.size, SIZE).custom_formatter(percent), t("Tamaño"), "");
        choice(ui, &mut board.place, &PLACES.map(|(place, _, name)| (place, t(name))), t("Sitio"), "");
        lettering::pick_face(ui, &mut board.face, t("Letra"));
    }
    toggle(ui, &mut board.announce, t("Anunciar los goles"), "");
    toggle(ui, &mut board.time_left, t("Tiempo que queda"), "");
    ui.add_space(6.0);
    let used = board.style == style;
    let label = if used { t("En uso") } else { t("Usar este") };
    if ui.add_enabled_ui(!used, |ui| clean::primary(ui, label)).inner.clicked() {
        board.style = style;
    }
}
