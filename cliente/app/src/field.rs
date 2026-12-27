//! Dibuja la cancha, los discos y los nombres.

use std::f32::consts::TAU;

use egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, pos2, vec2 as size};
use nucleo::{
    room::{Player, Room, TeamColors},
    stadium::{Background, Disc, Shape as Curve, Team, Vec2},
};

pub const RED: Color32 = Color32::from_rgb(0xe5, 0x6e, 0x56);
pub const BLUE: Color32 = Color32::from_rgb(0x56, 0x89, 0xe5);
/// Sin color, en el protocolo.
const TRANSPARENT: i32 = -1;

pub fn team_color(team: Team) -> Color32 {
    match team {
        Team::Red => RED,
        Team::Blue => BLUE,
        Team::Spectators => Color32::from_gray(190),
    }
}

pub fn rgb(color: i32) -> Color32 {
    let [_, r, g, b] = color.to_be_bytes();
    Color32::from_rgb(r, g, b)
}

struct Colors {
    around: Color32,
    ground: Color32,
    lines: Color32,
}

fn colors(background: &Background) -> Colors {
    let (around, ground, lines) = match background.kind {
        1 => (rgb(0x5d7a50), rgb(0x688a59), rgb(0xc3dcb8)),
        2 => (rgb(0x434b59), rgb(0x535d6e), rgb(0xe2c874)),
        _ => (rgb(background.color), rgb(background.color), rgb(background.color)),
    };
    Colors { around, ground, lines }
}

/// Pasa de unidades del mapa a puntos de la pantalla.
struct View<'a> {
    painter: &'a Painter,
    center: Pos2,
    camera: Vec2,
    scale: f32,
}

impl View<'_> {
    fn at(&self, pos: Vec2) -> Pos2 {
        let from_camera = pos - self.camera;
        self.center + size(from_camera.x as f32, from_camera.y as f32) * self.scale
    }

    fn len(&self, value: f64) -> f32 {
        value as f32 * self.scale
    }

    fn stroke(&self, width: f32, color: Color32) -> Stroke {
        Stroke::new((width * self.scale).max(1.0), color)
    }
}

pub fn draw(painter: &Painter, room: &Room, me: i32, camera: Vec2, scale: f32) {
    let rect = painter.clip_rect();
    let view = View { painter, center: rect.center(), camera, scale };
    ground(&view, rect, &room.stadium.background);
    for segment in room.stadium.segments.iter().filter(|s| s.visible) {
        let stroke = view.stroke(3.0, rgb(segment.color));
        match segment.shape {
            Curve::Straight { .. } => {
                painter.line_segment([view.at(segment.start), view.at(segment.end)], stroke);
            }
            Curve::Arc { center, radius, .. } => {
                let angle = |p: Vec2| ((p.y - center.y) as f32).atan2((p.x - center.x) as f32);
                let start = angle(segment.start);
                arc(&view, center, radius, start, (angle(segment.end) - start).rem_euclid(TAU), stroke);
            }
        }
    }
    let Some(game) = &room.game else { return };
    for joint in room.stadium.joints.iter().filter(|j| j.color != TRANSPARENT) {
        let [Some(a), Some(b)] = joint.discs.map(|i| game.discs.get(usize::from(i))) else { continue };
        painter.line_segment([view.at(a.pos), view.at(b.pos)], view.stroke(3.0, rgb(joint.color)));
    }
    for disc in game.discs.iter().filter(|d| visible(&view, rect, d)) {
        match disc.player.and_then(|id| room.player(id)) {
            Some(player) => draw_player(&view, disc, player, &room.colors, player.id == me),
            None if disc.color as i32 != TRANSPARENT => {
                let (center, radius) = (view.at(disc.pos), view.len(disc.radius));
                painter.circle(center, radius, rgb(disc.color as i32), view.stroke(2.0, Color32::BLACK));
            }
            None => {}
        }
    }
}

fn visible(view: &View, rect: Rect, disc: &Disc) -> bool {
    let center = view.at(disc.pos);
    center.is_finite() && rect.expand(view.len(disc.radius) + 40.0).contains(center)
}

fn ground(view: &View, rect: Rect, background: &Background) {
    let Colors { around, ground, lines } = colors(background);
    let painter = view.painter;
    painter.rect_filled(rect, 0.0, around);
    if !matches!(background.kind, 1 | 2) || background.width <= 0.0 || background.height <= 0.0 {
        return;
    }
    let half = size(view.len(background.width), view.len(background.height));
    let center = view.at(Vec2::default());
    let field = Rect::from_center_size(center, half * 2.0);
    let line = view.stroke(3.0, lines);
    painter.rect(field, view.len(background.corner_radius).clamp(0.0, 255.0), ground, line, StrokeKind::Middle);
    painter.vline(center.x, field.y_range(), line);
    if background.kickoff_radius > 0.0 {
        painter.circle(center, view.len(background.kickoff_radius), ground, line);
    }
    if background.goal_line > 0.0 {
        for side in [-1.0, 1.0] {
            let x = center.x + side * (half.x - view.len(background.goal_line));
            painter.vline(x, field.y_range(), line);
        }
    }
}

fn arc(view: &View, center: Vec2, radius: f64, start: f32, sweep: f32, stroke: Stroke) {
    let (center, radius) = (view.at(center), view.len(radius));
    // Un tramo por cada pocos puntos de pantalla: suficiente para que se vea redondo.
    let steps = (radius * sweep / 6.0).clamp(4.0, 128.0) as usize;
    let points = (0..=steps).map(|i| around(center, radius, start + sweep * i as f32 / steps as f32)).collect();
    view.painter.line(points, stroke);
}

fn around(center: Pos2, radius: f32, angle: f32) -> Pos2 {
    center + size(angle.cos(), angle.sin()) * radius
}

fn draw_player(view: &View, disc: &Disc, player: &Player, colors: &[TeamColors; 2], own: bool) {
    let (center, radius) = (view.at(disc.pos), view.len(disc.radius));
    let painter = view.painter;
    if own {
        painter.circle_stroke(center, radius + view.len(9.0), view.stroke(3.0, Color32::from_white_alpha(90)));
    }
    let team = &colors[usize::from(player.team == Team::Blue)];
    let mut text = Color32::WHITE;
    if team.stripes.is_empty() {
        painter.circle_filled(center, radius, team_color(player.team));
    } else {
        text = rgb(team.text);
        stripes(painter, center, radius, team);
    }
    let edge = if player.kicking { Color32::WHITE } else { Color32::BLACK };
    painter.circle_stroke(center, radius, view.stroke(2.5, edge));

    let avatar = player.room_avatar.as_ref().or(player.avatar.as_ref()).map(ToString::to_string);
    let avatar = avatar.filter(|a| !a.trim().is_empty()).unwrap_or_else(|| player.id.to_string());
    painter.text(center, Align2::CENTER_CENTER, avatar, FontId::proportional((radius * 1.05).clamp(6.0, 60.0)), text);
    if player.typing {
        let above = center - size(0.0, radius + view.len(12.0));
        label(painter, above, "…", view.len(26.0).clamp(18.0, 40.0), Color32::WHITE);
    }
    if let Some(name) = &player.name {
        let font = FontId::proportional(view.len(13.0).clamp(10.0, 22.0));
        let below = center + size(0.0, radius + view.len(5.0));
        painter.text(below, Align2::CENTER_TOP, name, font, Color32::from_white_alpha(230));
    }
}

/// Reparte el disco en franjas iguales, giradas según el equipo.
fn stripes(painter: &Painter, center: Pos2, radius: f32, team: &TeamColors) {
    let count = team.stripes.len();
    if count == 1 {
        painter.circle_filled(center, radius, rgb(team.stripes[0]));
        return;
    }
    let turn = f32::from(team.angle) * TAU / 256.0;
    for (i, &color) in team.stripes.iter().enumerate() {
        // Ángulos donde el borde del disco corta los dos lados de la franja.
        let cut = |i: usize| (1.0 - 2.0 * i as f32 / count as f32).clamp(-1.0, 1.0).acos();
        let (from, to) = (cut(i), cut(i + 1));
        let side = |sign: f32| (0..=8).map(move |k| sign * (from + (to - from) * k as f32 / 8.0));
        // El ángulo 0 mira a la derecha: la primera franja es la de la izquierda.
        let points = side(1.0).chain(side(-1.0).rev()).map(|a| around(center, radius, turn + TAU / 2.0 - a));
        painter.add(Shape::convex_polygon(points.collect(), rgb(color), Stroke::NONE));
    }
}

/// Minutos y segundos.
pub fn clock(seconds: f64) -> String {
    let seconds = seconds.clamp(0.0, 359_999.0) as u32;
    format!("{:02}:{:02}", seconds / 60, seconds % 60)
}

pub fn label(painter: &Painter, at: Pos2, text: &str, points: f32, color: Color32) {
    let font = FontId::proportional(points);
    painter.text(at + size(2.0, 2.0), Align2::CENTER_CENTER, text, font.clone(), Color32::from_black_alpha(160));
    painter.text(at, Align2::CENTER_CENTER, text, font, color);
}

pub fn score(painter: &Painter, room: &Room) {
    let Some(game) = &room.game else { return };
    let top = painter.clip_rect().center_top();
    let bar = Rect::from_center_size(top + size(0.0, 20.0), size(210.0, 32.0));
    painter.rect_filled(bar, 6.0, Color32::from_black_alpha(170));
    let font = FontId::proportional(20.0);
    for (x, goals, color) in [(-80.0, game.red, RED), (-25.0, game.blue, BLUE)] {
        painter.rect_filled(
            Rect::from_center_size(pos2(bar.center().x + x, bar.center().y), size(14.0, 14.0)),
            3.0,
            color,
        );
        painter.text(
            pos2(bar.center().x + x + 20.0, bar.center().y),
            Align2::CENTER_CENTER,
            goals,
            font.clone(),
            Color32::WHITE,
        );
    }
    let limit = f64::from(room.time_limit) * 60.0;
    let extra = limit > 0.0 && game.time > limit;
    let color = if extra { Color32::from_rgb(255, 200, 90) } else { Color32::WHITE };
    painter.text(pos2(bar.center().x + 62.0, bar.center().y), Align2::CENTER_CENTER, clock(game.time), font, color);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_reloj_aguanta_valores_raros() {
        assert_eq!(clock(0.0), "00:00");
        assert_eq!(clock(185.9), "03:05");
        for odd in [f64::NAN, f64::INFINITY, -5.0] {
            clock(odd);
        }
    }

    #[test]
    fn colores_del_protocolo() {
        assert_eq!(rgb(0x123456), Color32::from_rgb(0x12, 0x34, 0x56));
        assert_eq!(rgb(-1), Color32::WHITE);
    }
}
