//! Mapas: los 10 oficiales y los personalizados que envían las salas.

use std::{
    ops::{Add, Mul, Neg, Sub},
    sync::{Arc, LazyLock},
};

use crate::bytes::{Malformed, Reader, Result, Text, Writer};

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Vec2 {
    pub x: f64,
    pub y: f64,
}

pub const fn vec2(x: f64, y: f64) -> Vec2 {
    Vec2 { x, y }
}

impl Vec2 {
    pub fn dot(self, other: Self) -> f64 {
        self.x * other.x + self.y * other.y
    }
    pub(crate) fn read(r: &mut Reader) -> Result<Self> {
        Ok(vec2(r.f64()?, r.f64()?))
    }
    pub(crate) fn write(self, w: &mut Writer) {
        w.f64(self.x);
        w.f64(self.y);
    }
}
impl Add for Vec2 {
    type Output = Self;
    fn add(self, other: Self) -> Self {
        vec2(self.x + other.x, self.y + other.y)
    }
}
impl Sub for Vec2 {
    type Output = Self;
    fn sub(self, other: Self) -> Self {
        vec2(self.x - other.x, self.y - other.y)
    }
}
impl Mul<f64> for Vec2 {
    type Output = Self;
    fn mul(self, factor: f64) -> Self {
        vec2(self.x * factor, self.y * factor)
    }
}
impl Neg for Vec2 {
    type Output = Self;
    fn neg(self) -> Self {
        vec2(-self.x, -self.y)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Team {
    #[default]
    Spectators,
    Red,
    Blue,
}

impl Team {
    pub fn id(self) -> u8 {
        self as u8
    }
    pub(crate) fn read(r: &mut Reader) -> Result<Self> {
        Ok(match r.i8()? {
            1 => Self::Red,
            2 => Self::Blue,
            _ => Self::Spectators,
        })
    }
    /// Hacia qué lado defiende: -1 a la izquierda, 1 a la derecha.
    pub(crate) fn side(self) -> f64 {
        [0.0, -1.0, 1.0][self as usize]
    }
    /// Barrera que lo retiene antes del saque del rival.
    pub(crate) fn kickoff_mask(self) -> i32 {
        [-1, group::RED_KO, group::BLUE_KO][self as usize]
    }
    pub(crate) fn group(self) -> i32 {
        [0, group::RED, group::BLUE][self as usize]
    }
}

/// Grupos de colisión. Dos cosas chocan si cada una está en la máscara de la otra.
pub mod group {
    pub const BALL: i32 = 1;
    pub const RED: i32 = 2;
    pub const BLUE: i32 = 4;
    pub const RED_KO: i32 = 8;
    pub const BLUE_KO: i32 = 16;
    pub const WALL: i32 = 32;
    pub const ALL: i32 = 63;
    pub const KICK: i32 = 64;
    pub const SCORE: i32 = 128;
}

#[derive(Debug, Clone)]
pub struct Vertex {
    pub pos: Vec2,
    pub b_coef: f64,
    pub mask: i32,
    pub group: i32,
}

#[derive(Debug, Clone)]
pub enum Shape {
    Straight { normal: Vec2 },
    Arc { center: Vec2, radius: f64, start_normal: Vec2, end_normal: Vec2 },
}

#[derive(Debug, Clone)]
pub struct Segment {
    pub vertices: [u8; 2],
    pub bias: f64,
    /// Inverso de la tangente de medio ángulo; infinito si es recto.
    pub curve: f64,
    pub color: i32,
    pub visible: bool,
    pub b_coef: f64,
    pub mask: i32,
    pub group: i32,
    pub start: Vec2,
    pub end: Vec2,
    pub shape: Shape,
}

#[derive(Debug, Clone)]
pub struct Plane {
    pub normal: Vec2,
    pub dist: f64,
    pub b_coef: f64,
    pub mask: i32,
    pub group: i32,
}

#[derive(Debug, Clone)]
pub struct Goal {
    pub p0: Vec2,
    pub p1: Vec2,
    pub team: Team,
}

impl Goal {
    /// Si algo que va de `from` a `to` cruza la línea.
    pub(crate) fn crossed(&self, to: Vec2, from: Vec2) -> bool {
        let Self { p0, p1, .. } = *self;
        let side = |d: Vec2, origin: Vec2, p: Vec2| 0.0 < d.y * (p.x - origin.x) - d.x * (p.y - origin.y);
        let path = from - to;
        if side(path, to, p0) == side(path, to, p1) {
            return false;
        }
        let line = p1 - p0;
        side(line, p0, to) != side(line, p0, from)
    }
}

#[derive(Debug, Clone)]
pub struct Disc {
    pub pos: Vec2,
    pub speed: Vec2,
    pub gravity: Vec2,
    pub radius: f64,
    pub b_coef: f64,
    pub inv_mass: f64,
    pub damping: f64,
    pub color: u32,
    pub mask: i32,
    pub group: i32,
    /// Jugador al que pertenece.
    pub player: Option<i32>,
}

impl Default for Disc {
    fn default() -> Self {
        Self {
            pos: Vec2::default(),
            speed: Vec2::default(),
            gravity: Vec2::default(),
            radius: 10.0,
            b_coef: 0.5,
            inv_mass: 1.0,
            damping: 0.99,
            color: 0xffffff,
            mask: group::ALL,
            group: group::ALL,
            player: None,
        }
    }
}

impl Disc {
    pub(crate) fn read(r: &mut Reader) -> Result<Self> {
        Ok(Self {
            pos: Vec2::read(r)?,
            speed: Vec2::read(r)?,
            gravity: Vec2::read(r)?,
            radius: r.f64()?,
            b_coef: r.f64()?,
            inv_mass: r.f64()?,
            damping: r.f64()?,
            color: r.u32()?,
            mask: r.i32()?,
            group: r.i32()?,
            player: None,
        })
    }
    pub(crate) fn write(&self, w: &mut Writer) {
        self.pos.write(w);
        self.speed.write(w);
        self.gravity.write(w);
        for value in [self.radius, self.b_coef, self.inv_mass, self.damping] {
            w.f64(value);
        }
        w.u32(self.color);
        w.i32(self.mask);
        w.i32(self.group);
    }
}

#[derive(Debug, Clone)]
pub struct Joint {
    pub discs: [u8; 2],
    pub min: f64,
    pub max: f64,
    /// Fuerza del muelle; infinita si la unión es rígida.
    pub strength: f64,
    pub color: i32,
}

#[derive(Debug, Clone)]
pub struct PlayerPhysics {
    pub b_coef: f64,
    pub inv_mass: f64,
    pub damping: f64,
    pub acceleration: f64,
    pub kicking_acceleration: f64,
    pub kicking_damping: f64,
    pub kick_strength: f64,
    pub gravity: Vec2,
    pub group: i32,
    pub radius: f64,
    pub kickback: f64,
}

impl Default for PlayerPhysics {
    fn default() -> Self {
        Self {
            b_coef: 0.5,
            inv_mass: 0.5,
            damping: 0.96,
            acceleration: 0.1,
            kicking_acceleration: 0.07,
            kicking_damping: 0.96,
            kick_strength: 5.0,
            gravity: Vec2::default(),
            group: 0,
            radius: 15.0,
            kickback: 0.0,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Background {
    /// 0 liso, 1 césped, 2 hockey.
    pub kind: i32,
    pub width: f64,
    pub height: f64,
    pub kickoff_radius: f64,
    pub corner_radius: f64,
    pub goal_line: f64,
    pub color: i32,
}

#[derive(Debug, Clone, Default)]
pub struct Stadium {
    /// Número de mapa oficial. Los oficiales se envían solo por su número.
    pub builtin: Option<u8>,
    pub name: Option<Text>,
    pub background: Background,
    pub width: f64,
    pub height: f64,
    pub spawn_distance: f64,
    pub player_physics: PlayerPhysics,
    pub max_view_width: u16,
    pub camera_follow: u8,
    pub can_be_stored: bool,
    /// Tras un gol se recolocan todos los discos y no solo la pelota.
    pub full_kickoff_reset: bool,
    pub vertices: Vec<Vertex>,
    pub segments: Vec<Segment>,
    pub planes: Vec<Plane>,
    pub goals: Vec<Goal>,
    /// El primero es la pelota. Nunca está vacío.
    pub discs: Vec<Disc>,
    pub joints: Vec<Joint>,
    pub red_spawns: Vec<Vec2>,
    pub blue_spawns: Vec<Vec2>,
}

const CUSTOM: u8 = 255;

fn list<T>(r: &mut Reader, item: impl Fn(&mut Reader) -> Result<T>) -> Result<Vec<T>> {
    (0..r.u8()?).map(|_| item(r)).collect()
}

fn write_list<T>(w: &mut Writer, items: &[T], write: impl Fn(&mut Writer, &T)) {
    w.u8(items.len() as u8);
    items.iter().for_each(|item| write(w, item));
}

impl Stadium {
    pub fn builtins() -> &'static [Arc<Self>] {
        static BUILTINS: LazyLock<Vec<Arc<Stadium>>> = LazyLock::new(builtins);
        &BUILTINS
    }

    pub fn read(r: &mut Reader) -> Result<Arc<Self>> {
        let id = r.u8()?;
        if id != CUSTOM {
            return Self::builtins().get(usize::from(id)).cloned().ok_or(Malformed);
        }
        let name = r.optional_text()?;
        let background = Background {
            kind: r.i32()?,
            width: r.f64()?,
            height: r.f64()?,
            kickoff_radius: r.f64()?,
            corner_radius: r.f64()?,
            goal_line: r.f64()?,
            color: r.i32()?,
        };
        let (width, height, spawn_distance) = (r.f64()?, r.f64()?, r.f64()?);
        let player_physics = PlayerPhysics {
            b_coef: r.f64()?,
            inv_mass: r.f64()?,
            damping: r.f64()?,
            acceleration: r.f64()?,
            kicking_acceleration: r.f64()?,
            kicking_damping: r.f64()?,
            kick_strength: r.f64()?,
            gravity: Vec2::read(r)?,
            group: r.i32()?,
            radius: r.f64()?,
            kickback: r.f64()?,
        };
        let (max_view_width, camera_follow) = (r.u16()?, r.u8()?);
        let (can_be_stored, full_kickoff_reset) = (r.bool()?, r.bool()?);
        let vertices =
            list(r, |r| Ok(Vertex { pos: Vec2::read(r)?, b_coef: r.f64()?, mask: r.i32()?, group: r.i32()? }))?;
        let stadium = Self {
            builtin: None,
            name,
            background,
            width,
            height,
            spawn_distance,
            player_physics,
            max_view_width,
            camera_follow,
            can_be_stored,
            full_kickoff_reset,
            segments: list(r, |r| read_segment(r, &vertices))?,
            vertices,
            planes: list(r, |r| {
                Ok(Plane { normal: Vec2::read(r)?, dist: r.f64()?, b_coef: r.f64()?, mask: r.i32()?, group: r.i32()? })
            })?,
            goals: list(r, |r| Ok(Goal { p0: Vec2::read(r)?, p1: Vec2::read(r)?, team: Team::read(r)? }))?,
            discs: list(r, Disc::read)?,
            joints: list(r, |r| {
                Ok(Joint {
                    discs: [r.u8()?, r.u8()?],
                    min: r.f64()?,
                    max: r.f64()?,
                    strength: r.f64()?,
                    color: r.i32()?,
                })
            })?,
            red_spawns: list(r, Vec2::read)?,
            blue_spawns: list(r, Vec2::read)?,
        };
        if stadium.discs.is_empty() { Err(Malformed) } else { Ok(Arc::new(stadium)) }
    }

    pub fn write(&self, w: &mut Writer) {
        if let Some(id) = self.builtin {
            return w.u8(id);
        }
        w.u8(CUSTOM);
        w.optional_text(self.name.as_ref());
        let bg = &self.background;
        w.i32(bg.kind);
        for value in [bg.width, bg.height, bg.kickoff_radius, bg.corner_radius, bg.goal_line] {
            w.f64(value);
        }
        w.i32(bg.color);
        for value in [self.width, self.height, self.spawn_distance] {
            w.f64(value);
        }
        let p = &self.player_physics;
        for value in [
            p.b_coef,
            p.inv_mass,
            p.damping,
            p.acceleration,
            p.kicking_acceleration,
            p.kicking_damping,
            p.kick_strength,
            p.gravity.x,
            p.gravity.y,
        ] {
            w.f64(value);
        }
        w.i32(p.group);
        w.f64(p.radius);
        w.f64(p.kickback);
        w.u16(self.max_view_width);
        w.u8(self.camera_follow);
        w.bool(self.can_be_stored);
        w.bool(self.full_kickoff_reset);
        write_list(w, &self.vertices, |w, v| {
            v.pos.write(w);
            w.f64(v.b_coef);
            w.i32(v.mask);
            w.i32(v.group);
        });
        write_list(w, &self.segments, write_segment);
        write_list(w, &self.planes, |w, p| {
            p.normal.write(w);
            w.f64(p.dist);
            w.f64(p.b_coef);
            w.i32(p.mask);
            w.i32(p.group);
        });
        write_list(w, &self.goals, |w, g| {
            g.p0.write(w);
            g.p1.write(w);
            w.u8(g.team.id());
        });
        write_list(w, &self.discs, |w, d| d.write(w));
        write_list(w, &self.joints, |w, j| {
            w.u8(j.discs[0]);
            w.u8(j.discs[1]);
            for value in [j.min, j.max, j.strength] {
                w.f64(value);
            }
            w.i32(j.color);
        });
        write_list(w, &self.red_spawns, |w, p| p.write(w));
        write_list(w, &self.blue_spawns, |w, p| p.write(w));
    }
}

fn read_segment(r: &mut Reader, vertices: &[Vertex]) -> Result<Segment> {
    let flags = r.u8()?;
    let ends = [r.u8()?, r.u8()?];
    let [Some(start), Some(end)] = ends.map(|v| vertices.get(usize::from(v))) else { return Err(Malformed) };
    let bias = if flags & 1 != 0 { r.f64()? } else { 0.0 };
    let curve = if flags & 2 != 0 { r.f64()? } else { f64::INFINITY };
    let color = if flags & 4 != 0 { r.i32()? } else { 0 };
    Ok(Segment {
        vertices: ends,
        bias,
        curve,
        color,
        visible: flags & 8 != 0,
        b_coef: r.f64()?,
        mask: r.i32()?,
        group: r.i32()?,
        start: start.pos,
        end: end.pos,
        shape: shape(start.pos, end.pos, curve),
    })
}

fn write_segment(w: &mut Writer, s: &Segment) {
    let (bias, curve, color) = (s.bias != 0.0, s.curve != f64::INFINITY, s.color != 0);
    w.u8(u8::from(bias) | u8::from(curve) << 1 | u8::from(color) << 2 | u8::from(s.visible) << 3);
    w.u8(s.vertices[0]);
    w.u8(s.vertices[1]);
    if bias {
        w.f64(s.bias);
    }
    if curve {
        w.f64(s.curve);
    }
    if color {
        w.i32(s.color);
    }
    w.f64(s.b_coef);
    w.i32(s.mask);
    w.i32(s.group);
}

pub(crate) fn shape(start: Vec2, end: Vec2, curve: f64) -> Shape {
    if !curve.is_finite() {
        let d = start - end;
        let length = (d.y * d.y + d.x * d.x).sqrt();
        return Shape::Straight { normal: vec2(-d.y / length, d.x / length) };
    }
    let half = vec2(0.5 * (end.x - start.x), 0.5 * (end.y - start.y));
    let center = vec2(start.x + half.x - half.y * curve, start.y + half.y + half.x * curve);
    let d = start - center;
    let start_normal = vec2(center.y - start.y, start.x - center.x);
    let end_normal = vec2(end.y - center.y, center.x - end.x);
    let inside = 0.0 >= curve;
    Shape::Arc {
        center,
        radius: (d.x * d.x + d.y * d.y).sqrt(),
        start_normal: if inside { -start_normal } else { start_normal },
        end_normal: if inside { -end_normal } else { end_normal },
    }
}

/// Convierte grados en la curva de un segmento. `libm` da el mismo resultado en cualquier PC.
pub(crate) fn curve_from_degrees(degrees: f64) -> f64 {
    1.0 / libm::tan(degrees * 0.017453292519943295 / 2.0)
}

/// Medidas de un mapa oficial.
struct Field {
    name: &'static str,
    size: Vec2,
    field: Vec2,
    goal: f64,
    kickoff_radius: f64,
    corner: f64,
    /// Distancia del fondo a la línea de gol. Solo en hockey.
    goal_line: Option<f64>,
}

fn builtins() -> Vec<Arc<Stadium>> {
    let field = |name, width, height, w, h, goal, kickoff_radius, corner| Field {
        name,
        size: vec2(width, height),
        field: vec2(w, h),
        goal,
        kickoff_radius,
        corner,
        goal_line: None,
    };
    [
        field("Classic", 420.0, 200.0, 370.0, 170.0, 64.0, 75.0, 0.0),
        field("Easy", 420.0, 200.0, 370.0, 170.0, 90.0, 75.0, 0.0),
        field("Small", 420.0, 200.0, 320.0, 130.0, 55.0, 70.0, 0.0),
        field("Big", 600.0, 270.0, 550.0, 240.0, 80.0, 80.0, 0.0),
        field("Rounded", 420.0, 200.0, 370.0, 170.0, 64.0, 75.0, 75.0),
        Field { goal_line: Some(120.0), ..field("Hockey", 420.0, 204.0, 398.0, 182.0, 68.0, 75.0, 100.0) },
        Field { goal_line: Some(160.0), ..field("Big Hockey", 600.0, 270.0, 550.0, 240.0, 90.0, 75.0, 150.0) },
        field("Big Easy", 600.0, 270.0, 550.0, 240.0, 95.0, 80.0, 0.0),
        field("Big Rounded", 600.0, 270.0, 550.0, 240.0, 80.0, 75.0, 100.0),
        field("Huge", 750.0, 350.0, 700.0, 320.0, 100.0, 80.0, 0.0),
    ]
    .into_iter()
    .enumerate()
    .map(|(id, field)| Arc::new(build(id as u8, &field)))
    .collect()
}

fn build(id: u8, f: &Field) -> Stadium {
    let hockey = f.goal_line.is_some();
    let goal_x = f.field.x - f.goal_line.unwrap_or(0.0);
    let mut s = Stadium {
        builtin: Some(id),
        name: Some(f.name.into()),
        background: Background {
            kind: if hockey { 2 } else { 1 },
            width: f.field.x,
            height: f.field.y,
            kickoff_radius: f.kickoff_radius,
            corner_radius: f.corner,
            goal_line: f.goal_line.unwrap_or(0.0),
            color: 0x718c5a,
        },
        width: f.size.x,
        height: f.size.y,
        spawn_distance: (0.75 * goal_x).min(400.0),
        can_be_stored: true,
        discs: vec![Disc { group: group::ALL & !62 | group::KICK | group::SCORE, ..Disc::default() }],
        ..Stadium::default()
    };
    let sides = [vec2(0.0, 1.0), vec2(0.0, -1.0), vec2(1.0, 0.0), vec2(-1.0, 0.0)];
    let limits = |size: Vec2| [-size.y, -size.y, -size.x, -size.x];
    let plane = |normal, dist, b_coef, mask| Plane { normal, dist, b_coef, mask, group: group::WALL };
    for (normal, dist) in sides.into_iter().zip(limits(f.size)) {
        s.planes.push(plane(normal, dist, 0.0, group::ALL));
    }

    let mask = if hockey { group::ALL } else { group::BALL };
    s.add_goal(goal_x, 1.0, f.goal, 0xccccff, Team::Blue, mask);
    s.add_goal(-goal_x, -1.0, f.goal, 0xffcccc, Team::Red, mask);
    s.add_kickoff_barrier(f.kickoff_radius, f.size.y);

    // En hockey la pelota rebota en los cuatro lados; en césped, los fondos dejan hueco a la portería.
    for (normal, dist) in sides.into_iter().zip(limits(f.field)).take(if hockey { 4 } else { 2 }) {
        s.planes.push(plane(normal, dist, 1.0, group::BALL));
    }
    if !hockey {
        let (w, h, g) = (f.field.x, f.field.y, f.goal);
        let v = [(-w, -h), (w, -h), (w, -g), (w, g), (w, h), (-w, h), (-w, g), (-w, -g)]
            .map(|(x, y)| s.add_vertex(vec2(x, y), 1.0, 0, group::WALL));
        for (a, b) in [(1, 2), (3, 4), (5, 6), (7, 0)] {
            s.add_segment([v[a], v[b]], 0.0, 1.0, group::BALL, group::WALL, false);
        }
    }
    s.add_corners(f.field, f.corner);
    s
}

impl Stadium {
    fn add_vertex(&mut self, pos: Vec2, b_coef: f64, mask: i32, group: i32) -> u8 {
        self.vertices.push(Vertex { pos, b_coef, mask, group });
        self.vertices.len() as u8 - 1
    }

    fn add_segment(&mut self, mut ends: [u8; 2], degrees: f64, b_coef: f64, mask: i32, group: i32, visible: bool) {
        if degrees < 0.0 {
            ends.reverse();
        }
        let curve = if degrees == 0.0 { f64::INFINITY } else { curve_from_degrees(degrees.abs()) };
        let [start, end] = ends.map(|v| self.vertices[usize::from(v)].pos);
        self.segments.push(Segment {
            vertices: ends,
            bias: 0.0,
            curve,
            color: 0,
            visible,
            b_coef,
            mask,
            group,
            start,
            end,
            shape: shape(start, end, curve),
        });
    }

    fn add_goal(&mut self, x: f64, side: f64, half: f64, color: u32, team: Team, mask: i32) {
        let post = x + 8.0 * side;
        let back = x + 30.0 * side;
        let [top, bottom, back_top, back_bottom] =
            [vec2(post, -half), vec2(post, half), vec2(back, 22.0 - half), vec2(back, half - 22.0)]
                .map(|pos| self.add_vertex(pos, 0.1, mask, group::WALL));
        self.add_segment([top, back_top], 90.0 * side, 0.1, mask, group::WALL, true);
        self.add_segment([back_bottom, back_top], 0.0, 0.1, mask, group::WALL, true);
        self.add_segment([back_bottom, bottom], 90.0 * side, 0.1, mask, group::WALL, true);
        for y in [-half, half] {
            self.discs.push(Disc { pos: vec2(x, y), inv_mass: 0.0, radius: 8.0, color, ..Disc::default() });
        }
        self.goals.push(Goal { p0: vec2(x, -half), p1: vec2(x, half), team });
    }

    fn add_kickoff_barrier(&mut self, radius: f64, height: f64) {
        let both = group::RED_KO | group::BLUE_KO;
        let mask = group::RED | group::BLUE;
        let [top, circle_top, circle_bottom, bottom] =
            [-height, -radius, radius, height].map(|y| self.add_vertex(vec2(0.0, y), 0.1, mask, both));
        self.add_segment([top, circle_top], 0.0, 0.1, mask, both, false);
        self.add_segment([circle_bottom, bottom], 0.0, 0.1, mask, both, false);
        self.add_segment([circle_top, circle_bottom], 180.0, 0.1, mask, group::RED_KO, false);
        self.add_segment([circle_bottom, circle_top], 180.0, 0.1, mask, group::BLUE_KO, false);
    }

    fn add_corners(&mut self, field: Vec2, radius: f64) {
        if radius <= 0.0 {
            return;
        }
        let Vec2 { x: w, y: h } = field;
        let r = radius;
        let v =
            [(-w + r, -h), (-w, -h + r), (-w + r, h), (-w, h - r), (w - r, h), (w, h - r), (w - r, -h), (w, -h + r)]
                .map(|(x, y)| self.add_vertex(vec2(x, y), 1.0, 0, group::WALL));
        for (i, degrees) in [-90.0, 90.0, -90.0, 90.0].into_iter().enumerate() {
            self.add_segment([v[2 * i], v[2 * i + 1]], degrees, 1.0, group::BALL, group::WALL, false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_curva_coincide_con_la_del_cliente_web() {
        // Valores de `1 / Math.tan(grados / 2)` en V8, bit a bit.
        for (degrees, bits) in [(90.0, 0x3ff0000000000001), (180.0, 0x3c91a62633145c07), (33.3, 0x400ac00bc248eebb_u64)]
        {
            assert_eq!(curve_from_degrees(degrees).to_bits(), bits, "{degrees}");
        }
    }

    #[test]
    fn un_gol_solo_cuenta_si_cruza_entre_los_postes() {
        let goal = Goal { p0: vec2(10.0, -5.0), p1: vec2(10.0, 5.0), team: Team::Blue };
        assert!(goal.crossed(vec2(12.0, 0.0), vec2(8.0, 0.0)));
        assert!(goal.crossed(vec2(8.0, 0.0), vec2(12.0, 0.0)));
        assert!(!goal.crossed(vec2(12.0, 6.0), vec2(8.0, 6.0)));
        assert!(!goal.crossed(vec2(9.0, 0.0), vec2(8.0, 0.0)));
    }

    #[test]
    fn rechaza_mapas_sin_pelota_o_con_vertices_que_no_existen() {
        let read = |stadium: Stadium| {
            let mut w = Writer::default();
            stadium.write(&mut w);
            Stadium::read(&mut Reader::new(&w.into_bytes())).err()
        };
        let valid = || Stadium { builtin: None, ..(*Stadium::builtins()[0]).clone() };
        assert_eq!(read(valid()), None);
        assert_eq!(read(Stadium { discs: vec![], ..valid() }), Some(Malformed));
        let mut wrong = valid();
        wrong.segments[0].vertices[1] = 200;
        assert_eq!(read(wrong), Some(Malformed));
        assert_eq!(Stadium::read(&mut Reader::new(&[10])).err(), Some(Malformed));
    }
}
