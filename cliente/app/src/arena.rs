//! El estadio en tres dimensiones: una opción del modo experimental. Solo DLSS 5 va con clave.
//!
//! Aquí se decide qué hay y dónde; `engine` lo dibuja y `neural` le pasa la imagen a DLSS 5. Todo se ve donde está
//! de verdad: la perspectiva del suelo es la misma que la del modo experimental.

mod camera;
mod engine;
mod figure;
mod neural;
mod venue;

use std::{
    collections::HashMap,
    f32::consts::{PI, TAU},
    sync::Arc,
};

use egui::{Color32, Painter, Pos2, Rect, Vec2 as Size, vec2 as size};
use idiomas::t;
use nucleo::stadium::Stadium;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::settings::{flag, number};

pub use camera::{Director, Shoot, VIEWS, View};
pub use engine::{broken, fit, old, ready, tidy};
pub use figure::{Bone, Dress, Figure, HEAD, Pose, bones, person_of};
pub use neural::{State, state};
pub use venue::{VENUES, Venue};

/// Lo alto que es un jugador, en unidades del mapa.
pub const TALL: f32 = 12.0;
/// Lo alta que es una portería. La pelota nunca se levanta: es solo para que lo parezca.
pub const POST: f32 = 30.0;
/// Más filas de grada no se ven, y más público no aporta nada.
const ROWS: u16 = 14;
const MAX_CROWD: usize = 7000;
/// La huella de la clave. La clave no está en el código.
const KEY: [u8; 32] = [
    0x1f, 0x21, 0x85, 0xa7, 0x45, 0xa8, 0x70, 0x0f, 0x40, 0xb9, 0x8c, 0xba, 0x97, 0x9e, 0xa9, 0xbf, 0xa0, 0x90, 0x4e,
    0x99, 0x02, 0x3d, 0x6f, 0x0d, 0xa9, 0x56, 0x1b, 0xac, 0x0e, 0x24, 0x3d, 0x61,
];

/// Lo que se elige de esta opción.
#[derive(Debug, Clone, PartialEq)]
pub struct Extra {
    pub key: String,
    pub stadium: bool,
    pub venue: Venue,
    pub neural: bool,
    pub style: u8,
    pub force: f32,
    /// Se juega con muñecos en vez de con fichas.
    pub people: bool,
    pub view: View,
    /// El campo en pequeño, con las cámaras que no lo enseñan entero.
    pub map: bool,
    /// Con las cámaras que giran, arriba es hacia delante.
    pub steer: bool,
    pub quality: Quality,
}

/// Lo que se le pide a la tarjeta gráfica.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Quality {
    Low,
    #[default]
    Medium,
    High,
}

/// Cada calidad, cómo se guarda y cómo se llama.
pub const QUALITIES: [(Quality, &str, &str); 3] =
    [(Quality::Low, "ligera", "Ligera"), (Quality::Medium, "media", "Media"), (Quality::High, "maxima", "Máxima")];

impl Quality {
    fn pick<T>(self, [low, medium, high]: [T; 3]) -> T {
        match self {
            Self::Low => low,
            Self::Medium => medium,
            Self::High => high,
        }
    }

    /// Parte de la pantalla a la que se dibuja, por lado.
    fn share(self) -> f32 {
        self.pick([0.72, 1.0, 1.0])
    }

    /// Muestras por punto, para los bordes.
    fn samples(self) -> i32 {
        self.pick([2, 4, 8])
    }

    /// Lado de cada mapa de sombras, cuántas veces se mira y cuántos focos hacen sombra.
    fn shadow(self) -> [i32; 3] {
        self.pick([[1024, 4, 2], [2048, 8, 4], [3072, 14, 4]])
    }

    /// Briznas por lado delante de las cámaras bajas, y lo que mide cada hueco.
    fn grass(self) -> (i32, f32) {
        self.pick([(0, 1.0), (230, 2.6), (420, 1.9)])
    }

    /// Parte del público que va al campo.
    fn crowd(self) -> f32 {
        self.pick([0.5, 1.0, 1.0])
    }

    /// Desde qué alto en pantalla lleva un muñeco todo el detalle, en puntos.
    fn detail(self) -> f32 {
        self.pick([f32::INFINITY, 120.0, 40.0])
    }
}

impl Default for Extra {
    fn default() -> Self {
        Self {
            key: String::new(),
            stadium: false,
            venue: Venue::Original,
            neural: false,
            style: 0,
            force: 1.0,
            people: false,
            view: View::Classic,
            map: true,
            steer: true,
            quality: Quality::Medium,
        }
    }
}

impl Extra {
    /// Si la clave de DLSS 5 es buena. Los guiones, los espacios y las mayúsculas dan igual.
    pub fn unlocked(&self) -> bool {
        let clean: String = self.key.chars().filter(char::is_ascii_alphanumeric).collect();
        !clean.is_empty() && Sha256::digest(clean.to_ascii_uppercase().as_bytes())[..] == KEY
    }

    pub fn read(value: &Value) -> Self {
        let key = value["clave"].as_str().unwrap_or_default().chars().take(40).collect();
        let mut extra = Self { key, ..Self::default() };
        flag(&value["estadio"], &mut extra.stadium);
        extra.venue = value["sede"].as_str().map_or(Venue::Original, Venue::read);
        flag(&value["dlss"], &mut extra.neural);
        number(&value["fuerza"], &mut extra.force, &(0.0..=1.0));
        extra.style = value["estilo"].as_u64().map_or(0, |style| style.min(2) as u8);
        flag(&value["munecos"], &mut extra.people);
        flag(&value["minimapa"], &mut extra.map);
        flag(&value["girar_teclas"], &mut extra.steer);
        extra.view = value["camara"].as_str().map_or(View::Classic, View::read);
        let quality = QUALITIES.iter().find(|(_, key, _)| value["calidad"] == *key);
        extra.quality = quality.map_or(Quality::Medium, |(quality, ..)| *quality);
        extra
    }

    pub fn write(&self) -> Value {
        json!({
            "clave": self.key,
            "estadio": self.stadium,
            "sede": self.venue.key(),
            "dlss": self.neural,
            "estilo": self.style,
            "fuerza": self.force,
            "munecos": self.people,
            "camara": self.view.key(),
            "minimapa": self.map,
            "girar_teclas": self.steer,
            "calidad": QUALITIES[self.quality as usize].1,
        })
    }
}

/// De qué está hecho cada cosa. El número es el que entiende `scene.frag`.
#[derive(Clone, Copy)]
pub enum Matter {
    Ground = 0,
    Paint = 1,
    Plastic = 2,
    Metal = 3,
    Board = 4,
    Concrete = 6,
    Cloth = 8,
    Person = 9,
    Lamp = 10,
    Glow = 11,
    Seat = 12,
    Boxes = 13,
    Shell = 14,
    Roof = 15,
    /// Tiene luz propia, y más de noche.
    Shine = 16,
    // El 17 es un muñeco y el 18, una brizna.
}

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Point {
    pub at: [f32; 3],
    pub normal: [f32; 3],
    pub color: [f32; 4],
    /// Dos medidas propias de cada material, qué material es y un número distinto para cada cosa.
    pub extra: [f32; 4],
}

/// Triángulos sueltos.
#[derive(Debug, Default, Clone)]
pub struct Solid(pub Vec<Point>);

type P3 = [f32; 3];

fn add(a: P3, b: P3) -> P3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn sub(a: P3, b: P3) -> P3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn times(a: P3, k: f32) -> P3 {
    a.map(|v| v * k)
}
fn dot(a: P3, b: P3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: P3, b: P3) -> P3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn unit(a: P3) -> P3 {
    times(a, 1.0 / dot(a, a).sqrt().max(1e-6))
}
fn up(at: Size, height: f32) -> P3 {
    [at.x, at.y, height]
}

/// El color como lo suma la luz, no como se guarda.
pub fn linear(color: Color32) -> [f32; 4] {
    egui::Rgba::from(color.to_opaque()).to_array()
}

impl Solid {
    fn quad(&mut self, corners: [P3; 4], normal: P3, color: [f32; 4], uv: [[f32; 2]; 4], matter: Matter, phase: f32) {
        for i in [0, 1, 2, 0, 2, 3] {
            let extra = [uv[i][0], uv[i][1], matter as u8 as f32, phase];
            self.0.push(Point { at: corners[i], normal, color, extra });
        }
    }

    fn flat(&mut self, corners: [P3; 4], color: [f32; 4], matter: Matter) {
        let normal = unit(cross(sub(corners[1], corners[0]), sub(corners[2], corners[0])));
        self.quad(corners, normal, color, [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]], matter, 0.0);
    }

    /// Una caja con el suelo en `low`, girada para mirar hacia `along`.
    fn block(&mut self, low: P3, along: Size, half: Size, height: f32, color: [f32; 4], matter: Matter) {
        let (a, b) = (along.normalized() * half.x, along.normalized().rot90() * half.y);
        let corner = |x: f32, y: f32, z: f32| add(low, up(a * x + b * y, z));
        let ring = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
        self.flat(ring.map(|(x, y)| corner(x, y, height)), color, matter);
        for i in 0..4 {
            let ((ax, ay), (bx, by)) = (ring[i], ring[(i + 1) % 4]);
            let out = unit(sub(corner((ax + bx) / 2.0, (ay + by) / 2.0, 0.0), low));
            let corners = [corner(ax, ay, 0.0), corner(bx, by, 0.0), corner(bx, by, height), corner(ax, ay, height)];
            self.quad(corners, out, color, [[0.0; 2]; 4], matter, 0.0);
        }
    }

    /// Un tubo de un punto a otro.
    pub fn tube(&mut self, [from, to]: [P3; 2], radius: f32, sides: u8, color: [f32; 4], matter: Matter) {
        let along = unit(sub(to, from));
        let u = unit(cross(along, if along[2].abs() < 0.9 { [0.0, 0.0, 1.0] } else { [1.0, 0.0, 0.0] }));
        let v = cross(along, u);
        let side = |i: u8| {
            let (sin, cos) = (f32::from(i) / f32::from(sides) * TAU).sin_cos();
            add(times(u, cos), times(v, sin))
        };
        for i in 0..sides {
            let (a, b) = (side(i), side((i + 1) % sides));
            let point = |end: P3, n: P3| Point {
                at: add(end, times(n, radius)),
                normal: n,
                color,
                extra: [0.0, 0.0, matter as u8 as f32, 0.0],
            };
            let ring = [point(from, a), point(from, b), point(to, b), point(to, a)];
            self.0.extend([0, 1, 2, 0, 2, 3].map(|i| ring[i]));
        }
    }

    /// Una línea pintada en el suelo.
    pub fn stripe(&mut self, points: &[Size], width: f32, height: f32, color: [f32; 4], matter: Matter) {
        for pair in points.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            let along = b - a;
            if !along.is_finite() || along.length() < 1e-3 || along.length() > 2e4 {
                continue;
            }
            // Se alarga un poco para que los tramos de una curva no dejen huecos.
            let (ahead, side) = (along.normalized() * width * 0.2, along.normalized().rot90() * width / 2.0);
            let corners = [a - ahead - side, b + ahead - side, b + ahead + side, a - ahead + side];
            let uv = [[0.0, -1.0], [0.0, -1.0], [0.0, 1.0], [0.0, 1.0]];
            self.quad(corners.map(|p| up(p, height)), [0.0, 0.0, 1.0], color, uv, matter, 0.0);
        }
    }

    /// Una pared fina que sube del suelo.
    pub fn wall(&mut self, points: &[Size], width: f32, height: f32, color: [f32; 4]) {
        for pair in points.windows(2) {
            let along = pair[1] - pair[0];
            if along.is_finite() && (1e-3..2e4).contains(&along.length()) {
                let middle = up((pair[0] + pair[1]) / 2.0, 0.0);
                let half = size(along.length() / 2.0 + width * 0.2, width / 2.0);
                self.block(middle, along, half, height, color, Matter::Plastic);
            }
        }
    }

    /// Un hilo que siempre enseña su ancho a la cámara.
    pub fn thread(&mut self, [a, b]: [P3; 2], width: f32, eye: P3, color: [f32; 4], matter: Matter) {
        let middle = times(add(a, b), 0.5);
        let side = times(unit(cross(sub(b, a), sub(eye, middle))), width / 2.0);
        let corners = [sub(a, side), sub(b, side), add(b, side), add(a, side)];
        self.quad(corners, unit(sub(eye, middle)), color, [[0.0; 2]; 4], matter, 0.0);
    }
}

/// Un aficionado: dónde está, hacia dónde mira, de qué va vestido y un número para que no se muevan todos a la vez.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fan {
    pub at: [f32; 4],
    pub dress: [f32; 4],
}

/// Una serie de números que siempre sale igual.
struct Dice(u32);

impl Dice {
    fn roll(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (self.0 >> 8) as f32 / (1_u32 << 24) as f32
    }
}

/// Lo que no cambia mientras no cambie el mapa.
#[derive(Default)]
pub struct Set {
    pub solid: Solid,
    /// Gradas altas y techos: se ven, pero no echan sombra en el campo.
    pub high: Solid,
    /// Lo que quedaría entre la cámara y el campo. En la partida no se dibuja.
    pub front: Solid,
    pub crowd: Vec<Fan>,
    pub crowd_front: Vec<Fan>,
    pub lamps: [P3; 4],
    /// Media cancha y media zona de juego, sin contar lo de fuera.
    pub field: Size,
    pub bounds: Size,
}

/// Una medida del mapa que puede venir imposible.
fn sane(value: f64) -> f32 {
    if value.is_finite() { value.clamp(0.0, 6000.0) as f32 } else { 0.0 }
}

/// Media zona de juego, media cancha, y si la cancha se sabe o se supone.
fn measures(stadium: &Stadium) -> (Size, Size, bool) {
    let background = &stadium.background;
    let whole = size(sane(stadium.width).max(120.0), sane(stadium.height).max(80.0));
    let drawn = size(sane(background.width), sane(background.height));
    let known = matches!(background.kind, 1 | 2) && drawn.min_elem() > 0.0;
    (whole, if known { drawn.min(whole) } else { whole }, known)
}

/// Media cancha.
pub fn field(stadium: &Stadium) -> Size {
    measures(stadium).1
}

/// El estadio de alrededor. Nada de esto llega a donde se juega.
pub fn build(stadium: &Stadium, teams: [Color32; 2], venue: Venue) -> Set {
    let background = &stadium.background;
    let (whole, field, known) = measures(stadium);
    // Los jugadores pueden salir de la cancha: nada de adorno antes de esto.
    let bounds = whole.max(field + size(70.0, 45.0)) + size(14.0, 14.0);
    let mut set = Set { field, bounds, ..Set::default() };
    let far = bounds.max_elem() * 8.0 + 9000.0;
    let ground = [size(-far, -far), size(far, -far), size(far, far), size(-far, far)].map(|p| up(p, 0.0));
    set.solid.flat(ground, [1.0; 4], Matter::Ground);
    let reach = field.max_elem();
    let height = (230.0 + reach * 0.62).max(venue::height(venue));
    set.lamps = [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)]
        .map(|(x, y)| [x * (bounds.x * 0.86 + 150.0), y * (bounds.y + 230.0), height]);
    boards(&mut set.solid, bounds);
    let mut dice = Dice(77);
    if !venue::raise(&mut set, venue, bounds, teams, &mut dice) {
        stands(&mut set, bounds, teams, &mut dice);
        for lamp in set.lamps {
            tower(&mut set.solid, lamp);
        }
    }
    if known && background.kind == 1 {
        corners(&mut set.solid, field, sane(background.corner_radius), teams);
    }
    benches(&mut set.solid, bounds, teams);
    press(&mut set, bounds, &mut dice);
    flags(&mut set, bounds, teams, &mut dice);
    set
}

/// Las vallas de anuncios, con luz propia.
fn boards(solid: &mut Solid, bounds: Size) {
    const HIGH: f32 = 19.0;
    let Size { x: w, y: h } = bounds;
    let sides = [
        (size(-w, -h), size(w, -h), size(0.0, 1.0)),
        (size(w, h), size(-w, h), size(0.0, -1.0)),
        (size(-w, h), size(-w, -h), size(1.0, 0.0)),
        (size(w, -h), size(w, h), size(-1.0, 0.0)),
    ];
    for (i, (from, to, inside)) in (0_u8..).zip(sides) {
        let long = (to - from).length();
        // Se inclinan un poco hacia atrás, como las de verdad.
        let lean = inside * -4.0;
        let corners = [up(from, 1.5), up(to, 1.5), up(to + lean, HIGH), up(from + lean, HIGH)];
        let uv = [[0.0, 0.0], [long, 0.0], [long, HIGH], [0.0, HIGH]];
        solid.quad(corners, unit([inside.x, inside.y, 0.22]), [1.0; 4], uv, Matter::Board, f32::from(i));
        let (middle, along) = ((from + to) / 2.0 - inside * 6.0, to - from);
        solid.block(up(middle, 0.0), along, size(long / 2.0, 1.6), HIGH, [0.02, 0.022, 0.026, 1.0], Matter::Plastic);
    }
}

/// Gradas por los cuatro lados y el público que las llena.
fn stands(set: &mut Set, bounds: Size, teams: [Color32; 2], dice: &mut Dice) {
    const DEEP: f32 = 15.0;
    const STEP: f32 = 8.0;
    let gap = 46.0;
    let teams = teams.map(linear);
    let concrete = [0.13, 0.135, 0.15, 1.0];
    let long = 4.0 * (bounds.x + bounds.y) * f32::from(ROWS);
    let spacing = (long / MAX_CROWD as f32).max(9.5);
    for (inside, half, away) in [
        (size(0.0, 1.0), bounds.x, bounds.y),
        (size(0.0, -1.0), bounds.x, bounds.y),
        (size(1.0, 0.0), bounds.y, bounds.x),
        (size(-1.0, 0.0), bounds.y, bounds.x),
    ] {
        let along = inside.rot90();
        for row in 0..ROWS {
            let r = f32::from(row);
            let (back, height) = (away + gap + r * DEEP, 14.0 + r * STEP);
            // Las esquinas quedan abiertas: ahí van los focos.
            let half = half * 0.97 + r * 2.0;
            let middle = inside * -(back + DEEP / 2.0);
            set.solid.block(up(middle, 0.0), along, size(half, DEEP / 2.0), height, concrete, Matter::Concrete);
            let seats = (half * 2.0 / spacing) as u32;
            for seat in 0..seats {
                let place = -half + (seat as f32 + 0.5) * spacing;
                // Escaleras cada poco, y algún sitio vacío.
                if (place / 118.0).rem_euclid(1.0) < 0.11 || dice.roll() < 0.06 {
                    continue;
                }
                let at = middle + along * (place + (dice.roll() - 0.5) * 2.0) + inside * (dice.roll() * 3.0 - 1.5);
                let side = usize::from(at.x > (dice.roll() - 0.5) * 160.0);
                let tone = 0.25 + dice.roll() * 0.5;
                let plain = [[0.55, 0.55, 0.52], [0.05, 0.06, 0.08], [0.16, 0.2, 0.3], [0.3, 0.24, 0.17]];
                let color = if dice.roll() < 0.55 {
                    [teams[side][0], teams[side][1], teams[side][2]].map(|v| v * (0.45 + tone * 0.7))
                } else {
                    plain[(dice.roll() * 3.99) as usize].map(|v| v * (0.6 + tone))
                };
                let phase = if side == 0 { dice.roll() } else { 1.0 + dice.roll() * 0.999 };
                set.crowd.push(Fan {
                    at: [at.x, at.y, height, inside.angle()],
                    dress: [color[0], color[1], color[2], phase],
                });
            }
        }
        let back = inside * -(away + gap + f32::from(ROWS) * DEEP + 5.0);
        let top = 14.0 + f32::from(ROWS) * STEP + 24.0;
        set.solid.block(up(back, 0.0), along, size(half, 4.0), top, [0.09, 0.1, 0.12, 1.0], Matter::Concrete);
    }
}

fn tower(solid: &mut Solid, [x, y, z]: P3) {
    let steel = [0.35, 0.37, 0.4, 1.0];
    let inside = -size(x, y).normalized();
    let foot = size(x, y) - inside * 20.0;
    solid.tube([up(foot, 0.0), up(foot, z)], 6.0, 10, steel, Matter::Metal);
    let (side, back) = (inside.rot90(), up(foot + inside * 6.0, z));
    for row in 0..4_u8 {
        for column in 0..6_u8 {
            let at = add(back, up(side * (f32::from(column) - 2.5) * 12.0, (f32::from(row) - 1.5) * 12.0));
            let (a, b) = (up(side * 5.0, 0.0), up(inside * 1.5, 5.0));
            let corners = [sub(sub(at, a), b), add(sub(at, b), a), add(add(at, a), b), sub(add(at, b), a)];
            let normal = unit([inside.x, inside.y, -0.9]);
            solid.quad(corners, normal, [1.0, 0.95, 0.85, 1.0], [[0.0; 2]; 4], Matter::Lamp, 0.0);
        }
    }
}

/// Un banderín en cada esquina, por fuera de las líneas.
fn corners(solid: &mut Solid, field: Size, round: f32, teams: [Color32; 2]) {
    let inset = round * (1.0 - std::f32::consts::FRAC_1_SQRT_2);
    for (x, y) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
        let foot = size(x * (field.x - inset + 5.0), y * (field.y - inset + 5.0));
        solid.tube([up(foot, 0.0), up(foot, 34.0)], 0.7, 8, [0.85, 0.85, 0.8, 1.0], Matter::Plastic);
        let color = linear(teams[usize::from(x > 0.0)]);
        // La tela, en tiras para que ondee.
        for i in 0..6_u8 {
            let (a, b) = (f32::from(i) / 6.0, f32::from(i + 1) / 6.0);
            let at = |share: f32, z: f32| up(foot + size(x * share * 16.0, 0.0), z);
            let corners = [at(a, 24.0 + a * 4.0), at(b, 24.0 + b * 4.0), at(b, 34.0 - b * 4.0), at(a, 34.0 - a * 4.0)];
            let uv = [[a, 0.0], [b, 0.0], [b, 1.0], [a, 1.0]];
            solid.quad(corners, [0.0, 1.0, 0.0], color, uv, Matter::Cloth, x + y * 0.5);
        }
    }
}

/// Fotógrafos detrás de cada portería y cámaras de televisión en la banda.
fn press(set: &mut Set, bounds: Size, dice: &mut Dice) {
    let dark = [0.02, 0.022, 0.026, 1.0];
    for side in [-1.0, 1.0] {
        for i in 0..14_u8 {
            let y = (f32::from(i) - 6.5) * 17.0 + dice.roll() * 7.0;
            if y.abs() > bounds.y - 12.0 {
                continue;
            }
            let at = size(side * (bounds.x + 19.0), y);
            let dress = [0.75, 0.34 + dice.roll() * 0.1, 0.05, dice.roll()];
            set.crowd.push(Fan { at: [at.x, at.y, 0.0, if side > 0.0 { PI } else { 0.0 }], dress });
            let lens = at - size(side * 5.0, 0.0);
            set.solid.block(up(lens, 9.0), size(1.0, 0.0), size(3.2, 1.0), 2.0, dark, Matter::Plastic);
        }
        for x in [-0.62, 0.0, 0.62] {
            let foot = size(bounds.x * x, side * (bounds.y + 20.0));
            for leg in 0..3_u8 {
                let out = Size::angled(f32::from(leg) * TAU / 3.0) * 6.0;
                set.solid.tube([up(foot + out, 0.0), up(foot, 17.0)], 0.7, 6, [0.3, 0.3, 0.32, 1.0], Matter::Metal);
            }
            set.solid.block(up(foot, 17.0), size(0.0, 1.0), size(7.0, 3.0), 6.0, dark, Matter::Plastic);
            set.solid.block(
                up(foot - size(0.0, side * 10.0), 18.0),
                size(0.0, 1.0),
                size(3.0, 2.2),
                4.0,
                dark,
                Matter::Metal,
            );
            let dress = [0.05, 0.06, 0.09, dice.roll()];
            set.crowd.push(Fan { at: [foot.x, foot.y + side * 11.0, 0.0, -side * PI / 2.0], dress });
        }
    }
}

/// Banderas grandes entre el público.
fn flags(set: &mut Set, bounds: Size, teams: [Color32; 2], dice: &mut Dice) {
    // Entre los que están sentados al fondo o a los lados, y no muy arriba.
    let near = |fan: &&Fan| (13.0..90.0).contains(&fan.at[2]) && fan.at[1] < bounds.y * 0.7;
    let seats: Vec<Fan> = set.crowd.iter().filter(near).copied().collect();
    if seats.is_empty() {
        return;
    }
    let solid = &mut set.solid;
    for _ in 0..26_u8 {
        let [x, y, high, _] = seats[((dice.roll() * seats.len() as f32) as usize).min(seats.len() - 1)].at;
        let foot = size(x, y);
        let mut color = linear(teams[usize::from(foot.x > 0.0)]);
        if dice.roll() < 0.3 {
            color = [0.8, 0.8, 0.78, 1.0];
        }
        solid.tube([up(foot, high), up(foot, high + 38.0)], 0.6, 6, [0.5, 0.45, 0.35, 1.0], Matter::Plastic);
        let phase = dice.roll() * 7.0;
        for strip in 0..8_u8 {
            let (a, b) = (f32::from(strip) / 8.0, f32::from(strip + 1) / 8.0);
            let at = |share: f32, z: f32| up(foot + size(share * 30.0, 0.0), high + z);
            let uv = [[a, 0.0], [b, 0.0], [b, 1.0], [a, 1.0]];
            let corners = [at(a, 19.0), at(b, 19.0), at(b, 38.0), at(a, 38.0)];
            solid.quad(corners, [0.0, 1.0, 0.0], color, uv, Matter::Cloth, phase);
        }
    }
}

/// Los banquillos, al fondo y a cada lado del centro.
fn benches(solid: &mut Solid, bounds: Size, teams: [Color32; 2]) {
    for (x, team) in [(-1.0, teams[0]), (1.0, teams[1])] {
        let middle = size(x * (bounds.x * 0.32).clamp(70.0, 400.0), -bounds.y - 23.0);
        let along = size(1.0, 0.0);
        solid.block(up(middle, 0.0), along, size(44.0, 9.0), 2.0, [0.1, 0.1, 0.11, 1.0], Matter::Concrete);
        let mut roof = linear(team);
        roof.iter_mut().take(3).for_each(|v| *v *= 0.5);
        solid.block(up(middle - size(0.0, 7.0), 2.0), along, size(44.0, 1.0), 22.0, roof, Matter::Plastic);
        solid.block(up(middle - size(0.0, 1.0), 24.0), along, size(45.0, 8.0), 1.6, roof, Matter::Plastic);
        for seat in 0..8_u8 {
            let at = middle + size((f32::from(seat) - 3.5) * 10.0, -2.0);
            solid.block(up(at, 2.0), along, size(3.6, 3.2), 6.0, linear(team), Matter::Plastic);
        }
    }
}

/// Las letras de las vallas: cada una, cinco por siete puntos.
const LETTERS: [(char, [u8; 7]); 9] = [
    ('P', [0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000]),
    ('D', [0b11110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b11110]),
    ('H', [0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001]),
    ('A', [0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001]),
    ('X', [0b10001, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b10001]),
    ('L', [0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111]),
    ('U', [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110]),
    ('I', [0b01110, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110]),
    (' ', [0; 7]),
];

/// El texto de las vallas, en puntos encendidos o apagados.
fn sign(text: &str) -> (usize, Vec<u8>) {
    let rows: Vec<_> =
        text.chars().filter_map(|c| LETTERS.iter().find(|(letter, _)| *letter == c)).map(|(_, rows)| rows).collect();
    let width = rows.len() * 6;
    let dot = |x: usize, y: usize| x % 6 < 5 && rows[x / 6][y] >> (4 - x % 6) & 1 == 1;
    (width, (0..7).flat_map(|y| (0..width).map(move |x| (x, y))).map(|(x, y)| u8::from(dot(x, y)) * 255).collect())
}

/// Desde dónde se mira. En el suelo coincide punto por punto con la cámara del modo experimental.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Eye {
    pub center: Pos2,
    pub camera: Size,
    pub scale: f32,
    pub distance: f32,
    pub sin: f32,
    pub cos: f32,
    /// Lo que se ha girado alrededor del centro. En la partida, nada.
    pub turn: f32,
}

pub type Matrix = [f32; 16];

impl Eye {
    /// Una dirección del campo, vista desde donde está la cámara.
    fn turned(&self, v: Size) -> Size {
        let (sin, cos) = self.turn.sin_cos();
        size(v.x * cos + v.y * sin, v.y * cos - v.x * sin)
    }

    /// Más cerca que esto no se ve nada.
    fn close(&self) -> f32 {
        // Las cámaras bajas tienen cosas muy cerca.
        self.distance * 0.12 * (self.cos * 1.3).clamp(0.02, 1.0)
    }

    /// Lo lejos que está algo por delante de la cámara. Si queda detrás, menos de cero.
    pub fn ahead(&self, point: Size, height: f32) -> f32 {
        self.distance - self.turned(point - self.camera).y * self.sin - height * self.cos
    }

    pub fn at(&self, point: Size, height: f32) -> Pos2 {
        let away = self.turned(point - self.camera);
        let zoom = self.distance / self.ahead(point, height).max(self.close() * 0.83);
        self.center + size(away.x, away.y * self.cos - height * self.sin) * self.scale * zoom
    }

    /// Lo que se agranda algo a esa altura.
    pub fn len(&self, value: f32, point: Size, height: f32) -> f32 {
        value * self.scale * self.distance / self.ahead(point, height).max(self.close() * 0.83)
    }

    pub fn place(&self) -> P3 {
        let (sin, cos) = self.turn.sin_cos();
        up(self.camera + size(-sin, cos) * self.distance * self.sin, self.distance * self.cos)
    }

    /// Por filas, y con la fila de arriba primero, como la quiere Direct3D.
    pub fn matrix(&self, screen: Rect) -> Matrix {
        let (near, far) = (self.close(), self.distance * 5.0 + 9000.0);
        let share = (self.center - screen.min) / screen.size() * 2.0 - size(1.0, 1.0);
        let k = size(2.0, 2.0) * self.scale * self.distance / screen.size();
        // Lo lejos que está cada punto, como una fila más.
        let Size { x: cx, y: cy } = self.camera;
        let (sin, cos) = self.turn.sin_cos();
        let ahead = cy * cos - cx * sin;
        let deep = [sin * self.sin, -cos * self.sin, -self.cos, self.distance + ahead * self.sin];
        let row =
            |own: [f32; 4], share: f32, k: f32| -> [f32; 4] { std::array::from_fn(|i| own[i] * k + deep[i] * share) };
        let x = row([cos, sin, 0.0, -cx * cos - cy * sin], share.x, k.x);
        let y = row([-sin * self.cos, cos * self.cos, -self.sin, -ahead * self.cos], share.y, k.y);
        let mut z = deep.map(|v| v * (far + near) / (far - near));
        z[3] -= 2.0 * far * near / (far - near);
        let mut all = [0.0; 16];
        for (into, from) in all.iter_mut().zip([x, y, z, deep].into_iter().flatten()) {
            *into = from;
        }
        all
    }
}

/// Un disco en la cancha.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Puck {
    /// Cuál es: así se sabe dónde estaba en la imagen anterior.
    pub id: usize,
    pub at: Size,
    pub radius: f32,
    pub height: f32,
    pub colors: [[f32; 4]; 3],
    pub stripes: u8,
    pub angle: f32,
    /// Está pateando.
    pub lit: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ball {
    pub at: Size,
    pub radius: f32,
    pub color: [f32; 4],
    pub turn: [[f32; 3]; 3],
}

/// Todo lo que hace falta para una imagen.
pub struct Frame {
    pub stadium: Arc<Stadium>,
    pub venue: Venue,
    /// Se ve desde fuera, entero.
    pub whole: bool,
    pub teams: [Color32; 2],
    pub eye: Eye,
    pub pucks: Vec<Puck>,
    pub figures: Vec<Figure>,
    pub ball: Option<Ball>,
    /// Redes, líneas, estela y papelillos: lo que se hace de nuevo cada vez.
    pub loose: Solid,
    /// Lo mismo, pero que brilla y no tapa.
    pub bright: Solid,
    pub ground: Ground,
    pub time: f32,
    /// Hace cuánto fue el gol, y si lo marcó el rojo (0) o el azul (1).
    pub cheer: [f32; 2],
    /// Con 0 es de día.
    pub night: f32,
    pub shadows: f32,
    pub neural: Option<(u8, f32)>,
    pub quality: Quality,
}

impl Frame {
    /// Se mira de lado, desde el campo: se ven el cielo, los focos y las gradas.
    fn low(&self) -> bool {
        !self.whole && self.eye.cos < 0.62
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ground {
    /// 0 pista, 1 césped, 2 hielo.
    pub kind: i32,
    pub inside: [f32; 4],
    pub around: [f32; 4],
    pub stripes: f32,
    pub stripe: f32,
    pub texture: f32,
    pub corner: f32,
}

/// Lo girada que está la cámara que se pasea por fuera: una vuelta cada minuto y medio.
pub fn stroll(time: f64) -> f32 {
    (time / 90.0).fract() as f32 * TAU + 0.45
}

/// Dibuja el estadio en lo que ocupa `painter`. Lo que se pinte después queda encima.
pub fn show(painter: &Painter, frame: Frame) {
    let rect = painter.clip_rect();
    let paint = egui_glow::CallbackFn::new(move |info, painter| engine::draw(&info, painter.gl(), &frame));
    painter.add(egui::PaintCallback { rect, callback: Arc::new(paint) });
}

/// La ficha de un jugador, hecha en un torno: por dónde pasa su perfil, de fuera adentro.
fn puck() -> Solid {
    const SIDES: u16 = 48;
    // Radio, altura y qué parte es: 0 canto, 1 borde, 2 cara.
    const PROFILE: [(f32, f32, f32); 8] = [
        (0.97, 0.0, 0.0),
        (1.0, 0.06, 0.0),
        (1.0, 0.8, 0.0),
        (0.975, 0.93, 0.0),
        (0.93, 1.0, 1.0),
        (0.87, 1.0, 1.0),
        (0.845, 0.95, 1.0),
        (0.0, 0.95, 2.0),
    ];
    let mut solid = Solid::default();
    for pair in PROFILE.windows(2) {
        let ((r0, z0, _), (r1, z1, part)) = (pair[0], pair[1]);
        // El perfil va de unidades de radio a unidades de altura: la normal se corrige al dibujar.
        let normal = |angle: f32| {
            let side = Size::angled(angle) * (z1 - z0);
            unit([side.x, side.y, (r0 - r1).max(1e-4)])
        };
        for i in 0..SIDES {
            let [a, b] = [i, i + 1].map(|i| f32::from(i) / f32::from(SIDES) * TAU);
            let at = |angle: f32, r: f32, z: f32| Point {
                at: up(Size::angled(angle) * r, z),
                normal: normal(angle),
                color: [1.0; 4],
                extra: [part, 0.0, Matter::Plastic as u8 as f32, 0.0],
            };
            let ring = [at(a, r0, z0), at(b, r0, z0), at(b, r1, z1), at(a, r1, z1)];
            solid.0.extend([0, 1, 2, 0, 2, 3].map(|i| ring[i]));
        }
    }
    solid
}

fn sphere(rings: u16, sides: u16) -> Solid {
    let mut solid = Solid::default();
    let at = |ring: u16, side: u16| {
        let (tall, turn) = (f32::from(ring) / f32::from(rings) * PI, f32::from(side) / f32::from(sides) * TAU);
        let normal = up(Size::angled(turn) * tall.sin(), tall.cos());
        Point { at: normal, normal, color: [1.0; 4], extra: [0.0, 0.0, 5.0, 0.0] }
    };
    for ring in 0..rings {
        for side in 0..sides {
            let corners = [at(ring, side), at(ring, side + 1), at(ring + 1, side + 1), at(ring + 1, side)];
            solid.0.extend([0, 1, 2, 0, 2, 3].map(|i| corners[i]));
        }
    }
    solid
}

/// Una persona sentada, vista desde lejos: piernas, cuerpo y cabeza. La primera medida dice qué parte es.
fn person(fine: bool) -> Solid {
    let mut solid = Solid::default();
    let along = size(1.0, 0.0);
    let parts = [
        (up(size(2.6, 0.0), 0.0), size(1.4, 2.6), 3.2, 0.0),
        (up(size(0.0, 0.0), 0.0), size(1.9, 3.1), 9.0, 1.0),
        (up(size(1.0, 3.9), 3.5), size(1.2, 0.8), 5.0, 1.0),
        (up(size(1.0, -3.9), 3.5), size(1.2, 0.8), 5.0, 1.0),
    ];
    for (low, half, height, part) in parts {
        let from = solid.0.len();
        solid.block(low, along, half, height, [1.0; 4], Matter::Person);
        solid.0[from..].iter_mut().for_each(|point| point.extra[0] = part);
    }
    // En los polos hay triángulos sin superficie. Son miles de cabezas: no se mandan.
    let round = if fine { sphere(5, 8) } else { sphere(3, 6) };
    let real = |face: &&[Point; 3]| {
        let area = cross(sub(face[1].at, face[0].at), sub(face[2].at, face[0].at));
        dot(area, area) > 1e-9
    };
    solid.0.extend(round.0.as_chunks().0.iter().filter(real).flatten().map(|point| Point {
        at: add(times(point.at, 2.3), [0.3, 0.0, 11.4]),
        extra: [2.0, 0.0, Matter::Person as u8 as f32, 0.0],
        ..*point
    }));
    solid
}

/// El resplandor de cada foco y el haz que baja al campo.
fn beams(lamps: &[P3; 4], eye: P3) -> Solid {
    let mut all = Solid::default();
    let mut light = |points: [P3; 3], glow: [f32; 3]| {
        for (at, glow) in points.into_iter().zip(glow) {
            let extra = [0.0, 0.0, Matter::Glow as u8 as f32, 0.0];
            all.0.push(Point { at, normal: [0.0, 0.0, 1.0], color: [1.0, 0.95, 0.86, glow], extra });
        }
    };
    for &lamp in lamps {
        let to_eye = unit(sub(eye, lamp));
        let side = unit(cross(to_eye, [0.0, 0.0, 1.0]));
        let high = cross(side, to_eye);
        let around = |i: u8, radius: f32| {
            let (sin, cos) = (f32::from(i) / 20.0 * TAU).sin_cos();
            add(times(side, cos * radius), times(high, sin * radius))
        };
        let front = add(lamp, times(to_eye, 14.0));
        for i in 0..20 {
            for (radius, glow) in [(75.0, 0.42), (210.0, 0.09)] {
                light([front, add(front, around(i, radius)), add(front, around(i + 1, radius))], [glow, 0.0, 0.0]);
            }
        }
        // El haz: dos láminas anchas que se apagan por los lados y al caer.
        let way = sub([lamp[0] * 0.12, lamp[1] * 0.1, 0.0], lamp);
        let across = unit(cross(way, sub(eye, lamp)));
        for (from, to, glow) in [(0.0, 0.35, [0.075, 0.03]), (0.35, 0.8, [0.03, 0.0])] {
            let at =
                |share: f32, off: f32| add(add(lamp, times(way, share)), times(across, off * (34.0 + 330.0 * share)));
            for off in [-1.0, 1.0] {
                light([at(from, 0.0), at(from, off), at(to, 0.0)], [glow[0], 0.0, glow[1]]);
                light([at(from, off), at(to, 0.0), at(to, off)], [0.0, glow[1], 0.0]);
            }
        }
    }
    all
}

/// Dónde estaba cada disco y cada muñeco en la imagen anterior.
#[derive(Default)]
struct Before {
    pucks: HashMap<usize, Size>,
    figures: HashMap<usize, (Size, [Bone; figure::BONES])>,
}

#[cfg(test)]
mod tests {
    use egui::pos2;

    use super::*;

    fn eye(tilt: f32) -> Eye {
        let (sin, cos) = tilt.sin_cos();
        Eye {
            center: pos2(500.0, 290.0),
            camera: size(120.0, -30.0),
            scale: 1.25,
            distance: 1040.0,
            sin,
            cos,
            turn: 0.0,
        }
    }

    #[test]
    fn la_gente_de_lejos_cuesta_menos_de_la_mitad_que_antes() {
        let (simple, fine) = (person(false).0, person(true).0);
        assert!(simple.len() <= 200 && fine.len() <= 320, "{} {}", simple.len(), fine.len());
        for point in simple.iter().chain(&fine) {
            assert!(point.normal.iter().all(|v| v.is_finite()) && (0.0..=14.0).contains(&point.at[2]), "{point:?}");
        }
    }

    #[test]
    fn la_tarjeta_dibuja_cada_cosa_donde_la_interfaz_cree_que_esta() {
        let screen = Rect::from_min_size(pos2(0.0, 0.0), size(1000.0, 600.0));
        for tilt in [0.0, 0.5, 0.92] {
            for turn in [0.0, 0.7, -2.0] {
                let eye = Eye { turn, ..eye(tilt) };
                let m = eye.matrix(screen);
                for (point, height) in [(size(0.0, 0.0), 0.0), (size(300.0, -170.0), 12.0), (size(-200.0, 90.0), 30.0)]
                {
                    let from = [point.x, point.y, height, 1.0];
                    let to: [f32; 4] = std::array::from_fn(|row| (0..4).map(|i| m[row * 4 + i] * from[i]).sum());
                    let drawn = pos2((to[0] / to[3] + 1.0) * 500.0, (to[1] / to[3] + 1.0) * 300.0);
                    assert!((drawn - eye.at(point, height)).length() < 0.05, "{tilt} {point:?} {drawn:?}");
                    assert!((-1.0..1.0).contains(&(to[2] / to[3])));
                }
            }
        }
    }

    #[test]
    fn los_adornos_no_entran_donde_se_juega() {
        for (stadium, venue) in Stadium::builtins().iter().flat_map(|s| VENUES.map(|(venue, ..)| (s, venue))) {
            let set = build(stadium, [Color32::RED, Color32::BLUE], venue);
            // Los banderines van detrás de la curva de la esquina: ahí ya no se juega.
            let round = sane(stadium.background.corner_radius);
            let inside = |p: &&Point| {
                let far = size(p.at[0].abs(), p.at[1].abs()) - (set.field - size(round, round));
                p.at[2] > 0.0 && far.max(Size::ZERO).length() + far.max_elem().min(0.0) < round - 1.0
            };
            let all = [&set.solid, &set.high, &set.front].map(|solid| solid.0.iter().filter(inside).count());
            assert_eq!(all, [0; 3], "{:?} {venue:?}", stadium.name);
            let people = set.crowd.len() + set.crowd_front.len();
            assert!((300..=MAX_CROWD).contains(&people), "{venue:?} {people}");
            // Lo que se dibuja en la partida no puede quedar por delante del campo.
            let hides = |p: &&Point| p.at[2] > 130.0 && p.at[1] > set.bounds.y && p.at[0].abs() < set.bounds.x;
            assert_eq!(set.high.0.iter().filter(hides).count(), 0, "{:?} {venue:?}", stadium.name);
        }
    }

    #[test]
    fn un_mapa_imposible_no_hace_un_estadio_imposible() {
        let mut stadium = Stadium::clone(&Stadium::builtins()[0]);
        for bad in [f64::NAN, f64::INFINITY, -5.0, 0.0, 1e300] {
            (stadium.width, stadium.height) = (bad, bad);
            (stadium.background.width, stadium.background.height) = (bad, bad);
            stadium.background.corner_radius = bad;
            for (venue, ..) in VENUES {
                let set = build(&stadium, [Color32::RED, Color32::BLUE], venue);
                let all = [&set.solid, &set.high, &set.front].map(|solid| solid.0.as_slice()).concat();
                assert!(all.iter().flat_map(|p| p.at).all(f32::is_finite), "{bad} {venue:?}");
                assert!(set.crowd.len() <= MAX_CROWD && all.len() < 250_000, "{bad} {venue:?} {}", all.len());
            }
        }
    }

    #[test]
    fn sin_la_clave_no_se_abre() {
        for wrong in ["", "-", "1234", "LUIH", "0000-0000-0000-0000-0000"] {
            assert!(!Extra { key: wrong.into(), stadium: true, ..Extra::default() }.unlocked());
        }
        let odd = Extra::read(&json!({ "clave": 7, "estilo": 90, "fuerza": 9, "dlss": "x" }));
        assert_eq!((odd.key.as_str(), odd.style, odd.force, odd.neural), ("", 2, 1.0, false));
        let own = Extra {
            key: "AB-1".into(),
            stadium: true,
            venue: Venue::Wembley,
            neural: true,
            style: 1,
            force: 0.5,
            people: true,
            view: View::Behind,
            map: false,
            steer: false,
            quality: Quality::High,
        };
        assert_eq!(Extra::read(&own.write()), own);
    }

    #[test]
    fn las_vallas_saben_escribir() {
        let (width, dots) = sign("PD ?");
        assert_eq!((width, dots.len()), (18, 126));
        assert_eq!(dots[..6], [255, 255, 255, 255, 0, 0]);
    }
}
