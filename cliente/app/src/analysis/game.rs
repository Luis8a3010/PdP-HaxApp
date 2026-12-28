//! Una partida: su repetición, las cifras de cada jugador, por dónde se movió y qué puede mejorar.

use idiomas::{t, tr};
use std::{borrow::Cow, path::PathBuf, sync::Arc};

use analisis::{
    evolution::accuracy,
    extract::Goal,
    stats::{Event, Heatmap, Kind, PlayerStats, Stats, heatmap, run},
    tips::{Check, checks, tips},
};
use egui::{
    Align, Align2, Button, Color32, ComboBox, CursorIcon, Key, Layout, Rect, RichText, Role, ScrollArea, Sense, Shape,
    Stroke, TextureHandle, Ui, UiBuilder, WidgetInfo, pos2, vec2 as size,
};
use nucleo::{
    room::Observer,
    stadium::{Team, vec2},
};

use super::{charts, map_name, percent};
use crate::{
    backdrop::Mask,
    camera::Camera,
    chat::readable,
    clean::{self, BAD, DIM, Plan, QUIET, clipped, strong, tapped, text, wide, word},
    field::{
        Shot,
        depth::{Effects, Style},
        team_color,
    },
    film::SPEEDS,
    hud::{self, clock},
    library::{Opened, Opening},
    settings::{Settings, VIEW_HEIGHT},
};

pub const TABS: [&str; 4] = ["Replay", "Jugadores", "Mapa de calor", "Consejos"];
/// Lo más que se puede acercar, en unidades del mapa a lo ancho.
const CLOSEST: f32 = 300.0;
/// Lo que ocupa la barra del tiempo.
const BAR: f32 = 44.0;

/// Qué jugadas salen al lado.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Plays {
    Goals,
    All,
    Own,
}

pub struct Viewer {
    path: PathBuf,
    pub title: String,
    opening: Option<Opening>,
    opened: Option<Box<Opened>>,
    problem: Option<String>,
    pub tab: usize,
    /// El jugador del que se habla, por su posición en las estadísticas.
    player: Option<usize>,
    /// Sus consejos y su mapa de calor, ya calculados.
    checks: Option<(usize, Vec<Check>)>,
    heat: Option<(usize, Heatmap, TextureHandle)>,
    /// El recorrido de cada uno.
    runs: Vec<Option<f64>>,
    plays: Plays,
    camera: Camera,
    effects: Effects,
    /// Ancho de cancha que se ve, en unidades del mapa.
    width: Option<f32>,
    /// La repetición ocupa toda la ventana.
    big: bool,
}

/// Lo que pasa en la repetición y se dibuja con efectos.
struct Watch<'a>(&'a mut Effects);
impl Observer for Watch<'_> {
    fn ball_kicked(&mut self, player: i32) {
        self.0.kick(player);
    }
    fn faked(&mut self, player: i32) {
        self.0.fake(player);
    }
    fn goal(&mut self, scorer: Team) {
        self.0.goal(scorer);
    }
}

fn team_name(team: Team) -> &'static str {
    if team == Team::Blue { t("azul") } else { t("rojo") }
}

/// Pasar por un equipo un momento, mientras se reparten, no es jugar.
fn played(player: &PlayerStats) -> bool {
    player.minutes >= 0.5 || player.touches > 0 || player.goals + player.own_goals > 0
}

/// Quién es el usuario. Si jugó en los dos equipos, donde más tiempo; con dos candidatos en uno, nadie.
fn find_me(players: &[PlayerStats], settings: &Settings) -> Option<usize> {
    let mine = || players.iter().enumerate().filter(|(_, p)| p.minutes > 0.0 && settings.is_me(&p.name));
    let twice = [Team::Red, Team::Blue].iter().any(|&team| mine().filter(|(_, p)| p.team == team).count() > 1);
    let most = mine().max_by(|a, b| a.1.minutes.total_cmp(&b.1.minutes)).map(|(i, _)| i);
    most.filter(|_| !twice)
}

impl Viewer {
    pub fn new(path: PathBuf, index: usize, title: String, context: &egui::Context) -> Self {
        let context = context.clone();
        Self {
            opening: Some(Opening::new(path.clone(), index, Arc::new(move || context.request_repaint()))),
            path,
            title,
            opened: None,
            problem: None,
            tab: 0,
            player: None,
            checks: None,
            heat: None,
            runs: Vec::new(),
            plays: Plays::Goals,
            camera: Camera::default(),
            effects: Effects::default(),
            width: None,
            big: false,
        }
    }

    pub fn is_playing(&self) -> bool {
        self.tab == 0 && self.opened.as_ref().is_some_and(|opened| opened.film.playing)
    }

    pub fn is_big(&self) -> bool {
        self.big && self.tab == 0 && self.opened.is_some()
    }

    fn receive(&mut self, settings: &Settings) {
        let Some(answer) = self.opening.as_ref().and_then(Opening::poll) else { return };
        self.opening = None;
        match answer {
            Ok(opened) => {
                if let Some(stats) = &opened.stats {
                    self.player = find_me(&stats.players, settings);
                    self.runs = stats.players.iter().map(|player| run(&opened.game, player)).collect();
                }
                self.opened = Some(opened);
            }
            Err(problem) => self.problem = Some(problem),
        }
    }

    /// La repetición en toda la ventana.
    pub fn show_big(&mut self, ui: &mut Ui, settings: &Settings, keys: bool) {
        let area = ui.max_rect();
        if keys {
            self.keys(ui);
            if tapped(ui, Key::Escape) {
                self.big = false;
            }
        }
        let bar = area.with_min_y(area.bottom() - BAR - 8.0);
        ui.painter().rect_filled(area, 0.0, Color32::from_rgb(8, 12, 11));
        self.field(ui, area.with_max_y(bar.top()), None, settings);
        self.bar(ui, bar.shrink2(size(18.0, 4.0)), settings);
    }

    fn keys(&mut self, ui: &Ui) {
        let Some(opened) = &mut self.opened else { return };
        let film = &mut opened.film;
        if tapped(ui, Key::Space) {
            film.toggle();
        }
        let steps = [(Key::ArrowLeft, -5), (Key::ArrowRight, 5)];
        for (_, seconds) in steps.into_iter().filter(|(key, _)| ui.input(|i| i.key_pressed(*key))) {
            film.skip(seconds);
            self.camera = Camera::default();
        }
    }

    /// Devuelve si han cambiado los ajustes.
    pub fn show(&mut self, ui: &mut Ui, plan: &Plan, settings: &mut Settings, mask: Mask, keys: bool) -> bool {
        self.receive(settings);
        let main = UiBuilder::new().max_rect(plan.main);
        if let Some(problem) = &self.problem {
            ui.scope_builder(main, |ui| {
                clean::headline(ui, t("No se pudo abrir"), 21.0);
                ui.colored_label(BAD, problem);
                ui.weak(self.path.display().to_string());
            });
            return false;
        }
        if self.opened.is_none() {
            ui.scope_builder(main, |ui| {
                ui.horizontal(|ui| {
                    ui.add(egui::Spinner::new().size(20.0).color(QUIET));
                    ui.label(t("Preparando la partida…"));
                });
            });
            return false;
        }
        if keys && self.tab == 0 {
            self.keys(ui);
        }
        let whole = plan.side.map_or(plan.main, |side| plan.main.with_max_x(side.right()));
        if self.tab == 0 {
            self.replay(ui, plan, settings, mask);
            return false;
        }
        let mut save = false;
        ui.scope_builder(UiBuilder::new().max_rect(whole), |ui| {
            if self.opened.as_ref().is_none_or(|opened| opened.stats.is_none()) {
                ui.label(t(NO_STATS));
                return;
            }
            save = match self.tab {
                1 => self.players(ui, settings),
                2 => self.heatmap(ui, settings),
                _ => self.tips(ui, settings),
            };
        });
        save
    }

    // --- Replay -------------------------------------------------------------------------------

    fn replay(&mut self, ui: &mut Ui, plan: &Plan, settings: &Settings, mask: Mask) {
        let area = plan.main;
        let strip = if area.height() > 330.0 { 78.0 } else { 0.0 };
        let field = area.with_max_y(area.bottom() - strip - BAR);
        self.field(ui, field, Some(mask), settings);
        let bar = Rect::from_min_max(pos2(area.left(), field.bottom() + 4.0), pos2(area.right(), field.bottom() + BAR));
        self.bar(ui, bar, settings);
        if strip > 0.0 {
            let strip = area.with_min_y(area.bottom() - strip + 14.0);
            ui.scope_builder(UiBuilder::new().max_rect(strip), |ui| self.totals(ui, settings));
        }
        if let Some(side) = plan.side {
            ui.scope_builder(UiBuilder::new().max_rect(side), |ui| self.story(ui, settings));
        }
    }

    /// La cancha en este momento.
    fn field(&mut self, ui: &mut Ui, area: Rect, mask: Option<Mask>, settings: &Settings) {
        let Some(opened) = &mut self.opened else { return };
        if !area.is_positive() {
            return;
        }
        let seconds = f64::from(ui.input(|i| i.stable_dt.min(0.1)));
        if opened.film.playing {
            opened.film.advance(seconds, &mut Watch(&mut self.effects));
            ui.ctx().request_repaint();
        }
        let room = opened.film.room();
        // Más ancho que el mapa entero no hay nada que ver.
        let fit = |half: f64, share: f32| (half as f32 * 2.0 * share).clamp(300.0, 6000.0);
        let whole = fit(room.stadium.width, 1.0).max(fit(room.stadium.height, area.width() / area.height()));
        let widest = whole.max(CLOSEST);
        let response = ui.interact(area, ui.scope_id().with("cancha"), Sense::click());
        response.widget_info(|| WidgetInfo::labeled(Role::Image, true, t("Repetición")));
        let wheel = if response.contains_pointer() { ui.input(|i| i.smooth_scroll_delta.y) } else { 0.0 };
        let width = self.width.unwrap_or(area.width() / area.height() * VIEW_HEIGHT) * (-wheel / 400.0).exp();
        let width = width.clamp(CLOSEST, widest);
        if wheel != 0.0 {
            self.width = Some(width);
        }
        let scale = area.width() / width;
        let ids = opened.stats.as_ref().and_then(|stats| Some(&stats.players.get(self.player?)?.ids));
        let me = ids.into_iter().flatten().copied().find(|id| room.player(*id).is_some_and(|p| p.disc.is_some()));
        let me = me.unwrap_or(-1);
        let view = vec2(f64::from(width), f64::from(area.height() / scale));
        let rate = if opened.film.playing { SPEEDS[opened.film.speed].0.max(1.0) } else { 1.0 };
        let shot = Shot { camera: self.camera.follow(&room, me, view, seconds * rate), scale, clear: area };
        let painter = ui.painter_at(area);
        let look = settings.look();
        // Tu skin es tuya: si se sigue a otro, no la lleva él.
        let name = room.player(me).and_then(|player| player.name.as_ref()).map(ToString::to_string);
        let mine = name.is_some_and(|name| settings.is_me(&name));
        let wardrobe =
            if mine { Cow::Borrowed(&settings.wardrobe) } else { Cow::Owned(settings.wardrobe.without_own()) };
        let style = Style { mode: settings.mode, look, wardrobe: &wardrobe, extra: None, whole: None };
        self.effects.show(&painter, &room, me, &shot, &style);
        if let Some(mask) = mask {
            mask.round(&painter.with_clip_rect(area.expand(1.0).intersect(ui.clip_rect())), area, 24.0);
        } else {
            hud::score(&painter, &room, settings.mode, look, &settings.board);
        }
        if response.double_clicked() {
            self.big = !self.big;
        } else if response.clicked() {
            opened.film.toggle();
        }
    }

    /// Pausa, tiempo, goles y velocidad.
    fn bar(&mut self, ui: &mut Ui, area: Rect, settings: &Settings) {
        let Some(opened) = &mut self.opened else { return };
        let Opened { game, film, .. } = &mut **opened;
        let middle = area.center().y;
        let button = Rect::from_center_size(pos2(area.left() + 18.0, middle), size(36.0, 36.0));
        let response = ui.interact(button, ui.scope_id().with("pausa"), Sense::click());
        let name = if film.playing { t("Pausar") } else { t("Reproducir") };
        response.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
        let painter = ui.painter();
        painter.circle_filled(button.center(), 18.0, Color32::WHITE);
        if film.playing {
            for x in [-4.5, 4.5] {
                let part = Rect::from_center_size(button.center() + size(x, 0.0), size(4.5, 14.0));
                painter.rect_filled(part, 1.0, clean::INK);
            }
        } else {
            let tip = [size(-4.5, -8.0), size(9.0, 0.0), size(-4.5, 8.0)].map(|p| button.center() + p);
            painter.add(Shape::convex_polygon(tip.into(), clean::INK, Stroke::NONE));
        }
        if response.has_focus() {
            painter.circle_stroke(button.center(), 21.0, Stroke::new(2.0, Color32::WHITE));
        }
        if response.on_hover_cursor(CursorIcon::PointingHand).on_hover_text(name).clicked() {
            film.toggle();
        }

        let time = |frame: u32| clock(game.frame(frame).clock.into());
        let now = ui.painter().text(
            pos2(button.right() + 14.0, middle),
            Align2::LEFT_CENTER,
            time(film.frame()),
            text(16.5),
            Color32::WHITE,
        );
        let words = Rect::from_min_max(pos2(area.right() - 116.0, middle - 14.0), pos2(area.right(), middle + 14.0));
        ui.scope_builder(UiBuilder::new().max_rect(words), |ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 14.0;
                let name = if self.big { t("Reducir") } else { t("Ampliar") };
                if word(ui, name, true, strong(16.0)).clicked() {
                    self.big = !self.big;
                }
                if word(ui, SPEEDS[film.speed].1, true, strong(16.0)).on_hover_text(t("Velocidad")).clicked() {
                    film.speed = (film.speed + 1) % SPEEDS.len();
                }
            });
        });
        let end = ui.painter().text(
            pos2(words.left() - 8.0, middle),
            Align2::RIGHT_CENTER,
            time(film.end),
            text(16.5),
            QUIET,
        );

        let left = now.left().max(button.right() + 14.0) + 58.0;
        let track = Rect::from_min_max(pos2(left, middle - 11.0), pos2(end.left() - 14.0, middle + 11.0));
        if track.width() < 30.0 {
            return;
        }
        let response =
            ui.interact(track.expand2(size(6.0, 0.0)), ui.scope_id().with("tiempo"), Sense::click_and_drag());
        response.widget_info(|| WidgetInfo::slider(true, f64::from(film.share()), t("Momento de la partida")));
        let grabbed = response.is_pointer_button_down_on() || response.clicked();
        if let (true, Some(pointer)) = (grabbed, response.interact_pointer_pos()) {
            film.seek_share((pointer.x - track.left()) / track.width());
            self.camera = Camera::default();
        }
        let painter = ui.painter();
        let thin = Rect::from_center_size(track.center(), size(track.width(), 4.0));
        painter.rect_filled(thin, 2.0, Color32::from_white_alpha(70));
        let here = track.left() + track.width() * film.share();
        painter.rect_filled(thin.with_max_x(here), 2.0, Color32::WHITE);
        let length = f64::from((film.end - film.start).max(1));
        for goal in &game.goals {
            let share = f64::from(goal.frame.saturating_sub(film.start)) / length;
            let at = pos2(track.left() + track.width() * share.min(1.0) as f32, middle);
            painter.circle(
                at,
                6.5,
                team_color(settings.look(), goal.team),
                Stroke::new(1.5, Color32::from_rgb(12, 18, 16)),
            );
        }
        painter.circle_filled(
            pos2(here, middle),
            if response.hovered() || grabbed { 7.0 } else { 4.5 },
            Color32::WHITE,
        );
        if let Some(pointer) = response.hover_pos() {
            let share = ((pointer.x - track.left()) / track.width()).clamp(0.0, 1.0);
            let frame = film.start + (length * f64::from(share)) as u32;
            painter.text(
                pos2(pointer.x, track.top() - 2.0),
                Align2::CENTER_BOTTOM,
                time(frame),
                strong(14.0),
                Color32::WHITE,
            );
        }
        response.on_hover_cursor(CursorIcon::PointingHand);
    }

    /// Las cifras de los dos equipos, el rojo primero.
    fn totals(&self, ui: &mut Ui, settings: &Settings) {
        let Some(stats) = self.opened.as_ref().and_then(|opened| opened.stats.as_ref()) else {
            ui.weak(t(NO_STATS));
            return;
        };
        let [red, blue] = &stats.teams;
        let shots = |of: fn(&analisis::stats::Shooting) -> u32| {
            Some([of(red.shooting.as_ref()?).to_string(), of(blue.shooting.as_ref()?).to_string()])
        };
        let all = [
            (red.possession.zip(blue.possession).map(|(a, b)| [percent(a), percent(b)]), t("Posesión")),
            (shots(|s| s.shots), t("Tiros")),
            (shots(|s| s.on_target), t("A puerta")),
            (Some([red.passes.to_string(), blue.passes.to_string()]), t("Pases buenos")),
            (shots(|s| s.saves), t("Atajadas")),
        ];
        let known: Vec<_> = all.into_iter().filter_map(|(values, name)| Some((values?, name))).collect();
        let area = ui.max_rect();
        // La posesión, con sus dos porcentajes, necesita más sitio.
        let share = |name: &str| if name == t("Posesión") { 1.75 } else { 1.0 };
        let fits = (area.width() / 105.0) as usize;
        let shown = &known[..known.len().min(fits.max(2))];
        let unit = area.width() / shown.iter().map(|(_, name)| share(name)).sum::<f32>().max(1.0);
        let mut left = area.left();
        let painter = ui.painter();
        for ([a, b], name) in shown {
            let mut x = left;
            for (value, points, color, team) in
                [(a, 23.0, Color32::WHITE, Team::Red), (b, 23.0, Color32::WHITE, Team::Blue)]
            {
                let value = painter.layout_no_wrap(value.clone(), wide(points), color);
                let width = value.size().x;
                let low = area.top() + value.size().y;
                painter.galley(pos2(x, area.top()), value, color);
                // Una raya con el color del equipo dice de quién es cada cifra.
                let mark = Rect::from_min_size(pos2(x, low + 1.0), size(width, 3.0));
                painter.rect_filled(mark, 1.5, team_color(settings.look(), team));
                x += width + 14.0;
            }
            painter.text(pos2(left, area.top() + 38.0), Align2::LEFT_TOP, *name, text(15.0), QUIET);
            left += unit * share(name);
        }
    }

    /// El resultado y las jugadas, al lado de la repetición.
    fn story(&mut self, ui: &mut Ui, settings: &Settings) {
        let Some(opened) = &mut self.opened else { return };
        let Opened { game, stats, film } = &mut **opened;
        ui.spacing_mut().item_spacing.y = 4.0;
        ui.label(RichText::new(format!("{}-{}", game.red, game.blue)).font(wide(46.0)).color(Color32::WHITE));
        let result = match game.red.cmp(&game.blue) {
            _ if game.partial => t("Rojo contra azul. El replay no la recoge entera"),
            std::cmp::Ordering::Greater => t("Ganó el rojo"),
            std::cmp::Ordering::Less => t("Ganó el azul"),
            std::cmp::Ordering::Equal => t("Empate"),
        };
        ui.weak(result);
        let mine = stats.as_ref().and_then(|stats| find_me(&stats.players, settings).map(|at| stats.players[at].team));
        if let Some(team) = mine {
            ui.weak(tr!("Jugaste con el {}", team_name(team)));
        }
        let map = map_name(&game.stadium.name.as_ref().map(ToString::to_string).unwrap_or_default());
        if map != self.title {
            ui.weak(map);
        }
        ui.add_space(4.0);
        let me = self.player.filter(|_| stats.is_some());
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 14.0;
            let own = stats.as_ref().zip(me).map(|(stats, me)| settings.is_me(&stats.players[me].name));
            let own = own.map(|mine| (Plays::Own, if mine { t("Tuyas") } else { t("Suyas") }));
            let all = stats.is_some().then_some((Plays::All, t("Todas")));
            for (plays, name) in [Some((Plays::Goals, t("Goles"))), all, own].into_iter().flatten() {
                if word(ui, name, self.plays == plays, strong(15.5)).clicked() {
                    self.plays = plays;
                }
            }
        });
        if me.is_none() && self.plays == Plays::Own {
            self.plays = Plays::Goals;
        }
        let list = moments(&game.goals, stats.as_ref(), self.plays, me, |player| settings.is_me(player));
        let now = film.frame();
        let mut go = None;
        ScrollArea::vertical().id_salt(("jugadas", self.plays as u8)).auto_shrink(false).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            if list.is_empty() {
                ui.add_space(8.0);
                ui.weak(if self.plays == Plays::Goals {
                    t("No hubo goles.")
                } else {
                    t("No hay jugadas que enseñar.")
                });
            }
            for (i, moment) in list.iter().enumerate() {
                let next = list.get(i + 1).map_or(u32::MAX, |next| next.frame);
                let current = (moment.frame..next).contains(&now);
                let (rect, response) = ui.allocate_exact_size(size(ui.available_width() - 10.0, 46.0), Sense::click());
                let time = clock(game.frame(moment.frame).clock.into());
                let about = if moment.detail.is_empty() { time } else { format!("{time}, {}", moment.detail) };
                response.widget_info(|| {
                    WidgetInfo::selected(Role::Button, true, current, format!("{} {about}", moment.text))
                });
                if !ui.is_rect_visible(rect) {
                    continue;
                }
                let bright = current || response.hovered();
                let color = if bright { Color32::WHITE } else { QUIET };
                ui.painter().circle_filled(
                    rect.left_center() + size(5.0, -9.0),
                    4.5,
                    team_color(settings.look(), moment.team),
                );
                let name = clipped(ui, &moment.text, strong(16.5), color, rect.width() - 18.0);
                let about = clipped(ui, about, text(14.5), DIM, rect.width() - 18.0);
                ui.painter().galley(rect.min + size(18.0, 3.0), name, color);
                ui.painter().galley(rect.min + size(18.0, 24.0), about, DIM);
                if response.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                    go = Some(moment.frame);
                }
            }
        });
        if let Some(frame) = go {
            film.show(frame);
            self.camera = Camera::default();
        }
    }

    // --- Jugadores ----------------------------------------------------------------------------

    fn players(&mut self, ui: &mut Ui, settings: &mut Settings) -> bool {
        let Some(stats) = self.opened.as_ref().and_then(|opened| opened.stats.as_ref()) else { return false };
        let area = ui.max_rect();
        let columns = columns(area.width() - 24.0);
        let mut chosen = self.player;
        let mut save = false;
        let heading = Rect::from_min_size(area.min, size(area.width() - 24.0, 28.0));
        for (column, right) in &columns {
            let place = Rect::from_min_max(
                pos2(heading.left() + right - column.width, heading.top()),
                pos2(heading.left() + right, heading.bottom()),
            );
            ui.painter().text(place.right_center(), Align2::RIGHT_CENTER, t(column.name), text(14.5), DIM);
            ui.interact(place, ui.scope_id().with(column.name), Sense::hover()).on_hover_text(t(column.help));
        }
        let below = Rect::from_min_max(pos2(area.left(), heading.bottom()), pos2(area.right(), area.bottom() - 58.0));
        ui.scope_builder(UiBuilder::new().max_rect(below), |ui| {
            ScrollArea::vertical().id_salt("jugadores").auto_shrink(false).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                for team in [Team::Red, Team::Blue] {
                    let mut rows: Vec<_> =
                        stats.players.iter().enumerate().filter(|(_, p)| p.team == team && played(p)).collect();
                    rows.sort_by(|a, b| b.1.minutes.total_cmp(&a.1.minutes));
                    for (i, player) in rows {
                        let (rect, response) = ui.allocate_exact_size(size(heading.width(), 38.0), Sense::click());
                        let on = chosen == Some(i);
                        response.widget_info(|| {
                            let cells = columns
                                .iter()
                                .map(|(c, _)| format!("{} {}", t(c.name), (c.value)(player, self.runs[i])));
                            let text = format!(
                                "{} ({}): {}",
                                player.name,
                                team_name(team),
                                cells.collect::<Vec<_>>().join(", ")
                            );
                            WidgetInfo::selected(Role::ListBoxOption, true, on, text)
                        });
                        if on {
                            ui.painter().rect_filled(
                                rect.expand2(size(10.0, 0.0)),
                                14.0,
                                Color32::from_white_alpha(26),
                            );
                        }
                        let color = if on || response.hovered() { Color32::WHITE } else { QUIET };
                        let middle = rect.center().y;
                        ui.painter().circle_filled(
                            pos2(rect.left() + 6.0, middle),
                            5.5,
                            team_color(settings.look(), team),
                        );
                        let room = columns.first().map_or(rect.width(), |(c, right)| right - c.width) - 26.0;
                        let mut name = readable(&player.name);
                        if settings.is_me(&player.name) {
                            name = tr!("{} (tú)", name);
                        }
                        let name = clipped(ui, name, strong(16.5), color, room);
                        ui.painter().galley(pos2(rect.left() + 20.0, middle - name.size().y / 2.0), name, color);
                        for (column, right) in &columns {
                            let value = (column.value)(player, self.runs[i]);
                            ui.painter().text(
                                pos2(rect.left() + right, middle),
                                Align2::RIGHT_CENTER,
                                value,
                                text(16.5),
                                color,
                            );
                        }
                        if response.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                            chosen = Some(i);
                        }
                    }
                    ui.add_space(12.0);
                }
            });
        });
        let foot = area.with_min_y(area.bottom() - 48.0);
        let mut tab = None;
        ui.scope_builder(UiBuilder::new().max_rect(foot), |ui| {
            ui.horizontal(|ui| {
                let Some(player) = chosen.map(|i| &stats.players[i]) else {
                    ui.weak(t("Elige un jugador para ver su mapa de calor y sus consejos."));
                    return;
                };
                if ui.button(t("Mapa de calor")).clicked() {
                    tab = Some(2);
                }
                if ui.button(t("Consejos")).clicked() {
                    tab = Some(3);
                }
                save = claim(ui, player, settings);
            });
        });
        self.player = chosen;
        self.tab = tab.unwrap_or(self.tab);
        save
    }

    /// De quién se habla, para cambiarlo sin volver a la tabla.
    fn picker(&mut self, ui: &mut Ui, settings: &mut Settings) -> bool {
        let Some(stats) = self.opened.as_ref().and_then(|opened| opened.stats.as_ref()) else { return false };
        let name = |player: &PlayerStats| format!("{} ({})", readable(&player.name), team_name(player.team));
        ui.horizontal(|ui| {
            let shown = self.player.map_or(t("Elige un jugador").into(), |i| name(&stats.players[i]));
            let width = (ui.available_width() - 120.0).clamp(140.0, 300.0);
            let style = ui.style().clone();
            ComboBox::from_id_salt("quien").width(width).truncate().selected_text(shown).show_ui(ui, |ui| {
                ui.set_style(style);
                for (i, player) in stats.players.iter().enumerate().filter(|(_, p)| played(p)) {
                    if ui.selectable_label(self.player == Some(i), name(player)).clicked() {
                        self.player = Some(i);
                    }
                }
            });
            self.player.is_some_and(|i| claim(ui, &stats.players[i], settings))
        })
        .inner
    }

    // --- Mapa de calor y consejos -------------------------------------------------------------

    fn heatmap(&mut self, ui: &mut Ui, settings: &mut Settings) -> bool {
        let save = self.picker(ui, settings);
        let Some(opened) = &self.opened else { return save };
        let (Some(at), Some(stats)) = (self.player, &opened.stats) else { return save };
        let player = &stats.players[at];
        if self.heat.as_ref().is_none_or(|(of, ..)| *of != at) {
            let map = heatmap(&opened.game, player);
            let texture = charts::heat_texture(ui, &map);
            self.heat = Some((at, map, texture));
        }
        let Some((_, map, texture)) = &self.heat else { return save };
        ui.add_space(6.0);
        let area = ui.available_rect_before_wrap();
        let field = charts::pitch(area.with_max_y(area.bottom() - 74.0), map);
        let field = field.translate(area.left_top() - field.left_top());
        let stadium = &opened.game.stadium;
        charts::heat(ui.painter(), field, map, texture, stadium);
        let parts = charts::thirds(map, stadium, player.team);
        let response = ui.interact(field, ui.scope_id().with("calor"), Sense::hover());
        let said = parts.map(|[own, middle, rival]| {
            tr!(
                "{} del tiempo cerca de su portería, {} en el medio y {} cerca de la rival.",
                percent(own),
                percent(middle),
                percent(rival)
            )
        });
        response.widget_info(|| WidgetInfo::labeled(Role::Image, true, said.clone().unwrap_or_default()));
        let under = Rect::from_min_max(pos2(area.left(), field.bottom() + 12.0), area.max);
        ui.scope_builder(UiBuilder::new().max_rect(under), |ui| {
            ui.spacing_mut().item_spacing.y = 3.0;
            if let Some(said) = said {
                ui.label(said);
            }
            ui.weak(t("Solo cuenta con el balón en juego. Más claro es más tiempo."));
        });
        save
    }

    fn tips(&mut self, ui: &mut Ui, settings: &mut Settings) -> bool {
        let save = self.picker(ui, settings);
        let Some(opened) = &mut self.opened else { return save };
        let (Some(at), Some(stats)) = (self.player, &opened.stats) else { return save };
        if self.checks.as_ref().is_none_or(|(of, _)| *of != at) {
            self.checks = Some((at, checks(&opened.game, stats, at)));
        }
        let Some((_, checks)) = &self.checks else { return save };
        let given = tips(checks);
        let game = &opened.game;
        let mut go = None;
        let mut moments = |ui: &mut Ui, check: &Check| {
            if check.moments.is_empty() {
                return;
            }
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = size(14.0, 0.0);
                for &frame in &check.moments {
                    if word(ui, &clock(game.frame(frame).clock.into()), true, strong(15.5)).clicked() {
                        go = Some(frame);
                    }
                }
            });
        };
        ui.add_space(8.0);
        ScrollArea::vertical().id_salt("consejos-partida").auto_shrink(false).show(ui, |ui| {
            ui.set_max_width((ui.available_width() - 14.0).min(760.0));
            ui.spacing_mut().item_spacing.y = 4.0;
            if given.is_empty() {
                ui.label(t("No hay consejos en esta partida: ningún error se repitió lo suficiente."));
            }
            for tip in &given {
                ui.label(RichText::new(tip.title()).font(strong(20.0)).color(Color32::WHITE));
                ui.label(tip.rule.advice());
                moments(ui, tip);
                ui.add_space(14.0);
            }
            ui.add_space(6.0);
            ui.label(RichText::new(t("Todo lo que se revisó")).font(strong(17.0)).color(Color32::WHITE));
            for check in checks {
                let count = match check.chances {
                    0 => t("ninguna ocasión").into(),
                    chances => tr!("{} de {}", check.cases(), chances),
                };
                ui.weak(format!("{}: {count}", check.rule.name()));
                if !given.iter().any(|tip| tip.rule == check.rule) {
                    moments(ui, check);
                }
            }
            if checks.is_empty() {
                ui.weak(t("Este mapa no tiene porterías reconocibles."));
            }
        });
        if let Some(frame) = go {
            opened.film.show(frame);
            self.camera = Camera::default();
            self.tab = 0;
        }
        save
    }
}

const NO_STATS: &str = "Este mapa no permite calcular estadísticas: no juega con un único balón.";

/// El botón para decir que un jugador es el usuario. Devuelve si lo ha dicho.
fn claim(ui: &mut Ui, player: &PlayerStats, settings: &mut Settings) -> bool {
    let help = t("Te buscaré con este nick en todos tus replays");
    let said = !settings.is_me(&player.name) && ui.add(Button::new(t("Soy yo"))).on_hover_text(help).clicked();
    if said {
        settings.add_nick(&player.name);
    }
    said
}

struct Moment {
    frame: u32,
    team: Team,
    text: String,
    detail: String,
}

/// Las jugadas que tocan, en orden.
fn moments(
    goals: &[Goal],
    stats: Option<&Stats>,
    plays: Plays,
    player: Option<usize>,
    is_me: impl Fn(&str) -> bool,
) -> Vec<Moment> {
    let name = |at: usize| stats.map_or("", |stats| stats.players[at].name.as_str());
    let of = |at: usize, what: &str| match name(at) {
        nick if is_me(nick) => tr!("{} tuyo", what),
        nick => tr!("{0} de {1}", what, readable(nick)),
    };
    let by = |at: usize, own: &str, other: &str| match name(at) {
        nick if is_me(nick) => own.to_owned(),
        nick => format!("{other} {}", readable(nick)),
    };
    let events = || stats.into_iter().flat_map(|stats| &stats.events);
    let goal = |goal: &Goal| {
        let score = format!("{}-{}", goal.red, goal.blue);
        let event = events().find(|e| matches!(e.kind, Kind::Goal { .. }) && e.frame == goal.frame);
        let Some(Event { kind: Kind::Goal { own, assist, .. }, player, .. }) = event else {
            return (
                Moment {
                    frame: goal.frame,
                    team: goal.team,
                    text: tr!("Gol del {}", team_name(goal.team)),
                    detail: score,
                },
                vec![],
            );
        };
        let text = if *own { of(*player, t("Gol en propia")) } else { of(*player, t("Gol")) };
        let detail = match assist {
            Some(assist) => format!("{score}, {}", by(*assist, t("asistencia tuya"), t("asistencia de"))),
            None => score,
        };
        let involved = [Some(*player), *assist].into_iter().flatten().collect();
        (Moment { frame: goal.frame, team: goal.team, text, detail }, involved)
    };
    let other = |event: &Event| {
        let (text, detail) = match event.kind {
            Kind::Shot { on_target } => {
                (of(event.player, t("Tiro")), if on_target { t("a puerta") } else { t("fuera") })
            }
            Kind::Save => (by(event.player, t("Paraste tú"), t("Paró")), ""),
            Kind::Loss { .. } => (by(event.player, t("La perdiste"), t("La perdió")), ""),
            // Son demasiados para una lista.
            Kind::Pass | Kind::Goal { .. } => return None,
        };
        let moment = Moment { frame: event.frame, team: event.team, text, detail: detail.into() };
        Some((moment, vec![event.player]))
    };
    let mut all: Vec<_> = goals.iter().map(goal).collect();
    if plays != Plays::Goals {
        all.extend(events().filter_map(other));
    }
    if plays == Plays::Own {
        all.retain(|(_, involved)| player.is_some_and(|player| involved.contains(&player)));
    }
    all.sort_by_key(|(moment, _)| moment.frame);
    all.into_iter().map(|(moment, _)| moment).collect()
}

struct Column {
    name: &'static str,
    width: f32,
    help: &'static str,
    value: fn(&PlayerStats, Option<f64>) -> String,
}

fn or_dash(value: Option<String>) -> String {
    value.unwrap_or_else(|| "-".into())
}

/// Primero las que más importan: si no caben todas, sobran las últimas.
const COLUMNS: [Column; 10] = [
    Column { name: "Min", width: 44.0, help: "Minutos jugados", value: |p, _| format!("{:.0}", p.minutes) },
    Column { name: "Goles", width: 56.0, help: "Goles marcados", value: |p, _| p.goals.to_string() },
    Column { name: "Asist.", width: 56.0, help: "Asistencias", value: |p, _| p.assists.to_string() },
    Column {
        name: "Tiros",
        width: 66.0,
        help: "Tiros, y cuántos a puerta",
        value: |p, _| or_dash(p.shooting.as_ref().map(|s| format!("{} ({})", s.shots, s.on_target))),
    },
    Column { name: "Pases", width: 58.0, help: "Pases que recibió un compañero", value: |p, _| p.passes.to_string() },
    Column {
        name: "Llegan",
        width: 68.0,
        help: "Pases buenos entre pases buenos y pérdidas",
        value: |p, _| or_dash(accuracy(p.passes.into(), p.losses.into()).map(percent)),
    },
    Column { name: "Pérd.", width: 56.0, help: "Balones perdidos", value: |p, _| p.losses.to_string() },
    Column {
        name: "Ataj.",
        width: 52.0,
        help: "Tiros a puerta parados",
        value: |p, _| or_dash(p.shooting.as_ref().map(|s| s.saves.to_string())),
    },
    Column { name: "Toques", width: 66.0, help: "Veces que tocó el balón", value: |p, _| p.touches.to_string() },
    Column {
        name: "Recorrido",
        width: 88.0,
        help: "Lo que corrió con el balón en juego, en largos de cancha",
        value: |_, run| or_dash(run.map(|run| format!("{run:.0}"))),
    },
];

/// Las columnas que caben y dónde acaba cada una, contando desde la izquierda.
fn columns(width: f32) -> Vec<(&'static Column, f32)> {
    const NAME: f32 = 150.0;
    let mut used = NAME;
    let fits: Vec<_> = COLUMNS
        .iter()
        .take_while(|column| {
            used += column.width;
            used <= width
        })
        .collect();
    let mut right = width;
    let mut placed: Vec<_> = fits
        .into_iter()
        .rev()
        .map(|column| {
            let end = right;
            right -= column.width;
            (column, end)
        })
        .collect();
    placed.reverse();
    placed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn las_columnas_que_no_caben_no_salen() {
        assert_eq!(columns(2000.0).len(), COLUMNS.len());
        for width in [100.0, 200.0, 380.0, 600.0, 900.0] {
            let shown = columns(width);
            assert!(shown.iter().all(|(column, right)| right - column.width >= 150.0 && *right <= width), "{width}");
        }
        assert!(columns(100.0).is_empty() && columns(380.0).len() >= 3);
    }

    #[test]
    fn con_dos_candidatos_en_un_equipo_no_se_elige_a_nadie() {
        let player = |name: &str, team, minutes| PlayerStats {
            ids: vec![1],
            name: name.into(),
            team,
            minutes,
            goals: 0,
            own_goals: 0,
            assists: 0,
            touches: 0,
            passes: 0,
            losses: 0,
            shooting: None,
        };
        let mut settings = Settings::default();
        settings.add_nick("ana");
        settings.add_nick("ana 2");
        let (red, blue) = (player("Ana", Team::Red, 2.0), player("ana 2", Team::Blue, 5.0));
        assert_eq!(find_me(&[red.clone(), player("beto", Team::Red, 9.0), blue], &settings), Some(2));
        assert_eq!(find_me(&[red.clone(), player("ana 2", Team::Red, 5.0)], &settings), None);
        assert_eq!(find_me(&[player("ana", Team::Red, 0.0)], &settings), None);
        assert_eq!(find_me(&[red], &Settings::default()), None);
    }
}
