//! La partida dentro del estadio en tres dimensiones. Lo que se lee (nombres, avatares, flechas) se escribe encima.

use super::*;
use crate::arena::{self, Ball, Extra, Eye, Frame, Ground, Matter, POST, Puck, Solid, TALL, linear};
use crate::motion::{LANES, THIN, WAKE};

/// Lo que se levantan las paredes del mapa.
const WALL: f32 = 7.0;
/// Las líneas, un pelo por encima del suelo para que no se confundan con él.
const PAINT: f32 = 0.25;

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

/// La estela de una fake: tres cintas de luz a ras de la ficha.
fn streak(into: &mut Solid, wake: &[Rib]) {
    for pair in wake.windows(2) {
        let color = faded(WAKE, pair[1].glow * 0.95);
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
fn goal(into: &mut Solid, net: &Net, burst: Option<(Size, f32)>, amount: f32, eye: [f32; 3]) {
    let white = [0.86, 0.88, 0.9, 1.0];
    let post = |into: &mut Solid, a, b, radius| into.tube([a, b], radius, 10, white, Matter::Plastic);
    let [a, b] = net.line;
    for foot in net.line {
        post(into, up(foot, 0.0), up(foot, POST), 2.1);
    }
    post(into, up(a, POST), up(b, POST), 2.1);
    let push = net.push(burst, amount);
    let count = net.depth.len() - 1;
    // Sale casi recta del larguero y cae al fondo.
    let hung = |share: f32| POST * (1.0 - share.powf(2.6));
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
        let eye = match whole {
            Some(turn) => from_outside(shot.clear, stadium, turn),
            None => Eye { center, camera, scale, distance, sin, cos, turn: 0.0 },
        };
        let discs: &[Disc] = room.game.as_ref().map_or(&[], |game| &game.discs);
        let fine = |disc: &&Disc| flat(disc.pos).is_finite() && (0.1..2000.0).contains(&disc.radius);
        let owner = |disc: &Disc| disc.player.and_then(|id| room.player(id));
        let burst = self.goal.as_ref().map(|burst| (burst.place, (now - burst.at).as_secs_f32()));
        let teams = [Team::Red, Team::Blue].map(|team| team_color(look, team));

        let mut loose = Solid::default();
        self.paint(&mut loose, room, look, me);
        for net in stadium.goals.iter().filter_map(|goal| Net::new(goal, stadium)) {
            goal(&mut loose, &net, burst, depth.net, eye.place());
        }
        let mut bright = Solid::default();
        if depth.trail > 0.0 {
            self.shine(&mut bright, discs, now, depth.trail);
        }
        for wake in self.wakes(look, now) {
            streak(&mut bright, &wake);
        }

        let mut pucks = Vec::new();
        for (id, disc) in discs.iter().enumerate().skip(1).filter(|(_, disc)| fine(disc)) {
            let (mut colors, mut stripes, mut angle, mut lit) = ([linear(rgb(disc.color as i32)); 3], 1, 0.0, false);
            if let Some(player) = owner(disc) {
                let outfit = outfit(player, &room.colors, player.id == me, look, wardrobe);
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
            radius: ball.radius as f32,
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
            time: (now - self.born).as_secs_f32(),
            cheer: self.goal.as_ref().map_or([99.0, 0.0], |goal| [(now - goal.at).as_secs_f32(), goal.side]),
            night: f32::from(u8::from(depth.light > 0.3)),
            shadows: depth.shadows,
            neural: (extra.neural && whole.is_none() && extra.unlocked()).then_some((extra.style, extra.force)),
        };
        arena::show(painter, frame);
        self.write(painter, room, me, shot, look, wardrobe, &eye);
        if room.game.as_ref().is_some_and(|g| g.pause > 0) {
            painter.rect_filled(painter.clip_rect(), 0.0, Color32::from_rgba_unmultiplied(34, 38, 44, 120));
        }
    }

    /// Las líneas, las paredes y lo que se marca en el suelo.
    fn paint(&self, into: &mut Solid, room: &Room, look: &Look, me: i32) {
        let stadium = &room.stadium;
        // Cada línea, un poco más alta que la anterior: si dos coinciden, manda la última, como en HaxBall.
        let mut heights = (0..150_u16).map(|i| PAINT + f32::from(i) * 0.01).chain(std::iter::repeat(PAINT + 1.5));
        let mut height = || heights.next().unwrap_or(PAINT);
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
        for disc in &game.discs {
            if disc.player == Some(me) && look.ring > 0.0 {
                let white = [0.95 * look.ring; 4];
                into.stripe(&circle(disc, 8.0), 2.4, PAINT + 1.6, white, Matter::Plastic);
            } else if disc.player.is_none() && disc.color as i32 == TRANSPARENT && disc.radius > 0.0 {
                // Sin relleno solo se ve el borde: así señalan las salas un córner o un saque.
                into.stripe(&circle(disc, 0.0), 2.0, PAINT + 1.6, [0.01, 0.01, 0.015, 1.0], Matter::Plastic);
            }
        }
    }

    /// La estela, el aro de una patada y los papelillos del gol.
    fn shine(&self, into: &mut Solid, discs: &[Disc], now: Instant, amount: f32) {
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
            let ring = Mark::Arc(flat(disc.pos), disc.radius as f32 + share * 18.0, [0.0, TAU]).points();
            into.stripe(&ring, 3.0, tall(disc) + 0.5, faded(Color32::WHITE, (1.0 - share) * 0.8), Matter::Glow);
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
    fn write(&self, painter: &Painter, room: &Room, me: i32, shot: &Shot, look: &Look, wardrobe: &Wardrobe, eye: &Eye) {
        let Some(game) = &room.game else { return };
        let view = View { painter, shot, gray: false };
        let players = || game.discs.iter().filter_map(|disc| Some((disc, room.player(disc.player?)?)));
        if look.arrows {
            let ball = game.discs.first().map(|d| (d.pos, rgb(d.color as i32)));
            for (pos, color) in ball.into_iter().chain(players().map(|(d, p)| (d.pos, team_color(look, p.team)))) {
                if let Some((at, angle)) = arrow(shot, eye.at(flat(pos), 0.0)) {
                    draw_arrow(&view, at, angle, color);
                }
            }
        }
        let limit = Stage::new(shot, look.depth.map_or(0.0, |depth| depth.tilt)).limit();
        let clip = painter.clip_rect().expand(60.0);
        let mut seen: Vec<_> = players().filter(|(d, _)| flat(d.pos).is_finite() && (d.pos.y as f32) < limit).collect();
        seen.retain(|(disc, _)| clip.contains(eye.at(flat(disc.pos), 0.0)));
        seen.sort_by(|(a, _), (b, _)| a.pos.y.total_cmp(&b.pos.y));
        for (disc, player) in seen {
            let (place, radius, height) = (flat(disc.pos), disc.radius as f32, tall(disc));
            let outfit = outfit(player, &room.colors, player.id == me, look, wardrobe);
            let top = eye.at(place, height);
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
