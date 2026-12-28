//! Mapas en el formato `.hbs`, el que se comparte entre jugadores.
//!
//! Los valores iniciales y las rarezas son los del cliente web: el mismo archivo tiene que dar
//! el mismo mapa, bit a bit, o las partidas no coincidirían.

use idiomas::{t, tr};
use std::fmt;

use crate::{
    bytes::Writer,
    json5::{self, Value},
    stadium::{
        Background, Disc, Goal, Joint, Plane, PlayerPhysics, Segment, Stadium, Team, Vec2, Vertex, curve_from_degrees,
        group, shape, vec2,
    },
};

/// Por qué no sirve un archivo, dicho para quien lo abre.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem(String);

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(&self.0)
    }
}

type Result<T> = std::result::Result<T, Problem>;

fn problem<T>(text: impl Into<String>) -> Result<T> {
    Err(Problem(text.into()))
}

const GROUPS: [(&str, i32); 13] = [
    ("all", group::ALL),
    ("ball", group::BALL),
    ("red", group::RED),
    ("blue", group::BLUE),
    ("redKO", group::RED_KO),
    ("blueKO", group::BLUE_KO),
    ("wall", group::WALL),
    ("kick", group::KICK),
    ("score", group::SCORE),
    ("c0", 1 << 28),
    ("c1", 1 << 29),
    ("c2", 1 << 30),
    ("c3", 1 << 31),
];
const GRASS: i32 = 0x718c5a;
const MAX_ITEMS: usize = 255;

pub fn parse(text: &str) -> Result<Stadium> {
    let root =
        json5::parse(text).map_err(|e| Problem(tr!("No es un mapa de HaxBall: la línea {} no se entiende", e.line)))?;
    let bg = root.get("bg");
    if !matches!(root, Value::Object(_)) || !matches!(bg, Value::Object(_)) {
        return problem(t("No es un mapa de HaxBall: le falta el fondo (bg)"));
    }
    let name = match root.get("name") {
        Value::Null => None,
        Value::Text(name) => Some(name.as_str().into()),
        _ => return problem(t("El nombre del mapa no es un texto")),
    };
    let zero = |name| number(bg, name, 0.0);
    let background = Background {
        kind: match bg.get("type") {
            Value::Text(kind) if kind == "grass" => 1,
            Value::Text(kind) if kind == "hockey" => 2,
            _ => 0,
        },
        width: zero("width")?,
        height: zero("height")?,
        kickoff_radius: zero("kickOffRadius")?,
        corner_radius: zero("cornerRadius")?,
        goal_line: zero("goalLine")?,
        color: color(bg, GRASS)?,
    };

    let vertices = list(&root, "vertexes", true, read_vertex)?;
    let mut discs = Vec::new();
    match root.get("ballPhysics") {
        Value::Text(kind) if kind == "disc0" => {}
        Value::Null => discs.push(ball()),
        physics => {
            let mut ball = read_disc(physics, ball())?;
            ball.group |= group::KICK | group::SCORE;
            discs.push(ball);
        }
    }
    let segments = list(&root, "segments", true, |v| read_segment(v, &vertices))?;
    let goals = list(&root, "goals", true, read_goal)?;
    discs.extend(list(&root, "discs", true, |v| read_disc(v, Disc::default()))?);
    let planes = list(&root, "planes", true, read_plane)?;
    let joints = list(&root, "joints", true, |v| read_joint(v, &discs))?;
    let spawn = |v: &Value| Ok(vec2(at(v, 0)?.unwrap_or(0.0), at(v, 1)?.unwrap_or(0.0)));
    let stadium = Stadium {
        builtin: None,
        name,
        background,
        width: required(&root, "width")?,
        height: required(&root, "height")?,
        spawn_distance: number(&root, "spawnDistance", 200.0)?,
        player_physics: read_player(root.get("playerPhysics"))?,
        // El archivo admite cualquier número y el protocolo se queda con 16 bits.
        max_view_width: number(&root, "maxViewWidth", 0.0)? as i64 as u16,
        camera_follow: matches!(root.get("cameraFollow"), Value::Text(who) if who == "player").into(),
        can_be_stored: flag(&root, "canBeStored", true)?,
        full_kickoff_reset: matches!(root.get("kickOffReset"), Value::Text(what) if what == "full"),
        vertices,
        segments,
        planes,
        goals,
        discs,
        joints,
        red_spawns: list(&root, "redSpawnPoints", false, spawn)?,
        blue_spawns: list(&root, "blueSpawnPoints", false, spawn)?,
    };
    if stadium.discs.is_empty() {
        return problem(t("El mapa no tiene pelota"));
    }
    if stadium.discs.len() > MAX_ITEMS {
        return problem(tr!("Tiene {} discos y el máximo es {}", stadium.discs.len(), MAX_ITEMS));
    }
    let bg = &stadium.background;
    if bg.corner_radius < 0.0 || bg.kickoff_radius < 0.0 || stadium.player_physics.radius < 0.0 {
        return problem(t("El mapa tiene un radio negativo"));
    }
    let mut content = Writer::default();
    stadium.write(&mut content);
    if miniz_oxide::deflate::compress_to_vec(&content.into_bytes(), 9).len() > usize::from(u16::MAX) {
        return problem(t("El mapa es demasiado grande para enviarlo a los jugadores"));
    }
    Ok(stadium)
}

/// La pelota de quien no dice nada de ella.
fn ball() -> Disc {
    Disc { group: group::BALL | group::KICK | group::SCORE, ..Disc::default() }
}

/// Lee una lista. Con `traits`, a cada cosa se le añade lo que diga su rasgo y ella no.
fn list<T>(root: &Value, name: &str, traits: bool, read: impl Fn(&Value) -> Result<T>) -> Result<Vec<T>> {
    let items = match root.get(name) {
        Value::Null => return Ok(Vec::new()),
        Value::List(items) => items,
        _ => return problem(tr!("{} no es una lista", name)),
    };
    if items.len() > MAX_ITEMS {
        return problem(tr!("Tiene {} en {} y el máximo es {}", items.len(), name, MAX_ITEMS));
    }
    let read = |(i, item): (usize, &Value)| {
        let mut item = item.clone();
        if traits
            && let Value::Text(kind) = item.get("trait")
            && let Value::Object(extra) = root.get("traits").get(kind)
        {
            let missing: Vec<_> = extra.iter().filter(|(name, _)| *item.get(name) == Value::Null).cloned().collect();
            if let Value::Object(fields) = &mut item {
                fields.extend(missing);
            }
        }
        read(&item).map_err(|Problem(what)| Problem(tr!("Fallo en {}, número {}: {}", name, i, what)))
    };
    items.iter().enumerate().map(read).collect()
}

fn finite(value: &Value, name: &str) -> Result<Option<f64>> {
    match value {
        Value::Null => Ok(None),
        Value::Number(n) if n.is_finite() => Ok(Some(*n)),
        _ => problem(tr!("{} no es un número válido", name)),
    }
}

fn number(object: &Value, name: &str, missing: f64) -> Result<f64> {
    Ok(finite(object.get(name), name)?.unwrap_or(missing))
}

fn required(object: &Value, name: &str) -> Result<f64> {
    finite(object.get(name), name)?.map_or_else(|| problem(format!("falta {name}")), Ok)
}

fn flag(object: &Value, name: &str, missing: bool) -> Result<bool> {
    match object.get(name) {
        Value::Null => Ok(missing),
        Value::Bool(value) => Ok(*value),
        _ => problem(tr!("{} no es true ni false", name)),
    }
}

/// El número de una posición de la lista.
fn at(list: &Value, i: usize) -> Result<Option<f64>> {
    match list {
        Value::List(items) => finite(items.get(i).unwrap_or(&Value::Null), t("una coordenada")),
        _ => problem(t("se esperaban dos coordenadas")),
    }
}

fn point(object: &Value, name: &str) -> Result<Vec2> {
    match (at(object.get(name), 0)?, at(object.get(name), 1)?) {
        (Some(x), Some(y)) => Ok(vec2(x, y)),
        _ => problem(tr!("a {} le falta una coordenada", name)),
    }
}

fn optional_point(object: &Value, name: &str) -> Result<Vec2> {
    if *object.get(name) == Value::Null { Ok(Vec2::default()) } else { point(object, name) }
}

/// Grupos de colisión. Los nombres desconocidos no cuentan.
fn groups(object: &Value, name: &str, missing: i32) -> Result<i32> {
    let names = match object.get(name) {
        Value::Null => return Ok(missing),
        Value::List(names) => names,
        _ => return problem(tr!("{} no es una lista", name)),
    };
    let bits = |name: &Value| GROUPS.iter().find(|(n, _)| matches!(name, Value::Text(t) if t == n)).map(|(_, b)| *b);
    Ok(names.iter().filter_map(bits).fold(0, |all, bits| all | bits))
}

/// `"transparent"`, un texto en hexadecimal o una lista de rojo, verde y azul.
fn color(object: &Value, missing: i32) -> Result<i32> {
    match object.get("color") {
        Value::Null => Ok(missing),
        Value::Text(text) if text == "transparent" => Ok(-1),
        // Como en la web, cuenta hasta el primer carácter que no sirve.
        Value::Text(text) => {
            let digits = text.chars().map_while(|c| c.to_digit(16));
            Ok(digits.fold(0u32, |value, digit| value.wrapping_shl(4) | digit) as i32)
        }
        list @ Value::List(_) => {
            let part = |i| Ok(at(list, i)?.unwrap_or(0.0) as i64 as i32);
            Ok(part(0)?.wrapping_shl(16).wrapping_add(part(1)?.wrapping_shl(8)).wrapping_add(part(2)?))
        }
        _ => problem(t("el color no se entiende")),
    }
}

fn read_vertex(v: &Value) -> Result<Vertex> {
    Ok(Vertex {
        pos: vec2(required(v, "x")?, required(v, "y")?),
        b_coef: number(v, "bCoef", 1.0)?,
        mask: groups(v, "cMask", group::ALL)?,
        group: groups(v, "cGroup", group::WALL)?,
    })
}

/// Un número de orden, menor que `count`.
fn index(object: &Value, name: &str, count: usize) -> Result<u8> {
    let value = required(object, name)?;
    if value.fract() != 0.0 || !(0.0..count.min(256) as f64).contains(&value) {
        return problem(tr!("{} apunta al {}, que no existe", name, value));
    }
    Ok(value as u8)
}

fn read_segment(v: &Value, vertices: &[Vertex]) -> Result<Segment> {
    let mut ends = [index(v, "v0", vertices.len())?, index(v, "v1", vertices.len())?];
    let mut bias = number(v, "bias", 0.0)?;
    let mut curve = f64::INFINITY;
    match v.get("curveF") {
        Value::Null => {
            let degrees = number(v, "curve", 0.0)?;
            if degrees * RADIANS < 0.0 {
                ends.reverse();
                bias = -bias;
            }
            // Fuera de estos ángulos, la web lo deja recto.
            let angle = (degrees * RADIANS).abs();
            if angle > 0.17435839227423353 && angle < 5.934119456780721 {
                curve = curve_from_degrees(degrees.abs());
            }
        }
        Value::Number(value) if !value.is_nan() => curve = *value,
        _ => return problem(t("curveF no es un número válido")),
    }
    let [start, end] = ends.map(|i| vertices[usize::from(i)].pos);
    Ok(Segment {
        vertices: ends,
        bias,
        curve,
        color: color(v, 0)?,
        visible: flag(v, "vis", true)?,
        b_coef: number(v, "bCoef", 1.0)?,
        mask: groups(v, "cMask", group::ALL)?,
        group: groups(v, "cGroup", group::WALL)?,
        start,
        end,
        shape: shape(start, end, curve),
    })
}

const RADIANS: f64 = 0.017453292519943295;

fn read_goal(v: &Value) -> Result<Goal> {
    let team = match v.get("team") {
        Value::Text(team) if team == "red" => Team::Red,
        Value::Text(team) if team == "blue" => Team::Blue,
        _ => return problem(t("team tiene que ser red o blue")),
    };
    Ok(Goal { p0: point(v, "p0")?, p1: point(v, "p1")?, team })
}

fn read_plane(v: &Value) -> Result<Plane> {
    let normal = v.get("normal");
    let (x, y) = (at(normal, 0)?.unwrap_or(0.0), at(normal, 1)?.unwrap_or(0.0));
    let length = (x * x + y * y).sqrt();
    // Sin dirección no choca con nada. El signo del resultado depende del PC, y se manda a todos.
    let normal = if length == 0.0 { vec2(f64::NAN, f64::NAN) } else { vec2(x / length, y / length) };
    Ok(Plane {
        normal,
        dist: required(v, "dist")?,
        b_coef: number(v, "bCoef", 1.0)?,
        mask: groups(v, "cMask", group::ALL)?,
        group: groups(v, "cGroup", group::WALL)?,
    })
}

fn read_disc(v: &Value, base: Disc) -> Result<Disc> {
    Ok(Disc {
        pos: optional_point(v, "pos")?,
        speed: optional_point(v, "speed")?,
        gravity: optional_point(v, "gravity")?,
        radius: number(v, "radius", base.radius)?,
        b_coef: number(v, "bCoef", base.b_coef)?,
        inv_mass: number(v, "invMass", base.inv_mass)?,
        damping: number(v, "damping", base.damping)?,
        color: color(v, base.color as i32)? as u32,
        mask: groups(v, "cMask", base.mask)?,
        group: groups(v, "cGroup", base.group)?,
        player: None,
    })
}

fn read_joint(v: &Value, discs: &[Disc]) -> Result<Joint> {
    let ends = [index(v, "d0", discs.len())?, index(v, "d1", discs.len())?];
    let (min, max) = match v.get("length") {
        Value::Null => {
            let [a, b] = ends.map(|i| discs[usize::from(i)].pos);
            let d = a - b;
            let length = (d.x * d.x + d.y * d.y).sqrt();
            (length, length)
        }
        list @ Value::List(_) => match (at(list, 0)?, at(list, 1)?) {
            (Some(min), Some(max)) => (min, max),
            _ => return problem(t("a length le falta un número")),
        },
        length => {
            let length = finite(length, "length")?.unwrap_or(0.0);
            (length, length)
        }
    };
    let strength = match v.get("strength") {
        Value::Null => f64::INFINITY,
        Value::Text(kind) if kind == "rigid" => f64::INFINITY,
        Value::Number(value) if !value.is_nan() => *value,
        _ => return problem(t("strength no es un número válido")),
    };
    Ok(Joint { discs: ends, min, max, strength, color: color(v, 0)? })
}

fn read_player(v: &Value) -> Result<PlayerPhysics> {
    let base = PlayerPhysics::default();
    Ok(PlayerPhysics {
        b_coef: number(v, "bCoef", base.b_coef)?,
        inv_mass: number(v, "invMass", base.inv_mass)?,
        damping: number(v, "damping", base.damping)?,
        acceleration: number(v, "acceleration", base.acceleration)?,
        kicking_acceleration: number(v, "kickingAcceleration", base.kicking_acceleration)?,
        kicking_damping: number(v, "kickingDamping", base.kicking_damping)?,
        kick_strength: number(v, "kickStrength", base.kick_strength)?,
        gravity: optional_point(v, "gravity")?,
        group: groups(v, "cGroup", base.group)?,
        radius: number(v, "radius", base.radius)?,
        kickback: number(v, "kickback", base.kickback)?,
    })
}

/// Campos de un objeto. Solo se escribe lo que cambia respecto al valor inicial.
#[derive(Default)]
struct Fields(Vec<(String, Value)>);

fn pair(p: Vec2) -> Value {
    Value::List(vec![Value::Number(p.x), Value::Number(p.y)])
}

impl Fields {
    fn put(&mut self, name: &str, value: Value) {
        self.0.push((name.into(), value));
    }

    fn number(&mut self, name: &str, value: f64) {
        self.put(name, Value::Number(value));
    }

    fn text(&mut self, name: &str, value: &str) {
        self.put(name, Value::Text(value.into()));
    }

    fn differs(&mut self, name: &str, value: f64, initial: f64) {
        if value.to_bits() != initial.to_bits() {
            self.number(name, value);
        }
    }

    fn point(&mut self, name: &str, value: Vec2) {
        if value != Vec2::default() {
            self.put(name, pair(value));
        }
    }

    fn color(&mut self, value: i32, initial: i32) {
        if value != initial {
            self.text("color", &if value < 0 { "transparent".into() } else { format!("{value:06X}") });
        }
    }

    fn groups(&mut self, name: &str, value: i32, initial: i32) {
        if value == initial {
            return;
        }
        let all = value & group::ALL == group::ALL;
        let names = GROUPS.iter().enumerate().filter(|&(i, &(_, bits))| {
            if i == 0 { all } else { value & bits != 0 && !(all && bits & group::ALL != 0) }
        });
        self.put(name, Value::List(names.map(|(_, (name, _))| Value::Text((*name).into())).collect()));
    }

    fn list<T>(&mut self, name: &str, items: &[T], write: impl Fn(&mut Self, &T)) {
        let object = |item| {
            let mut fields = Self::default();
            write(&mut fields, item);
            Value::Object(fields.0)
        };
        self.put(name, Value::List(items.iter().map(object).collect()));
    }

    fn collision(&mut self, b_coef: f64, mask: i32, group: i32) {
        self.differs("bCoef", b_coef, 1.0);
        self.groups("cMask", mask, group::ALL);
        self.groups("cGroup", group, group::WALL);
    }
}

/// El mapa como archivo `.hbs`.
pub fn export(s: &Stadium) -> String {
    let mut all = Fields::default();
    all.text("name", &s.name.as_ref().map(ToString::to_string).unwrap_or_default());
    all.number("width", s.width);
    all.number("height", s.height);
    let mut bg = Fields::default();
    if let Some(kind) = [None, Some("grass"), Some("hockey")].get(s.background.kind as usize).copied().flatten() {
        bg.text("type", kind);
    }
    bg.differs("width", s.background.width, 0.0);
    bg.differs("height", s.background.height, 0.0);
    bg.differs("kickOffRadius", s.background.kickoff_radius, 0.0);
    bg.differs("cornerRadius", s.background.corner_radius, 0.0);
    bg.differs("goalLine", s.background.goal_line, 0.0);
    bg.color(s.background.color, GRASS);
    all.put("bg", Value::Object(bg.0));
    if s.max_view_width != 0 {
        all.number("maxViewWidth", s.max_view_width.into());
    }
    if s.camera_follow == 1 {
        all.text("cameraFollow", "player");
    }
    all.differs("spawnDistance", s.spawn_distance, 200.0);
    if s.full_kickoff_reset {
        all.text("kickOffReset", "full");
    }
    if !s.can_be_stored {
        all.put("canBeStored", Value::Bool(false));
    }
    all.list("vertexes", &s.vertices, |f, v| {
        f.number("x", v.pos.x);
        f.number("y", v.pos.y);
        f.collision(v.b_coef, v.mask, v.group);
    });
    all.list("segments", &s.segments, |f, v| {
        f.number("v0", v.vertices[0].into());
        f.number("v1", v.vertices[1].into());
        f.differs("bias", v.bias, 0.0);
        if v.curve.is_finite() {
            // `curve` es para otros editores; el valor exacto es `curveF`.
            f.number("curve", 114.59155902616465 * libm::atan(1.0 / v.curve));
            f.number("curveF", v.curve);
        }
        if !v.visible {
            f.put("vis", Value::Bool(false));
        }
        f.color(v.color, 0);
        f.collision(v.b_coef, v.mask, v.group);
    });
    all.list("planes", &s.planes, |f, v| {
        let normal = if v.normal.x.is_nan() { Vec2::default() } else { v.normal };
        f.put("normal", pair(normal));
        f.number("dist", v.dist);
        f.collision(v.b_coef, v.mask, v.group);
    });
    all.list("goals", &s.goals, |f, v| {
        f.put("p0", pair(v.p0));
        f.put("p1", pair(v.p1));
        f.text("team", if v.team == Team::Red { "red" } else { "blue" });
    });
    all.list("discs", &s.discs, |f, v| {
        let base = Disc::default();
        f.point("pos", v.pos);
        f.point("speed", v.speed);
        f.point("gravity", v.gravity);
        f.differs("radius", v.radius, base.radius);
        f.differs("bCoef", v.b_coef, base.b_coef);
        f.differs("invMass", v.inv_mass, base.inv_mass);
        f.differs("damping", v.damping, base.damping);
        f.color(v.color as i32, base.color as i32);
        f.groups("cMask", v.mask, base.mask);
        f.groups("cGroup", v.group, base.group);
    });
    all.text("ballPhysics", "disc0");
    all.list("joints", &s.joints, |f, v| {
        f.number("d0", v.discs[0].into());
        f.number("d1", v.discs[1].into());
        f.put("length", pair(vec2(v.min, v.max)));
        f.differs("strength", v.strength, f64::INFINITY);
        f.color(v.color, 0);
    });
    all.put("redSpawnPoints", Value::List(s.red_spawns.iter().map(|&p| pair(p)).collect()));
    all.put("blueSpawnPoints", Value::List(s.blue_spawns.iter().map(|&p| pair(p)).collect()));
    let (p, base) = (&s.player_physics, PlayerPhysics::default());
    let mut f = Fields::default();
    f.differs("bCoef", p.b_coef, base.b_coef);
    f.differs("invMass", p.inv_mass, base.inv_mass);
    f.differs("damping", p.damping, base.damping);
    f.differs("acceleration", p.acceleration, base.acceleration);
    f.differs("kickingAcceleration", p.kicking_acceleration, base.kicking_acceleration);
    f.differs("kickingDamping", p.kicking_damping, base.kicking_damping);
    f.differs("kickStrength", p.kick_strength, base.kick_strength);
    f.point("gravity", p.gravity);
    f.groups("cGroup", p.group, base.group);
    f.differs("radius", p.radius, base.radius);
    f.differs("kickback", p.kickback, base.kickback);
    all.put("playerPhysics", Value::Object(f.0));
    Value::Object(all.0).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SMALL: &str = "{name:'x', width:100, height:50, bg:{}, traits:{t:{x:5, y:6, bCoef:2}}, \
        vertexes:[{trait:'t', y:1}, {x:0, y:0}], segments:[{v0:0, v1:1, curve:-90, bias:3}]";

    fn bytes(stadium: &Stadium) -> Vec<u8> {
        let mut w = Writer::default();
        stadium.write(&mut w);
        w.into_bytes()
    }

    fn error(extra: &str) -> String {
        parse(&format!("{SMALL}{extra}}}")).unwrap_err().to_string()
    }

    #[test]
    fn aplica_rasgos_y_valores_iniciales() {
        let s = parse(&format!("{SMALL}}}")).unwrap();
        assert_eq!((s.vertices[0].pos, s.vertices[0].b_coef), (vec2(5.0, 1.0), 2.0));
        assert_eq!((s.segments[0].vertices, s.segments[0].bias), ([1, 0], -3.0));
        assert_eq!((s.spawn_distance, s.discs.len(), s.discs[0].group), (200.0, 1, 193));
        assert!(s.can_be_stored && !s.full_kickoff_reset);
    }

    #[test]
    fn explica_que_le_pasa_al_mapa() {
        assert_eq!(parse("hola").unwrap_err().to_string(), "No es un mapa de HaxBall: la línea 1 no se entiende");
        assert_eq!(parse("{}").unwrap_err().to_string(), "No es un mapa de HaxBall: le falta el fondo (bg)");
        assert_eq!(error(", planes:[{normal:[0,1], dist:1}, {normal:[0,1]}]"), "Fallo en planes, número 1: falta dist");
        assert_eq!(error(", segments:[{v0:0, v1:7}]"), "Fallo en segments, número 0: v1 apunta al 7, que no existe");
        assert_eq!(error(", ballPhysics:'disc0'"), "El mapa no tiene pelota");
        assert_eq!(error(", discs:[{radius:NaN}]"), "Fallo en discs, número 0: radius no es un número válido");
        assert_eq!(error(", joints:[{d0:0, d1:1}]"), "Fallo en joints, número 0: d1 apunta al 1, que no existe");
        let many = ",{x:0,y:0}".repeat(256);
        assert_eq!(error(&format!(", vertexes:[{}]", &many[1..])), "Tiene 256 en vertexes y el máximo es 255");
    }

    #[test]
    fn los_mapas_oficiales_se_guardan_y_se_recuperan_iguales() {
        for official in Stadium::builtins() {
            let custom = Stadium { builtin: None, ..(**official).clone() };
            assert_eq!(bytes(&parse(&export(&custom)).unwrap()), bytes(&custom), "{:?}", official.name);
        }
    }
}
