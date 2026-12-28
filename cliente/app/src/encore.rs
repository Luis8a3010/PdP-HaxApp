//! La repetición de un gol, y los clips que se guardan solos.

use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver, TryRecvError},
    thread,
    time::Instant,
};

use egui::{Align2, Color32, Painter, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2 as size};
use idiomas::{t, tr};
use nucleo::{
    room::{Observer, Room, phase},
    stadium::{Team, vec2},
};
use red::{reel::Clip, scorer::Author};

use crate::{
    arena::{Extra, View},
    camera::Camera,
    chat::readable,
    clean::{self, strong},
    dates,
    field::{
        Shot,
        depth::{Effects, Style},
        team_color,
    },
    film::Film,
    look::Look,
    recordings, system,
};

/// Dónde se ve la repetición de un gol.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    No,
    /// En pequeño, sin tapar la partida.
    Corner,
    /// En toda la cancha, y solo mientras se celebra.
    Whole,
}

pub const PLACES: [(Place, &str, &str); 3] = [
    (Place::No, "no", "No"),
    (Place::Corner, "esquina", "En una esquina"),
    (Place::Whole, "entera", "En toda la pantalla"),
];

/// Qué goles se guardan como clip.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Keep {
    No,
    /// Los que marca o da el jugador.
    Own,
    All,
}

pub const KEEPS: [(Keep, &str, &str); 3] =
    [(Keep::No, "no", "No"), (Keep::Own, "mios", "Los míos"), (Keep::All, "todos", "Todos")];

/// Clips que se conservan. Los que se cambien de nombre no cuentan.
const MOST: usize = 200;
/// Lo que se ve antes del gol y el trozo final a cámara lenta, en segundos.
const BEFORE: f64 = 4.2;
const SLOW: f64 = 1.1;
const SLOWNESS: f64 = 0.5;
/// Unidades del mapa que caben a lo alto de la repetición.
const HEIGHT: f32 = 430.0;

pub fn folder(recordings: &Path) -> PathBuf {
    recordings.join("Clips")
}

/// Si el gol es del jugador: suyo o con su pase.
pub fn is_own(author: Option<&Author>, me: i32, is_me: impl Fn(&str) -> bool) -> bool {
    author.is_some_and(|author| author.id == me || author.assist.as_deref().is_some_and(is_me))
}

/// Guarda un clip en otro hilo, y quita los más viejos si hay demasiados.
pub fn save(clip: Clip, folder: PathBuf, room: &str) -> thread::JoinHandle<io::Result<String>> {
    let who = clip.author.as_ref().map_or_else(|| t("Gol").to_owned(), |author| recordings::safe_name(&author.name));
    let name = format!("{} {} - {}", system::timestamp(), who, recordings::safe_name(room));
    thread::spawn(move || {
        let name = recordings::write(&folder, name.trim().trim_end_matches(" -"), "hbr2", &clip.recording.into_file())?;
        prune(&folder)?;
        Ok(name)
    })
}

fn prune(folder: &Path) -> io::Result<()> {
    let own = |path: &PathBuf| {
        let name = path.file_stem().and_then(|name| name.to_str()).unwrap_or_default();
        path.extension().is_some_and(|e| e == "hbr2")
            && name.starts_with(|c: char| c.is_ascii_digit())
            && dates::from_name(name).is_some()
    };
    let mut files: Vec<_> = fs::read_dir(folder)?.filter_map(|file| Some(file.ok()?.path())).filter(own).collect();
    // El nombre empieza por la fecha.
    files.sort();
    files.iter().rev().skip(MOST).try_for_each(fs::remove_file)
}

/// La repetición que se está viendo, o preparando.
pub struct Encore {
    arriving: Option<Receiver<Option<Film>>>,
    film: Option<Film>,
    /// Fotograma del gol.
    goal: u32,
    whole: bool,
    team: Team,
    author: Option<Author>,
    effects: Effects,
    camera: Camera,
    shown: Option<Instant>,
}

impl Observer for Effects {
    fn ball_kicked(&mut self, player: i32) {
        self.kick(player);
    }
    fn faked(&mut self, player: i32) {
        self.fake(player);
    }
    fn goal(&mut self, scorer: Team) {
        Effects::goal(self, scorer);
    }
}

impl Encore {
    /// Prepara la repetición en otro hilo, para que la partida no se pare.
    pub fn new(clip: Clip, place: Place, context: &egui::Context) -> Self {
        let (sender, receiver) = mpsc::channel();
        let Clip { recording, team, author, .. } = clip;
        let context = context.clone();
        thread::spawn(move || {
            let _ = sender.send(Film::whole(&recording.into_file()).ok());
            context.request_repaint();
        });
        Self {
            arriving: Some(receiver),
            film: None,
            goal: 0,
            whole: place == Place::Whole,
            team,
            author,
            effects: Effects::default(),
            camera: Camera::default(),
            shown: None,
        }
    }

    fn receive(&mut self) -> bool {
        let Some(arriving) = &self.arriving else { return true };
        match arriving.try_recv() {
            Err(TryRecvError::Empty) => return true,
            Err(TryRecvError::Disconnected) | Ok(None) => return false,
            Ok(Some(mut film)) => {
                self.goal = film.last_goal().unwrap_or(film.end);
                // En toda la pantalla solo hay lo que dura la celebración: se va al grano.
                let before = if self.whole { 1.3 } else { BEFORE };
                film.seek(self.goal.saturating_sub((before * 60.0) as u32));
                film.playing = true;
                self.film = Some(film);
            }
        }
        self.arriving = None;
        true
    }

    /// Avanza lo que toque. Devuelve si aún hay algo que ver.
    pub fn follow(&mut self, live: &Room, seconds: f64) -> bool {
        if !self.receive() {
            return false;
        }
        let celebrating = live.game.as_ref().is_some_and(|game| game.phase >= phase::AFTER_GOAL);
        if self.whole && !celebrating {
            return false;
        }
        let Some(film) = &mut self.film else { return true };
        let left = (f64::from(self.goal) - f64::from(film.frame())) / 60.0;
        let slow = !self.whole && (0.0..SLOW).contains(&left);
        film.advance(seconds * if slow { SLOWNESS } else { 1.0 }, &mut self.effects);
        film.playing
    }

    /// Ocupa la cancha entera, y ya hay algo que enseñar.
    pub fn covers(&self) -> bool {
        self.whole && self.film.is_some()
    }

    /// La jugada, con la cámara de siempre.
    pub fn draw_whole(&mut self, painter: &Painter, clear: Rect, scale: f32, me: i32, seconds: f64, style: &Style) {
        let Some(film) = &self.film else { return };
        let room = film.room();
        let view = vec2(f64::from(clear.width() / scale), f64::from(clear.height() / scale));
        let shot = Shot { camera: self.camera.follow(&room, me, view, seconds), scale, clear };
        // Con muñecos, la jugada se ve de cerca y desde la banda, como en la tele.
        let near = style.extra.filter(|extra| extra.people);
        let near = near.map(|extra| Extra { view: View::Side, map: false, ..extra.clone() });
        self.effects.show(painter, &room, me, &shot, &Style { extra: near.as_ref().or(style.extra), ..*style });
        let since = self.shown.get_or_insert_with(Instant::now).elapsed().as_secs_f32();
        self.label(painter, clear.left_top() + size(24.0, 22.0), style.look, (since / 0.2).min(1.0));
    }

    /// La jugada en pequeño. `keep` son los puntos de la pantalla que no debe tapar.
    /// Devuelve si hay que quitarla: se ha pulsado, o estorba.
    pub fn draw_corner(
        &mut self,
        ui: &mut Ui,
        clear: Rect,
        me: i32,
        seconds: f64,
        style: &Style,
        keep: &[Pos2],
    ) -> bool {
        let Some(film) = &self.film else { return false };
        let width = (clear.width() * 0.27).clamp(240.0, 460.0);
        let whole = size(width, width * 9.0 / 16.0);
        if clear.height() < whole.y + 60.0 || clear.width() < whole.x * 2.0 {
            return false;
        }
        let since = self.shown.get_or_insert_with(Instant::now).elapsed().as_secs_f32();
        // Entra desde el borde en vez de aparecer de golpe.
        let enter = 1.0 - (1.0 - (since / 0.28).min(1.0)).powi(3);
        let corner = pos2(clear.right() - 14.0 - whole.x * enter, clear.top() + 14.0);
        let area = Rect::from_min_size(corner, whole);
        if keep.iter().any(|&point| area.expand(24.0).contains(point)) {
            return true;
        }
        let room = film.room();
        let scale = area.height() / HEIGHT;
        let view = vec2(f64::from(area.width() / scale), f64::from(HEIGHT));
        // Sigue a la pelota: de lejos no se busca a uno mismo.
        let shot = Shot { camera: self.camera.follow(&room, -1, view, seconds), scale, clear: area };
        let painter = ui.painter().with_clip_rect(area.intersect(ui.clip_rect()));
        let look = Look { arrows: false, typing: false, ..style.look.clone() };
        self.effects.show(&painter, &room, me, &shot, &Style { look: &look, extra: None, whole: None, ..*style });
        self.label(&painter, area.left_top() + size(12.0, 11.0), style.look, 1.0);
        let around = ui.painter();
        around.rect_stroke(area, 0.0, Stroke::new(3.0, Color32::from_rgb(10, 14, 13)), StrokeKind::Outside);
        around.hline(area.x_range(), area.bottom() + 1.0, Stroke::new(3.0, team_color(style.look, self.team)));
        let response = ui.interact(area, ui.scope_id().with("repeticion"), Sense::click());
        response.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(t("Quitar la repetición")).clicked()
    }

    fn label(&self, painter: &Painter, at: Pos2, look: &Look, share: f32) {
        let who = self.author.as_ref().map(|author| readable(&author.name));
        let text = who.map_or_else(|| t("Repetición").to_owned(), |who| tr!("Repetición: gol de {}", who));
        let galley = clean::shorten(painter, text, strong(14.0), Color32::WHITE, 300.0);
        let pill = Rect::from_min_size(at, galley.size() + size(30.0, 10.0));
        painter.rect_filled(pill, pill.height() / 2.0, Color32::from_black_alpha((190.0 * share) as u8));
        painter.circle_filled(pos2(pill.left() + 13.0, pill.center().y), 4.0, team_color(look, self.team));
        let corner = Align2::LEFT_CENTER.anchor_size(pos2(pill.left() + 22.0, pill.center().y), galley.size()).min;
        painter.galley(corner, galley, Color32::WHITE);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn solo_son_mios_los_que_marco_o_doy() {
        let author = |id, assist: Option<&str>| Author { id, name: "x".into(), assist: assist.map(Into::into) };
        let mine = |author: Option<Author>| is_own(author.as_ref(), 3, |name| name == "Luih");
        assert!(mine(Some(author(3, None))) && mine(Some(author(4, Some("Luih")))));
        assert!(!mine(Some(author(4, Some("otro")))) && !mine(None));
    }

    #[test]
    fn se_quitan_los_clips_viejos_y_nunca_los_que_tienen_otro_nombre() {
        let folder = std::env::temp_dir().join(format!("haxball-clips-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        for i in 0..MOST + 3 {
            let name = format!("2020-01-01 {:02}h{:02}m00 Luih - Sala.hbr2", i / 60, i % 60);
            fs::write(folder.join(name), b"x").unwrap();
        }
        for name in ["golazo.hbr2", "2020-01-01 nota.txt"] {
            fs::write(folder.join(name), b"x").unwrap();
        }
        prune(&folder).unwrap();
        let left = fs::read_dir(&folder).unwrap().count();
        let (old, kept) =
            (folder.join("2020-01-01 00h02m00 Luih - Sala.hbr2").exists(), folder.join("golazo.hbr2").exists());
        fs::remove_dir_all(&folder).unwrap();
        assert_eq!((left, old, kept), (MOST + 2, false, true));
    }
}
