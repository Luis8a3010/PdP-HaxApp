//! La jugada que se mueve en el menú mejorado. Es un guion, no la física del juego.

use std::time::{Duration, Instant};

use egui::{
    Align2, Color32, ColorImage, Mesh, Painter, Pos2, Rect, Shape, Stroke, TextureHandle, TextureOptions, Vec2, vec2,
};

use crate::theme;

/// El fondo del menú mejorado.
pub const NIGHT: Color32 = Color32::from_rgb(0x10, 0x1a, 0x26);
/// Cuando ya se ha calmado la red. Desde ahí es una imagen quieta que no gasta nada.
const END: f32 = 7.6;
/// Entra la pelota.
const GOAL: f32 = 5.2;
/// Entre una imagen y la siguiente. El menú no necesita la prisa de la partida.
const FRAME: Duration = Duration::from_millis(16);

const FIELD: Vec2 = vec2(420.0, 200.0);
const POST: f32 = 64.0;
const DISC: f32 = 15.0;
const BALL: f32 = 10.0;
/// Lo que levantan del suelo los discos.
const HEIGHT: f32 = 6.0;

const RED: [f32; 3] = [232.0, 84.0, 62.0];
const BLUE: [f32; 3] = [58.0, 126.0, 240.0];

/// Segundo y lugar.
type Key = (f32, f32, f32);

const BALL_PATH: [Key; 9] = [
    (0.0, -148.0, 62.0),
    (1.1, -98.0, 44.0),
    (2.0, 38.0, -92.0),
    (3.0, 112.0, -66.0),
    (3.8, 226.0, 64.0),
    (4.8, 288.0, 28.0),
    (5.25, 446.0, -34.0),
    (5.7, 452.0, -24.0),
    (9.0, 449.0, -20.0),
];

/// Quién la toca y cuándo.
const KICKS: [(f32, usize); 3] = [(1.1, 0), (3.0, 1), (4.8, 0)];

/// El primero es el jugador que usa el programa.
const PLAYERS: [([f32; 3], &str, &[Key]); 8] = [
    (
        RED,
        "",
        &[
            (0.0, -176.0, 72.0),
            (1.1, -124.0, 54.0),
            (3.0, 20.0, 60.0),
            (3.8, 200.0, 74.0),
            (4.8, 262.0, 34.0),
            (5.6, 300.0, 20.0),
            (7.5, 330.0, -70.0),
        ],
    ),
    (
        RED,
        "7",
        &[(0.0, -40.0, -110.0), (2.0, 12.0, -98.0), (3.0, 86.0, -72.0), (5.0, 200.0, -110.0), (7.5, 300.0, -90.0)],
    ),
    (RED, "8", &[(0.0, -240.0, -40.0), (4.0, -60.0, -30.0), (7.5, 230.0, -30.0)]),
    (RED, "1", &[(0.0, -392.0, 6.0), (5.0, -386.0, -8.0)]),
    (
        BLUE,
        "5",
        &[
            (0.0, -70.0, 20.0),
            (1.1, -58.0, 34.0),
            (3.0, 70.0, 10.0),
            (4.4, 236.0, 4.0),
            (5.5, 300.0, -26.0),
            (9.0, 290.0, 40.0),
        ],
    ),
    (BLUE, "9", &[(0.0, 90.0, -30.0), (2.0, 96.0, -96.0), (3.2, 158.0, -40.0), (5.0, 250.0, 80.0), (9.0, 200.0, 90.0)]),
    (BLUE, "3", &[(0.0, 180.0, 80.0), (3.4, 196.0, 34.0), (4.8, 330.0, 58.0), (9.0, 250.0, 130.0)]),
    (BLUE, "1", &[(0.0, 392.0, 4.0), (3.8, 394.0, 30.0), (4.9, 392.0, 34.0), (5.4, 398.0, 2.0)]),
];

/// Dónde está algo en ese momento. `sharp` frena al final, como una pelota pateada.
fn at(path: &[Key], time: f32, sharp: bool) -> Vec2 {
    let next = path.iter().position(|key| time <= key.0).unwrap_or(path.len());
    let point = |i: usize| vec2(path[i].1, path[i].2);
    if next == 0 || next == path.len() {
        return point(next.min(path.len() - 1));
    }
    let share = (time - path[next - 1].0) / (path[next].0 - path[next - 1].0);
    let share = if sharp { 1.0 - (1.0 - share).powf(1.7) } else { share * share * (3.0 - 2.0 * share) };
    point(next - 1) + (point(next) - point(next - 1)) * share
}

fn ball(time: f32) -> Vec2 {
    let kicked = (1.1..2.0).contains(&time) || (3.0..3.8).contains(&time) || time > 4.8;
    at(&BALL_PATH, time, kicked)
}

/// Quién juega en la portada.
pub struct Me<'a> {
    pub nick: &'a str,
    pub avatar: &'a str,
}

impl<'a> Me<'a> {
    /// Sin avatar se usa la primera letra del nick.
    pub fn new(nick: &'a str, avatar: &'a str) -> Self {
        let first = nick.chars().next().map_or("", |c| &nick[..c.len_utf8()]);
        Self { nick, avatar: if avatar.trim().is_empty() { first } else { avatar } }
    }
}

#[derive(Default)]
pub struct Hero {
    started: Option<Instant>,
    grass: Option<TextureHandle>,
}

impl Hero {
    /// La próxima vez que se vea, la jugada empieza de nuevo.
    pub fn restart(&mut self) {
        self.started = None;
    }

    /// La jugada en marcha. Pide más imágenes solo mientras algo se mueve.
    pub fn play(&mut self, painter: &Painter, rect: Rect, me: &Me) {
        let time = self.started.get_or_insert_with(Instant::now).elapsed().as_secs_f32();
        if time < END {
            painter.ctx().request_repaint_after(FRAME);
        }
        self.draw(painter, rect, time.min(END), me);
    }

    /// El campo quieto y oscuro, detrás de los cuadros.
    pub fn backdrop(&mut self, painter: &Painter, rect: Rect, me: &Me) {
        self.draw(painter, rect, END, me);
        painter.rect_filled(rect, 0.0, NIGHT.gamma_multiply(0.82));
    }

    fn draw(&mut self, painter: &Painter, rect: Rect, time: f32, me: &Me) {
        let grass = self.grass.get_or_insert_with(|| {
            let options = TextureOptions { wrap_mode: egui::TextureWrapMode::Repeat, ..TextureOptions::LINEAR };
            painter.ctx().load_texture("cesped", blades(), options)
        });
        // La portería de la derecha siempre entra en la imagen.
        let scale = (rect.height() / 330.0).max(rect.width() / 1500.0);
        let half = rect.size() / 2.0 / scale;
        let camera = vec2((590.0 - half.x).max(-60.0), 0.0);
        let scene = Scene { painter: painter.with_clip_rect(rect.intersect(painter.clip_rect())), rect, camera, scale };
        scene.ground(grass, half);
        scene.goals(time);
        scene.play(time, me);
    }
}

/// Briznas de hierba, siempre las mismas.
pub fn blades() -> ColorImage {
    const SIDE: usize = 256;
    let mut seed = 7_u64;
    let mut random = |limit: usize| {
        seed = seed * 16807 % 2_147_483_647;
        seed as usize % limit
    };
    let mut pixels = vec![Color32::TRANSPARENT; SIDE * SIDE];
    for _ in 0..9000 {
        let (x, y, long) = (random(SIDE), random(SIDE), 2 + random(4));
        let blade = if random(2) == 0 {
            Color32::from_rgba_unmultiplied(225, 255, 190, random(40) as u8)
        } else {
            Color32::from_rgba_unmultiplied(8, 30, 8, random(56) as u8)
        };
        for step in 0..long {
            let pixel = &mut pixels[(y + step) % SIDE * SIDE + x];
            *pixel = pixel.blend(blade);
        }
    }
    ColorImage::new([SIDE, SIDE], pixels)
}

/// Un círculo que pasa de un color en el centro a otro en el borde.
pub fn glow(center: Pos2, radius: f32, inner: Color32, outer: Color32) -> Mesh {
    const SIDES: u32 = 32;
    let mut mesh = Mesh::default();
    mesh.colored_vertex(center, inner);
    for i in 0..SIDES {
        mesh.colored_vertex(center + Vec2::angled(i as f32 / SIDES as f32 * std::f32::consts::TAU) * radius, outer);
        mesh.add_triangle(0, 1 + i, 1 + (i + 1) % SIDES);
    }
    mesh
}

/// Un rectángulo con un color a cada lado: de izquierda a derecha, o de arriba abajo.
pub fn fade(rect: Rect, colors: [Color32; 2], down: bool) -> Mesh {
    let mut mesh = Mesh::default();
    let corners = [rect.left_top(), rect.right_top(), rect.right_bottom(), rect.left_bottom()];
    let second = if down { [false, false, true, true] } else { [false, true, true, false] };
    for (corner, second) in corners.into_iter().zip(second) {
        mesh.colored_vertex(corner, colors[usize::from(second)]);
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    mesh
}

fn shade(color: [f32; 3], light: f32) -> Color32 {
    let [r, g, b] = color.map(|c| (c * light).min(255.0) as u8);
    Color32::from_rgb(r, g, b)
}

pub fn white(alpha: f32) -> Color32 {
    Color32::from_white_alpha((alpha.clamp(0.0, 1.0) * 255.0) as u8)
}

struct Scene {
    painter: Painter,
    rect: Rect,
    camera: Vec2,
    scale: f32,
}

impl Scene {
    fn to_screen(&self, point: Vec2) -> Pos2 {
        self.rect.center() + (point - self.camera) * self.scale
    }

    fn line(&self, points: impl IntoIterator<Item = Vec2>, width: f32, color: Color32) {
        let points = points.into_iter().map(|p| self.to_screen(p)).collect();
        self.painter.line(points, Stroke::new((width * self.scale).max(0.6), color));
    }

    fn ring(&self, center: Vec2, radius: f32, width: f32, color: Color32) {
        let stroke = Stroke::new((width * self.scale).max(0.8), color);
        self.painter.circle_stroke(self.to_screen(center), radius * self.scale, stroke);
    }

    fn glow(&self, center: Vec2, radius: f32, inner: Color32, outer: Color32) {
        self.painter.add(Shape::mesh(glow(self.to_screen(center), radius * self.scale, inner, outer)));
    }

    /// Una sombra por cada foco de las esquinas.
    fn shadow(&self, center: Vec2, radius: f32) {
        for light in [vec2(-1.0, -0.6), vec2(1.0, -0.6), vec2(-1.0, 0.7), vec2(1.0, 0.7)] {
            let dark = Color32::from_rgba_unmultiplied(0, 8, 4, 62);
            self.glow(center + light * 13.0 + vec2(0.0, 3.0), radius * 1.25, dark, Color32::TRANSPARENT);
        }
    }

    fn ground(&self, grass: &TextureHandle, half: Vec2) {
        self.painter.rect_filled(self.rect, 0.0, Color32::from_rgb(39, 74, 47));
        let world = |x: f32, y: f32| (vec2(x, y) + self.camera) / 128.0;
        let [min, max] = [world(-half.x, -half.y), world(half.x, half.y)];
        let uv = Rect::from_min_max(min.to_pos2(), max.to_pos2());
        self.painter.image(grass.id(), self.rect, uv, white(0.75));
        for i in (-8..8).step_by(2) {
            let left = self.to_screen(vec2(i as f32 * 70.0, 0.0)).x;
            let band = Rect::from_x_y_ranges(left..=left + 70.0 * self.scale, self.rect.y_range());
            self.painter.rect_filled(band, 0.0, Color32::from_rgba_unmultiplied(255, 255, 190, 13));
        }
        for x in [-300.0, 300.0] {
            for y in [-190.0, 190.0] {
                self.glow(vec2(x, y), 420.0, Color32::from_rgb_additive(58, 56, 40), Color32::TRANSPARENT);
            }
        }
        let chalk = Color32::from_rgba_unmultiplied(243, 248, 238, 215);
        let (w, h) = (FIELD.x, FIELD.y);
        let corners = [vec2(-w, -h), vec2(w, -h), vec2(w, h), vec2(-w, h), vec2(-w, -h)];
        self.line(corners, 3.2, chalk);
        self.line([vec2(0.0, -h), vec2(0.0, h)], 3.2, chalk);
        self.ring(Vec2::ZERO, 75.0, 3.2, chalk);
    }

    fn goals(&self, time: f32) {
        // La red se hunde donde entra la pelota y se calma.
        let since = time - GOAL;
        let hit = if since > 0.0 { 17.0 * (-since * 1.4).exp() * (since * 9.0).cos() + 5.0 } else { 0.0 };
        for side in [-1.0, 1.0] {
            let push = |y: f32| if side > 0.0 { hit * (-((y + 28.0) / 26.0).powi(2)).exp() } else { 0.0 };
            // El fondo se redondea en las esquinas.
            let back = |y: f32| 33.0 - (y.abs() - 46.0).max(0.0) * 0.9;
            let net = white(0.4);
            for i in -7..=7 {
                let y = i as f32 * 8.0;
                self.line([vec2(side * FIELD.x, y), vec2(side * (FIELD.x + back(y)) + push(y), y)], 0.8, net);
            }
            for share in [0.2, 0.4, 0.6, 0.8] {
                let knots = (-15..=15).map(|i| {
                    let y = i as f32 * 4.0;
                    vec2(side * (FIELD.x + back(y) * share) + push(y) * share, y)
                });
                self.line(knots, 0.8, net);
            }
            let mut frame = vec![vec2(side * FIELD.x, -POST)];
            for (corner, from) in [(-POST + 24.0, -90.0_f32), (POST - 24.0, 0.0)] {
                frame.extend((0..=6).map(|i| {
                    let arc = Vec2::angled((from + 15.0 * i as f32).to_radians()) * 24.0;
                    vec2(side * (FIELD.x + 10.0 + arc.x), corner + arc.y)
                }));
            }
            frame.push(vec2(side * FIELD.x, POST));
            self.line(frame, 3.0, Color32::from_rgb(0xee, 0xf2, 0xf5));
            for y in [-POST, POST] {
                let post = vec2(side * FIELD.x, y);
                self.shadow(post, 7.0);
                self.disc(post, 7.0, if side < 0.0 { [255.0, 217.0, 210.0] } else { [213.0, 226.0, 255.0] });
            }
        }
    }

    /// Un disco con canto y la cara iluminada desde arriba.
    fn disc(&self, center: Vec2, radius: f32, color: [f32; 3]) -> Pos2 {
        let size = radius * self.scale;
        for step in 0..4 {
            let low = self.to_screen(center - vec2(0.0, HEIGHT * step as f32 / 4.0));
            self.painter.circle_filled(low, size, shade(color, 0.5));
        }
        let face = self.to_screen(center - vec2(0.0, HEIGHT));
        self.painter.circle_filled(face, size, shade(color, 1.0));
        let light = glow(face - vec2(0.0, size * 0.35), size * 0.65, white(0.2), Color32::TRANSPARENT);
        self.painter.add(Shape::mesh(light));
        let edge = Color32::from_rgba_unmultiplied(8, 10, 14, 217);
        self.painter.circle_stroke(face, size, Stroke::new((1.8 * self.scale).max(1.0), edge));
        face
    }

    fn play(&self, time: f32, me: &Me) {
        let mut players: Vec<_> = PLAYERS.iter().enumerate().map(|(i, p)| (i, p, at(p.2, time, false))).collect();
        // Los de abajo tapan a los de arriba.
        players.sort_by(|a, b| a.2.y.total_cmp(&b.2.y));
        let ball_at = ball(time);
        for (_, _, place) in &players {
            self.shadow(*place, DISC);
        }
        self.shadow(ball_at, 9.0);
        if (ball_at - ball((time - 0.05).max(0.0))).length() > 5.0 {
            for i in (1..14).rev() {
                let old = ball((time - i as f32 * 0.016).max(0.0)) - vec2(0.0, HEIGHT / 2.0);
                let radius = 9.0 * (1.0 - i as f32 / 16.0) * self.scale;
                self.painter.circle_filled(self.to_screen(old), radius, white(0.07));
            }
        }
        for (i, (color, avatar, _), place) in &players {
            let own = *i == 0;
            if own {
                self.ring(*place + vec2(0.0, 1.0), 23.0, 2.0, white(0.7));
            }
            let face = self.disc(*place, DISC, *color);
            for (when, _) in KICKS.iter().filter(|(when, who)| who == i && (*when..when + 0.35).contains(&time)) {
                let share = (time - when) / 0.35;
                self.ring(*place - vec2(0.0, HEIGHT), DISC + share * 16.0, 2.4, white((1.0 - share) * 0.85));
            }
            let avatar = if own { me.avatar } else { avatar };
            let font = theme::bold(14.0 * self.scale);
            self.painter.text(face, Align2::CENTER_CENTER, avatar, font, Color32::WHITE);
        }
        let name = self.to_screen(at(PLAYERS[0].2, time, false) + vec2(0.0, 30.0));
        let font = theme::bold((12.0 * self.scale).max(11.0));
        for (offset, color) in [(1.0, Color32::from_black_alpha(190)), (0.0, Color32::WHITE)] {
            self.painter.text(name + vec2(offset, offset), Align2::CENTER_CENTER, me.nick, font.clone(), color);
        }
        self.ball(ball_at);
        self.sparks(time - GOAL);
    }

    fn ball(&self, place: Vec2) {
        let center = place - vec2(0.0, HEIGHT / 2.0);
        self.painter.circle_filled(self.to_screen(center), BALL * self.scale, Color32::from_rgb(0xfb, 0xfb, 0xf7));
        // Los parches giran con lo recorrido, y no se dibujan los que se salen.
        for patch in [vec2(0.0, 0.0), vec2(16.0, 8.0), vec2(-14.0, 12.0), vec2(6.0, -16.0), vec2(-10.0, -12.0)] {
            let turn = |n: f32| (n + 16.0).rem_euclid(32.0) - 16.0;
            let at = vec2(turn(patch.x + place.x * 0.7), turn(patch.y + place.y * 0.7));
            let radius = (BALL - at.length()).min(3.4);
            if radius > 0.6 {
                let dark = Color32::from_rgb(0x2a, 0x30, 0x38);
                self.painter.circle_filled(self.to_screen(center + at), radius * self.scale, dark);
            }
        }
        self.glow(center, BALL, Color32::TRANSPARENT, Color32::from_rgba_unmultiplied(0, 0, 20, 90));
        self.ring(center, BALL, 1.4, Color32::from_rgba_unmultiplied(8, 10, 14, 204));
    }

    /// Papelillos del gol.
    fn sparks(&self, since: f32) {
        if since <= 0.0 {
            return;
        }
        for i in 0..70_u16 {
            let (angle, speed) = (f32::from(i) * 2.4, 40.0 + f32::from(i * 37 % 90));
            let life = 1.2 + f32::from(i % 7) * 0.18;
            if since > life {
                continue;
            }
            let far = 1.0 - (-since * 2.0).exp();
            let place = vec2(424.0 - angle.cos().abs() * speed * far * 1.5, -30.0 + angle.sin() * speed * far);
            let color =
                [Color32::from_rgb(255, 124, 98), Color32::from_rgb(255, 241, 196), Color32::WHITE][i as usize % 3];
            let half = Vec2::angled(angle + since * 6.0) * 3.0;
            self.line([place - half, place + half], 3.0, color.gamma_multiply(0.7 * (1.0 - since / life)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_jugada_pasa_por_sus_puntos_y_no_se_sale() {
        for path in PLAYERS.iter().map(|p| p.2).chain([&BALL_PATH[..]]) {
            assert!(path.is_sorted_by(|a, b| a.0 < b.0));
            for &(time, x, y) in path {
                assert!((at(path, time, false) - vec2(x, y)).length() < 0.01);
            }
            assert_eq!(at(path, -1.0, false), vec2(path[0].1, path[0].2));
            let last = path[path.len() - 1];
            assert_eq!(at(path, 99.0, true), vec2(last.1, last.2));
        }
        for frame in 0..(END * 60.0) as u32 {
            let ball = ball(frame as f32 / 60.0);
            assert!(ball.x.abs() < FIELD.x + 34.0 && ball.y.abs() < FIELD.y, "{ball:?}");
        }
    }

    #[test]
    fn quien_patea_tiene_la_pelota_cerca() {
        for (time, player) in KICKS {
            let gap = (ball(time) - at(PLAYERS[player].2, time, false)).length();
            assert!(gap < DISC + BALL + 6.0, "{time}: {gap}");
        }
    }

    #[test]
    fn la_hierba_se_repite_sin_opacar() {
        let image = blades();
        assert_eq!(image.resolution(), [256, 256]);
        assert!(image.pixels().iter().any(|p| p.a() > 0));
        assert_eq!(image, blades());
    }
}
