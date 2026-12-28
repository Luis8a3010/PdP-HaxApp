//! El modo experimental: la misma partida, con volumen, luz y sombras.
//!
//! La base de cada cosa está en su sitio exacto. Lo que tiene altura solo sube hacia el fondo.

mod real;

use std::{
    collections::VecDeque,
    f32::consts::{PI, TAU},
    time::Instant,
};

use egui::{
    Color32, Mesh, Painter, Pos2, Rect, Shape, Stroke, TextureHandle, TextureOptions, Vec2 as Size, epaint::Vertex,
    pos2, vec2 as size,
};
use nucleo::{
    room::{Player, Room, TeamColors},
    stadium::{Background, Disc, Goal, Segment, Shape as Curve, Stadium, Team, Vec2, vec2},
};

use super::{
    Colors, Outfit, Shot, TRANSPARENT, View, arrow, bubble, colors, draw_arrow, outfit, outline, rgb, slices, stripes,
    team_color,
};
use crate::{
    arena::{Director, Extra},
    brush::{blades, glow, white},
    chat::readable,
    lettering::write_name,
    look::{Depth, Look, Mode},
    motion::{Motion, Rib, ribbons},
    skin::{self, Wardrobe},
};

/// Lo más que se inclina la cámara.
const MAX_TILT: f32 = 0.96;
/// Lo lejos que está la cámara, en anchos de lo que se ve.
const DISTANCE: f32 = 1.3;
/// Más cerca de la cámara que esto, en partes de su distancia, no se dibuja.
const NEAR: f32 = 0.2;
/// Lo que levantan los discos con el relieve al máximo, en unidades del mapa.
const HEIGHT: f32 = 11.0;
/// Lo que se ve de la estela, en segundos.
const TRAIL: f32 = 0.24;
const KICK: f32 = 0.35;
/// Lo que tarda la red en calmarse.
const GOAL: f32 = 3.0;
/// Lo más hondo que puede ser una portería.
const MAX_NET: f64 = 160.0;
/// Entre dos hilos de la red.
const KNOT: f32 = 8.0;
/// De qué grupos es un jugador, y con cuáles choca: la pelota, los otros y las paredes.
const PLAYER: i32 = 0b1_1110;
const PLAYER_MASK: i32 = 0b10_0111;

fn flat(point: Vec2) -> Size {
    size(point.x as f32, point.y as f32)
}

/// Pasa del mapa a la pantalla con altura y perspectiva.
struct Stage {
    center: Pos2,
    camera: Size,
    scale: f32,
    distance: f32,
    sin: f32,
    cos: f32,
}

impl Stage {
    fn new(shot: &Shot, tilt: f32) -> Self {
        let (sin, cos) = (tilt.clamp(0.0, 1.0) * MAX_TILT).sin_cos();
        let distance = (shot.clear.width() / shot.scale * DISTANCE).max(1.0);
        Self { center: shot.clear.center(), camera: flat(shot.camera), scale: shot.scale, distance, sin, cos }
    }

    /// Cuánto se agranda lo que está a esa altura de la cancha.
    fn zoom(&self, y: f32) -> f32 {
        1.0 / (1.0 - (y - self.camera.y) * self.sin / self.distance).max(NEAR)
    }

    /// Lo más cerca de la cámara que se dibuja.
    fn limit(&self) -> f32 {
        if self.sin < 1e-3 { f32::INFINITY } else { self.camera.y + self.distance * (1.0 - NEAR) / self.sin }
    }

    fn at(&self, point: Size, height: f32) -> Pos2 {
        let away = point - self.camera;
        let up = height * (0.5 + 0.5 * self.sin);
        self.center + size(away.x, away.y * self.cos - up) * self.scale * self.zoom(point.y)
    }

    /// El punto del suelo que se ve ahí.
    fn ground(&self, screen: Pos2) -> Size {
        let away = (screen - self.center) / self.scale;
        let y = away.y * self.distance / (self.distance * self.cos + away.y * self.sin).max(1.0);
        self.camera + size(away.x * (1.0 - y * self.sin / self.distance), y)
    }

    fn len(&self, value: f32, y: f32) -> f32 {
        value * self.scale * self.zoom(y)
    }

    /// Una recta del suelo, sin lo que queda detrás de la cámara.
    fn straight(&self, [a, b]: [Size; 2]) -> Option<[Size; 2]> {
        let limit = self.limit();
        let (a, b) = if a.y <= b.y { (a, b) } else { (b, a) };
        if !(a.y < limit && a.is_finite() && b.is_finite()) {
            return None;
        }
        Some([a, if b.y > limit { a + (b - a) * ((limit - a.y) / (b.y - a.y)) } else { b }])
    }
}

/// Cuánto más ancho que en el centro se ve lo del fondo, y cuánto menos lo de delante.
pub fn spread(clear: Rect, tilt: f32) -> [f32; 2] {
    let (sin, cos) = (tilt.clamp(0.0, 1.0) * MAX_TILT).sin_cos();
    let up = clear.height() / 2.0 / (clear.width().max(1.0) * DISTANCE);
    [cos / (cos - up * sin).max(0.05), cos / (cos + up * sin)]
}

/// Una portería con red: por dónde entra la pelota y hasta dónde llega el fondo.
struct Net {
    /// De un poste al otro.
    line: [Size; 2],
    out: Size,
    /// Lo honda que es en cada hilo, repartidos por igual a lo largo de la línea.
    depth: Vec<Option<f32>>,
}

impl Net {
    fn new(goal: &Goal, stadium: &Stadium) -> Option<Self> {
        let ball = stadium.discs.first()?;
        let along = goal.p1 - goal.p0;
        let long = along.dot(along).sqrt();
        if !(1.0..2000.0).contains(&long) {
            return None;
        }
        let middle = (goal.p0 + goal.p1) * 0.5;
        let normal = vec2(along.y / long, -along.x / long);
        // La red queda del lado contrario al centro del campo.
        let out = if normal.dot(middle) < 0.0 { -normal } else { normal };
        let count = (long / f64::from(KNOT)).round().clamp(4.0, 60.0) as u32;
        let depth = (0..=count).map(|i| {
            let from = goal.p0 + along * (f64::from(i) / f64::from(count));
            let solid = stadium.segments.iter().filter(|s| stops(s, ball.mask, ball.group));
            let hits = solid.filter_map(|s| crossing(s, from, out));
            // Más cerca que esto es la propia línea de gol.
            hits.filter(|far| (8.0..MAX_NET).contains(far)).min_by(f64::total_cmp).map(|far| far as f32)
        });
        let depth: Vec<_> = depth.collect();
        let known = depth.iter().flatten().count();
        (known * 2 > depth.len()).then(|| Self { line: [flat(goal.p0), flat(goal.p1)], out: flat(out), depth })
    }

    /// Un punto de la red: a qué parte de la línea y a qué parte del fondo está.
    fn at(&self, i: usize, share: f32, push: f32) -> Option<Size> {
        let along = i as f32 / (self.depth.len() - 1) as f32;
        let far = self.depth[i]?;
        Some(self.line[0] + (self.line[1] - self.line[0]) * along + self.out * ((far + push) * share))
    }

    /// Lo que se hunde cada hilo: donde entró la pelota, y se va calmando.
    fn push(&self, goal: Option<(Size, f32)>, amount: f32) -> impl Fn(usize) -> f32 {
        let along = self.line[1] - self.line[0];
        let (long, count) = (along.length(), self.depth.len() - 1);
        let middle = (self.line[0] + self.line[1]) / 2.0;
        let hit = goal.filter(|(place, _)| (*place - middle).length() < long + MAX_NET as f32).map(|(place, since)| {
            let wave = 17.0 * (-since * 1.4).exp() * (since * 9.0).cos() + 5.0 * (1.0 - since / GOAL).max(0.0);
            ((place - self.line[0]).dot(along) / long, wave * amount)
        });
        move |i| {
            hit.map_or(0.0, |(center, wave)| {
                let away = (i as f32 / count as f32 * long - center) / 26.0;
                wave * (-away * away).exp()
            })
        }
    }
}

/// Una línea pintada en el suelo.
enum Mark {
    Line([Size; 2]),
    /// Centro, radio, dónde empieza y cuánto gira.
    Arc(Size, f32, [f32; 2]),
}

impl Mark {
    fn of(segment: &Segment) -> Self {
        match segment.shape {
            Curve::Straight { .. } => Self::Line([flat(segment.start), flat(segment.end)]),
            Curve::Arc { center, radius, .. } => Self::Arc(flat(center), radius as f32, angles(segment, center)),
        }
    }

    fn points(&self) -> Vec<Size> {
        match *self {
            Self::Line(ends) => ends.into(),
            Self::Arc(center, radius, [from, sweep]) => {
                let steps = (radius * sweep / 5.0).clamp(8.0, 96.0) as usize;
                let angles = (0..=steps).map(|i| from + sweep * i as f32 / steps as f32);
                angles.map(|angle| center + Size::angled(angle) * radius).collect()
            }
        }
    }
}

/// Las líneas que HaxBall pone por su cuenta según el tipo de suelo.
fn marks(background: &Background, look: &Look) -> Vec<(Mark, Color32)> {
    let (w, h) = (background.width as f32, background.height as f32);
    if !(matches!(background.kind, 1 | 2) && w > 0.0 && h > 0.0 && w.max(h) < 1e5) {
        return Vec::new();
    }
    let chalk = colors(background, Mode::Experimental, look).lines;
    let corner = (background.corner_radius as f32).clamp(0.0, w.min(h));
    let (iw, ih) = (w - corner, h - corner);
    let line = |a: Size, b: Size| Mark::Line([a, b]);
    let mut all: Vec<_> = [-h, h].map(|y| (line(size(-iw, y), size(iw, y)), chalk)).into();
    all.extend([-w, w].map(|x| (line(size(x, -ih), size(x, ih)), chalk)));
    if corner > 0.0 {
        for (i, (x, y)) in [(iw, ih), (-iw, ih), (-iw, -ih), (iw, -ih)].into_iter().enumerate() {
            all.push((Mark::Arc(size(x, y), corner, [i as f32 * TAU / 4.0, TAU / 4.0]), chalk));
        }
    }
    let radius = background.kickoff_radius as f32;
    if background.kind == 1 {
        all.push((line(size(0.0, -h), size(0.0, h)), chalk));
        if radius > 0.0 {
            all.push((Mark::Arc(Size::ZERO, radius, [0.0, TAU]), chalk));
        }
        return all;
    }
    // Hockey: el centro a trazos y, en el color de cada equipo, su medio círculo y su línea de gol.
    for i in 0..((h / 15.0) as i32).min(200) {
        let y = -h + 30.0 * i as f32;
        all.push((line(size(0.0, y), size(0.0, (y + 15.0).min(h))), chalk));
    }
    let behind = background.goal_line as f32;
    for (side, color) in [(-1.0, 0xe18977), (1.0, 0x85acf3)] {
        if radius > 0.0 {
            all.push((Mark::Arc(Size::ZERO, radius, [-side * PI / 2.0, PI]), rgb(color)));
        }
        if behind > 0.0 && behind >= corner {
            all.push((line(size(side * (w - behind), -h), size(side * (w - behind), h)), rgb(color)));
        }
    }
    all
}

/// El choque tiene que quererlo cada uno de los dos. Hay mapas con franjas de adorno que solo lo quieren por un lado.
fn stops(segment: &Segment, mask: i32, group: i32) -> bool {
    segment.mask & group != 0 && segment.group & mask != 0
}

/// Un tamaño de letra, en píxeles enteros. Con la cámara inclinada cambia al moverse, y cada tamaño
/// distinto guarda sus letras en memoria: sin redondear, crecería sin parar.
fn letters(len: f32, from: f32, to: f32) -> f32 {
    len.round().clamp(from, to)
}

/// Verde: la hierba se siega a franjas, y un suelo de otro color no.
fn grassy(color: Color32) -> bool {
    let [r, g, b, _] = color.to_array();
    g > r.saturating_add(8) && g > b.saturating_add(8)
}

/// A qué distancia corta el segmento un rayo que sale de `from`.
fn crossing(segment: &Segment, from: Vec2, out: Vec2) -> Option<f64> {
    let cross = |a: Vec2, b: Vec2| a.x * b.y - a.y * b.x;
    match segment.shape {
        Curve::Straight { .. } => {
            let along = segment.end - segment.start;
            let turn = cross(out, along);
            let start = segment.start - from;
            let (far, share) = (cross(start, along) / turn, cross(start, out) / turn);
            (0.0..=1.0).contains(&share).then_some(far)
        }
        Curve::Arc { center, radius, start_normal, end_normal } => {
            let away = center - from;
            let near = away.dot(out);
            let half = (radius * radius - (away.dot(away) - near * near)).sqrt();
            let on_curve = |far: &f64| {
                let point = from + out * *far - center;
                let within = start_normal.dot(point) > 0.0 && end_normal.dot(point) > 0.0;
                within != (segment.curve <= 0.0)
            };
            [near - half, near + half].into_iter().filter(|far| *far > 0.0).find(on_curve)
        }
    }
}

/// Un giro en tres dimensiones, por filas.
type Turn = [[f32; 3]; 3];

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn unit(a: [f32; 3]) -> [f32; 3] {
    let long = dot(a, a).sqrt().max(1e-6);
    a.map(|v| v / long)
}

/// Gira `points` como una pelota de ese radio que rueda `moved`.
fn roll(points: &mut Turn, moved: Size, radius: f32) {
    let far = moved.length();
    if far < 1e-4 || radius <= 0.0 {
        return;
    }
    let axis = [-moved.y / far, moved.x / far, 0.0];
    let (sin, cos) = (far / radius).sin_cos();
    for point in points.iter_mut() {
        let [x, y, z] = *point;
        let across = [axis[1] * z, -axis[0] * z, axis[0] * y - axis[1] * x];
        let keep = dot(axis, *point) * (1.0 - cos);
        // Se corrige lo que se pierde al redondear, o la pelota acabaría deformada.
        *point = unit(std::array::from_fn(|i| point[i] * cos + across[i] * sin + axis[i] * keep));
    }
}

struct Burst {
    at: Instant,
    place: Size,
    color: Color32,
    /// 0 si lo marcó el rojo y 1 si fue el azul.
    side: f32,
}

/// Cómo se ha elegido ver la partida.
#[derive(Clone, Copy)]
pub struct Style<'a> {
    pub mode: Mode,
    pub look: &'a Look,
    pub wardrobe: &'a Wardrobe,
    /// El estadio 3D, si está puesto.
    pub extra: Option<&'a Extra>,
    /// Con el estadio, verlo entero y girado lo que diga.
    pub whole: Option<f32>,
    /// Desde arriba, el borde de los discos justo donde lo pone HaxBall.
    pub snug: bool,
}

/// Lo que se mueve por su cuenta entre una imagen y la siguiente.
pub struct Effects {
    grass: Option<TextureHandle>,
    trail: VecDeque<(Instant, Size)>,
    turn: Turn,
    motion: Motion,
    kicked: Vec<i32>,
    kicks: Vec<(Instant, i32)>,
    scored: Option<Team>,
    goal: Option<Burst>,
    /// La cámara del estadio.
    director: Director,
    born: Instant,
}

impl Default for Effects {
    fn default() -> Self {
        Self {
            grass: None,
            trail: VecDeque::new(),
            turn: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            motion: Motion::default(),
            kicked: Vec::new(),
            kicks: Vec::new(),
            scored: None,
            goal: None,
            director: Director::default(),
            born: Instant::now(),
        }
    }
}

impl Effects {
    /// Este jugador ha dado a la pelota.
    pub fn kick(&mut self, player: i32) {
        self.kicked.push(player);
        self.motion.kicked(player);
    }

    /// Este jugador ha hecho una fake.
    pub fn fake(&mut self, player: i32) {
        self.motion.faked(player);
    }

    /// Los octavos de vuelta que lleva dados la cámara. Con la de siempre, ninguno.
    pub fn eighth(&self) -> u8 {
        self.director.eighth()
    }

    pub fn goal(&mut self, scorer: Team) {
        self.scored = Some(scorer);
    }

    fn follow(&mut self, room: &Room, look: &Look, now: Instant) {
        self.motion.follow(room, now);
        let since = |at: Instant| (now - at).as_secs_f32();
        self.trail.retain(|(at, _)| since(*at) < TRAIL);
        self.kicks.retain(|(at, _)| since(*at) < KICK);
        self.goal.take_if(|goal| since(goal.at) > GOAL);
        self.kicks.extend(self.kicked.drain(..).map(|player| (now, player)));
        let scored = self.scored.take();
        let Some(game) = &room.game else {
            self.trail.clear();
            return;
        };
        let Some(ball) = game.discs.first() else { return };
        let place = flat(ball.pos);
        if !place.is_finite() {
            return;
        }
        if let Some((_, last)) = self.trail.back() {
            let moved = place - *last;
            // Un salto así es un saque, no una pelota que rueda.
            if moved.length() > 100.0 {
                self.trail.clear();
            } else {
                roll(&mut self.turn, moved, ball.radius as f32);
            }
        }
        self.trail.push_back((now, place));
        if let Some(team) = scored {
            self.goal = Some(Burst {
                at: now,
                place,
                color: team_color(look, team),
                side: f32::from(u8::from(team == Team::Blue)),
            });
        }
    }

    fn wakes(&self, look: &Look, now: Instant) -> Vec<Vec<Rib>> {
        if look.wake { self.motion.wakes(now) } else { Vec::new() }
    }

    /// La partida tal como se haya elegido verla.
    pub fn show(&mut self, painter: &Painter, room: &Room, me: i32, shot: &Shot, style: &Style) {
        let Style { mode, look, wardrobe, extra, whole, snug } = *style;
        match (mode, extra) {
            (Mode::Experimental, Some(extra)) => {
                self.draw_real(painter, room, me, shot, look, wardrobe, extra, whole);
            }
            (Mode::Experimental, None) => self.draw(painter, room, me, shot, look, wardrobe),
            _ => {
                let now = Instant::now();
                self.follow(room, look, now);
                super::draw(painter, room, me, shot, mode, look, wardrobe, &self.wakes(look, now), snug);
            }
        }
    }

    /// Lo mismo que `field::draw`, con volumen.
    fn draw(&mut self, painter: &Painter, room: &Room, me: i32, shot: &Shot, look: &Look, wardrobe: &Wardrobe) {
        let now = Instant::now();
        self.follow(room, look, now);
        let depth = look.depth.unwrap_or(crate::look::NIGHT);
        let grass = self.grass.get_or_insert_with(|| {
            let options = TextureOptions {
                wrap_mode: egui::TextureWrapMode::Repeat,
                mipmap_mode: Some(egui::TextureFilter::Linear),
                ..TextureOptions::LINEAR
            };
            painter.ctx().load_texture("cesped-partida", blades(), options)
        });
        let scene = Scene {
            painter,
            stage: Stage::new(shot, depth.tilt),
            depth,
            height: HEIGHT * depth.relief,
            lamps: lamps(&room.stadium),
            ball: room.stadium.discs.first().map_or((0, 0), |ball| (ball.mask, ball.group)),
            look,
            wardrobe,
        };
        scene.ground(grass.id(), &room.stadium.background);
        scene.marks(room);
        scene.lights();
        for goal in &room.stadium.goals {
            if let Some(net) = Net::new(goal, &room.stadium) {
                scene.net(&net, self.goal.as_ref().map(|burst| (burst.place, (now - burst.at).as_secs_f32())));
            }
        }
        scene.walls(&room.stadium.segments);
        let paused = room.game.as_ref().is_some_and(|g| g.pause > 0);
        if let Some(game) = &room.game {
            self.play(&scene, room, &game.discs, me, shot, now);
        }
        if paused {
            painter.rect_filled(painter.clip_rect(), 0.0, Color32::from_rgba_unmultiplied(34, 38, 44, 120));
        }
        scene.vignette();
    }

    fn play(&self, scene: &Scene, room: &Room, discs: &[Disc], me: i32, shot: &Shot, now: Instant) {
        let look = scene.look;
        let owner = |disc: &Disc| disc.player.and_then(|id| room.player(id));
        let view = View { painter: scene.painter, shot, gray: false, snug: false };
        if look.arrows {
            let ball = discs.first().map(|d| (d.pos, rgb(d.color as i32)));
            let players = discs.iter().filter_map(|d| Some((d.pos, team_color(look, owner(d)?.team))));
            for (pos, color) in ball.into_iter().chain(players) {
                if let Some((at, angle)) = arrow(shot, scene.stage.at(flat(pos), 0.0)) {
                    draw_arrow(&view, at, angle, color);
                }
            }
        }
        let shown = |disc: &&Disc| disc.player.is_some() || disc.color as i32 != TRANSPARENT;
        let mut seen: Vec<_> = discs.iter().skip(1).filter(shown).filter(|d| scene.sees(d)).collect();
        // Los de delante tapan a los del fondo.
        seen.sort_by(|a, b| a.pos.y.total_cmp(&b.pos.y));
        let ball = discs.first().filter(|d| scene.sees(d));
        // Sin relleno solo se ve el borde, pintado en el suelo: así señalan las salas un córner o un saque.
        for disc in discs.iter().filter(|d| !shown(d) && d.radius > 0.0 && scene.sees(d)) {
            scene.ring(flat(disc.pos), disc.radius as f32, 0.0, 2.0, EDGE);
        }
        for disc in &seen {
            scene.shadow(flat(disc.pos), disc.radius as f32, scene.tall(disc));
        }
        if let Some(ball) = ball {
            scene.shadow(flat(ball.pos), ball.radius as f32 * 0.9, scene.tall(ball));
            scene.trail(&self.trail, ball, now);
        }
        let wakes = self.wakes(look, now);
        if !wakes.is_empty() {
            scene.painter.add(Shape::mesh(ribbons(&wakes, |at| scene.stage.at(at, 1.0))));
        }
        for disc in &seen {
            if let Some(player) = owner(disc) {
                let kick = self.kicks.iter().rfind(|(_, id)| *id == player.id);
                let kick = kick.map(|(at, _)| (now - *at).as_secs_f32() / KICK);
                scene.player(disc, player, &room.colors, player.id == me, kick);
            } else {
                let color = rgb(disc.color as i32);
                scene.puck(disc, scene.tall(disc), color, |face| scene.fill(face, color));
            }
        }
        for disc in &seen {
            if let Some(player) = owner(disc) {
                scene.name(disc, player, player.id == me);
                if player.typing && look.typing {
                    let radius = disc.radius as f32;
                    let top = scene.stage.at(flat(disc.pos), scene.tall(disc));
                    bubble(&view, top - size(0.0, scene.stage.len(radius + 16.0, disc.pos.y as f32)));
                }
            }
        }
        if let Some(ball) = ball.filter(|b| b.color as i32 != TRANSPARENT) {
            scene.ball(ball, &self.turn);
        }
        if let Some(goal) = &self.goal {
            scene.sparks(goal, (now - goal.at).as_secs_f32());
        }
    }
}

/// Los cuatro focos, en las esquinas del campo.
fn lamps(stadium: &Stadium) -> [Size; 4] {
    let background = &stadium.background;
    let side =
        |own: f64, whole: f64| (if own > 0.0 { own.min(whole.max(1.0)) } else { whole }).clamp(50.0, 5000.0) as f32;
    let (w, h) = (side(background.width, stadium.width), side(background.height, stadium.height));
    [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)].map(|(x, y)| size(x * w * 0.72, y * h * 0.95))
}

struct Scene<'a> {
    painter: &'a Painter,
    stage: Stage,
    depth: Depth,
    /// Lo que levanta un disco.
    height: f32,
    lamps: [Size; 4],
    /// Con qué choca la pelota, y de qué grupos es.
    ball: (i32, i32),
    look: &'a Look,
    wardrobe: &'a Wardrobe,
}

impl Scene<'_> {
    fn night(&self) -> bool {
        self.depth.light > 0.3
    }

    fn sees(&self, disc: &Disc) -> bool {
        let (place, y) = (flat(disc.pos), disc.pos.y as f32);
        let center = self.stage.at(place, 0.0);
        let reach = self.stage.len(disc.radius as f32, y) + 60.0;
        y < self.stage.limit() && center.is_finite() && self.painter.clip_rect().expand(reach).contains(center)
    }

    /// Los discos enormes son decoración: como mucho, una placa.
    fn tall(&self, disc: &Disc) -> f32 {
        let radius = disc.radius as f32;
        if radius > 40.0 { 0.0 } else { self.height.min(radius * 0.9) }
    }

    /// Los puntos de un círculo tumbado a esa altura. El ángulo crece hacia delante.
    fn circle(&self, center: Size, radius: f32, height: f32, from: f32, sweep: f32) -> Vec<Pos2> {
        let steps = (self.stage.len(radius, center.y) * sweep / 5.0).clamp(8.0, 72.0) as usize;
        let angles = (0..=steps).map(|i| from + sweep * i as f32 / steps as f32);
        angles.map(|angle| self.stage.at(center + Size::angled(angle) * radius, height)).collect()
    }

    fn fill(&self, points: Vec<Pos2>, color: Color32) {
        self.painter.add(Shape::convex_polygon(clean(points), color, Stroke::NONE));
    }

    fn stroke(&self, width: f32, y: f32, color: Color32) -> Stroke {
        Stroke::new(self.stage.len(width, y).max(1.0), color)
    }

    fn line(&self, ends: [Size; 2], height: f32, width: f32, color: Color32) {
        let Some(ends) = self.stage.straight(ends) else { return };
        let stroke = self.stroke(width, (ends[0].y + ends[1].y) / 2.0, color);
        self.painter.line_segment(ends.map(|end| self.stage.at(end, height)), stroke);
    }

    fn ring(&self, center: Size, radius: f32, height: f32, width: f32, color: Color32) {
        self.arc(center, radius, height, [0.0, TAU], width, color);
    }

    fn arc(&self, center: Size, radius: f32, height: f32, [from, sweep]: [f32; 2], width: f32, color: Color32) {
        let limit = self.stage.limit();
        if !(center.is_finite() && radius.is_finite() && center.y - radius < limit) {
            return;
        }
        let steps = (self.stage.len(radius, center.y) * sweep / 6.0).clamp(6.0, 160.0) as usize;
        let points = (0..=steps).map(|i| center + Size::angled(from + sweep * i as f32 / steps as f32) * radius);
        let points: Vec<_> = points.filter(|p| p.y < limit).map(|p| self.stage.at(p, height)).collect();
        self.painter.line(points, self.stroke(width, center.y, color));
    }

    /// Una mancha redonda en el suelo que se apaga hacia fuera. `core` es la parte de color entero.
    fn blob(&self, center: Size, radius: f32, core: f32, color: Color32) {
        const SIDES: u32 = 24;
        if !(center + size(0.0, radius)).is_finite() || center.y - radius > self.stage.limit() {
            return;
        }
        let mut mesh = Mesh::default();
        mesh.colored_vertex(self.stage.at(center, 0.0), color);
        for i in 0..SIDES {
            let side = Size::angled(i as f32 / SIDES as f32 * TAU) * radius;
            mesh.colored_vertex(self.stage.at(center + side * core, 0.0), color);
            mesh.colored_vertex(self.stage.at(center + side, 0.0), Color32::TRANSPARENT);
            let (here, next) = (1 + 2 * i, 1 + 2 * ((i + 1) % SIDES));
            mesh.add_triangle(0, here, next);
            mesh.add_triangle(here, here + 1, next);
            mesh.add_triangle(next, here + 1, next + 1);
        }
        self.painter.add(Shape::mesh(mesh));
    }

    /// El trozo de suelo que se ve.
    fn seen(&self) -> Rect {
        let rect = self.painter.clip_rect();
        let corners = [rect.left_top(), rect.right_top(), rect.right_bottom(), rect.left_bottom()];
        let mut seen = Rect::NOTHING;
        for corner in corners {
            seen.extend_with(self.stage.ground(corner).to_pos2());
        }
        seen.max.y = seen.max.y.min(self.stage.limit());
        seen
    }

    fn ground(&self, grass: egui::TextureId, background: &Background) {
        let (rect, seen) = (self.painter.clip_rect(), self.seen());
        let Colors { around, ground, .. } = colors(background, Mode::Experimental, self.look);
        self.painter.rect_filled(rect, 0.0, around);
        let half = size(background.width as f32, background.height as f32);
        let field = Rect::from_center_size(pos2(0.0, 0.0), half * 2.0);
        let field = outline(field, (background.corner_radius as f32).clamp(0.0, 1e4), seen);
        let known = matches!(background.kind, 1 | 2) && half.x > 0.0 && half.y > 0.0 && field.len() >= 3;
        let place = |points: Vec<Pos2>| points.into_iter().map(|p| self.stage.at(p.to_vec2(), 0.0)).collect();
        if known {
            self.fill(place(field.clone()), ground);
        }
        // Franjas verticales, como las que deja un cortacésped. Sin césped marcado, van por todo el suelo.
        let mown = if known { field } else { outline(seen, 0.0, seen) };
        if grassy(if known { ground } else { around }) && self.look.stripes > 0.0 {
            let light = Color32::from_rgba_unmultiplied(255, 255, 190, (self.look.stripes * 40.0) as u8);
            // En pantalla muy finas no se distinguen.
            if self.look.stripe_width * self.stage.scale >= 3.0 {
                for stripe in stripes(&mown, pos2(0.0, 0.0), self.look.stripe_width, size(1.0, 0.0)) {
                    self.fill(place(stripe), light);
                }
            }
        }
        if self.depth.texture > 0.0 {
            self.texture(grass, rect, if background.kind == 1 { 1.0 } else { 0.5 });
        }
    }

    /// La hierba, en una rejilla: con la cámara inclinada, un solo rectángulo saldría torcido.
    fn texture(&self, grass: egui::TextureId, rect: Rect, strength: f32) {
        let (columns, rows) = if self.stage.sin < 1e-3 { (1, 1) } else { (20_u32, 28_u32) };
        let color = white(self.depth.texture * strength);
        let mut mesh = Mesh::with_texture(grass);
        for row in 0..=rows {
            for column in 0..=columns {
                let share = size(column as f32 / columns as f32, row as f32 / rows as f32);
                let pos = rect.min + share * rect.size();
                let uv = (self.stage.ground(pos) / 128.0).to_pos2();
                mesh.vertices.push(Vertex { pos, uv, color });
                if row < rows && column < columns {
                    let here = row * (columns + 1) + column;
                    mesh.add_triangle(here, here + 1, here + columns + 1);
                    mesh.add_triangle(here + 1, here + columns + 1, here + columns + 2);
                }
            }
        }
        self.painter.add(Shape::mesh(mesh));
    }

    /// Las líneas pintadas en el suelo.
    fn marks(&self, room: &Room) {
        for (mark, color) in marks(&room.stadium.background, self.look) {
            self.mark(&mark, 0.0, 3.2, color);
        }
        for segment in room.stadium.segments.iter().filter(|s| s.visible && !self.rises(s)) {
            self.mark(&Mark::of(segment), 0.0, 3.0, rgb(segment.color));
        }
        let Some(game) = &room.game else { return };
        for joint in room.stadium.joints.iter().filter(|j| j.color != TRANSPARENT) {
            let [Some(a), Some(b)] = joint.discs.map(|i| game.discs.get(usize::from(i))) else { continue };
            self.line([flat(a.pos), flat(b.pos)], self.height * 0.5, 3.0, rgb(joint.color));
        }
    }

    fn mark(&self, mark: &Mark, height: f32, width: f32, color: Color32) {
        match *mark {
            Mark::Line(ends) => self.line(ends, height, width, color),
            Mark::Arc(center, radius, turn) => self.arc(center, radius, height, turn, width, color),
        }
    }

    /// Una pared de verdad: choca con la pelota o con alguien.
    fn rises(&self, segment: &Segment) -> bool {
        let (mask, group) = self.ball;
        self.height > 0.5 && (stops(segment, mask, group) || stops(segment, PLAYER_MASK, PLAYER))
    }

    /// Las paredes suben la mitad que los discos, para que no tapen la jugada.
    fn walls(&self, segments: &[Segment]) {
        let height = self.height * 0.5;
        for segment in segments.iter().filter(|s| s.visible && self.rises(s)) {
            let color = rgb(segment.color);
            self.wall(segment, height, color.lerp_to_gamma(Color32::BLACK, 0.55));
            self.mark(&Mark::of(segment), height, 3.0, color);
        }
    }

    /// El lado de una pared, del suelo a su altura.
    fn wall(&self, segment: &Segment, height: f32, color: Color32) {
        let points: Vec<Size> = match segment.shape {
            Curve::Straight { .. } => {
                let Some(ends) = self.stage.straight([flat(segment.start), flat(segment.end)]) else { return };
                ends.into()
            }
            Curve::Arc { center, radius, .. } => {
                let (middle, radius, [from, sweep]) = (flat(center), radius as f32, angles(segment, center));
                let steps = (self.stage.len(radius, middle.y) * sweep / 6.0).clamp(6.0, 160.0) as usize;
                let all = (0..=steps).map(|i| middle + Size::angled(from + sweep * i as f32 / steps as f32) * radius);
                all.filter(|p| p.y < self.stage.limit()).collect()
            }
        };
        if points.len() < 2 || !points.iter().all(|p| p.is_finite()) {
            return;
        }
        let mut mesh = Mesh::default();
        for (i, point) in (0_u32..).zip(points) {
            mesh.colored_vertex(self.stage.at(point, 0.0), color);
            mesh.colored_vertex(self.stage.at(point, height), color);
            if i > 0 {
                mesh.add_triangle(2 * i - 2, 2 * i - 1, 2 * i);
                mesh.add_triangle(2 * i - 1, 2 * i, 2 * i + 1);
            }
        }
        self.painter.add(Shape::mesh(mesh));
    }

    /// La noche y los focos, solo sobre el suelo: a los jugadores se les tiene que ver siempre bien.
    fn lights(&self) {
        let light = self.depth.light;
        if light <= 0.0 {
            return;
        }
        let dark = Color32::from_rgba_unmultiplied(5, 12, 34, (light * 118.0) as u8);
        self.painter.rect_filled(self.painter.clip_rect(), 0.0, dark);
        let beam = [74.0, 70.0, 52.0].map(|c| (c * light) as u8);
        let beam = Color32::from_rgb_additive(beam[0], beam[1], beam[2]);
        let radius = self.lamps[3].length().max(150.0) * 1.15;
        for lamp in self.lamps {
            self.blob(lamp, radius, 0.02, beam);
        }
    }

    /// De noche, una sombra por foco: más larga y más débil cuanto más lejos queda. De día, la del sol.
    fn shadow(&self, place: Size, radius: f32, height: f32) {
        let strength = self.depth.shadows;
        if strength <= 0.0 {
            return;
        }
        let long = 3.0 + height * 1.3;
        let dark = |alpha: f32| Color32::from_rgba_unmultiplied(0, 8, 4, (alpha.min(1.0) * 255.0) as u8);
        if !self.night() {
            return self.blob(place + size(0.6, 0.45) * long, radius * 1.2, 0.72, dark(strength * 0.6));
        }
        let reach = self.lamps[3].length().max(150.0);
        for lamp in self.lamps {
            let away = place - lamp;
            let far = away.length().max(1.0) / reach;
            let offset = away.normalized() * long * (0.7 + 0.6 * far);
            self.blob(place + offset, radius * 1.2, 0.68, dark(strength * 0.42 / (0.7 + far)));
        }
    }

    fn net(&self, net: &Net, goal: Option<(Size, f32)>) {
        let count = net.depth.len() - 1;
        let middle = (net.line[0] + net.line[1]) / 2.0;
        let push = net.push(goal, self.depth.net);
        let color = white(0.38);
        // Cuelga del larguero y toca el suelo al fondo.
        let up = |share: f32| self.height * (1.0 - share);
        let limit = self.stage.limit();
        let draw = |points: Vec<Option<(Size, f32)>>| {
            for part in points.split(Option::is_none) {
                let points = part.iter().flatten().filter(|(p, _)| p.y < limit);
                let points: Vec<_> = points.map(|(p, height)| self.stage.at(*p, *height)).collect();
                self.painter.line(points, Stroke::new(self.stage.len(0.8, middle.y).max(0.6), color));
            }
        };
        let shares = [0.0, 0.2, 0.4, 0.6, 0.8, 1.0];
        for i in 0..=count {
            draw(shares.iter().map(|&s| Some((net.at(i, s, push(i))?, up(s)))).collect());
        }
        for share in &shares[1..] {
            draw((0..=count).map(|i| Some((net.at(i, *share, push(i))?, up(*share)))).collect());
        }
        if self.height > 0.5 {
            self.line(net.line, self.height, 2.6, Color32::from_rgb(0xee, 0xf2, 0xf5));
        }
    }

    /// Un disco con canto. `face` pinta su cara, que llega como los puntos de su borde.
    fn puck(&self, disc: &Disc, height: f32, color: Color32, face: impl FnOnce(Vec<Pos2>)) {
        const SIDES: u32 = 20;
        let (place, radius) = (flat(disc.pos), disc.radius as f32);
        if height > 0.0 {
            let mut mesh = Mesh::default();
            // La luz llega de la izquierda: el canto se oscurece hacia la derecha.
            for i in 0..=SIDES {
                let angle = PI * i as f32 / SIDES as f32;
                let side = place + Size::angled(angle) * radius;
                let tone = color.lerp_to_gamma(Color32::BLACK, 0.5 + 0.2 * angle.cos());
                mesh.colored_vertex(self.stage.at(side, 0.0), tone);
                mesh.colored_vertex(self.stage.at(side, height), tone);
                if i > 0 {
                    mesh.add_triangle(2 * i - 2, 2 * i - 1, 2 * i);
                    mesh.add_triangle(2 * i - 1, 2 * i, 2 * i + 1);
                }
            }
            self.painter.add(Shape::mesh(mesh));
            let mut low = self.circle(place, radius, 0.0, 0.0, PI);
            low.insert(0, self.stage.at(place + size(radius, 0.0), height));
            low.push(self.stage.at(place - size(radius, 0.0), height));
            self.painter.line(low, self.stroke(1.6, place.y, EDGE));
        }
        face(self.circle(place, radius, height, 0.0, TAU));
        let light = self.stage.at(place - size(0.0, radius * 0.35), height);
        let light = glow(light, self.stage.len(radius * 0.62, place.y), white(0.2), Color32::TRANSPARENT);
        self.painter.add(Shape::mesh(light));
        self.ring(place, radius, height, 1.8, EDGE);
    }

    fn player(&self, disc: &Disc, player: &Player, colors: &[TeamColors; 2], own: bool, kick: Option<f32>) {
        let (place, radius, height) = (flat(disc.pos), disc.radius as f32, self.tall(disc));
        if own && self.look.ring > 0.0 {
            self.ring(place, radius + 8.0, 0.0, 2.4, white(self.look.ring));
        }
        let outfit = outfit(player, colors, own, self.look, self.wardrobe);
        let Outfit { base, kit, worn, .. } = &outfit;
        let base = *base;
        self.puck(disc, height, base, |face| {
            self.fill(face, base);
            if let Some(worn) = worn {
                skin::face(self.painter, worn.wear, false, |at| {
                    self.stage.at(place + at * radius * skin::INNER, height)
                });
            }
            if let Some(team) = kit.filter(|team| team.stripes.len() > 1) {
                for (slice, color) in slices(team, |a| self.stage.at(place + Size::angled(a) * radius, height)) {
                    self.fill(slice, color);
                }
            }
        });
        if player.kicking {
            self.ring(place, radius, height, 2.2, Color32::WHITE);
        }
        if let Some(share) = kick.filter(|_| self.depth.trail > 0.0) {
            self.ring(place, radius + share * 16.0, height, 2.4, white((1.0 - share) * 0.85));
        }
        let at = self.stage.at(place, height);
        outfit.write(self.painter, at, self.stage.len(radius, place.y), self.look, false);
    }

    fn name(&self, disc: &Disc, player: &Player, own: bool) {
        let Some(name) = player.name.as_ref().filter(|_| self.look.names && (self.look.own_name || !own)) else {
            return;
        };
        let place = flat(disc.pos) + size(0.0, disc.radius as f32 + 4.0);
        let points = letters(self.stage.len(self.look.name_size, place.y), 9.0, 40.0);
        let (at, name) = (self.stage.at(place, 0.0), readable(&name.to_string()));
        let color = self.look.letters.name_color(team_color(self.look, player.team));
        write_name(self.painter, at, points, &name, &self.look.letters.name, color, true);
    }

    fn trail(&self, trail: &VecDeque<(Instant, Size)>, ball: &Disc, now: Instant) {
        // Despacio no deja estela.
        let speed = flat(ball.speed).length();
        let strength = self.depth.trail * ((speed - 1.5) / 3.0).clamp(0.0, 1.0);
        if strength <= 0.0 || trail.len() < 3 {
            return;
        }
        let height = self.tall(ball) * 0.5;
        let mut mesh = Mesh::default();
        let mut side = Size::ZERO;
        for (i, (at, place)) in trail.iter().enumerate() {
            let next = trail[(i + 1).min(trail.len() - 1)].1 - trail[i.saturating_sub(1)].1;
            if next.length() > 0.01 {
                side = next.normalized().rot90();
            }
            let left = 1.0 - ((now - *at).as_secs_f32() / TRAIL).min(1.0);
            let half = side * ball.radius as f32 * 0.9 * left;
            let color = Color32::from_rgba_unmultiplied(255, 250, 215, (strength * left * 120.0) as u8);
            mesh.colored_vertex(self.stage.at(*place + half, height), color);
            mesh.colored_vertex(self.stage.at(*place - half, height), color);
            if let Some(i) = u32::try_from(i).ok().filter(|i| *i > 0) {
                mesh.add_triangle(2 * i - 2, 2 * i - 1, 2 * i);
                mesh.add_triangle(2 * i - 1, 2 * i, 2 * i + 1);
            }
        }
        self.painter.add(Shape::mesh(mesh));
    }

    /// Una esfera con parches que ruedan de verdad.
    fn ball(&self, disc: &Disc, turn: &Turn) {
        let place = flat(disc.pos);
        let radius = self.stage.len(disc.radius as f32, place.y);
        let center = self.stage.at(place, self.tall(disc) * 0.5);
        let color = rgb(disc.color as i32);
        self.painter.circle_filled(center, radius, color);
        if radius > 4.0 {
            let bright = color.intensity();
            let patch = if bright > 0.35 {
                color.lerp_to_gamma(Color32::from_rgb(0x1c, 0x22, 0x2a), 0.85)
            } else {
                color.lerp_to_gamma(Color32::WHITE, 0.55)
            };
            // Sin suavizar: de canto, un parche es tan fino que sus bordes sacarían picos.
            let mut mesh = Mesh::default();
            for middle in patches() {
                // Del balón a cómo está girado ahora.
                let middle: [f32; 3] = std::array::from_fn(|i| (0..3).map(|j| turn[j][i] * middle[j]).sum());
                if middle[2] > -0.25 {
                    let first = mesh.vertices.len() as u32;
                    for point in spot(middle) {
                        mesh.colored_vertex(center + size(point[0], point[1]) * radius, patch);
                    }
                    (1..4).for_each(|i| mesh.add_triangle(first, first + i, first + i + 1));
                }
            }
            self.painter.add(Shape::mesh(mesh));
        }
        let shine = glow(center - size(0.3, 0.38) * radius, radius * 0.6, white(0.5), Color32::TRANSPARENT);
        self.painter.add(Shape::mesh(shine));
        let shade = glow(center, radius, Color32::TRANSPARENT, Color32::from_rgba_unmultiplied(0, 0, 20, 60));
        self.painter.add(Shape::mesh(shade));
        self.painter.circle_stroke(center, radius, self.stroke(1.5, place.y, EDGE));
    }

    /// Papelillos del gol.
    fn sparks(&self, goal: &Burst, since: f32) {
        if self.depth.trail <= 0.0 {
            return;
        }
        for i in 0..70_u16 {
            let (angle, speed) = (f32::from(i) * 2.4, 40.0 + f32::from(i * 37 % 90));
            let life = 1.2 + f32::from(i % 7) * 0.22;
            if since > life {
                continue;
            }
            let far = 1.0 - (-since * 2.0).exp();
            let place = goal.place + Size::angled(angle) * speed * far * 1.3;
            // Suben y caen.
            let height = (60.0 * since * (life - since)).max(0.0) * self.depth.relief;
            let color = [goal.color, Color32::from_rgb(255, 241, 196), Color32::WHITE][usize::from(i) % 3];
            let half = Size::angled(angle + since * 6.0) * 3.0;
            let color = color.gamma_multiply((1.0 - since / life) * self.depth.trail.sqrt());
            self.line([place - half, place + half], height, 3.0, color);
        }
    }

    /// Las esquinas, un poco más oscuras.
    fn vignette(&self) {
        const SIDES: u32 = 32;
        let rect = self.painter.clip_rect();
        let dark = Color32::from_rgba_unmultiplied(0, 4, 10, ((0.12 + self.depth.light * 0.36) * 255.0) as u8);
        let mut mesh = Mesh::default();
        for i in 0..SIDES {
            let side = Size::angled(i as f32 / SIDES as f32 * TAU) * rect.size();
            mesh.colored_vertex(rect.center() + side * 0.34, Color32::TRANSPARENT);
            mesh.colored_vertex(rect.center() + side * 0.72, dark);
            let next = (i + 1) % SIDES;
            mesh.add_triangle(2 * i, 2 * i + 1, 2 * next);
            mesh.add_triangle(2 * next, 2 * i + 1, 2 * next + 1);
        }
        self.painter.add(Shape::mesh(mesh));
    }
}

/// Sin puntos repetidos ni formas casi sin área: al suavizar sus bordes saldrían picos.
fn clean(mut points: Vec<Pos2>) -> Vec<Pos2> {
    points.dedup_by(|a, b| (*a - *b).length() < 0.2);
    while points.len() > 1 && (points[0] - points[points.len() - 1]).length() < 0.2 {
        points.pop();
    }
    let next = points.iter().cycle().skip(1);
    let area = points.iter().zip(next).map(|(a, b)| a.x * b.y - b.x * a.y).sum::<f32>().abs() / 2.0;
    if points.len() < 3 || area < 0.5 { Vec::new() } else { points }
}

const EDGE: Color32 = Color32::from_rgba_premultiplied(8, 9, 13, 220);

/// Dónde empieza un segmento curvo y cuánto gira.
fn angles(segment: &Segment, center: Vec2) -> [f32; 2] {
    let angle = |p: Vec2| flat(p - center).angle();
    let start = angle(segment.start);
    [start, (angle(segment.end) - start).rem_euclid(TAU)]
}

/// Los centros de los doce parches de un balón: las puntas de un icosaedro.
fn patches() -> [[f32; 3]; 12] {
    const GOLD: f32 = std::f32::consts::GOLDEN_RATIO;
    let mut all = [[0.0; 3]; 12];
    for (i, patch) in all.iter_mut().enumerate() {
        let (a, b) = (if i & 1 == 0 { 1.0 } else { -1.0 }, if i & 2 == 0 { GOLD } else { -GOLD });
        *patch = unit(match i / 4 {
            0 => [0.0, a, b],
            1 => [a, b, 0.0],
            _ => [b, 0.0, a],
        });
    }
    all
}

/// Las cinco puntas de un parche. Lo que queda por detrás se pega al borde.
fn spot(middle: [f32; 3]) -> [[f32; 3]; 5] {
    let away = if middle[0].abs() < 0.8 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] };
    let cross =
        |a: [f32; 3], b: [f32; 3]| [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
    let u = unit(cross(middle, away));
    let v = cross(middle, u);
    std::array::from_fn(|i| {
        let (sin, cos) = (i as f32 * TAU / 5.0).sin_cos();
        let point = unit(std::array::from_fn(|k| middle[k] + 0.32 * (u[k] * cos + v[k] * sin)));
        if point[2] < 0.0 { unit([point[0], point[1], 0.0]) } else { point }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shot() -> Shot {
        let clear = Rect::from_min_size(pos2(0.0, 40.0), size(1000.0, 500.0));
        Shot { camera: vec2(120.0, -30.0), scale: 1.25, clear }
    }

    #[test]
    fn un_disco_sin_color_enseña_su_borde_en_el_suelo() {
        let room = super::super::signal();
        let clear = Rect::from_min_size(pos2(0.0, 0.0), size(1000.0, 1000.0));
        let shot = Shot { camera: Vec2::default(), scale: 1.0, clear };
        let look = Look { depth: Some(Depth { tilt: 0.0, ..crate::look::NIGHT }), ..Look::new(Mode::Experimental) };
        let input = egui::RawInput { screen_rect: Some(clear), ..Default::default() };
        let mut output = egui::Context::default().run_ui(input, |ui| {
            Effects::default().draw(ui.painter(), &room, 0, &shot, &look, &Wardrobe::default());
        });
        output.textures_delta.clear();
        let around = |points: &[Pos2]| {
            points.len() > 40 && points.iter().all(|p| ((*p - clear.center()).length() - 420.0).abs() < 0.5)
        };
        let drawn = |shape: &egui::epaint::ClippedShape| match &shape.shape {
            Shape::Path(path) => path.fill == Color32::TRANSPARENT && around(&path.points),
            _ => false,
        };
        assert!(output.shapes.iter().any(drawn));
    }

    #[test]
    fn sin_inclinar_todo_esta_donde_en_los_otros_modos() {
        let (stage, shot) = (Stage::new(&shot(), 0.0), shot());
        let view = View {
            painter: &Painter::new(egui::Context::default(), egui::LayerId::background(), Rect::EVERYTHING),
            shot: &shot,
            gray: false,
            snug: false,
        };
        for (x, y) in [(0.0, 0.0), (300.0, -170.0), (-700.0, 90.0)] {
            let point = vec2(x, y);
            assert!((stage.at(flat(point), 0.0) - view.at(point)).length() < 0.01);
        }
    }

    #[test]
    fn de_la_pantalla_al_suelo_y_vuelta() {
        for tilt in [0.0, 0.3, 0.65, 1.0] {
            let stage = Stage::new(&shot(), tilt);
            for screen in [pos2(0.0, 0.0), pos2(1000.0, 0.0), pos2(500.0, 290.0), pos2(20.0, 540.0)] {
                let back = stage.at(stage.ground(screen), 0.0);
                assert!((back - screen).length() < 0.05, "{tilt} {screen:?} {back:?}");
            }
        }
    }

    #[test]
    fn inclinar_no_deja_ver_mas_ancho_que_el_limite_del_mapa() {
        let clear = shot().clear;
        assert_eq!(spread(clear, 0.0), [1.0, 1.0]);
        for tilt in [0.4, 1.0] {
            let [far, near] = spread(clear, tilt);
            assert!(far > 1.0 && near < 1.0);
            // Al dibujar a `escala * far`, el fondo mide justo lo que se veía sin inclinar.
            let stage = Stage::new(&Shot { scale: 1.25 * far, ..shot() }, tilt);
            let top = [clear.left_top(), clear.right_top()].map(|corner| stage.ground(corner).x);
            assert!((top[1] - top[0] - clear.width() / 1.25).abs() < 0.1, "{tilt}");
        }
    }

    #[test]
    fn una_recta_no_se_tuerce_al_pasar_por_detras_de_la_camara() {
        let stage = Stage::new(&shot(), 1.0);
        let whole = [size(400.0, -200.0), size(400.0, 9000.0)];
        let [a, b] = stage.straight(whole).unwrap().map(|p| stage.at(p, 0.0));
        let middle = stage.at(size(400.0, 100.0), 0.0);
        let turn = (b - a).normalized().rot90().dot(middle - a);
        assert!(turn.abs() < 0.05, "{turn}");
        assert!(stage.straight([size(0.0, 9000.0), size(5.0, 9000.0)]).is_none());
        assert!(stage.straight([size(f32::NAN, 0.0), size(5.0, 1.0)]).is_none());
    }

    #[test]
    fn la_red_del_clasico_llega_hasta_su_fondo() {
        let stadium = &Stadium::builtins()[0];
        let nets: Vec<_> = stadium.goals.iter().filter_map(|goal| Net::new(goal, stadium)).collect();
        assert_eq!(nets.len(), 2);
        for net in nets {
            assert!(net.out.x * net.line[0].x > 0.0);
            let deepest = net.depth.iter().flatten().fold(0.0_f32, |a, b| a.max(*b));
            assert!((20.0..60.0).contains(&deepest), "{deepest}");
        }
    }

    #[test]
    fn una_porteria_sin_fondo_o_imposible_no_lleva_red() {
        let goal = |x: f64, y: f64| Goal { p0: vec2(x, -y), p1: vec2(x, y), team: Team::Red };
        let empty = Stadium { segments: Vec::new(), ..Stadium::clone(&Stadium::builtins()[0]) };
        assert!(Net::new(&goal(370.0, 64.0), &empty).is_none());
        for (x, y) in [(370.0, 0.0), (f64::NAN, 64.0), (1e300, 1e300), (370.0, f64::INFINITY)] {
            assert!(Net::new(&goal(x, y), &Stadium::builtins()[0]).is_none());
        }
    }

    #[test]
    fn una_linea_de_adorno_no_se_levanta() {
        let mut segment = Stadium::builtins()[0].segments[0].clone();
        (segment.mask, segment.group) = (1, 32);
        assert!(stops(&segment, 63, 193));
        // Quiere parar a la pelota, pero la pelota no choca con su grupo.
        segment.group = 1 << 28;
        assert!(!stops(&segment, 63, 193));
        (segment.mask, segment.group) = (0, 32);
        assert!(!stops(&segment, 63, 193) && !stops(&segment, PLAYER_MASK, PLAYER));
    }

    #[test]
    fn solo_lo_verde_lleva_franjas() {
        assert!(grassy(rgb(0x3c6f38)) && grassy(rgb(0x2b591c)));
        assert!(!grassy(rgb(0x1d2431)) && !grassy(rgb(0x808080)) && !grassy(rgb(0xc8a060)));
    }

    #[test]
    fn cruzar_el_campo_inclinado_usa_pocos_tamanos_de_letra() {
        let stage = Stage::new(&shot(), 0.65);
        let sizes = (-2000..2000).map(|i| letters(stage.len(14.0, i as f32 / 10.0), 9.0, 40.0).to_bits());
        assert!(sizes.collect::<std::collections::HashSet<_>>().len() < 12);
        assert_eq!((letters(2.0, 9.0, 40.0), letters(99.0, 9.0, 40.0)), (9.0, 40.0));
    }

    #[test]
    fn una_forma_con_puntos_repetidos_se_limpia() {
        let square = [pos2(0.0, 0.0), pos2(9.0, 0.0), pos2(9.0, 9.0), pos2(0.0, 9.0)];
        let repeated = vec![square[0], square[0], square[1], square[2], square[2], square[3], square[0]];
        assert_eq!(clean(repeated), square);
        assert!(clean(vec![pos2(0.0, 0.0), pos2(9.0, 0.0), pos2(4.0, 0.01)]).is_empty());
        assert!(clean(Vec::new()).is_empty());
    }

    #[test]
    fn la_pelota_rueda_hacia_donde_va_y_no_se_deforma() {
        let mut turn = Effects::default().turn;
        // Un cuarto de vuelta hacia la derecha: lo de arriba queda a la derecha.
        roll(&mut turn, size(10.0 * PI / 2.0, 0.0), 10.0);
        assert!((turn[2][0] - 1.0).abs() < 1e-3, "{turn:?}");
        for i in 0..20_000 {
            roll(&mut turn, Size::angled(i as f32) * 7.0, 10.0);
        }
        for i in 0..3 {
            assert!((dot(turn[i], turn[i]) - 1.0).abs() < 1e-3);
            assert!(dot(turn[i], turn[(i + 1) % 3]).abs() < 1e-2, "{turn:?}");
        }
    }
}
