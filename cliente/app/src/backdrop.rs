//! El fondo del menú: una cancha difuminada. Se calcula una vez y queda como una imagen quieta.

use egui::{Color32, ColorImage, Mesh, Painter, Pos2, Rect, Shape, TextureHandle, TextureOptions, Vec2, pos2, vec2};
use nucleo::{room::Room, stadium::Team};

use crate::{
    brush::fade,
    look::{BLUE, RED},
};

/// La cancha se pone siempre a este tamaño: la mitad de su alto.
const HALF: f32 = 200.0;
const MOST_DISCS: usize = 60;
const NIGHT: Color32 = Color32::from_rgb(7, 11, 10);

type Rgb = [f32; 3];

#[derive(Clone, Copy)]
struct Disc {
    at: Vec2,
    radius: f32,
    color: Rgb,
}

/// Dónde estaba cada uno. No guarda nombres.
pub struct Scene {
    wide: f32,
    discs: Vec<Disc>,
}

impl Default for Scene {
    /// Una jugada cualquiera, para cuando todavía no se ha jugado.
    fn default() -> Self {
        let [red, blue, white] = [RED, BLUE, [245; 3]].map(|c| c.map(f32::from));
        let disc = |(x, y, color)| Disc { at: vec2(x, y), radius: 16.0, color };
        let mut discs: Vec<_> = [
            (-250.0, 20.0, red),
            (-60.0, -90.0, red),
            (130.0, 95.0, red),
            (40.0, -20.0, blue),
            (250.0, 40.0, blue),
            (330.0, -10.0, blue),
        ]
        .map(disc)
        .into();
        discs.push(Disc { at: vec2(175.0, 78.0), radius: 10.0, color: white });
        Self { wide: 400.0, discs }
    }
}

impl Scene {
    /// Un momento de una partida. El mapa lo manda la sala, así que nada se da por bueno.
    pub fn from_room(room: &Room) -> Option<Self> {
        let game = room.game.as_ref()?;
        let ground = &room.stadium.background;
        let sides = [(ground.width, room.stadium.width), (ground.height, room.stadium.height)];
        let [wide, high] = sides.map(|(a, b)| if a > 0.0 { a } else { b } as f32);
        if !(50.0..1e5).contains(&wide) || !(50.0..1e5).contains(&high) {
            return None;
        }
        let scale = HALF / high;
        let disc = |disc: &nucleo::stadium::Disc| {
            let at = vec2(disc.pos.x as f32, disc.pos.y as f32) * scale;
            let radius = disc.radius as f32 * scale;
            let team = disc.player.and_then(|id| room.player(id)).map(|p| p.team);
            let [_, r, g, b] = disc.color.to_be_bytes();
            let color = match team {
                Some(Team::Red) => RED,
                Some(Team::Blue) => BLUE,
                _ => [r, g, b],
            };
            // Los transparentes del mapa tampoco se ven en la partida.
            let seen = at.x.is_finite() && at.y.is_finite() && (1.0..60.0).contains(&radius);
            (seen && disc.color != u32::MAX).then_some(Disc { at, radius, color: color.map(f32::from) })
        };
        Some(Self { wide: wide * scale, discs: game.discs.iter().filter_map(disc).take(MOST_DISCS).collect() })
    }

    /// El color de un punto de la cancha.
    fn color(&self, p: Vec2) -> Rgb {
        let mut color = [52.0, 88.0, 54.0];
        let mut blend = |with: Rgb, share: f32| {
            for (c, w) in color.iter_mut().zip(with) {
                *c += (w - *c) * share.clamp(0.0, 1.0);
            }
        };
        let inside = p.x.abs() < self.wide && p.y.abs() < HALF;
        if !inside {
            blend([20.0, 34.0, 24.0], 0.55);
        }
        if (p.x / 62.0).floor() as i64 % 2 == 0 {
            blend([255.0, 255.0, 200.0], 0.07);
        }
        let edge = vec2(p.x.abs() - self.wide, p.y.abs() - HALF);
        let border = if inside { edge.x.max(edge.y).abs() } else { edge.max(Vec2::ZERO).length() };
        let line = border.min((p.length() - 72.0).abs()).min(if inside { p.x.abs() } else { f32::MAX });
        blend([236.0, 244.0, 232.0], (2.6 - line).clamp(0.0, 1.0) * 0.85);
        if (0.0..34.0).contains(&edge.x) && p.y.abs() < 62.0 {
            let knot = (p.x.rem_euclid(8.0) - 4.0).abs().max((p.y.rem_euclid(8.0) - 4.0).abs());
            blend([235.0; 3], if knot > 3.0 { 0.4 } else { 0.06 });
        }
        for disc in &self.discs {
            let shadow = (p - disc.at - vec2(disc.radius * 0.35, disc.radius * 0.45)).length();
            blend([4.0, 10.0, 6.0], (disc.radius * 1.15 - shadow) / disc.radius * 1.4 * 0.5);
        }
        for disc in &self.discs {
            let away = (p - disc.at).length();
            blend([12.0, 14.0, 14.0], disc.radius + 2.0 - away);
            blend(disc.color, disc.radius - away);
        }
        // Un foco sobre el lado donde se ataca.
        let light = 0.72 + 0.6 * (-(p - vec2(self.wide * 0.35, 0.0)).length_sq() / 90_000.0).exp();
        color.map(|c| c * light)
    }

    /// La cancha de cerca e inclinada, o entera y desde arriba.
    fn picture(&self, near: bool) -> ColorImage {
        let (width, height): (usize, usize) = if near { (640, 360) } else { (320, 180) };
        let half = vec2(width as f32, height as f32) / 2.0;
        let mut pixels = Vec::with_capacity(width * height);
        for y in 0..height {
            for x in 0..width {
                let screen = (vec2(x as f32 + 0.5, y as f32 + 0.5) - half) / half.y;
                pixels.push(self.color(if near { tilted(screen, self.wide) } else { screen * (HALF + 26.0) }));
            }
        }
        let (radius, tone) = if near { (3, 0.95) } else { (2, 0.34) };
        for _ in 0..3 {
            blur(&mut pixels, width, radius);
        }
        let mut seed = 7_u32;
        let pixels = pixels.into_iter().map(|color| {
            // Un grano invisible, para que las sombras no salgan a escalones.
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let grain = (seed >> 16) as f32 / 65_536.0;
            let [r, g, b] = color.map(|c| (c * tone + grain).clamp(0.0, 255.0) as u8);
            Color32::from_rgb(r, g, b)
        });
        ColorImage::new([width, height], pixels.collect())
    }
}

/// El punto del suelo que se ve ahí con la cámara inclinada, con una portería a la derecha.
fn tilted(screen: Vec2, wide: f32) -> Vec2 {
    let (sin, cos) = 24.0_f32.to_radians().sin_cos();
    let (away, zoom) = (520.0, 2.3);
    // Lo que avanza el rayo de ese punto de la imagen hasta tocar el suelo.
    let reach = away * cos / (zoom * cos + screen.y * sin);
    vec2(wide - 360.0 + screen.x * reach, away * sin + reach * (screen.y * cos - zoom * sin))
}

/// Cada punto pasa a ser la media de sus vecinos, en horizontal y en vertical.
fn blur(pixels: &mut [Rgb], width: usize, radius: usize) {
    let height = pixels.len() / width;
    let mut line = Vec::new();
    let mut pass = |start: usize, step: usize, count: usize| {
        line.clear();
        line.extend((0..count).map(|i| pixels[start + i * step]));
        for i in 0..count {
            let near = &line[i.saturating_sub(radius)..(i + radius + 1).min(count)];
            let sum = near.iter().fold([0.0; 3], |a, b| [a[0] + b[0], a[1] + b[1], a[2] + b[2]]);
            pixels[start + i * step] = sum.map(|c| c / near.len() as f32);
        }
    };
    (0..height).for_each(|y| pass(y * width, 1, width));
    (0..width).for_each(|x| pass(x, width, height));
}

/// La parte de la imagen que llena ese sitio sin deformarla.
fn cover(rect: Rect, picture: Vec2) -> Rect {
    let share = rect.size() / picture;
    let seen = share / share.max_elem().max(f32::MIN_POSITIVE);
    Rect::from_center_size(pos2(0.5, 0.5), seen)
}

#[derive(Default)]
pub struct Backdrop {
    scene: Scene,
    /// La inclinada y la de arriba.
    pictures: [Option<TextureHandle>; 2],
}

impl Backdrop {
    pub fn set(&mut self, scene: Scene) {
        *self = Self { scene, pictures: [None, None] };
    }

    fn texture(&mut self, painter: &Painter, near: bool) -> &TextureHandle {
        self.pictures[usize::from(!near)].get_or_insert_with(|| {
            painter.ctx().load_texture("fondo", self.scene.picture(near), TextureOptions::LINEAR)
        })
    }

    /// El del menú principal: la cancha se ve a la derecha y se apaga donde hay letras.
    pub fn home(&mut self, painter: &Painter, rect: Rect) {
        let texture = self.texture(painter, true);
        painter.image(texture.id(), rect, cover(rect, texture.resolution_vec2()), Color32::WHITE);
        let across = |from: f32, to: f32| {
            Rect::from_x_y_ranges(
                rect.lerp_inside(vec2(from, 0.0)).x..=rect.lerp_inside(vec2(to, 0.0)).x,
                rect.y_range(),
            )
        };
        let dark = |share: f32| NIGHT.gamma_multiply(share);
        for (place, colors, down) in [
            (across(0.0, 0.36), [dark(0.9), dark(0.62)], false),
            (across(0.36, 0.8), [dark(0.62), dark(0.12)], false),
            (across(0.8, 1.0), [dark(0.12), dark(0.0)], false),
            (rect.with_min_y(rect.bottom() - rect.height() * 0.34), [dark(0.0), dark(0.85)], true),
            (rect.with_max_y(rect.top() + rect.height() * 0.45), [dark(0.55), dark(0.0)], true),
        ] {
            painter.add(Shape::mesh(fade(place, colors, down)));
        }
    }

    /// El de los apartados y los cuadros: oscuro y casi sin detalle.
    pub fn inside(&mut self, painter: &Painter, rect: Rect) -> Mask {
        let texture = self.texture(painter, false);
        let mask = Mask::Picture { texture: texture.id(), rect, seen: cover(rect, texture.resolution_vec2()) };
        painter.add(Shape::mesh(mask.mesh([
            rect.left_top(),
            rect.right_top(),
            rect.right_bottom(),
            rect.left_bottom(),
        ])));
        mask
    }
}

/// Lo que hay detrás de algo, para redondearle las esquinas.
#[derive(Clone, Copy)]
pub enum Mask {
    Picture { texture: egui::TextureId, rect: Rect, seen: Rect },
    Plain(Color32),
}

impl Mask {
    fn mesh(self, points: impl IntoIterator<Item = Pos2>) -> Mesh {
        let mut mesh = Mesh::default();
        for point in points {
            match self {
                Self::Picture { texture, rect, seen } => {
                    mesh.texture_id = texture;
                    let uv = seen.lerp_inside((point - rect.min) / rect.size());
                    mesh.vertices.push(egui::epaint::Vertex { pos: point, uv, color: Color32::WHITE });
                }
                Self::Plain(color) => mesh.colored_vertex(point, color),
            }
        }
        for i in 2..mesh.vertices.len() as u32 {
            mesh.add_triangle(0, i - 1, i);
        }
        mesh
    }

    /// Tapa las esquinas de `rect` con lo de detrás.
    pub fn round(self, painter: &Painter, rect: Rect, radius: f32) {
        // Medio punto más, para que no asome un filo.
        let rect = rect.expand(0.5);
        for (corner, sign) in [
            (rect.left_top(), vec2(1.0, 1.0)),
            (rect.right_top(), vec2(-1.0, 1.0)),
            (rect.right_bottom(), vec2(-1.0, -1.0)),
            (rect.left_bottom(), vec2(1.0, -1.0)),
        ] {
            let center = corner + sign * radius;
            let arc =
                (0..=24).map(|i| center - sign * Vec2::angled(i as f32 / 24.0 * std::f32::consts::FRAC_PI_2) * radius);
            painter.add(Shape::mesh(self.mesh(std::iter::once(corner).chain(arc))));
        }
        // Un filo oscuro disimula los escalones del recorte.
        painter.rect_stroke(rect, radius, (2.0, NIGHT.gamma_multiply(0.8)), egui::StrokeKind::Inside);
    }
}

#[cfg(test)]
mod tests {
    use nucleo::{
        event::{Action, Event},
        stadium::vec2 as point,
    };

    use super::*;

    #[test]
    fn la_imagen_se_calcula_con_cualquier_cancha() {
        for scene in
            [Scene::default(), Scene { wide: 80.0, discs: Vec::new() }, Scene { wide: 9000.0, discs: Vec::new() }]
        {
            assert_eq!(scene.picture(true).resolution(), [640, 360]);
            assert_eq!(scene.picture(false).resolution(), [320, 180]);
        }
    }

    #[test]
    fn un_mapa_absurdo_no_llega_al_fondo() {
        let mut room = Room::new("".into());
        assert!(Scene::from_room(&room).is_none(), "sin partida no hay momento");
        room.apply(Event { by: 0, action: Action::StartGame }, &mut ());
        let ball = &mut room.game.as_mut().unwrap().discs[0];
        ball.pos = point(f64::NAN, 0.0);
        let scene = Scene::from_room(&room).unwrap();
        assert!(scene.discs.iter().all(|d| d.at.x.is_finite()));
        let mut stadium = (*room.stadium).clone();
        (stadium.background.width, stadium.width) = (f64::INFINITY, 0.0);
        room.stadium = stadium.into();
        assert!(Scene::from_room(&room).is_none());
    }

    #[test]
    fn la_imagen_llena_sin_deformarse() {
        let picture = vec2(640.0, 360.0);
        for size in [vec2(640.0, 420.0), vec2(3840.0, 1600.0), vec2(500.0, 900.0)] {
            let seen = cover(Rect::from_min_size(Pos2::ZERO, size), picture);
            assert!(Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)).expand(1e-4).contains_rect(seen));
            let shown = seen.size() * picture;
            assert!((shown.x / shown.y - size.x / size.y).abs() < 0.01);
        }
    }
}
