//! Partidas mínimas para las pruebas: cancha de 800 x 400 con la portería roja a la izquierda.
#![allow(dead_code, clippy::type_complexity)]

use std::{ops::Range, sync::Arc};

use analisis::extract::{Frame, Goal, Match, Pace, Spot, Touch, Track};
use nucleo::stadium::{Background, Goal as GoalLine, Stadium, Team, vec2};

pub use nucleo::stadium::Team::{Blue, Red, Spectators as Out};

/// Fotograma desde el que vale, y posición.
pub type Path = Vec<(u32, f64, f64)>;

#[derive(Clone)]
pub struct Scene {
    pub length: u32,
    /// Número, nick y equipo desde cada fotograma.
    pub players: Vec<(i32, String, Vec<(u32, Team)>)>,
    /// El balón va en línea recta de un punto a otro.
    pub ball: Path,
    pub touches: Vec<(u32, i32, bool)>,
    pub goals: Vec<(u32, Team)>,
    /// Tramos en los que el balón espera un saque.
    pub dead: Vec<Range<u32>>,
    pub paused: Vec<Range<u32>>,
    pub no_goals: bool,
    pub at: Vec<(i32, Path)>,
}

pub const KICK: bool = true;
pub const CONTACT: bool = false;
pub const WHITE: u32 = 0xffffff;

pub fn player(id: i32, name: &str, team: Team) -> (i32, String, Vec<(u32, Team)>) {
    (id, name.into(), vec![(0, team)])
}

impl Default for Scene {
    fn default() -> Self {
        Self {
            length: 300,
            players: vec![
                player(1, "ana", Red),
                player(2, "beto", Red),
                player(3, "caro", Blue),
                player(4, "dani", Blue),
            ],
            ball: vec![(0, 0.0, 0.0)],
            touches: vec![],
            goals: vec![],
            dead: vec![],
            paused: vec![],
            no_goals: false,
            at: vec![],
        }
    }
}

impl Scene {
    pub fn build(&self) -> Match {
        let inside = |ranges: &[Range<u32>], frame| ranges.iter().any(|range| range.contains(&frame));
        let frames = (0..self.length).map(|frame| {
            let next = self.ball.iter().position(|p| p.0 > frame);
            let a = self.ball[next.unwrap_or(self.ball.len()).max(1) - 1];
            let b = next.map_or(a, |next| self.ball[next]);
            let t = if a.0 == b.0 { 0.0 } else { f64::from(frame.saturating_sub(a.0)) / f64::from(b.0 - a.0) };
            let after_goal = self.goals.iter().any(|goal| frame > goal.0 && frame <= goal.0 + 60);
            Frame {
                x: (a.1 + (b.1 - a.1) * t) as f32,
                y: (a.2 + (b.2 - a.2) * t) as f32,
                color: if inside(&self.dead, frame) { 0xff3f34 } else { WHITE },
                clock: frame as f32 / 60.0,
                pace: match () {
                    () if inside(&self.paused, frame) => Pace::Paused,
                    () if after_goal => Pace::Waiting,
                    () => Pace::Playing,
                },
            }
        });
        let last = |frame, list: &[(u32, Team)]| list.iter().rev().find(|&&(from, _)| from <= frame).unwrap().1;
        let tracks = self.players.iter().map(|(id, name, teams)| {
            let path = self.at.iter().find(|(player, _)| player == id).map(|(_, path)| path);
            let spots = (0..self.length).map(|frame| {
                let here = path.and_then(|path| path.iter().rev().find(|p| p.0 <= frame));
                let (x, y) = here.map_or((0.0, 0.0), |p| (p.1 as f32, p.2 as f32));
                Spot { x, y, radius: 15.0, team: last(frame, teams) }
            });
            Track { id: *id, name: name.as_str().into(), first: 0, spots: spots.collect() }
        });
        let (mut red, mut blue) = (0, 0);
        let goals = self.goals.iter().map(|&(frame, team)| {
            *if team == Red { &mut red } else { &mut blue } += 1;
            Goal { frame, team, red, blue }
        });
        let goals = goals.collect();
        let line = |x, y, team| GoalLine { p0: vec2(x, y), p1: vec2(x, -y), team };
        Match {
            start: 0,
            end: self.length - 1,
            goals,
            touches: self.touches.iter().map(|&(frame, player, kick)| Touch { frame, player, kick }).collect(),
            red,
            blue,
            partial: false,
            stadium: Arc::new(Stadium {
                name: Some("Prueba".into()),
                width: 450.0,
                height: 250.0,
                background: Background { width: 400.0, height: 200.0, ..Background::default() },
                goals: if self.no_goals { vec![] } else { vec![line(-400.0, -50.0, Red), line(400.0, 50.0, Blue)] },
                ..Stadium::default()
            }),
            ball_count: 1,
            ball_damping: 0.99,
            frames: frames.collect(),
            tracks: tracks.collect(),
        }
    }
}
