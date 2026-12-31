//! La partida dentro del estadio en tres dimensiones. Lo que se lee (nombres, avatares, flechas) se escribe encima.

use super::*;
use crate::arena::{
    self, Ball, Dress, Extra, Eye, Figure, Frame, Ground, HEAD, Matter, POST, Pose, Puck, Shoot, Solid, TALL,
    View as From, linear,
};
use crate::motion::{Body, LANES, THIN, WAKE};
use crate::skin::Design;

/// Lo que se levantan las paredes del mapa.
const WALL: f32 = 7.0;
/// Las líneas, un pelo por encima del suelo para que no se confundan con él.
const PAINT: f32 = 0.25;
/// Con las cámaras bajas hay hierba de verdad, y la cal la cubre casi del todo.
const CHALK: f32 = 1.1;
/// Lo que mide de verdad la portería cuando hay muñecos: si no, no cabrían debajo.
const HIGH_POST: f32 = 74.0;
/// Lo ancho del minimapa, en puntos.
const MAP: f32 = 190.0;

fn faded(color: Color32, share: f32) -> [f32; 4] {
    let mut color = linear(color);
    color[3] = share.clamp(0.0, 1.0);
    color
}

/// Un triángulo de luz, sin sombra ni relieve.
fn spark(into: &mut Solid, points: [[f32; 3]; 3], color: [f32; 4]) {
    let extra = [0.0, 0.0, Matter::Glow as u8 as f32, 0.0];
    into.0.extend(points.map(|at| arena::Point { at, normal: [0.0, 0.0, 1.0], color, extra }));
}

/// La estela de una fake: tres cintas de luz a ras de la ficha, o a tres alturas del cuerpo.
fn streak(into: &mut Solid, wake: &[Rib], people: bool) {
    for pair in wake.windows(2) {
        let color = faded(WAKE, pair[1].glow * 0.95);
        if people {
            for (height, half) in [(9.0, 1.7), (30.0, 1.4), (50.0, 1.1)] {
                let [a, b, c, d] =
                    [(0, -half), (0, half), (1, -half), (1, half)].map(|(i, z)| up(pair[i].at, height + z));
                spark(into, [a, b, c], color);
                spark(into, [b, c, d], color);
            }
            continue;
        }
        for lane in LANES {
            let [a, b, c, d] = [(0, -THIN), (0, THIN), (1, -THIN), (1, THIN)]
                .map(|(i, edge)| up(pair[i].at + pair[i].side * (lane + edge), 3.0));
            spark(into, [a, b, c], color);
            spark(into, [b, c, d], color);
        }
    }
}

fn up(at: Size, height: f32) -> [f32; 3] {
    [at.x, at.y, height]
}

/// Lo que levanta un disco. Los enormes son decoración: como mucho, una placa.
fn tall(disc: &Disc) -> f32 {
    let radius = disc.radius as f32;
    if radius > 40.0 { 0.6 } else { TALL.min(radius * 0.9) }
}

/// Una portería con su larguero, y la red colgando.
fn goal(into: &mut Solid, net: &Net, burst: Option<(Size, f32)>, amount: f32, eye: [f32; 3], high: f32) {
    let white = [0.86, 0.88, 0.9, 1.0];
    let post = |into: &mut Solid, a, b, radius| into.tube([a, b], radius, 10, white, Matter::Plastic);
    let [a, b] = net.line;
    for foot in net.line {
        post(into, up(foot, 0.0), up(foot, high), 2.1);
    }
    post(into, up(a, high), up(b, high), 2.1);
    let push = net.push(burst, amount);
    let count = net.depth.len() - 1;
    // Sale casi recta del larguero y cae al fondo.
    let hung = |share: f32| high * (1.0 - share.powf(2.6));
    let point = |i: usize, share: f32| Some(up(net.at(i, share, push(i))?, hung(share)));
    let mut thread = |from: Option<[f32; 3]>, to: Option<[f32; 3]>| {
        if let (Some(from), Some(to)) = (from, to) {
            into.thread([from, to], 0.55, eye, [0.8, 0.82, 0.85, 1.0], Matter::Cloth);
        }
    };
    let shares = [0.0, 0.17, 0.34, 0.5, 0.64, 0.76, 0.86, 0.94, 1.0];
    for i in 0..=count {
        for pair in shares.windows(2) {
            thread(point(i, pair[0]), point(i, pair[1]));
        }
        if i < count {
            shares[1..].iter().for_each(|share| thread(point(i, *share), point(i + 1, *share)));
        }
    }
}

/// Cómo está puesto un jugador ahora mismo.
fn pose(body: &Body, time: f32, party: Option<(bool, f32)>) -> Pose {
    let share = party.map_or(0.0, |(_, share)| share);
    let glad = party.is_some_and(|(glad, _)| glad);
    Pose {
        heading: body.heading,
        phase: body.phase,
        run: body.run,
        kick: body.kick,
        trick: body.trick,
        joy: if glad { share } else { 0.0 },
        grief: if glad { 0.0 } else { share * (1.0 - body.run) },
        time,
        own: body.id as f32 * 2.4,
    }
}

/// La ropa de un jugador: la camiseta de la sala o su skin, y el resto a juego.
fn dress(player: &Player, outfit: &Outfit) -> Dress {
    let base = linear(outfit.base);
    let name = player.name.as_ref().map(ToString::to_string).unwrap_or_default();
    let (skin, hair, style) = arena::person_of(&name);
    let (mut shirt, mut stripes, mut angle, mut pattern) = ([base; 3], 1, 0.0, 0);
    let mut ink = linear(outfit.text);
    if let Some(kit) = outfit.kit.filter(|kit| !kit.stripes.is_empty()) {
        for (into, color) in shirt.iter_mut().zip(&kit.stripes) {
            *into = linear(rgb(*color));
        }
        (stripes, angle) = (kit.stripes.len().min(3) as u8, f32::from(kit.angle) * TAU / 256.0);
    } else if let Some(worn) = outfit.worn.as_ref().filter(|worn| worn.wear.design != Design::Picture) {
        let [a, b] = worn.wear.colors.map(|[r, g, b]| linear(Color32::from_rgb(r, g, b)));
        shirt = [a, b, b];
        pattern = match worn.wear.design {
            Design::Stripes => 1,
            Design::Sash => 2,
            Design::Halves => 3,
            Design::Band => 4,
            Design::Hoops => 5,
            Design::Quarters => 6,
            Design::Chevrons | Design::Peak | Design::Bolt => 7,
            Design::Collar => 8,
            Design::Lava | Design::Ice | Design::Galaxy | Design::Ink | Design::Camouflage | Design::Marble => 9,
            _ => 10,
        };
        let light = (a[0] * 0.3 + a[1] * 0.6 + a[2] * 0.1).max(if pattern == 10 { 0.0 } else { b[1] * 0.6 });
        ink = if light > 0.32 { [0.01, 0.012, 0.016, 1.0] } else { [0.9, 0.92, 0.94, 1.0] };
    }
    let boots = [0xf2f4f5, 0xff5a36, 0x101418, 0xe9f04a, 0x2fb7d6, 0xd8b46a];
    let boots = linear(rgb(boots[(player.id.unsigned_abs() % 6) as usize]));
    // De qué equipo es se ve siempre en las medias, lleve lo que lleve arriba.
    let light = shirt[0][0] * 0.3 + shirt[0][1] * 0.6 + shirt[0][2] * 0.1;
    let shorts = if light > 0.45 { [0.02, 0.024, 0.034, 1.0] } else { [0.74, 0.76, 0.78, 1.0] };
    let number = outfit.avatar.trim().parse().ok().filter(|number| *number < 100);
    Dress { shirt, stripes, angle, pattern, shorts, socks: base, boots, skin, hair, style, number, ink }
}

/// Lo que enseña la cámara de siempre en un mapa que limita lo que se ve. Las demás no pueden enseñar más.
fn window(shot: &Shot, stadium: &Stadium) -> Option<Rect> {
    let half = shot.clear.size() / shot.scale / 2.0 + size(20.0, 20.0);
    let middle = flat(shot.camera).to_pos2();
    (stadium.max_view_width > 0).then(|| Rect::from_min_max(middle - half, middle + half))
}

/// El estadio entero, desde lo alto y dando la vuelta.
fn from_outside(clear: Rect, stadium: &Stadium, turn: f32) -> Eye {
    let number = |value: f64| if value.is_finite() { value.clamp(80.0, 6000.0) as f32 } else { 500.0 };
    let (wide, high) = (number(stadium.width) + 330.0, number(stadium.height) + 330.0);
    let (sin, cos) = 0.98_f32.sin_cos();
    // De lado cabe lo largo y de punta lo ancho: siempre lo justo.
    let across = (wide * turn.cos()).hypot(high * turn.sin());
    let deep = (wide * turn.sin()).hypot(high * turn.cos());
    let scale = (clear.width() / (across * 1.95)).min(clear.height() / (deep * 1.5 + 480.0));
    let distance = (wide.hypot(high) * 2.6).max(1.0);
    let center = clear.center() + size(0.0, clear.height() * 0.025);
    Eye { center, camera: Size::ZERO, scale: scale.max(1e-3), distance, sin, cos, turn }
}

impl Effects {
    /// Lo mismo que `draw`, en el estadio. Con `whole` se ve entero, girado lo que diga.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_real(
        &mut self,
        painter: &Painter,
        room: &Room,
        me: i32,
        shot: &Shot,
        look: &Look,
        wardrobe: &Wardrobe,
        extra: &Extra,
        whole: Option<f32>,
    ) {
        let now = Instant::now();
        self.follow(room, look, now);
        let depth = look.depth.unwrap_or(crate::look::NIGHT);
        let Stage { center, camera, scale, distance, sin, cos } = Stage::new(shot, depth.tilt);
        let stadium = &room.stadium;
        let discs: &[Disc] = room.game.as_ref().map_or(&[], |game| &game.discs);
        let plain = Eye { center, camera, scale, distance, sin, cos, turn: 0.0 };
        let (eye, from) = match whole {
            Some(turn) => (from_outside(shot.clear, stadium, turn), From::Classic),
            None => {
                let spot = |pos: Vec2| Some(flat(pos)).filter(|at| at.is_finite() && at.length() < 1e5);
                let own = self.motion.body(me).filter(|body| body.at.length() < 1e5);
                let attack = if room.player(me).is_some_and(|own| own.team == Team::Blue) { -1.0 } else { 1.0 };
                // Donde la sala limita la vista, se mira a donde la cámara de siempre: ir detrás de una pelota
                // que no se ve diría dónde está.
                let ball = if stadium.max_view_width > 0 {
                    flat(shot.camera)
                } else {
                    discs.first().and_then(|ball| spot(ball.pos)).unwrap_or_default()
                };
                self.director.follow(&Shoot {
                    view: extra.view,
                    clear: shot.clear,
                    plain,
                    own: own.map(|body| (body.at, body.run, attack)),
                    ball,
                    field: arena::field(stadium),
                    now: &now,
                })
            }
        };
        let people = extra.people && whole.is_none();
        let lone = from != From::Classic;
        let window = window(shot, stadium).filter(|_| lone);
        let shown = |at: Size| window.is_none_or(|window| window.contains(at.to_pos2()));
        let fine = |disc: &&Disc| {
            let at = flat(disc.pos);
            at.is_finite() && (0.1..2000.0).contains(&disc.radius) && shown(at)
        };
        let owner = |disc: &Disc| disc.player.and_then(|id| room.player(id));
        let burst = self.goal.as_ref().map(|burst| (burst.place, (now - burst.at).as_secs_f32()));
        let teams = [Team::Red, Team::Blue].map(|team| team_color(look, team));

        let mut loose = Solid::default();
        let paint = if eye.cos < 0.62 && extra.quality != arena::Quality::Low { CHALK } else { PAINT };
        self.paint(&mut loose, room, look, me, &Floor { low: paint, people, window });
        for net in stadium.goals.iter().filter_map(|goal| Net::new(goal, stadium)) {
            goal(&mut loose, &net, burst, depth.net, eye.place(), if people || lone { HIGH_POST } else { POST });
        }
        let mut bright = Solid::default();
        let rolling = discs.first().is_some_and(|ball| shown(flat(ball.pos)));
        if depth.trail > 0.0 && rolling {
            self.shine(&mut bright, discs, now, depth.trail * if lone { 0.3 } else { 1.0 }, people, window);
        }
        for wake in self.wakes(look, now) {
            if wake.last().is_some_and(|rib| shown(rib.at)) {
                streak(&mut bright, &wake, people);
            }
        }

        let time = (now - self.born).as_secs_f32();
        let after = room.game.as_ref().is_some_and(|game| game.phase == nucleo::room::phase::AFTER_GOAL);
        let party =
            burst.filter(|_| after).map(|(_, since)| ((since - 0.15) / 0.35).min((GOAL - since) / 0.5).clamp(0.0, 1.0));
        let (mut pucks, mut figures) = (Vec::new(), Vec::new());
        for (id, disc) in discs.iter().enumerate().skip(1).filter(|(_, disc)| fine(disc)) {
            let (mut colors, mut stripes, mut angle, mut lit) = ([linear(rgb(disc.color as i32)); 3], 1, 0.0, false);
            if let Some(player) = owner(disc) {
                let outfit = outfit(player, &room.colors, player.id == me, look, wardrobe);
                if people && let Some(body) = self.motion.body(player.id) {
                    // En primera persona no se ve la propia cara por dentro.
                    if from == From::First && player.id == me {
                        continue;
                    }
                    let glad = self.goal.as_ref().is_some_and(|goal| (goal.side > 0.5) == (player.team == Team::Blue));
                    let bones = arena::bones(body.at, &pose(body, time, party.map(|share| (glad, share))));
                    figures.push(Figure { id, at: body.at, bones, dress: dress(player, &outfit) });
                    continue;
                }
                colors = [linear(outfit.base); 3];
                if let Some(kit) = outfit.kit.filter(|kit| !kit.stripes.is_empty()) {
                    for (into, color) in colors.iter_mut().zip(&kit.stripes) {
                        *into = linear(rgb(*color));
                    }
                    (stripes, angle) = (kit.stripes.len().min(3) as u8, f32::from(kit.angle) * TAU / 256.0);
                }
                lit = player.kicking;
            } else if disc.color as i32 == TRANSPARENT {
                continue;
            }
            let (at, radius, height) = (flat(disc.pos), disc.radius as f32, tall(disc));
            pucks.push(Puck { id, at, radius, height, colors, stripes, angle, lit });
        }
        let ball = discs.first().filter(fine).filter(|ball| ball.color as i32 != TRANSPARENT);
        let ball = ball.map(|ball| Ball {
            at: flat(ball.pos),
            // Junto a un cuerpo, del tamaño del disco parecería de playa.
            radius: ball.radius as f32 * if people && ball.radius > 7.0 { 0.8 } else { 1.0 },
            color: linear(rgb(ball.color as i32)),
            turn: self.turn,
        });
        let background = &stadium.background;
        let Colors { around, ground, .. } = colors(background, Mode::Experimental, look);
        let known = matches!(background.kind, 1 | 2) && background.width > 0.0 && background.height > 0.0;
        let inside = if known { ground } else { around };
        let frame = Frame {
            stadium: std::sync::Arc::clone(stadium),
            venue: extra.venue,
            whole: whole.is_some(),
            teams,
            eye,
            pucks,
            figures,
            ball,
            loose,
            bright,
            ground: Ground {
                kind: if background.kind == 2 { 2 } else { i32::from(grassy(inside)) },
                inside: linear(inside),
                around: linear(around),
                stripes: look.stripes,
                stripe: look.stripe_width.max(4.0),
                texture: depth.texture,
                corner: (background.corner_radius as f32).clamp(0.0, 4000.0),
            },
            time,
            cheer: self.goal.as_ref().map_or([99.0, 0.0], |goal| [(now - goal.at).as_secs_f32(), goal.side]),
            night: f32::from(u8::from(depth.light > 0.3)),
            shadows: if arena::old() { 0.0 } else { depth.shadows },
            neural: (extra.neural && !arena::old() && whole.is_none() && extra.unlocked())
                .then_some((extra.style, extra.force)),
            quality: if arena::old() { arena::Quality::Low } else { extra.quality },
        };
        arena::show(painter, frame);
        let scene = Seen { eye, from, people, window };
        self.write(painter, room, me, shot, look, wardrobe, &scene);
        if lone && extra.map && room.game.is_some() {
            minimap(painter, room, me, shot.clear, look, window);
        }
        if room.game.as_ref().is_some_and(|g| g.pause > 0) {
            painter.rect_filled(painter.clip_rect(), 0.0, Color32::from_rgba_unmultiplied(34, 38, 44, 120));
        }
    }

    /// Las líneas, las paredes y lo que se marca en el suelo.
    fn paint(&self, into: &mut Solid, room: &Room, look: &Look, me: i32, floor: &Floor) {
        let Floor { low, people, window } = *floor;
        let stadium = &room.stadium;
        // Cada línea, un poco más alta que la anterior: si dos coinciden, manda la última, como en HaxBall.
        let mut heights = (0..150_u16).map(|i| low + f32::from(i) * 0.01).chain(std::iter::repeat(low + 1.5));
        let mut height = || heights.next().unwrap_or(low);
        for (mark, color) in marks(&stadium.background, look) {
            into.stripe(&mark.points(), 3.2, height(), linear(color), Matter::Paint);
        }
        let ball = stadium.discs.first().map_or((0, 0), |ball| (ball.mask, ball.group));
        for segment in stadium.segments.iter().filter(|s| s.visible) {
            let (points, color) = (Mark::of(segment).points(), linear(rgb(segment.color)));
            if stops(segment, ball.0, ball.1) || stops(segment, PLAYER_MASK, PLAYER) {
                into.wall(&points, 2.4, WALL, color);
            } else {
                into.stripe(&points, 3.0, height(), color, Matter::Paint);
            }
        }
        let Some(game) = &room.game else { return };
        for joint in stadium.joints.iter().filter(|j| j.color != TRANSPARENT) {
            let [Some(a), Some(b)] = joint.discs.map(|i| game.discs.get(usize::from(i))) else { continue };
            into.stripe(&[flat(a.pos), flat(b.pos)], 3.0, 5.0, linear(rgb(joint.color)), Matter::Plastic);
        }
        let circle = |disc: &Disc, more: f32| Mark::Arc(flat(disc.pos), disc.radius as f32 + more, [0.0, TAU]).points();
        let shown = |disc: &&Disc| window.is_none_or(|window| window.contains(flat(disc.pos).to_pos2()));
        for disc in game.discs.iter().filter(shown) {
            if people && let Some(player) = disc.player.and_then(|id| room.player(id)) {
                // Un aro a sus pies: de qué equipo es, y hasta dónde llega de verdad.
                let own = player.id == me;
                let color = if own { [0.95; 4] } else { linear(team_color(look, player.team)) };
                into.stripe(&circle(disc, 0.0), if own { 2.6 } else { 2.0 }, low + 1.6, color, Matter::Plastic);
            } else if disc.player == Some(me) && look.ring > 0.0 {
                let white = [0.95 * look.ring; 4];
                into.stripe(&circle(disc, 8.0), 2.4, low + 1.6, white, Matter::Plastic);
            } else if disc.player.is_none() && disc.color as i32 == TRANSPARENT && disc.radius > 0.0 {
                // Sin relleno solo se ve el borde: así señalan las salas un córner o un saque.
                into.stripe(&circle(disc, 0.0), 2.0, low + 1.6, [0.01, 0.01, 0.015, 1.0], Matter::Plastic);
            }
        }
    }

    /// La estela, el aro de una patada y los papelillos del gol.
    fn shine(&self, into: &mut Solid, discs: &[Disc], now: Instant, amount: f32, people: bool, window: Option<Rect>) {
        let since = |at: Instant| (now - at).as_secs_f32();
        if let Some(ball) = discs.first().filter(|_| self.trail.len() > 2) {
            let strength = amount * ((flat(ball.speed).length() - 1.5) / 3.0).clamp(0.0, 1.0);
            let ribs: Vec<_> = (self.trail.iter().zip(self.trail.iter().skip(1)))
                .filter(|((_, a), (_, b))| (*b - *a).length() > 0.01)
                .map(|((_, a), (at, b))| {
                    let left = 1.0 - (since(*at) / TRAIL).min(1.0);
                    let side = (*b - *a).normalized().rot90() * ball.radius as f32 * 0.85 * left;
                    let height = ball.radius as f32 * 0.8;
                    let glow = faded(Color32::from_rgb(255, 250, 215), strength * left * 0.4);
                    ([up(*b + side, height), up(*b - side, height)], glow)
                })
                .collect();
            for pair in ribs.windows(2) {
                let (([a, b], _), ([c, d], color)) = (pair[0], pair[1]);
                spark(into, [a, b, c], color);
                spark(into, [b, c, d], color);
            }
        }
        for (at, id) in &self.kicks {
            let Some(disc) = discs.iter().find(|disc| disc.player == Some(*id)) else { continue };
            let share = (since(*at) / KICK).min(1.0);
            if window.is_some_and(|window| !window.contains(flat(disc.pos).to_pos2())) {
                continue;
            }
            let ring = Mark::Arc(flat(disc.pos), disc.radius as f32 + share * 18.0, [0.0, TAU]).points();
            into.stripe(
                &ring,
                3.0,
                if people { 2.5 } else { tall(disc) + 0.5 },
                faded(Color32::WHITE, (1.0 - share) * 0.8),
                Matter::Glow,
            );
        }
        let Some(goal) = &self.goal else { return };
        let since = since(goal.at);
        for i in 0..160_u16 {
            let (angle, speed) = (f32::from(i) * 2.4, 40.0 + f32::from(i * 37 % 110));
            let life = 1.4 + f32::from(i % 7) * 0.2;
            if since > life {
                continue;
            }
            let place = goal.place + Size::angled(angle) * speed * (1.0 - (-since * 2.0).exp()) * 1.5;
            let height = 4.0 + (95.0 * since * (life - since)).max(0.0);
            let color = [goal.color, Color32::from_rgb(255, 214, 120), Color32::WHITE][usize::from(i) % 3];
            let (a, b) = (Size::angled(angle + since * 7.0) * 2.6, Size::angled(angle * 3.0 + since * 5.0) * 1.8);
            let color = faded(color, (1.0 - since / life) * amount.sqrt());
            spark(into, [up(place - a, height), up(place + a, height + 1.5), up(place + b, height - 1.5)], color);
        }
    }

    /// Lo que se lee va siempre nítido, por encima de la imagen.
    #[allow(clippy::too_many_arguments)]
    fn write(
        &self,
        painter: &Painter,
        room: &Room,
        me: i32,
        shot: &Shot,
        look: &Look,
        wardrobe: &Wardrobe,
        seen: &Seen,
    ) {
        let Seen { eye, from, people, window } = seen;
        let lone = *from != From::Classic;
        let Some(game) = &room.game else { return };
        let view = View { painter, shot, gray: false, classic: false };
        let players = || game.discs.iter().filter_map(|disc| Some((disc, room.player(disc.player?)?)));
        if look.arrows && !lone {
            let ball = game.discs.first().map(|d| (d.pos, rgb(d.color as i32)));
            for (pos, color) in ball.into_iter().chain(players().map(|(d, p)| (d.pos, team_color(look, p.team)))) {
                if let Some((at, angle)) = arrow(shot, eye.at(flat(pos), 0.0)) {
                    draw_arrow(&view, at, angle, color);
                }
            }
        }
        let tilt = look.depth.map_or(0.0, |depth| depth.tilt);
        let limit = if lone { f32::INFINITY } else { Stage::new(shot, tilt).limit() };
        let clip = painter.clip_rect().expand(60.0);
        let mut all: Vec<_> = players().filter(|(d, _)| flat(d.pos).is_finite() && (d.pos.y as f32) < limit).collect();
        all.retain(|(disc, _)| {
            let at = flat(disc.pos);
            let ahead =
                !lone || eye.ahead(at, HEAD) > 40.0 && window.is_none_or(|window| window.contains(at.to_pos2()));
            ahead && clip.contains(eye.at(at, if *people { HEAD * 0.5 } else { 0.0 }))
        });
        all.sort_by(|(a, _), (b, _)| eye.ahead(flat(b.pos), 0.0).total_cmp(&eye.ahead(flat(a.pos), 0.0)));
        for (disc, player) in all {
            let (place, radius, height) = (flat(disc.pos), disc.radius as f32, tall(disc));
            let outfit = outfit(player, &room.colors, player.id == me, look, wardrobe);
            let top = eye.at(place, height);
            if *people {
                self.tag(&view, player, me, look, &outfit, place, seen);
                continue;
            }
            if let Some(worn) = &outfit.worn {
                skin::face(painter, worn.wear, false, |at| eye.at(place + at * radius * skin::INNER, height));
            }
            outfit.write(painter, top, eye.len(radius, place, height), look, false);
            let own = player.id == me;
            if let Some(name) = player.name.as_ref().filter(|_| look.names && (look.own_name || !own)) {
                let under = place + size(0.0, radius + 4.0);
                let points = letters(eye.len(look.name_size, under, 0.0), 9.0, 40.0);
                let color = look.letters.name_color(team_color(look, player.team));
                let name = readable(&name.to_string());
                write_name(painter, eye.at(under, 0.0), points, &name, &look.letters.name, color, true);
            }
            if player.typing && look.typing {
                bubble(&view, top - size(0.0, eye.len(radius + 16.0, place, height)));
            }
        }
    }

    /// Lo que lleva escrito encima un muñeco: el nombre, el avatar si no es un número, y si está escribiendo.
    #[allow(clippy::too_many_arguments)]
    fn tag(&self, view: &View, player: &Player, me: i32, look: &Look, outfit: &Outfit, place: Size, seen: &Seen) {
        let Seen { eye, from, .. } = seen;
        let own = player.id == me;
        if own && *from == From::First {
            return;
        }
        // Lo de muy lejos y lo que está encima de la cámara no se lee.
        let ahead = eye.ahead(place, HEAD);
        if ahead > eye.distance.max(700.0) * 2.6 {
            return;
        }
        let top = eye.at(place, HEAD);
        let mut above = top - size(0.0, 6.0);
        let color = team_color(look, player.team);
        let wanted = look.names && (!own || look.own_name && *from != From::Behind);
        if let Some(name) = player.name.as_ref().filter(|_| wanted) {
            let points = letters(eye.len(look.name_size * 0.72, place, HEAD), 11.0, 22.0);
            let color = look.letters.name_color(color);
            above.y -= points;
            write_name(view.painter, above, points, &readable(&name.to_string()), &look.letters.name, color, true);
            above.y -= 4.0;
        }
        // El avatar, solo de cerca: de lejos tapan más de lo que dicen.
        let radius = eye.len(12.0, place, HEAD).min(18.0);
        let letters = outfit.avatar.trim();
        if radius > 9.5 && letters.parse::<u8>().is_err() && !letters.is_empty() && !own {
            above.y -= radius * 0.9;
            outfit.write(view.painter, above, radius, look, false);
            above.y -= radius * 0.9;
        }
        if player.typing && look.typing {
            bubble(view, above - size(0.0, 14.0));
        }
    }
}

/// Cómo se marca el suelo: a qué altura va la cal, si hay muñecos y qué trozo se puede enseñar.
struct Floor {
    low: f32,
    people: bool,
    window: Option<Rect>,
}

/// Cómo se está viendo la partida en esta imagen.
struct Seen {
    eye: Eye,
    from: From,
    people: bool,
    /// En los mapas que limitan lo que se ve, el trozo que se puede enseñar.
    window: Option<Rect>,
}

/// El campo en pequeño, encima del chat a la derecha.
fn minimap(painter: &Painter, room: &Room, me: i32, clear: Rect, look: &Look, window: Option<Rect>) {
    let Some(game) = &room.game else { return };
    let field = arena::field(&room.stadium).max(size(40.0, 30.0));
    let high = (MAP * field.y / field.x).clamp(50.0, 150.0);
    if clear.width() < MAP * 3.0 || clear.height() < high * 2.5 {
        return;
    }
    let corner = clear.right_bottom() - size(14.0, 14.0);
    let area = Rect::from_min_max(corner - size(MAP, high), corner);
    painter.rect_filled(area.expand(7.0), 7.0, Color32::from_black_alpha(125));
    let line = Stroke::new(1.0, Color32::from_white_alpha(95));
    let scale = (area.width() / field.x).min(area.height() / field.y) / 2.0;
    let pitch = Rect::from_center_size(area.center(), field * scale * 2.0);
    painter.rect_stroke(pitch, 1.0, line, egui::StrokeKind::Middle);
    painter.vline(pitch.center().x, pitch.y_range(), line);
    painter.circle_stroke(
        pitch.center(),
        (room.stadium.background.kickoff_radius as f32).clamp(0.0, field.y) * scale,
        line,
    );
    let place = |disc: &Disc| {
        let at = flat(disc.pos);
        let known = at.is_finite() && window.is_none_or(|window| window.contains(at.to_pos2()));
        known.then(|| area.expand(3.0).clamp(pitch.center() + at * scale))
    };
    for goal in &room.stadium.goals {
        let ends = [goal.p0, goal.p1].map(flat);
        if ends.iter().all(|end| end.is_finite()) {
            let ends = ends.map(|end| area.clamp(pitch.center() + end * scale));
            painter.line_segment(ends, Stroke::new(3.0, team_color(look, goal.team)));
        }
    }
    let own = |disc: &&Disc| disc.player == Some(me);
    let players = game.discs.iter().filter(|disc| disc.player.is_some());
    // Uno mismo, siempre por encima de los demás.
    for disc in players.clone().filter(|disc| !own(disc)).chain(players.filter(own)) {
        let (Some(at), Some(player)) = (place(disc), disc.player.and_then(|id| room.player(id))) else { continue };
        if player.id == me {
            painter.circle_filled(at, 6.0, Color32::WHITE);
        }
        painter.circle_filled(at, 4.2, team_color(look, player.team));
    }
    if let Some(at) = game.discs.first().and_then(place) {
        painter.circle(at, 3.0, Color32::from_rgb(255, 236, 150), Stroke::new(1.0, Color32::BLACK));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn en_el_estadio_nadie_cambia_de_sitio() {
        let clear = Rect::from_min_size(pos2(0.0, 40.0), size(1000.0, 500.0));
        let shot = Shot { camera: vec2(120.0, -30.0), scale: 1.25, clear };
        for tilt in [0.0, 0.4, 1.0] {
            let stage = Stage::new(&shot, tilt);
            let Stage { center, camera, scale, distance, sin, cos } = Stage::new(&shot, tilt);
            let eye = Eye { center, camera, scale, distance, sin, cos, turn: 0.0 };
            for point in [size(0.0, 0.0), size(-420.0, 170.0), size(370.0, -200.0)] {
                assert!((stage.at(point, 0.0) - eye.at(point, 0.0)).length() < 0.05, "{tilt} {point:?}");
            }
        }
    }

    #[test]
    fn el_estadio_no_se_queda_a_medias_con_un_mapa_raro() {
        let mut room = super::super::super::signal();
        let clear = Rect::from_min_size(pos2(0.0, 0.0), size(800.0, 600.0));
        let shot = Shot { camera: Vec2::default(), scale: 1.0, clear };
        let look = Look::new(Mode::Experimental);
        let odd = [vec2(f64::NAN, 0.0), vec2(f64::INFINITY, 1.0), vec2(1e300, -1e300)];
        for pos in odd {
            if let Some(game) = &mut room.game {
                game.discs.iter_mut().for_each(|disc| disc.pos = pos);
            }
            let input = egui::RawInput { screen_rect: Some(clear), ..Default::default() };
            let mut output = egui::Context::default().run_ui(input, |ui| {
                let mut effects = Effects::default();
                effects.goal(Team::Red);
                effects.draw_real(ui.painter(), &room, 0, &shot, &look, &Wardrobe::default(), &Extra::default(), None);
            });
            output.textures_delta.clear();
            assert!(output.shapes.iter().any(|shape| matches!(shape.shape, Shape::Callback(_))));
        }
    }
}
