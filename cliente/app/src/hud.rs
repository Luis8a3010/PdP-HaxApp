//! Lo que se pone encima de la cancha: marcador, rótulos y pausa.

use idiomas::t;
use std::time::Instant;

use egui::{Align2, Color32, CornerRadius, FontId, Painter, Pos2, Rect, pos2, vec2 as size};
use nucleo::{
    room::{Game, Room, phase},
    stadium::Team,
};
use red::scorer::Author;

use crate::{
    board::{self, Board, Facts, Style, Tick},
    chat::readable,
    clean::strong,
    field,
    look::{Look, Mode},
    skin::Wardrobe,
    theme,
};

/// Lo que ocupa la barra del marcador.
pub const BAR: f32 = 35.0;
/// Segundos que dura un rótulo.
const BANNER: f32 = 2.4;

/// Un rótulo en dos líneas.
pub struct Banner {
    lines: [&'static str; 2],
    color: Color32,
    since: Instant,
}

impl Banner {
    pub fn new(lines: [&'static str; 2], color: Color32) -> Self {
        Self { lines, color, since: Instant::now() }
    }

    /// Devuelve si sigue en pantalla.
    pub fn show(&self, painter: &Painter, clear: Rect) -> bool {
        let elapsed = self.since.elapsed().as_secs_f32();
        two_lines(painter, clear, self.lines, |line| {
            let (shift, alpha) = slide((elapsed - 0.12 * line as f32) / BANNER);
            // Una entra por cada lado.
            (if line == 0 { shift } else { -shift }, self.color.gamma_multiply(alpha), alpha)
        });
        elapsed < BANNER + 0.12
    }
}

/// Cuánto se aparta una línea y cuánto se ve, según la parte del tiempo que ha pasado.
fn slide(time: f32) -> (f32, f32) {
    let (enter, leave) = ((time / 0.18).clamp(0.0, 1.0), 1.0 - ((1.0 - time) / 0.2).clamp(0.0, 1.0));
    let shift = 180.0 * (leave * leave - (1.0 - enter) * (1.0 - enter));
    (shift, enter * (1.0 - leave))
}

fn two_lines(painter: &Painter, clear: Rect, lines: [&str; 2], style: impl Fn(usize) -> (f32, Color32, f32)) {
    let points = (clear.width() * 0.085).min(clear.height() * 0.2).clamp(18.0, 70.0);
    for (i, line) in lines.into_iter().enumerate() {
        let (shift, color, alpha) = style(i);
        let at = clear.center() + size(shift, points * (i as f32 - 0.5));
        let shadow = Color32::BLACK.gamma_multiply(alpha);
        painter.text(at + size(1.0, 1.0) * points * 0.08, Align2::CENTER_CENTER, line, theme::heavy(points), shadow);
        painter.text(at, Align2::CENTER_CENTER, line, theme::heavy(points), color);
    }
}

/// Lo que se nota un gol: un temblor corto de la cámara y una luz del color del equipo en los bordes.
pub struct Quake {
    color: Color32,
    since: Instant,
}

/// Segundos que dura.
const QUAKE: f32 = 1.2;

impl Quake {
    pub fn new(color: Color32) -> Self {
        Self { color, since: Instant::now() }
    }

    pub fn is_over(&self) -> bool {
        self.since.elapsed().as_secs_f32() > QUAKE
    }

    /// Cuánto se aparta la cámara, en puntos de la pantalla.
    pub fn shift(&self) -> egui::Vec2 {
        shake(self.since.elapsed().as_secs_f32())
    }

    pub fn light(&self, painter: &Painter) {
        let time = (self.since.elapsed().as_secs_f32() / QUAKE).min(1.0);
        // Suma luz en vez de tapar.
        let color = self.color.gamma_multiply(0.36 * (1.0 - time).powi(2)).additive();
        let whole = painter.clip_rect();
        let inside = whole.shrink(whole.size().min_elem() * 0.22);
        let mut mesh = egui::Mesh::default();
        let corners = |rect: Rect| [rect.left_top(), rect.right_top(), rect.right_bottom(), rect.left_bottom()];
        for (outer, inner) in corners(whole).into_iter().zip(corners(inside)) {
            mesh.colored_vertex(outer, color);
            mesh.colored_vertex(inner, Color32::TRANSPARENT);
        }
        for i in 0..4 {
            let (here, next) = (2 * i, 2 * ((i + 1) % 4));
            mesh.add_triangle(here, here + 1, next);
            mesh.add_triangle(next, here + 1, next + 1);
        }
        painter.add(mesh);
    }
}

fn shake(since: f32) -> egui::Vec2 {
    size((since * 61.0).sin(), (since * 47.0).cos()) * 6.0 * (-since * 7.0).exp()
}

/// `pause` es 120 parada, y baja hasta 0 al reanudar.
pub fn paused(painter: &Painter, clear: Rect, pause: i32) {
    two_lines(painter, clear, [t("Partida"), t("en pausa")], |_| (0.0, Color32::WHITE, 1.0));
    if pause < 120 {
        let left = 200.0 * pause as f32 / 120.0;
        let bar = Rect::from_center_size(clear.center() + size(0.0, clear.height() * 0.3), size(left, 14.0));
        painter.rect_filled(bar, 0.0, Color32::WHITE);
    }
}

/// Lo que se acaba de cambiar con una tecla, arriba en el centro. `since` son los segundos que lleva puesto.
pub fn notice(painter: &Painter, clear: Rect, words: &str, since: f32) -> bool {
    const LAST: f32 = 1.7;
    let share = (since / 0.12).min((LAST - since) / 0.3).clamp(0.0, 1.0);
    let galley = painter.layout(words.into(), strong(18.0), Color32::WHITE, (clear.width() - 80.0).max(100.0));
    let area = Rect::from_center_size(pos2(clear.center().x, clear.top() + 86.0), galley.size() + size(40.0, 18.0));
    painter.rect_filled(area, area.height() / 2.0, Color32::from_black_alpha(190).gamma_multiply(share));
    painter.galley_with_override_text_color(
        area.center() - galley.size() / 2.0,
        galley,
        Color32::WHITE.gamma_multiply(share),
    );
    since < LAST
}

/// Minutos y segundos.
pub fn clock(seconds: f64) -> String {
    let seconds = seconds.clamp(0.0, 359_999.0) as u32;
    format!("{:02}:{:02}", seconds / 60, seconds % 60)
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Time {
    Normal,
    /// Queda menos de medio minuto.
    Ending,
    Extra,
}

fn time(game: &Game, minutes: i32) -> Time {
    let left = f64::from(minutes) * 60.0 - game.time;
    if minutes <= 0 || left > 30.0 {
        Time::Normal
    } else if left > 0.0 {
        Time::Ending
    } else {
        Time::Extra
    }
}

/// Lo que marca el reloj. Contando hacia atrás, en el tiempo extra vuelve a sumar.
fn reading(game: &Game, minutes: i32, left: bool) -> String {
    let limit = f64::from(minutes) * 60.0;
    if !left || minutes <= 0 {
        return clock(game.time);
    }
    if game.time < limit { clock((limit - game.time).ceil()) } else { format!("+{}", clock(game.time - limit)) }
}

/// Los colores de los dos equipos.
fn teams(look: &Look) -> [Color32; 2] {
    [field::opaque(look.red), field::opaque(look.blue)]
}

/// El aviso de gol de los marcadores elegibles.
pub struct Cheer {
    team: Team,
    author: Option<Author>,
    since: Instant,
}

/// Segundos que dura el aviso de gol.
const CHEER: f32 = 3.6;

impl Cheer {
    pub fn new(team: Team, author: Option<Author>) -> Self {
        Self { team, author, since: Instant::now() }
    }

    /// Debajo del marcador, que está en `spot`. Devuelve si sigue en pantalla.
    pub fn show(
        &self,
        painter: &Painter,
        spot: (Rect, f32),
        room: &Room,
        me: i32,
        look: &Look,
        (board, wardrobe): (&Board, &Wardrobe),
    ) -> bool {
        let elapsed = self.since.elapsed().as_secs_f32();
        let seen = (elapsed / 0.2).min((CHEER - elapsed) / 0.35).clamp(0.0, 1.0);
        let names = self.author.as_ref().map(|author| (readable(&author.name), author.assist.as_deref().map(readable)));
        let author = names.as_ref().map(|(name, assist)| (name.as_str(), assist.as_deref()));
        let goal = board::Goal { team: usize::from(self.team == Team::Blue), author };
        board::announce(painter, spot, board, teams(look), &goal, seen, |painter, center, radius| {
            // Quien marcó puede haberse ido ya.
            if let Some(player) = self.author.as_ref().and_then(|author| room.player(author.id)) {
                field::badge(painter, center, radius, player, &room.colors, player.id == me, look, wardrobe);
            }
        });
        elapsed < CHEER
    }
}

/// Dibuja el marcador elegido. Devuelve dónde ha quedado y a qué escala.
pub fn score(painter: &Painter, room: &Room, mode: Mode, look: &Look, board: &Board) -> Option<(Rect, f32)> {
    let game = room.game.as_ref()?;
    if board.style == Style::Original {
        original(painter, room, game, mode, look, board);
        return None;
    }
    let time = time(game, room.time_limit);
    // El último medio minuto parpadea.
    let blink = (game.time * 3.0).fract() < 0.5 && game.phase == phase::PLAYING;
    let tick = match time {
        Time::Ending if blink => Tick::Alarm,
        Time::Extra => Tick::Extra,
        _ => Tick::Normal,
    };
    let title = readable(&room.name.as_ref().map(ToString::to_string).unwrap_or_default());
    let clock = reading(game, room.time_limit, board.time_left);
    let facts = Facts { goals: [game.red, game.blue], clock, tick, title: &title };
    let (rect, scale) = board::show(painter, painter.clip_rect(), board, teams(look), &facts);
    let rect = if time == Time::Extra { board::extra(painter, rect, scale) } else { rect };
    Some((rect, scale))
}

fn original(painter: &Painter, room: &Room, game: &Game, mode: Mode, look: &Look, board: &Board) {
    let shown = reading(game, room.time_limit, board.time_left);
    let time = time(game, room.time_limit);
    let clock_color = match time {
        // Late, como avisa el original.
        Time::Ending if (game.time * 3.0).fract() < 0.5 => theme::BAD,
        _ => Color32::WHITE,
    };
    let top = painter.clip_rect().center_top();
    if mode == Mode::Experimental {
        return wide_score(painter, game, shown, top, look, clock_color, time == Time::Extra);
    }
    if mode == Mode::Light {
        return small_score(
            painter,
            game,
            shown,
            top,
            look,
            if time == Time::Extra { theme::GOLD } else { clock_color },
        );
    }
    let extra = time == Time::Extra;
    let bar = Rect::from_min_size(top - size(if extra { 195.0 } else { 125.0 }, 0.0), size(250.0, BAR));
    let bar = if extra { bar.with_max_x(bar.left() + 390.0) } else { bar };
    let round = CornerRadius { sw: 5, se: 5, ..CornerRadius::ZERO };
    painter.rect_filled(bar, round, theme::BACKGROUND);
    let (font, y) = (theme::heavy(20.0), bar.center().y);
    let text = |x: f32, align: Align2, text: String, color: Color32| {
        painter.text(pos2(bar.left() + x, y), align, text, font.clone(), color)
    };
    for (x, team) in [(16.5, look.red), (136.5, look.blue)] {
        let icon = Rect::from_center_size(pos2(bar.left() + x, y), size(23.0, 23.0));
        painter.rect_filled(icon, 5.0, field::opaque(team));
    }
    text(45.0, Align2::CENTER_CENTER, game.red.to_string(), Color32::WHITE);
    text(76.0, Align2::CENTER_CENTER, "-".into(), Color32::WHITE);
    text(108.0, Align2::CENTER_CENTER, game.blue.to_string(), Color32::WHITE);
    let right = bar.width() - 10.0;
    text(right, Align2::RIGHT_CENTER, shown, clock_color);
    if extra {
        let at = pos2(bar.left() + right - 78.0, y);
        painter.text(at, Align2::RIGHT_CENTER, t("TIEMPO EXTRA"), theme::heavy(13.0), theme::GOLD);
    }
}

/// Cada equipo a un lado del reloj, con su color en el borde.
fn wide_score(
    painter: &Painter,
    game: &Game,
    clock: String,
    top: Pos2,
    look: &Look,
    clock_color: Color32,
    extra: bool,
) {
    let bar = Rect::from_min_size(top - size(126.0, 0.0), size(252.0, BAR));
    let (left, right) = (CornerRadius { sw: 7, ..CornerRadius::ZERO }, CornerRadius { se: 7, ..CornerRadius::ZERO });
    painter.rect_filled(bar, CornerRadius { sw: 7, se: 7, ..CornerRadius::ZERO }, Color32::from_rgb(12, 16, 21));
    painter.rect_filled(Rect::from_center_size(bar.center(), size(104.0, BAR)), 0.0, Color32::from_white_alpha(20));
    for (side, goals, color, round) in [(-1.0, game.red, look.red, left), (1.0, game.blue, look.blue, right)] {
        let edge = Rect::from_center_size(bar.center() + size(side * 121.5, 0.0), size(9.0, BAR));
        painter.rect_filled(edge, round, field::opaque(color));
        let at = bar.center() + size(side * 84.0, 0.0);
        painter.text(at, Align2::CENTER_CENTER, goals.to_string(), theme::heavy(23.0), Color32::WHITE);
    }
    let (up, clock_color) = if extra { (5.0, theme::GOLD) } else { (0.0, clock_color) };
    let at = bar.center() - size(0.0, up);
    painter.text(at, Align2::CENTER_CENTER, clock, theme::bold(20.0 - up * 0.6), clock_color);
    if extra {
        let at = bar.center() + size(0.0, 10.0);
        painter.text(at, Align2::CENTER_CENTER, t("TIEMPO EXTRA"), theme::heavy(10.0), theme::GOLD);
    }
}

fn small_score(painter: &Painter, game: &Game, clock: String, top: Pos2, look: &Look, clock_color: Color32) {
    let bar = Rect::from_center_size(top + size(0.0, 20.0), size(210.0, 32.0));
    painter.rect_filled(bar, 6.0, Color32::from_black_alpha(170));
    let font = FontId::proportional(20.0);
    let text = |x: f32, text: String, color| {
        painter.text(bar.center() + size(x, 0.0), Align2::CENTER_CENTER, text, font.clone(), color);
    };
    for (x, goals, color) in [(-80.0, game.red, look.red), (-25.0, game.blue, look.blue)] {
        let icon = Rect::from_center_size(bar.center() + size(x, 0.0), size(14.0, 14.0));
        painter.rect_filled(icon, 3.0, field::opaque(color));
        text(x + 20.0, goals.to_string(), Color32::WHITE);
    }
    text(62.0, clock, clock_color);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_temblor_del_gol_es_corto_y_pequeño() {
        assert!((0..100).all(|i| shake(i as f32 / 100.0).length() < 9.0));
        assert!((70..200).all(|i| shake(i as f32 / 100.0).length() < 0.1));
    }

    #[test]
    fn el_reloj_aguanta_valores_raros() {
        assert_eq!(clock(0.0), "00:00");
        assert_eq!(clock(185.9), "03:05");
        for odd in [f64::NAN, f64::INFINITY, -5.0] {
            clock(odd);
        }
    }

    #[test]
    fn los_rotulos_entran_se_quedan_y_se_van() {
        assert_eq!(slide(0.0), (-180.0, 0.0));
        assert_eq!(slide(0.5), (0.0, 1.0));
        assert_eq!(slide(1.0), (180.0, 0.0));
        assert_eq!(slide(-3.0), slide(0.0));
    }
}
