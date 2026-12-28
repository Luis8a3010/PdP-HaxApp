//! Las skins. Cada diseño se pinta una vez en una textura, y la partida solo la coloca. Son dibujos
//! hechos por fórmulas, y nadie más las ve.

use idiomas::t;
use std::{
    fs::{self, File},
    io::{BufRead, BufReader, Cursor, Seek},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

use egui::{
    Align2, Color32, ColorImage, FontId, Id, Mesh, Painter, Pos2, Shape, TextureFilter, TextureHandle, TextureId,
    TextureOptions, Vec2 as Size, pos2,
};
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, Limits, RgbaImage, imageops::FilterType};
use nucleo::{room::Player, stadium::Team};
use serde_json::{Value, json};

use crate::{
    emoji, lock,
    look::Rgb,
    settings::{self, flag, limited},
};

pub const MAX_NUMBER: usize = 2;
/// Lo que ocupa el diseño dentro del disco. Lo de fuera es el borde, del color del equipo.
pub const INNER: f32 = 0.84;
/// Puntos de la textura por lado.
const SIDE: usize = 256;
/// Texturas hechas que se guardan. Al mover un color salen muchas.
const KEPT: usize = 48;
const MAX_FILE: u64 = 25 << 20;
const MAX_SIDE: u32 = 8000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Design {
    Graphite,
    Stripes,
    Sash,
    Halves,
    Band,
    Hoops,
    Carbon,
    Collar,
    Wine,
    Lava,
    Ice,
    Gold,
    Galaxy,
    Bolt,
    Chrome,
    Ink,
    Camouflage,
    Marble,
    Star,
    Crown,
    Peak,
    Quarters,
    Chevrons,
    Tower,
    Picture,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Family {
    Shirts,
    Materials,
    Crests,
    Picture,
}

/// Cada diseño: cómo se guarda, cómo se llama, y sus colores de fondo y de detalle.
pub const DESIGNS: [(Design, &str, &str, Family, [u32; 2]); 25] = [
    (Design::Graphite, "grafito", "Grafito", Family::Shirts, [0x1d2124, 0xe5533d]),
    (Design::Stripes, "bastones", "Bastones", Family::Shirts, [0xeceeec, 0x1c3568]),
    (Design::Sash, "banda", "Banda", Family::Shirts, [0xeceeec, 0xb3271f]),
    (Design::Halves, "mitades", "Mitades", Family::Shirts, [0x17315f, 0x7a1a2e]),
    (Design::Band, "franja", "Franja", Family::Shirts, [0x12161a, 0xd8dbd9]),
    (Design::Hoops, "aros", "Aros", Family::Shirts, [0x1f5a3f, 0xe6e8e4]),
    (Design::Carbon, "carbono", "Carbono", Family::Shirts, [0x15181a, 0x343b3f]),
    (Design::Collar, "cuello", "Cuello", Family::Shirts, [0xe9ebe8, 0x262b30]),
    (Design::Wine, "vino", "Vino", Family::Shirts, [0x5c1627, 0xd8b46a]),
    (Design::Lava, "lava", "Lava", Family::Materials, [0x2a0d08, 0xff7a1a]),
    (Design::Ice, "hielo", "Hielo", Family::Materials, [0x5fb4d6, 0xe8f9ff]),
    (Design::Gold, "oro", "Oro", Family::Materials, [0x8a5c08, 0xf8dc7c]),
    (Design::Galaxy, "galaxia", "Galaxia", Family::Materials, [0x0d0a2e, 0xc65bd6]),
    (Design::Bolt, "rayo", "Rayo", Family::Materials, [0x1b2a6b, 0xffe14a]),
    (Design::Chrome, "cromo", "Cromo", Family::Materials, [0x4a555d, 0xf4f8fa]),
    (Design::Ink, "tinta", "Tinta", Family::Materials, [0xf3f1ea, 0x14110f]),
    (Design::Camouflage, "camuflaje", "Camuflaje", Family::Materials, [0x3f4a2f, 0x9a8f63]),
    (Design::Marble, "marmol", "Mármol", Family::Materials, [0xe9e7e2, 0x6c6f75]),
    (Design::Star, "estrella", "Estrella", Family::Crests, [0x17315f, 0xd8b46a]),
    (Design::Crown, "corona", "Corona", Family::Crests, [0x5c1627, 0xe9cf8a]),
    (Design::Peak, "cumbre", "Cumbre", Family::Crests, [0x24566b, 0xeceeec]),
    (Design::Quarters, "cuartelado", "Cuartelado", Family::Crests, [0xb3271f, 0xeceeec]),
    (Design::Chevrons, "galones", "Galones", Family::Crests, [0x1d2124, 0xe0862f]),
    (Design::Tower, "torre", "Torre", Family::Crests, [0x1f5a3f, 0xeceeec]),
    (Design::Picture, "imagen", "Tu imagen", Family::Picture, [0, 0]),
];

fn split(color: u32) -> Rgb {
    let [_, r, g, b] = color.to_be_bytes();
    [r, g, b]
}

impl Design {
    fn row(self) -> &'static (Self, &'static str, &'static str, Family, [u32; 2]) {
        DESIGNS.iter().find(|(design, ..)| *design == self).unwrap_or(&DESIGNS[0])
    }

    pub fn name(self) -> &'static str {
        t(self.row().2)
    }

    pub fn family(self) -> Family {
        self.row().3
    }

    pub fn colors(self) -> [Rgb; 2] {
        self.row().4.map(split)
    }
}

/// Un diseño con sus colores, listo para llevarlo.
#[derive(Debug, Clone, PartialEq)]
pub struct Wear {
    pub design: Design,
    /// Fondo y detalle.
    pub colors: [Rgb; 2],
    /// Lleva el número encima.
    pub numbered: bool,
}

impl Wear {
    pub fn new(design: Design) -> Self {
        let numbered = matches!(design.family(), Family::Shirts | Family::Materials);
        Self { design, colors: design.colors(), numbered }
    }

    fn read(value: &Value) -> Option<Self> {
        let (design, ..) = DESIGNS.iter().find(|(_, key, ..)| value["diseno"] == *key)?;
        let mut wear = Self::new(*design);
        if let Ok(colors) = serde_json::from_value(value["colores"].clone()) {
            wear.colors = colors;
        }
        flag(&value["numero"], &mut wear.numbered);
        Some(wear)
    }

    fn write(&self) -> Value {
        json!({ "diseno": self.design.row().1, "colores": self.colors, "numero": self.numbered })
    }
}

/// Qué skin lleva cada uno.
#[derive(Debug, Clone, PartialEq)]
pub struct Wardrobe {
    pub own: Option<Wear>,
    /// Vestir también a los demás, cada equipo con la suya.
    pub dress_teams: bool,
    pub teams: [Wear; 2],
    /// Si está vacío, el avatar.
    pub number: String,
    /// Llevarlas también cuando la sala pone camisetas o avatares.
    pub over_room: bool,
}

impl Default for Wardrobe {
    fn default() -> Self {
        Self {
            own: None,
            dress_teams: false,
            teams: [Design::Stripes, Design::Wine].map(Wear::new),
            number: String::new(),
            over_room: false,
        }
    }
}

/// La skin de un jugador y lo que lleva escrito encima.
#[derive(Debug, PartialEq)]
pub struct Worn<'a> {
    pub wear: &'a Wear,
    pub letters: String,
}

impl Wardrobe {
    pub fn read(value: &Value) -> Self {
        let mut all = Self { own: Wear::read(&value["propia"]), ..Self::default() };
        for i in 0..2 {
            if let Some(wear) = Wear::read(&value["equipos"][i]) {
                all.teams[i] = wear;
            }
        }
        all.number = limited(value["numero"].as_str().unwrap_or_default(), MAX_NUMBER);
        flag(&value["vestir_equipos"], &mut all.dress_teams);
        flag(&value["sobre_la_sala"], &mut all.over_room);
        all
    }

    pub fn write(&self) -> Value {
        json!({
            "propia": self.own.as_ref().map(Wear::write),
            "equipos": self.teams.iter().map(Wear::write).collect::<Vec<_>>(),
            "numero": self.number,
            "vestir_equipos": self.dress_teams,
            "sobre_la_sala": self.over_room,
        })
    }

    /// La misma, pero sin la propia: para cuando se sigue a otro jugador.
    pub fn without_own(&self) -> Self {
        Self { own: None, ..self.clone() }
    }

    /// Lo que lleva ese jugador. `dressed` es que la sala ha puesto camisetas a su equipo, y `avatar`
    /// lo que llevaría escrito sin skin.
    pub fn worn(&self, player: &Player, own: bool, dressed: bool, avatar: &str) -> Option<Worn<'_>> {
        if dressed && !self.over_room {
            return None;
        }
        let mine = self.own.as_ref().filter(|_| own);
        let wear = mine.or_else(|| {
            let team = [Team::Red, Team::Blue].iter().position(|team| *team == player.team)?;
            self.dress_teams.then(|| &self.teams[team])
        })?;
        let rules = player.room_avatar.is_some() && !self.over_room;
        let letters = if rules {
            avatar
        } else if !wear.numbered {
            ""
        } else if mine.is_some() && !self.number.trim().is_empty() {
            self.number.trim()
        } else {
            avatar
        };
        Some(Worn { wear, letters: letters.to_owned() })
    }
}

/// Las texturas ya hechas.
#[derive(Default)]
struct Closet {
    made: Vec<(Design, [Rgb; 2], TextureHandle)>,
    /// La imagen propia: sin mirar todavía, o lo que había.
    picture: Option<Option<TextureHandle>>,
    /// La última imagen en que se pintó un diseño.
    painted: Option<u64>,
}

fn closet(context: &egui::Context) -> Arc<Mutex<Closet>> {
    context.data_mut(|data| data.get_temp_mut_or_default::<Arc<Mutex<Closet>>>(Id::unique("skins")).clone())
}

/// Nada si es la imagen propia y no hay ninguna, o si el diseño aún no está pintado: se pinta uno por
/// imagen, para que abrir una lista entera no dé un tirón.
pub fn texture(context: &egui::Context, wear: &Wear) -> Option<TextureId> {
    let closet = closet(context);
    let mut closet = lock(&closet);
    let load = |name: &str, image| {
        let options = TextureOptions { mipmap_mode: Some(TextureFilter::Linear), ..TextureOptions::LINEAR };
        context.load_texture(name, image, options)
    };
    if wear.design == Design::Picture {
        let picture = closet.picture.get_or_insert_with(|| {
            let image = settings::folder().and_then(|folder| read(&stored(&folder)));
            image.map(|image| load("skin-imagen", image))
        });
        return picture.as_ref().map(TextureHandle::id);
    }
    if let Some(at) =
        closet.made.iter().position(|(design, colors, _)| (*design, *colors) == (wear.design, wear.colors))
    {
        return Some(closet.made[at].2.id());
    }
    let frame = context.cumulative_frame_nr();
    if closet.painted.replace(frame) == Some(frame) {
        context.request_repaint();
        return None;
    }
    if closet.made.len() >= KEPT {
        drop(closet.made.remove(0));
    }
    let handle = load(wear.design.row().1, paint(wear.design, wear.colors));
    let id = handle.id();
    closet.made.push((wear.design, wear.colors, handle));
    Some(id)
}

/// La imagen ha cambiado: se vuelve a leer.
pub fn forget_picture(context: &egui::Context) {
    lock(&closet(context)).picture = None;
}

/// Pinta el diseño. `place` dice dónde queda cada punto del círculo de radio 1. Devuelve si había qué pintar.
pub fn face(painter: &Painter, wear: &Wear, gray: bool, place: impl Fn(Size) -> Pos2) -> bool {
    const SIDES: u32 = 28;
    let Some(texture) = texture(painter.ctx(), wear) else { return false };
    let color = if gray { Color32::from_gray(120) } else { Color32::WHITE };
    let mut mesh = Mesh::with_texture(texture);
    let mut point = |at: Size| {
        let uv = pos2(0.5, 0.5) + at * 0.5;
        mesh.vertices.push(egui::epaint::Vertex { pos: place(at), uv, color });
    };
    point(Size::ZERO);
    for i in 0..SIDES {
        point(Size::angled(i as f32 / SIDES as f32 * std::f32::consts::TAU));
    }
    for i in 0..SIDES {
        mesh.add_triangle(0, 1 + i, 1 + (i + 1) % SIDES);
    }
    painter.add(Shape::mesh(mesh));
    true
}

/// El número, con borde oscuro para que se lea sobre cualquier dibujo.
pub fn letters(painter: &Painter, at: Pos2, text: &str, font: FontId, gray: bool) {
    if text.is_empty() {
        return;
    }
    let edge = (font.size * 0.085).max(1.0);
    let white = if gray { Color32::from_gray(170) } else { Color32::WHITE };
    let galley = painter.layout_no_wrap(text.to_owned(), font, Color32::PLACEHOLDER);
    let corner = Align2::CENTER_CENTER.anchor_size(at, galley.size()).min;
    // En grande, con pocas copias el borde saldría a escalones. Un emoticono no cambia de color: sus
    // copias se verían como manchas.
    let copies = match edge {
        _ if emoji::has_color(text) => 0,
        3.0.. => 24,
        _ => 8,
    };
    for i in 0..copies {
        let away = Size::angled(i as f32 * std::f32::consts::TAU / copies as f32) * edge;
        painter.galley(corner + away, galley.clone(), Color32::from_rgb(0x0c, 0x0f, 0x0e));
    }
    painter.galley(corner, galley, white);
}

/// Una ficha entera, para los menús y el aviso de gol.
pub fn disc(painter: &Painter, center: Pos2, radius: f32, team: Color32, worn: &Worn) {
    let edge = egui::Stroke::new((radius * 0.08).max(1.5), Color32::from_rgb(0x0c, 0x0f, 0x0e));
    painter.circle_filled(center, radius, team);
    face(painter, worn.wear, false, |at| center + at * radius * INNER);
    painter.circle_stroke(center, radius, edge);
    letters(painter, center, &worn.letters, crate::clean::strong(radius * 0.95), false);
}

// --- Los dibujos ------------------------------------------------------------------------------

type Tone = [f32; 3];

fn mix(a: Tone, b: Tone, share: f32) -> Tone {
    let share = share.clamp(0.0, 1.0);
    [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * share)
}

fn smooth(from: f32, to: f32, value: f32) -> f32 {
    let t = ((value - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Un número de 0 a 1 que siempre es el mismo para ese punto.
fn chance(x: i32, y: i32, seed: u32) -> f32 {
    let mut n = (x as u32).wrapping_mul(0x9e37_79b1) ^ (y as u32).wrapping_mul(0x85eb_ca77) ^ seed;
    n = (n ^ (n >> 15)).wrapping_mul(0x2c1b_3c6d);
    n = (n ^ (n >> 12)).wrapping_mul(0x297a_2d39);
    (n ^ (n >> 15)) as f32 / u32::MAX as f32
}

fn noise(x: f32, y: f32, seed: u32) -> f32 {
    let (fx, fy) = (x.floor(), y.floor());
    let (sx, sy) = (smooth(0.0, 1.0, x - fx), smooth(0.0, 1.0, y - fy));
    let at = |i, j| chance(fx as i32 + i, fy as i32 + j, seed);
    let line = |j| at(0, j) + (at(1, j) - at(0, j)) * sx;
    line(0) + (line(1) - line(0)) * sy
}

/// Ruido con detalle, de 0 a 1.
fn clouds(x: f32, y: f32, seed: u32) -> f32 {
    let octave = |scale: f32, i| noise(x * scale, y * scale, seed + i) / scale;
    (octave(1.0, 0) + octave(2.0, 1) + octave(4.0, 2) + octave(8.0, 3)) / 1.875
}

fn inside(x: f32, y: f32, points: &[(f32, f32)]) -> bool {
    let next = points.iter().cycle().skip(1);
    points
        .iter()
        .zip(next)
        .filter(|((ax, ay), (bx, by))| (*ay > y) != (*by > y) && x < (bx - ax) * (y - ay) / (by - ay) + ax)
        .count()
        % 2
        == 1
}

/// El color de un punto. El disco va de -80 a 80, y hacia abajo crece `y`.
fn shade(design: Design, [a, b]: [Tone; 2], x: f32, y: f32) -> Tone {
    let away = x.hypot(y);
    let pick = |on: bool| if on { b } else { a };
    match design {
        Design::Graphite | Design::Wine => pick((71.5..76.5).contains(&away)),
        Design::Stripes => pick([-77.0, -33.0, 11.0, 55.0].iter().any(|from| (*from..from + 22.0).contains(&x))),
        Design::Sash => pick(inside(x, y, &[(-120.0, -50.0), (-70.0, -100.0), (120.0, 50.0), (70.0, 100.0)])),
        Design::Halves => pick(x >= 0.0),
        Design::Band => pick(y.abs() < 34.0),
        Design::Hoops => pick([-82.0, -45.0, -9.0, 27.0, 64.0].iter().any(|from| (*from..from + 18.0).contains(&y))),
        Design::Carbon => {
            let (i, j) = ((x / 10.0).floor() as i32, (y / 10.0).floor() as i32);
            // Cada cuadro brilla en la dirección de su hilo.
            let along = if (i + j) % 2 == 0 { x } else { y };
            mix(a, b, if (i + j) % 2 == 0 { 0.75 } else { 0.15 } + 0.25 * (along / 10.0).rem_euclid(1.0))
        }
        Design::Collar => {
            pick(inside(x, y, &[(-100.0, -100.0), (100.0, -100.0), (100.0, -46.0), (0.0, 6.0), (-100.0, -46.0)]))
        }
        Design::Lava => {
            let crack = 1.0 - (2.0 * clouds(x / 34.0 + 9.0, y / 34.0, 11) - 1.0).abs();
            let rock = mix(a, [0.0; 3], 0.35 * clouds(x / 9.0, y / 9.0, 5));
            let glow = mix(rock, b, smooth(0.80, 0.95, crack));
            mix(glow, [255.0, 240.0, 150.0], smooth(0.95, 1.0, crack))
        }
        Design::Ice => {
            // Cada punto es de la esquirla que le queda más cerca.
            let (gx, gy) = (x / 42.0, y / 42.0);
            let (mut first, mut second, mut own) = (f32::MAX, f32::MAX, 0.0);
            for i in -1..=1 {
                for j in -1..=1 {
                    let (cx, cy) = (gx.floor() as i32 + i, gy.floor() as i32 + j);
                    let seed = (cx as f32 + chance(cx, cy, 21), cy as f32 + chance(cx, cy, 22));
                    let far = (seed.0 - gx).hypot(seed.1 - gy);
                    if far < first {
                        (second, first, own) = (first, far, chance(cx, cy, 23));
                    } else {
                        second = second.min(far);
                    }
                }
            }
            let face = mix(a, b, own * 0.85 + 0.15 * (1.0 - (y + 80.0) / 160.0));
            mix([255.0; 3], face, smooth(0.0, 0.07, second - first))
        }
        Design::Gold | Design::Chrome => {
            let wave = if design == Design::Gold {
                let sheen = (x * 0.8 - y) / 80.0 + 0.25 * noise(x / 60.0, y / 60.0, 3);
                0.5 + 0.5 * (sheen * 4.6 + 0.8).sin() + 0.08 * noise(x / 1.5, y / 40.0, 4)
            } else if y < 6.0 {
                // El cielo reflejado, y el suelo oscuro donde acaba.
                0.35 + 0.65 * smooth(6.0, -80.0, y) + 0.25 * smooth(-20.0, 6.0, y)
            } else {
                0.9 * smooth(2.0, 90.0, y + 0.06 * x * x / 10.0)
            };
            mix(a, b, wave * (1.0 - 0.35 * smooth(50.0, 82.0, away)))
        }
        Design::Galaxy => {
            let spin = away / 60.0;
            let (sin, cos) = spin.sin_cos();
            let (u, v) = (x * cos - y * sin, x * sin + y * cos);
            let dust = smooth(0.38, 0.85, clouds(u / 40.0 + 3.0, v / 22.0, 31)) * (1.25 - away / 90.0);
            let sky = mix(mix(a, b, dust), [255.0, 235.0, 255.0], smooth(26.0, 0.0, away) * 0.8);
            let (i, j) = ((x / 11.0).floor() as i32, (y / 11.0).floor() as i32);
            let place = |seed| 2.5 + 6.0 * chance(i, j, seed);
            let star = (x - i as f32 * 11.0 - place(41)).hypot(y - j as f32 * 11.0 - place(42));
            let bright = if chance(i, j, 43) > 0.6 { smooth(2.2, 0.4, star) } else { 0.0 };
            mix(sky, [255.0; 3], bright)
        }
        Design::Bolt => {
            let bolt =
                [(14.0, -74.0), (-34.0, 10.0), (-4.0, 10.0), (-18.0, 74.0), (40.0, -14.0), (8.0, -14.0), (36.0, -74.0)];
            let near = |d: f32| {
                (0..8).any(|i| {
                    let (sin, cos) = (i as f32 * std::f32::consts::FRAC_PI_4).sin_cos();
                    inside(x + d * cos, y + d * sin, &bolt)
                })
            };
            if inside(x, y, &bolt) {
                b
            } else if near(5.0) {
                [18.0, 17.0, 20.0]
            } else {
                mix(a, b, 0.28 * smooth(60.0, 0.0, (x - 0.3 * -y).abs()) * clouds(x / 14.0, y / 30.0, 51))
            }
        }
        Design::Ink => pick(clouds(x / 38.0 + 2.0, y / 38.0 + 5.0, 64) > 0.5),
        Design::Camouflage => {
            let spots = |seed| clouds(x / 36.0 + seed as f32, y / 28.0, seed);
            if spots(71) > 0.56 {
                b
            } else if spots(72) > 0.55 {
                mix(a, [0.0; 3], 0.5)
            } else if spots(73) > 0.56 {
                mix(a, b, 0.45)
            } else {
                a
            }
        }
        Design::Marble => {
            let vein = 1.0
                - (2.0 * clouds((x + y) / 60.0, (y - x) / 34.0 + 0.8 * clouds(x / 30.0, y / 30.0, 82), 81) - 1.0).abs();
            mix(mix(a, b, 0.25 * clouds(x / 50.0, y / 50.0, 83)), b, smooth(0.86, 1.0, vein) * 0.9)
        }
        _ => crest(design, [a, b], x, y),
    }
}

/// Un escudo sobre un fondo más oscuro.
fn crest(design: Design, [a, b]: [Tone; 2], x: f32, y: f32) -> Tone {
    // Recto por arriba y en punta por abajo. `grow` lo hace más grande por todos los lados.
    let shield = |grow: f32| {
        let half = if y < 0.0 { 1.0 } else { (1.0 - (y / (62.0 + grow)).powi(2)).max(0.0).sqrt() };
        y > -54.0 - grow && y < 62.0 + grow && x.abs() < (46.0 + grow) * half
    };
    if !shield(5.0) {
        return mix(a, [0.0; 3], 0.55);
    }
    if !shield(0.0) {
        return b;
    }
    let on = match design {
        Design::Star => {
            let turn = std::f32::consts::TAU / 10.0;
            let star: [(f32, f32); 10] = std::array::from_fn(|i| {
                let radius = if i % 2 == 0 { 33.0 } else { 13.5 };
                let (sin, cos) = (i as f32 * turn).sin_cos();
                (radius * sin, -3.0 - radius * cos)
            });
            inside(x, y, &star)
        }
        Design::Crown => {
            let crown =
                [(-30.0, 12.0), (-34.0, -24.0), (-16.0, -6.0), (0.0, -34.0), (16.0, -6.0), (34.0, -24.0), (30.0, 12.0)];
            inside(x, y, &crown) || x.abs() < 30.0 && (17.0..25.0).contains(&y)
        }
        Design::Peak => {
            let high = |cx: f32, top: f32, slope: f32| y > top + (x - cx).abs() * slope;
            let snow = |cx: f32, top: f32, slope: f32| high(cx, top, slope) && y < top + 24.0 + 4.0 * (x / 3.5).sin();
            let front = high(12.0, -30.0, 1.15);
            let sun = (x + 24.0).hypot(y + 32.0) < 8.0;
            if front || high(-18.0, -8.0, 1.0) {
                let white = snow(12.0, -30.0, 1.15) || !front && snow(-18.0, -8.0, 1.0);
                return if white { b } else { mix(a, [0.0; 3], if front { 0.45 } else { 0.25 }) };
            }
            sun
        }
        Design::Quarters => (x < 0.0) != (y < -2.0),
        Design::Chevrons => (0..3).any(|i| (0.0..13.0).contains(&(y + 38.0 - 25.0 * i as f32 - 0.6 * x.abs()))),
        Design::Tower => {
            let body = x.abs() < 19.0 && (-18.0..34.0).contains(&y) || x.abs() < 25.0 && (28.0..36.0).contains(&y);
            let top = x.abs() < 26.0 && (-26.0..-14.0).contains(&y);
            let teeth = (-38.0..-24.0).contains(&y) && [-20.5, 0.0, 20.5].iter().any(|c: &f32| (x - c).abs() < 5.8);
            let door = x.abs() < 7.0 && (14.0..36.0).contains(&y) || x.hypot(y - 14.0) < 7.0;
            let window = x.abs() < 2.8 && (-9.0..2.0).contains(&y);
            (body || top || teeth) && !door && !window
        }
        _ => false,
    };
    if on { b } else { a }
}

/// La textura de un diseño: un círculo de borde suave.
fn paint(design: Design, colors: [Rgb; 2]) -> ColorImage {
    let tones = colors.map(|color| color.map(f32::from));
    let unit = 160.0 / SIDE as f32;
    let pixel = |i: usize| {
        let (x, y) = ((i % SIDE) as f32, (i / SIDE) as f32);
        let mut sum = [0.0; 3];
        for (dx, dy) in [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)] {
            let tone = shade(design, tones, (x + dx) * unit - 80.0, (y + dy) * unit - 80.0);
            sum = [0, 1, 2].map(|i| sum[i] + tone[i] / 4.0);
        }
        round(sum, x, y)
    };
    ColorImage::new([SIDE, SIDE], (0..SIDE * SIDE).map(pixel).collect())
}

/// Un punto de la textura, transparente fuera del círculo.
fn round(tone: Tone, x: f32, y: f32) -> Color32 {
    let half = SIDE as f32 / 2.0;
    let seen = (half - (x + 0.5 - half).hypot(y + 0.5 - half)).clamp(0.0, 1.0);
    let [r, g, b] = tone.map(|v| v.round() as u8);
    Color32::from_rgb(r, g, b).gamma_multiply(seen)
}

// --- La imagen propia -------------------------------------------------------------------------

fn stored(folder: &Path) -> PathBuf {
    folder.join("skin.png")
}

/// Abre una imagen PNG o JPG sin fiarse de lo que diga que pesa.
fn open(path: &Path) -> Result<DynamicImage, &'static str> {
    let file = File::open(path).map_err(|_| t("No se pudo abrir el archivo"))?;
    if file.metadata().map_or(u64::MAX, |data| data.len()) > MAX_FILE {
        return Err(t("La imagen pesa demasiado. Como mucho, 25 MB"));
    }
    decode(BufReader::new(file))
}

/// Ni de lo que diga que mide.
fn decode(source: impl BufRead + Seek) -> Result<DynamicImage, &'static str> {
    const BAD: &str = "Ese archivo no es una imagen PNG o JPG que se pueda leer";
    let mut reader = ImageReader::new(source).with_guessed_format().map_err(|_| BAD)?;
    if !matches!(reader.format(), Some(ImageFormat::Png | ImageFormat::Jpeg)) {
        return Err(t(BAD));
    }
    let mut limits = Limits::default();
    limits.max_alloc = Some(300 << 20);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().map_err(|_| BAD)?;
    let (width, height) = decoder.dimensions();
    if width.max(height) > MAX_SIDE {
        return Err(t("La imagen es demasiado grande. Como mucho, 8000 puntos de lado"));
    }
    // Las fotos del móvil vienen tumbadas, con una nota de cómo girarlas.
    let turn = decoder.orientation();
    let mut image = DynamicImage::from_decoder(decoder).map_err(|_| BAD)?;
    if let Ok(turn) = turn {
        image.apply_orientation(turn);
    }
    Ok(image)
}

/// El cuadrado del centro, reducido.
fn reduce(image: &DynamicImage) -> RgbaImage {
    let side = image.width().min(image.height());
    let square = image.crop_imm((image.width() - side) / 2, (image.height() - side) / 2, side, side);
    square.resize_exact(SIDE as u32, SIDE as u32, FilterType::Triangle).into_rgba8()
}

/// Guarda una copia reducida de la imagen elegida. La original no se toca.
pub fn import(from: &Path, folder: &Path) -> Result<(), &'static str> {
    const FAILED: &str = "No se pudo guardar la imagen";
    let image = reduce(&open(from)?);
    fs::create_dir_all(folder).map_err(|_| t(FAILED))?;
    let (path, draft) = (stored(folder), folder.join("skin.nuevo"));
    image.save_with_format(&draft, ImageFormat::Png).map_err(|_| t(FAILED))?;
    fs::rename(draft, path).map_err(|_| t(FAILED))
}

pub fn has_picture(context: &egui::Context) -> bool {
    texture(context, &Wear::new(Design::Picture)).is_some()
}

fn read(path: &Path) -> Option<ColorImage> {
    Some(disc_image(&open(path).ok()?))
}

/// La imagen, reducida a un círculo.
fn disc_image(image: &DynamicImage) -> ColorImage {
    let image = reduce(image);
    let pixel = |(x, y, color): (u32, u32, &image::Rgba<u8>)| {
        // Lo transparente deja ver un fondo claro, no el color del equipo.
        let [r, g, b, alpha] = color.0;
        let tone = mix([236.0; 3], [r, g, b].map(f32::from), f32::from(alpha) / 255.0);
        round(tone, x as f32, y as f32)
    };
    ColorImage::new([SIDE, SIDE], image.enumerate_pixels().map(pixel).collect())
}

/// La portada de una canción, redonda. La da otro programa o un archivo: no es de fiar.
pub fn cover(bytes: &[u8]) -> Option<ColorImage> {
    decode(Cursor::new(bytes)).ok().map(|image| disc_image(&image))
}

#[cfg(test)]
mod tests {
    use nucleo::{
        event::{Action, Event},
        room::Room,
    };

    use super::*;

    #[test]
    fn cada_diseno_llena_el_disco_y_no_se_parece_a_otro() {
        let mut seen: Vec<(&str, ColorImage)> = Vec::new();
        for (design, _, name, family, _) in DESIGNS.into_iter().filter(|(.., family, _)| *family != Family::Picture) {
            let image = paint(design, design.colors());
            let at = |x: usize, y: usize| image.pixels()[y * SIDE + x];
            assert_eq!([at(0, 0), at(SIDE - 1, SIDE - 1)].map(|c| c.a()), [0, 0], "{name}");
            assert_eq!([at(SIDE / 2, 3), at(SIDE / 2, SIDE / 2), at(3, SIDE / 2)].map(|c| c.a()), [255; 3], "{name}");
            let different = |other: &ColorImage| {
                image.pixels().iter().zip(other.pixels()).filter(|(a, b)| a != b).count() > SIDE * SIDE / 20
            };
            assert!(seen.iter().all(|(_, other)| different(other)), "{name}");
            // Los dos colores se usan, y cambiarlos cambia el dibujo.
            for i in 0..2 {
                let mut colors = design.colors();
                colors[i] = [0, 255, 0];
                let other = paint(design, colors);
                let changed = image.pixels().iter().zip(other.pixels()).filter(|(a, b)| a != b).count();
                assert!(changed > SIDE * SIDE / 40, "{name}, color {i}: {changed}");
            }
            assert_ne!(family, Family::Picture);
            seen.push((name, image));
        }
    }

    fn players() -> Room {
        let mut room = Room::new("".into());
        for (id, team) in [(1, Team::Red), (2, Team::Red), (3, Team::Blue)] {
            for action in [
                Action::Join { id, name: Some("x".into()), flag: None, avatar: Some("7".into()) },
                Action::SetTeam { player: id, team },
            ] {
                room.apply(Event { by: 0, action }, &mut ());
            }
        }
        room
    }

    #[test]
    fn la_llevo_yo_y_los_equipos_solo_si_se_pide() {
        let mut room = players();
        let mut wardrobe = Wardrobe { own: Some(Wear::new(Design::Lava)), number: "10".into(), ..Wardrobe::default() };
        let of = |wardrobe: &Wardrobe, room: &Room, id: i32, dressed: bool| {
            let worn = wardrobe.worn(room.player(id).unwrap(), id == 1, dressed, "7");
            worn.map(|worn| (worn.wear.design, worn.letters))
        };
        assert_eq!(of(&wardrobe, &room, 1, false), Some((Design::Lava, "10".into())));
        assert_eq!([2, 3].map(|id| of(&wardrobe, &room, id, false)), [None, None]);
        assert_eq!(of(&Wardrobe::default(), &room, 1, false), None);
        wardrobe.dress_teams = true;
        assert_eq!(of(&wardrobe, &room, 1, false), Some((Design::Lava, "10".into())));
        assert_eq!(of(&wardrobe, &room, 2, false), Some((Design::Stripes, "7".into())));
        assert_eq!(of(&wardrobe, &room, 3, false), Some((Design::Wine, "7".into())));
        // Si la sala viste al equipo o pone un avatar, manda ella, salvo que se diga otra cosa.
        assert_eq!([1, 2].map(|id| of(&wardrobe, &room, id, true)), [None, None]);
        room.players.iter_mut().for_each(|p| p.room_avatar = Some("C".into()));
        assert_eq!(of(&wardrobe, &room, 1, false), Some((Design::Lava, "7".into())));
        wardrobe.over_room = true;
        assert_eq!(of(&wardrobe, &room, 1, true), Some((Design::Lava, "10".into())));
        assert_eq!(of(&wardrobe.without_own(), &room, 1, true), Some((Design::Stripes, "7".into())));
        wardrobe.own = Some(Wear::new(Design::Star));
        assert_eq!(of(&wardrobe, &room, 1, true), Some((Design::Star, String::new())));
    }

    #[test]
    fn se_guarda_y_un_archivo_danado_no_lo_estropea() {
        let mut wardrobe = Wardrobe {
            own: Some(Wear { colors: [[1, 2, 3], [4, 5, 6]], numbered: false, ..Wear::new(Design::Ice) }),
            dress_teams: true,
            number: "ñ9".into(),
            over_room: true,
            ..Wardrobe::default()
        };
        wardrobe.teams[1] = Wear::new(Design::Picture);
        assert_eq!(Wardrobe::read(&wardrobe.write()), wardrobe);
        let odd = json!({ "propia": { "diseno": "otra" }, "equipos": [{ "diseno": "lava", "colores": 3 }], "numero": "1234" });
        let read = Wardrobe::read(&odd);
        assert_eq!((read.own, read.teams[0].clone(), read.number.as_str()), (None, Wear::new(Design::Lava), "12"));
        assert_eq!(Wardrobe::read(&Value::Null), Wardrobe::default());
    }

    #[test]
    fn se_pinta_un_diseno_por_imagen() {
        let context = egui::Context::default();
        let [one, other] = [Design::Lava, Design::Gold].map(Wear::new);
        let mut seen = Vec::new();
        for _ in 0..2 {
            let mut frame = [false; 2];
            let mut output = context.run_ui(egui::RawInput::default(), |ui| {
                frame = [&one, &other].map(|wear| texture(ui.ctx(), wear).is_some());
            });
            output.textures_delta.clear();
            seen.push(frame);
        }
        assert_eq!(seen, [[true, false], [true, true]]);
    }

    #[test]
    fn la_imagen_se_recorta_y_lo_que_no_vale_no_borra_la_que_habia() {
        let folder = std::env::temp_dir().join(format!("skins-prueba-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        // Roja en el centro y verde a los lados, que se recortan.
        let wide = RgbaImage::from_fn(900, 300, |x, _| {
            image::Rgba(if (300..600).contains(&x) { [255, 0, 0, 255] } else { [0, 255, 0, 255] })
        });
        for name in ["a.png", "a.jpg"] {
            let from = folder.join(name);
            DynamicImage::from(wide.clone()).into_rgb8().save(&from).unwrap();
            import(&from, &folder).unwrap();
            let image = read(&stored(&folder)).unwrap();
            assert!(image.pixels().iter().filter(|p| p.a() == 255).all(|p| p.r() > 200 && p.g() < 60), "{name}");
        }
        let before = fs::read(stored(&folder)).unwrap();
        let bytes = fs::read(folder.join("a.png")).unwrap();
        // Dice medir 60000 puntos de lado.
        let mut huge = bytes.clone();
        huge[16..24].copy_from_slice(&[0, 0, 0xea, 0x60, 0, 0, 0xea, 0x60]);
        for (name, bytes) in [
            ("texto.png", b"hola".as_slice()),
            ("corta.png", &bytes[..60]),
            ("gif.png", b"GIF89a"),
            ("grande.png", &huge),
        ] {
            fs::write(folder.join(name), bytes).unwrap();
            assert!(import(&folder.join(name), &folder).is_err(), "{name}");
        }
        assert!(import(&folder.join("no-existe.png"), &folder).is_err());
        assert_eq!(fs::read(stored(&folder)).unwrap(), before);
        fs::remove_dir_all(folder).unwrap();
    }
}
