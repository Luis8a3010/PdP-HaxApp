//! La pantalla Música, y lo que se ve de ella en la partida.

use idiomas::{t, tr};
use std::{
    path::PathBuf,
    sync::{
        atomic::Ordering,
        mpsc::{self, Receiver, TryRecvError},
    },
    thread,
    time::Duration,
};

use egui::{
    Color32, CursorIcon, Id, Painter, Pos2, Rect, RichText, Role, ScrollArea, Sense, Shape, Stroke, Ui, UiBuilder,
    WidgetInfo, pos2, vec2 as size,
};
use winit::keyboard::KeyCode;

use super::{Music, Now, Press, SHOWS, Show, Song, Taste, Track};
use crate::{
    Shared,
    clean::{self, BAD, DIM, Plan, QUIET, RED, choice, percent, row, strong, text, toggle, word},
    keys, lock,
    settings::Settings,
};

pub const TABS: [&str; 4] = ["Suena ahora", "Tu carpeta", "En la partida", "Teclas"];
const PRESSES: [(Press, &str); 3] =
    [(Press::Pause, "Pausar o seguir"), (Press::Next, "Siguiente"), (Press::Previous, "Anterior")];
const FULL: Rect = Rect { min: Pos2::ZERO, max: Pos2 { x: 1.0, y: 1.0 } };

#[derive(Default)]
pub struct View {
    pub tab: usize,
    /// La acción que espera una tecla.
    wanted: Option<Press>,
    refused: bool,
    picking: Option<Receiver<Option<PathBuf>>>,
    /// La carpeta ya se ha leído desde que se entró.
    read: bool,
}

fn clock(seconds: f64) -> String {
    let seconds = seconds as u64;
    if seconds < 3600 {
        format!("{}:{:02}", seconds / 60, seconds % 60)
    } else {
        format!("{}:{:02}:{:02}", seconds / 3600, seconds / 60 % 60, seconds % 60)
    }
}

/// Quién la canta y dónde suena.
pub fn credits(song: &Song) -> String {
    match (song.artist.as_str(), song.from) {
        ("", Some(from)) => tr!("En {}", from),
        (artist, Some(from)) => tr!("{}, en {}", artist, from),
        (artist, None) => artist.to_owned(),
    }
}

/// La portada, o un disco si no hay.
pub fn draw_cover(painter: &Painter, center: Pos2, radius: f32, song: Option<&Song>, share: f32) {
    let white = |alpha: f32| Color32::WHITE.gamma_multiply(alpha * share);
    if let Some(cover) = song.and_then(|song| song.cover.as_ref()) {
        painter.image(cover.id(), Rect::from_center_size(center, size(2.0, 2.0) * radius), FULL, white(1.0));
        return;
    }
    painter.circle_filled(center, radius, Color32::from_rgb(18, 22, 23).gamma_multiply(share));
    for ring in [0.92, 0.74, 0.56] {
        painter.circle_stroke(center, radius * ring, Stroke::new((radius * 0.012).max(0.7), white(0.16)));
    }
    painter.circle_filled(center, radius * 0.34, RED.gamma_multiply(share));
    painter.circle_filled(center, radius * 0.06, Color32::from_rgb(18, 22, 23).gamma_multiply(share));
}

fn draw_progress(painter: &Painter, bar: Rect, song: &Song, share: f32) {
    let radius = bar.height() / 2.0;
    painter.rect_filled(bar, radius, Color32::WHITE.gamma_multiply(0.22 * share));
    if let Some(length) = song.length {
        let done = (song.position() / length).clamp(0.0, 1.0) as f32;
        let width = (bar.width() * done).max(bar.height());
        painter.rect_filled(bar.with_max_x(bar.left() + width), radius, Color32::WHITE.gamma_multiply(share));
    }
}

/// El dibujo de cada botón, hecho de triángulos y barras.
fn icon(painter: &Painter, center: Pos2, unit: f32, press: Press, playing: bool, color: Color32) {
    let at = |x: f32, y: f32| center + size(x, y) * unit;
    let bar = |x: f32, wide: f32| {
        let rect = Rect::from_center_size(at(x, 0.0), size(wide, 2.0) * unit);
        painter.rect_filled(rect, unit * 0.12, color);
    };
    let arrow = |x: f32, way: f32| {
        let points = vec![at(x - 0.8 * way, -1.0), at(x + 0.8 * way, 0.0), at(x - 0.8 * way, 1.0)];
        painter.add(Shape::convex_polygon(points, color, Stroke::NONE));
    };
    match press {
        Press::Pause if playing => {
            bar(-0.45, 0.5);
            bar(0.45, 0.5);
        }
        Press::Pause => arrow(0.15, 1.1),
        Press::Next => {
            arrow(-0.2, 1.0);
            bar(0.85, 0.3);
        }
        Press::Previous => {
            arrow(0.2, -1.0);
            bar(-0.85, 0.3);
        }
    }
}

/// Anterior, pausa y siguiente. `unit` es el tamaño del dibujo.
fn transport(ui: &mut Ui, center: Pos2, unit: f32, song: &Song, music: &Music) {
    for (place, press, name, usable) in [
        (-1.0, Press::Previous, t("Anterior"), song.previous),
        (0.0, Press::Pause, if song.playing { t("Pausar") } else { t("Seguir") }, true),
        (1.0, Press::Next, t("Siguiente"), song.next),
    ] {
        let at = center + size(place * unit * 7.0, 0.0);
        let main = press == Press::Pause;
        let radius = unit * 2.6;
        let sense = if usable { Sense::click() } else { Sense::hover() };
        let id = ui.scope_id().with(("mando", place as i32));
        let response = ui.interact(Rect::from_center_size(at, size(2.0, 2.0) * radius), id, sense);
        response.widget_info(|| WidgetInfo::labeled(Role::Button, usable, name));
        let over = usable && response.hovered();
        if main {
            ui.painter().circle_filled(at, radius, if over { Color32::WHITE } else { Color32::from_white_alpha(235) });
        } else if over {
            ui.painter().circle_filled(at, radius, Color32::from_white_alpha(28));
        }
        if response.has_focus() {
            ui.painter().circle_stroke(at, radius + 3.0, Stroke::new(2.0, Color32::WHITE));
        }
        let color = match (main, usable) {
            (true, _) => Color32::from_rgb(16, 20, 20),
            (_, true) => Color32::WHITE,
            _ => DIM,
        };
        icon(ui.painter(), at, unit, press, song.playing, color);
        if !usable {
            continue;
        }
        if response.on_hover_cursor(CursorIcon::PointingHand).on_hover_text(name).clicked() {
            music.press(press);
        }
    }
}

/// Lo que se elige para la partida.
pub fn choices(ui: &mut Ui, taste: &mut Taste) {
    let shows = SHOWS.map(|(show, _, name)| (show, t(name)));
    let help = t("El título y el artista, al lado del chat. Con Esc salen siempre, con sus botones");
    choice(ui, &mut taste.show, &shows, t("Ver la canción"), help);
    let help = t("Solo el programa que suena. Después vuelve a como estaba");
    toggle(ui, &mut taste.duck, t("Bajar la música en los goles"), help);
}

fn scroll(ui: &mut Ui, name: &str, content: impl FnOnce(&mut Ui)) {
    ScrollArea::vertical().id_salt(name).auto_shrink(false).show(ui, |ui| {
        ui.set_max_width(ui.available_width() - 14.0);
        ui.spacing_mut().item_spacing.y = 8.0;
        content(ui);
    });
}

/// Las canciones de la carpeta. Pulsar una la pone.
fn list(ui: &mut Ui, now: &Now, music: &Music) {
    const HEIGHT: f32 = 46.0;
    ui.spacing_mut().item_spacing.y = 2.0;
    let area = ScrollArea::vertical().id_salt("canciones").auto_shrink(false);
    area.show_rows(ui, HEIGHT, now.tracks.len(), |ui, range| {
        for track in &now.tracks[range] {
            line(ui, track, now.current.as_ref() == Some(&track.path), HEIGHT, music);
        }
    });
}

fn line(ui: &mut Ui, track: &Track, current: bool, height: f32, music: &Music) {
    let sense = if track.broken { Sense::hover() } else { Sense::click() };
    let (rect, response) = ui.allocate_exact_size(size(ui.available_width() - 14.0, height), sense);
    response.widget_info(|| WidgetInfo::selected(Role::Button, !track.broken, current, &track.title));
    if response.hovered() && !track.broken || response.has_focus() {
        ui.painter().rect_filled(rect, height / 2.0, Color32::from_white_alpha(22));
    }
    let inside = rect.shrink2(size(16.0, 4.0));
    let color = if track.broken { DIM } else { Color32::WHITE };
    let time = track.length.map(clock).unwrap_or_default();
    let time = clean::clipped(ui, time, text(14.0), QUIET, 80.0);
    let mut left = inside.left();
    if current {
        ui.painter().circle_filled(pos2(left + 4.0, inside.center().y), 4.0, RED);
        left += 18.0;
    }
    let width = inside.right() - left - time.size().x - 12.0;
    let under = if track.broken { t("No se puede leer") } else { &track.artist };
    let title = clean::clipped(ui, &track.title, strong(15.5), color, width);
    let end = pos2(inside.right() - time.size().x, inside.center().y - time.size().y / 2.0);
    ui.painter().galley(end, time, QUIET);
    if under.is_empty() {
        ui.painter().galley(pos2(left, inside.center().y - title.size().y / 2.0), title, color);
    } else {
        ui.painter().galley(pos2(left, inside.top()), title, color);
        let under = clean::clipped(ui, under, text(13.5), QUIET, width);
        ui.painter().galley(pos2(left, inside.bottom() - under.size().y), under, QUIET);
    }
    if !track.broken && response.on_hover_cursor(CursorIcon::PointingHand).clicked() {
        music.play(&track.path);
    }
}

impl View {
    /// Devuelve si ha cambiado algo que conviene guardar ya.
    pub fn show(&mut self, ui: &mut Ui, plan: &Plan, settings: &mut Settings, shared: &Shared) -> bool {
        let music = &*shared.music;
        if !std::mem::replace(&mut self.read, true) && settings.music.folder.is_some() {
            music.read(settings.music.folder.as_deref());
        }
        let picked = self.receive();
        if let Some(folder) = &picked {
            settings.music.folder = Some(folder.clone());
            music.read(Some(folder));
        }
        let now = music.now();
        if now.song.as_ref().is_some_and(|song| song.playing) {
            // Para que avance el tiempo.
            ui.ctx().request_repaint_after(Duration::from_millis(500));
        }
        ui.scope_builder(UiBuilder::new().max_rect(plan.main), |ui| match self.tab {
            0 => self.playing(ui, &now, settings, music),
            1 => self.folder(ui, &now, settings, music),
            2 => scroll(ui, "partida", |ui| choices(ui, &mut settings.music)),
            _ => scroll(ui, "teclas", |ui| self.keys(ui, settings, shared)),
        });
        if let Some(side) = plan.side.filter(|_| self.tab == 0 && !now.tracks.is_empty()) {
            ui.scope_builder(UiBuilder::new().max_rect(side), |ui| {
                ui.label(RichText::new(t("Tu carpeta")).font(strong(17.0)));
                list(ui, &now, music);
            });
        }
        picked.is_some()
    }

    /// Al salir del apartado ya no se espera ninguna tecla.
    pub fn close(&mut self, shared: &Shared) {
        shared.capturing.store(false, Ordering::Relaxed);
        (self.wanted, self.refused, self.read) = (None, false, false);
    }

    pub fn choose(&mut self, tab: usize, shared: &Shared) {
        shared.capturing.store(false, Ordering::Relaxed);
        (self.tab, self.wanted, self.refused) = (tab, None, false);
    }

    fn playing(&mut self, ui: &mut Ui, now: &Now, settings: &mut Settings, music: &Music) {
        let Some(song) = &now.song else {
            clean::headline(ui, t("No suena nada"), 23.0);
            let help = t(
                "Pon música en Spotify, en el navegador o en otro programa y saldrá aquí. Algunos reproductores no avisan a Windows y no aparecen.",
            );
            ui.label(RichText::new(help).color(QUIET));
            ui.add_space(8.0);
            if let Some(track) = now.tracks.iter().find(|track| !track.broken) {
                if clean::primary(ui, t("Poner tu carpeta")).clicked() {
                    music.play(&track.path);
                }
            } else {
                self.choose_folder(ui, t("Elegir una carpeta"));
            }
            if let Some(problem) = now.problem {
                ui.colored_label(BAD, problem);
            }
            return;
        };
        scroll(ui, "suena", |ui| {
            let radius = (ui.available_width() * 0.19).clamp(48.0, 92.0);
            let (rect, _) = ui.allocate_exact_size(size(ui.available_width(), radius * 2.0 + 8.0), Sense::hover());
            draw_cover(ui.painter(), pos2(rect.left() + radius, rect.center().y), radius, Some(song), 1.0);
            let left = rect.left() + radius * 2.0 + 24.0;
            let width = rect.right() - left;
            let mut job = egui::text::LayoutJob::simple(
                song.title.to_uppercase(),
                clean::wide((radius * 0.27).clamp(17.0, 24.0)),
                Color32::WHITE,
                width,
            );
            job.wrap.max_rows = 3;
            let title = ui.painter().layout_job(job);
            let under = clean::clipped(ui, credits(song), text(17.0), QUIET, width);
            let top = rect.center().y - (title.size().y + 6.0 + under.size().y) / 2.0;
            let below = top + title.size().y + 6.0;
            ui.painter().galley(pos2(left, top), title, Color32::WHITE);
            ui.painter().galley(pos2(left, below), under, QUIET);

            let (rect, _) = ui.allocate_exact_size(size(ui.available_width(), 34.0), Sense::hover());
            if let Some(length) = song.length {
                let bar = Rect::from_min_size(rect.min + size(0.0, 6.0), size(rect.width(), 5.0));
                draw_progress(ui.painter(), bar, song, 1.0);
                let write = |at: Pos2, align, seconds| {
                    ui.painter().text(at, align, clock(seconds), text(13.5), QUIET);
                };
                write(pos2(rect.left(), bar.bottom() + 5.0), egui::Align2::LEFT_TOP, song.position());
                write(pos2(rect.right(), bar.bottom() + 5.0), egui::Align2::RIGHT_TOP, length);
            }
            let (rect, _) = ui.allocate_exact_size(size(ui.available_width(), 62.0), Sense::hover());
            transport(ui, rect.center(), 10.0, song, music);
            ui.add_space(4.0);
            if let Some(mut volume) = song.volume {
                let before = volume;
                let name = match song.from {
                    Some(from) => tr!("Volumen de {}", from),
                    None => t("Volumen").into(),
                };
                percent(ui, &mut volume, 0.0..=1.0, &name, "");
                if (volume - before).abs() > 0.001 {
                    music.volume(volume);
                    if song.own {
                        settings.music.volume = volume;
                    }
                }
            }
            if let Some(problem) = now.problem {
                ui.colored_label(BAD, problem);
            }
        });
    }

    fn folder(&mut self, ui: &mut Ui, now: &Now, settings: &mut Settings, music: &Music) {
        let Some(folder) = settings.music.folder.clone() else {
            clean::headline(ui, t("Tu propia música"), 23.0);
            let help = t("Elige una carpeta con canciones MP3, OGG, FLAC o WAV. También se buscan en las de dentro.");
            ui.label(RichText::new(help).color(QUIET));
            ui.add_space(8.0);
            return self.choose_folder(ui, t("Elegir una carpeta"));
        };
        let count = match now.tracks.len() {
            0 if now.reading => t("Buscando canciones…").to_owned(),
            0 => t("No hay canciones MP3, OGG, FLAC o WAV").to_owned(),
            1 => t("1 canción").to_owned(),
            count => tr!("{} canciones", count),
        };
        let name =
            folder.file_name().map_or_else(|| folder.display().to_string(), |n| n.to_string_lossy().into_owned());
        row(ui, &name, &count, 150.0, |ui| {
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 18.0;
                if word(ui, t("Cambiar"), false, strong(16.0)).clicked() {
                    self.pick(ui.ctx());
                }
                if word(ui, t("Quitar"), false, strong(16.0)).clicked() {
                    settings.music.folder = None;
                    music.read(None);
                }
            });
        });
        if let Some(problem) = now.problem {
            ui.colored_label(BAD, problem);
        }
        list(ui, now, music);
    }

    fn choose_folder(&mut self, ui: &mut Ui, label: &str) {
        let free = self.picking.is_none();
        if ui.add_enabled_ui(free, |ui| clean::primary(ui, label)).inner.clicked() {
            self.pick(ui.ctx());
        }
    }

    /// El cuadro de Windows va aparte, para que la ventana siga viva.
    fn pick(&mut self, context: &egui::Context) {
        if self.picking.is_some() {
            return;
        }
        let (sender, receiver) = mpsc::channel();
        let context = context.clone();
        thread::spawn(move || {
            let _ = sender.send(rfd::FileDialog::new().set_title(t("Elegir una carpeta de música")).pick_folder());
            context.request_repaint();
        });
        self.picking = Some(receiver);
    }

    fn receive(&mut self) -> Option<PathBuf> {
        let picked = match self.picking.as_ref()?.try_recv() {
            Err(TryRecvError::Empty) => return None,
            picked => picked.ok().flatten(),
        };
        self.picking = None;
        picked
    }

    fn keys(&mut self, ui: &mut Ui, settings: &mut Settings, shared: &Shared) {
        if let (Some(press), Some(key)) = (self.wanted, lock(&shared.captured).take()) {
            self.wanted = None;
            self.refused = key != KeyCode::Escape && !settings.controls.assign_press(key, press);
        }
        for (press, name) in PRESSES.map(|(press, name)| (press, t(name))) {
            let used = settings.controls.music.iter().find(|(_, p)| *p == press).map(|(key, _)| *key);
            row(ui, name, "", 230.0, |ui| {
                let waiting = self.wanted == Some(press);
                let label = match used {
                    _ if waiting => t("Pulsa una tecla…").to_owned(),
                    Some(key) => keys::label(key),
                    None => t("Sin tecla").into(),
                };
                if ui.button(label).on_hover_text(t("Cambiar")).clicked() {
                    (self.wanted, self.refused) = (Some(press), false);
                    lock(&shared.captured).take();
                    shared.capturing.store(true, Ordering::Relaxed);
                }
                if used.is_some() && !waiting && word(ui, t("Quitar"), false, strong(15.5)).clicked() {
                    settings.controls.music.retain(|(_, p)| *p != press);
                }
            });
        }
        if self.refused {
            ui.colored_label(BAD, t("Esa tecla está reservada: Enter, Esc, F9 y F11 tienen siempre el mismo uso"));
        }
        ui.weak(t("Las teclas F1 a F12 valen en todo el programa. Las demás, solo jugando y sin el chat abierto."));
        let mut controls = lock(&shared.controls);
        if controls.music != settings.controls.music {
            *controls = settings.controls.clone();
        }
    }
}

// --- En la partida ----------------------------------------------------------------------------

/// Segundos que se ve el aviso, y los que tarda en salir y en irse.
const SEEN: f64 = 5.0;
const FADE: f64 = 0.3;
const WIDTH: f32 = 224.0;

/// El hueco libre a la derecha del chat, si cabe algo en él.
pub fn corner(full: Rect, chat: Rect) -> Option<Rect> {
    let right = full.right() - 8.0;
    let left = (chat.right() + 8.0).max(right - 260.0);
    (right - left >= 170.0).then(|| Rect::from_min_max(pos2(left, chat.top()), pos2(right, full.bottom() - 8.0)))
}

/// El aviso de que ha cambiado la canción.
#[derive(Default)]
pub struct Toast {
    seen: Option<u64>,
    since: Option<f64>,
}

impl Toast {
    /// Cuánto se ve ahora, de 0 a 1.
    fn share(&mut self, changes: u64, time: f64) -> f32 {
        // La que ya sonaba al entrar no es una novedad.
        if self.seen.replace(changes).is_some_and(|seen| seen != changes) {
            self.since = Some(time);
        }
        let Some(since) = self.since.map(|since| time - since) else { return 0.0 };
        if since > SEEN {
            self.since = None;
        }
        (since / FADE).min((SEEN - since) / FADE).clamp(0.0, 1.0) as f32
    }

    pub fn show(&mut self, ui: &Ui, now: &Now, show: Show, full: Rect, chat: Rect) {
        let share = self.share(now.changes, ui.input(|i| i.time));
        let corner = corner(full, chat);
        let Some(song) = now.song.as_ref().filter(|_| show != Show::Never) else { return };
        if share > 0.0 {
            // Sin sitio al lado del chat, encima de él.
            let place = corner.unwrap_or_else(|| {
                let end = pos2(full.right() - 8.0, chat.top() - 8.0);
                Rect::from_min_max(end - size(WIDTH.min(full.width() - 16.0), 60.0), end)
            });
            draw(ui, place, song, 60.0, 0.88, share);
        } else if show == Show::Always
            && song.playing
            && let Some(corner) = corner
        {
            draw(ui, corner, song, 44.0, 0.6, 1.0);
        }
    }
}

/// La canción en una pastilla, abajo del hueco.
fn draw(ui: &Ui, place: Rect, song: &Song, height: f32, dark: f32, share: f32) {
    let rect = place.with_min_y(place.bottom() - height);
    ui.painter().rect_filled(rect, height / 2.0, Color32::from_rgb(20, 24, 26).gamma_multiply(dark * share));
    let radius = height / 2.0 - 7.0;
    draw_cover(ui.painter(), pos2(rect.left() + height / 2.0, rect.center().y), radius, Some(song), share);
    let words = Rect::from_min_max(pos2(rect.left() + height + 4.0, rect.top()), rect.max - size(18.0, 0.0));
    write(ui, words, song, height / 60.0, share);
}

/// El título y el artista, centrados a lo alto.
fn write(ui: &Ui, rect: Rect, song: &Song, scale: f32, share: f32) {
    let line =
        |text: &str, font, color: Color32| clean::clipped(ui, text, font, color.gamma_multiply(share), rect.width());
    let title = line(&song.title, strong((15.0 * scale).max(13.0)), Color32::WHITE);
    let artist = line(&song.artist, text((14.0 * scale).max(12.0)), Color32::from_rgb(0xc6, 0xcd, 0xca));
    let tall = if song.artist.is_empty() { title.size().y } else { title.size().y + artist.size().y };
    let top = pos2(rect.left(), rect.center().y - tall / 2.0);
    let below = top + size(0.0, title.size().y);
    ui.painter().galley(top, title, Color32::WHITE);
    if !song.artist.is_empty() {
        ui.painter().galley(below, artist, Color32::WHITE);
    }
}

/// Los mandos, con la sala abierta.
pub fn panel(ui: &mut Ui, place: Rect, song: &Song, music: &Music) {
    let rect = place.with_min_y(place.bottom() - 122.0);
    ui.painter().rect_filled(rect, 22.0, Color32::from_rgb(20, 24, 26).gamma_multiply(0.92));
    let inside = rect.shrink2(size(14.0, 10.0));
    draw_cover(ui.painter(), inside.min + size(20.0, 20.0), 20.0, Some(song), 1.0);
    let words = Rect::from_min_max(inside.min + size(50.0, 0.0), pos2(inside.right(), inside.top() + 40.0));
    write(ui, words, song, 1.0, 1.0);
    if song.length.is_some() {
        let bar = Rect::from_min_size(pos2(inside.left(), inside.top() + 50.0), size(inside.width(), 4.0));
        draw_progress(ui.painter(), bar, song, 1.0);
    }
    let id = Id::unique("mandos-de-musica");
    ui.scope_builder(UiBuilder::new().max_rect(rect).id_salt(id), |ui| {
        transport(ui, pos2(rect.center().x, inside.bottom() - 18.0), 6.5, song, music);
    });
}

/// Lo mismo en una línea, para cuando no hay hueco al lado del chat.
pub fn strip(ui: &mut Ui, song: &Song, music: &Music) {
    let (rect, _) = ui.allocate_exact_size(size(ui.available_width(), 34.0), Sense::hover());
    let center = pos2(rect.right() - 56.0, rect.center().y);
    let title = if song.artist.is_empty() { song.title.clone() } else { format!("{}, {}", song.title, song.artist) };
    let title = clean::clipped(ui, title, text(14.5), Color32::WHITE, center.x - 60.0 - rect.left() - 34.0);
    draw_cover(ui.painter(), pos2(rect.left() + 14.0, rect.center().y), 13.0, Some(song), 1.0);
    let at = pos2(rect.left() + 34.0, rect.center().y - title.size().y / 2.0);
    ui.painter().galley(at, title, Color32::WHITE);
    transport(ui, center, 5.5, song, music);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_aviso_sale_al_cambiar_y_se_va_solo() {
        let mut toast = Toast::default();
        assert_eq!(toast.share(3, 10.0), 0.0, "la que ya sonaba al entrar no se anuncia");
        assert_eq!(toast.share(4, 20.0), 0.0);
        assert_eq!(toast.share(4, 22.0), 1.0);
        // Otra a mitad lo alarga.
        toast.share(5, 23.0);
        assert_eq!(toast.share(5, 26.0), 1.0);
        assert_eq!((toast.share(5, 28.5), toast.share(5, 40.0)), (0.0, 0.0));
    }

    #[test]
    fn el_hueco_no_pisa_el_chat() {
        for (width, fits) in [(640.0, false), (1040.0, false), (1280.0, true), (1920.0, true)] {
            let full = Rect::from_min_size(Pos2::ZERO, size(width, 720.0));
            let wide = (width - 232.0f32).clamp(200.0, 800.0);
            let chat = Rect::from_min_size(pos2((width - wide) / 2.0, 560.0), size(wide, 160.0));
            let corner = corner(full, chat);
            assert_eq!(corner.is_some(), fits, "{width}");
            assert!(corner.is_none_or(|corner| !corner.intersects(chat) && full.contains_rect(corner)));
        }
    }

    #[test]
    fn el_tiempo_se_lee_bien() {
        assert_eq!([0.0, 65.9, 3725.0].map(clock), ["0:00", "1:05", "1:02:05"]);
    }
}
