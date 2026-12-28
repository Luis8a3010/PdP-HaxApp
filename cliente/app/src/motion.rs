//! Cómo se mueve cada jugador en lo que se ve: por dónde ha pasado, hacia dónde mira y qué hace con las piernas.
//!
//! Solo mira la partida que se dibuja. Nada de esto vuelve a ella.

use std::{
    collections::VecDeque,
    f32::consts::{PI, TAU},
    time::Instant,
};

use egui::{Color32, Mesh, Pos2, Vec2 as Size, vec2 as size};
use nucleo::room::{Room, phase};

/// Lo que dura la estela de una fake, y el trozo de camino que enseña, en segundos.
const FADE: f32 = 1.0;
const TAIL: f32 = 0.5;
/// Una zancada entera, en unidades del mapa.
const STRIDE: f32 = 78.0;
/// Un disco que salta más que esto entre dos imágenes se ha recolocado.
const JUMP: f32 = 60.0;
/// A esta velocidad ya se corre del todo.
const SPRINT: f32 = 2.3;
/// El color de la estela.
pub const WAKE: Color32 = Color32::from_rgb(255, 150, 92);
/// Dónde va cada cinta de la estela de una ficha, en unidades del mapa, y su media anchura.
pub const LANES: [f32; 3] = [-9.0, 0.0, 9.0];
pub const THIN: f32 = 1.5;

/// Un jugador, tal como está ahora.
#[derive(Debug, Clone)]
pub struct Body {
    pub id: i32,
    pub at: Size,
    /// Hacia dónde mira, en radianes.
    pub heading: f32,
    /// Por dónde va la zancada, en radianes, y cuánto corre de 0 a 1.
    pub phase: f32,
    pub run: f32,
    /// Lo que lleva de patada y de regate, de 0 a 1. Con 0, nada.
    pub kick: f32,
    pub trick: f32,
    struck: bool,
    path: VecDeque<(Instant, Size)>,
    faked: Option<Instant>,
}

/// Un punto de la estela: dónde, hacia qué lado se ensancha y cuánto brilla.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rib {
    pub at: Size,
    pub side: Size,
    pub glow: f32,
}

/// Las cintas de esas estelas, tumbadas. `place` dice dónde se ve cada punto del campo.
pub fn ribbons(wakes: &[Vec<Rib>], place: impl Fn(Size) -> Pos2) -> Mesh {
    let mut mesh = Mesh::default();
    for wake in wakes {
        for lane in LANES {
            for (i, rib) in wake.iter().enumerate() {
                let color = WAKE.gamma_multiply(rib.glow * 0.95);
                for edge in [lane - THIN, lane + THIN] {
                    mesh.colored_vertex(place(rib.at + rib.side * edge), color);
                }
                if i > 0 {
                    let last = mesh.vertices.len() as u32;
                    mesh.add_triangle(last - 4, last - 3, last - 2);
                    mesh.add_triangle(last - 3, last - 2, last - 1);
                }
            }
        }
    }
    mesh
}

#[derive(Default)]
pub struct Motion {
    bodies: Vec<Body>,
    kicked: Vec<i32>,
    faked: Vec<i32>,
    last: Option<Instant>,
}

/// Acerca un ángulo a otro por el camino corto.
pub fn turn(from: f32, to: f32, share: f32) -> f32 {
    from + ((to - from + PI).rem_euclid(TAU) - PI) * share
}

/// La parte que se recorre en `seconds` yendo a ese paso, igual con muchas imágenes que con pocas.
pub fn ease(pace: f32, seconds: f32) -> f32 {
    1.0 - (-pace * seconds).exp()
}

impl Motion {
    pub fn kicked(&mut self, player: i32) {
        self.kicked.push(player);
    }

    pub fn faked(&mut self, player: i32) {
        self.faked.push(player);
    }

    pub fn bodies(&self) -> &[Body] {
        &self.bodies
    }

    pub fn body(&self, player: i32) -> Option<&Body> {
        self.bodies.iter().find(|body| body.id == player)
    }

    /// Mira cómo está la partida en esta imagen.
    pub fn follow(&mut self, room: &Room, now: Instant) {
        let (kicked, faked) = (std::mem::take(&mut self.kicked), std::mem::take(&mut self.faked));
        let seconds = self.last.map_or(0.0, |last| now.saturating_duration_since(last).as_secs_f32().min(0.1));
        self.last = Some(now);
        let Some(game) = &room.game else { return self.bodies.clear() };
        let still = game.pause > 0;
        let flat = |point: nucleo::stadium::Vec2| size(point.x as f32, point.y as f32);
        let ball = game.discs.first().map(|ball| flat(ball.pos)).filter(|ball| ball.is_finite()).unwrap_or_default();
        self.bodies.retain(|body| room.player(body.id).is_some_and(|player| player.disc.is_some()));
        for player in &room.players {
            let Some(disc) = player.disc.and_then(|disc| game.discs.get(disc)) else { continue };
            let (at, speed) = (flat(disc.pos), flat(disc.speed));
            if !at.is_finite() || !speed.is_finite() {
                continue;
            }
            let known = self.bodies.iter().position(|body| body.id == player.id);
            let known = known.unwrap_or_else(|| {
                self.bodies.push(Body::new(player.id, at, (ball - at).angle()));
                self.bodies.len() - 1
            });
            let body = &mut self.bodies[known];
            body.walk(at, now);
            if still {
                continue;
            }
            body.run += ((speed.length() / SPRINT).min(1.0) - body.run) * ease(12.0, seconds);
            // Parado, mira a la pelota.
            let look = if speed.length() > 0.5 || (ball - at).length() < 1.0 { speed } else { ball - at };
            if look.length() > 0.05 {
                body.heading = turn(body.heading, look.angle(), ease(10.5, seconds));
            }
            if kicked.contains(&player.id) {
                (body.kick, body.struck) = (0.4, true);
            }
            if faked.contains(&player.id) && game.phase == phase::PLAYING {
                body.faked = Some(now);
                body.trick = f32::EPSILON;
            }
            body.act(player.kicking, seconds);
        }
    }

    /// Las estelas de las fakes que se acaban de hacer, de la punta de atrás a la de delante.
    pub fn wakes(&self, now: Instant) -> Vec<Vec<Rib>> {
        self.bodies.iter().filter_map(|body| body.wake(now)).collect()
    }
}

impl Body {
    fn new(id: i32, at: Size, heading: f32) -> Self {
        Self {
            id,
            at,
            heading,
            phase: id as f32,
            run: 0.0,
            kick: 0.0,
            trick: 0.0,
            struck: false,
            path: VecDeque::new(),
            faked: None,
        }
    }

    fn walk(&mut self, at: Size, now: Instant) {
        let moved = (at - self.at).length();
        self.at = at;
        if moved > JUMP {
            self.path.clear();
            self.faked = None;
        } else {
            self.phase = (self.phase + moved / STRIDE * TAU).rem_euclid(TAU);
        }
        let old = |(then, _): &(Instant, Size)| now.saturating_duration_since(*then).as_secs_f32() > TAIL;
        while self.path.front().is_some_and(old) {
            self.path.pop_front();
        }
        // Con muchas imágenes por segundo no hace falta un punto en cada una.
        let near = |(then, _): &(Instant, Size)| now.saturating_duration_since(*then).as_secs_f32() < 0.012;
        if !self.path.back().is_some_and(near) {
            self.path.push_back((now, at));
        }
    }

    /// Prepara el pie mientras se tiene la tecla pulsada, y lo suelta con la patada.
    fn act(&mut self, kicking: bool, seconds: f32) {
        if self.struck {
            self.kick += seconds * 2.3;
            if self.kick >= 1.0 {
                (self.kick, self.struck) = (0.0, false);
            }
        } else if kicking {
            self.kick = (self.kick + seconds * 3.6).min(0.33);
        } else {
            self.kick = (self.kick - seconds * 4.8).max(0.0);
        }
        if self.trick > 0.0 {
            self.trick += seconds * 1.43;
            if self.trick >= 1.0 {
                self.trick = 0.0;
            }
        }
    }

    fn wake(&self, now: Instant) -> Option<Vec<Rib>> {
        let since = |then: Instant| now.saturating_duration_since(then).as_secs_f32();
        let age = since(self.faked?);
        if age >= FADE || self.path.len() < 3 {
            return None;
        }
        let life = (1.0 - age / FADE) * (age / 0.08).min(1.0);
        let mut side = Size::ZERO;
        let ribs = self.path.iter().enumerate().map(|(i, (then, at))| {
            let next = self.path[(i + 1).min(self.path.len() - 1)].1 - self.path[i.saturating_sub(1)].1;
            if next.length() > 0.01 {
                side = next.normalized().rot90();
            }
            Rib { at: *at, side, glow: life * (1.0 - since(*then) / TAIL).clamp(0.0, 1.0) }
        });
        Some(ribs.collect())
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use nucleo::{
        event::{Action, Event},
        stadium::{Team, vec2},
    };

    use super::*;

    fn playing() -> Room {
        let mut room = Room::new("".into());
        for action in [
            Action::Join { id: 1, name: None, flag: None, avatar: None },
            Action::SetTeam { player: 1, team: Team::Red },
            Action::StartGame,
        ] {
            room.apply(Event { by: 0, action }, &mut ());
        }
        room.game.as_mut().unwrap().phase = phase::PLAYING;
        room
    }

    fn run(motion: &mut Motion, room: &mut Room, start: Instant, frames: std::ops::Range<u32>) -> Instant {
        let disc = room.player(1).unwrap().disc.unwrap();
        for i in frames {
            let own = &mut room.game.as_mut().unwrap().discs[disc];
            (own.pos, own.speed) = (vec2(f64::from(i) * 2.5, 0.0), vec2(2.5, 0.0));
            motion.follow(room, start + Duration::from_millis(u64::from(i) * 16));
        }
        start + Duration::from_millis(16)
    }

    #[test]
    fn una_fake_deja_una_estela_que_se_apaga() {
        let (mut motion, mut room, start) = (Motion::default(), playing(), Instant::now());
        run(&mut motion, &mut room, start, 0..40);
        let at = |i: u64| start + Duration::from_millis(i * 16);
        assert!(motion.wakes(at(39)).is_empty());
        motion.faked(1);
        run(&mut motion, &mut room, start, 40..50);
        let wake = motion.wakes(at(49)).pop().unwrap();
        // Va de atrás adelante, cada vez con más luz, y mide medio segundo de carrera.
        assert!(wake.windows(2).all(|pair| pair[0].at.x < pair[1].at.x && pair[0].glow < pair[1].glow));
        let long = wake.last().unwrap().at.x - wake[0].at.x;
        assert!((60.0..85.0).contains(&long), "{long}");
        assert!(motion.body(1).unwrap().trick > 0.0);
        run(&mut motion, &mut room, start, 50..110);
        assert!(motion.wakes(at(109)).is_empty());
        assert_eq!(motion.body(1).unwrap().trick, 0.0);
    }

    #[test]
    fn quien_corre_mira_adelante_y_quien_se_recoloca_no_deja_estela() {
        let (mut motion, mut room, start) = (Motion::default(), playing(), Instant::now());
        run(&mut motion, &mut room, start, 0..60);
        let body = motion.body(1).unwrap();
        assert!(body.heading.sin().abs() < 0.05 && body.heading.cos() > 0.9 && body.run > 0.9, "{body:?}");
        motion.faked(1);
        run(&mut motion, &mut room, start, 60..62);
        run(&mut motion, &mut room, start, 200..202);
        assert!(motion.wakes(start + Duration::from_millis(201 * 16)).is_empty());
    }

    #[test]
    fn un_mapa_imposible_no_rompe_nada() {
        let (mut motion, mut room, now) = (Motion::default(), playing(), Instant::now());
        for pos in [vec2(f64::NAN, 0.0), vec2(1e300, 0.0), vec2(5.0, 5.0)] {
            room.game.as_mut().unwrap().discs.iter_mut().for_each(|disc| disc.pos = pos);
            motion.follow(&room, now);
        }
        let body = motion.body(1).unwrap();
        assert!(body.at.is_finite() && body.heading.is_finite());
    }
}
