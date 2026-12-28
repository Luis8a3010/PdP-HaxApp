//! Cinco errores frecuentes, cuántas veces ocurrieron y qué hacer con ellos.
//!
//! Las distancias van en unidades del mapa; un jugador mide 30. La proporción mínima de cada
//! regla deja fuera a unos tres de cada cuatro jugadores, para no aconsejar a alguien por hacer
//! lo mismo que todos.

use idiomas::{t, tr};
use std::f64::consts::FRAC_PI_2;

use nucleo::stadium::Team;

use crate::{
    FPS, distance,
    extract::{Match, Pace, Spot},
    stats::{Event, Kind, Stats, goals_of, rival},
};

/// Casos que hacen falta para dar un consejo.
const MIN_CASES: usize = 3;
const MAX_TIPS: usize = 3;
/// Un gol en contra este tiempo después relaciona el caso con el gol.
const CONCEDED_FRAMES: u32 = 5 * FPS;

/// En equipos más grandes es normal que los delanteros no bajen.
const AHEAD_MAX_TEAM: f64 = 6.0;
/// Cuánto más lejos que el balón, como parte del largo del campo.
const AHEAD_MARGIN: f64 = 1.0 / 15.0;
/// Parte del campo, desde la portería propia, que se considera cerca.
const NEAR_ZONE: f64 = 1.0 / 3.0;
const PUNISHED_FRAMES: u32 = 5 * FPS;
/// Parte de la portería tapada, vista desde el balón.
const COVERED: f64 = 0.6;
const CROWDED_DISTANCE: f64 = 80.0;
/// Distancia a la que se considera que alguien cubre a un rival.
const MARKING_DISTANCE: f64 = 120.0;
const CROWDED_FRAMES: u32 = FPS;
const FREE_SPACE: f64 = 150.0;
const FREE_LANE: f64 = 80.0;
const FREE_NEAR: f64 = 100.0;
const FREE_FAR: f64 = 600.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rule {
    Ahead,
    DangerousLoss,
    BlockedShot,
    Crowding,
    FreeTeammate,
}

impl Rule {
    pub const ALL: [Self; 5] =
        [Self::Ahead, Self::DangerousLoss, Self::BlockedShot, Self::Crowding, Self::FreeTeammate];

    /// Nombre con el que se guarda.
    pub fn key(self) -> &'static str {
        ["ahead", "dangerousLoss", "blockedShot", "crowding", "freeTeammate"][self as usize]
    }

    /// De qué trata, para enseñar casos sumados de varias partidas.
    pub fn name(self) -> &'static str {
        match self {
            Self::Ahead => t("Goles recibidos estando por delante del balón"),
            Self::DangerousLoss => t("Pérdidas cerca de tu portería que acabaron en tiro o gol"),
            Self::BlockedShot => t("Tiros con la portería tapada"),
            Self::Crowding => t("Ataques rivales pegado a un compañero"),
            Self::FreeTeammate => t("Pérdidas con un compañero libre"),
        }
    }

    /// Pasa lo bastante como para dar un consejo.
    pub fn is_common(self, cases: usize, chances: usize) -> bool {
        cases >= MIN_CASES && cases as f64 / chances as f64 >= self.min_share()
    }

    fn min_share(self) -> f64 {
        [0.65, 0.25, 0.2, 0.05, 0.35][self as usize]
    }

    pub fn title(self, cases: usize, chances: usize) -> String {
        let (n, m) = (cases, chances);
        match self {
            Self::Ahead => tr!("Quedaste por delante del balón en {} de {} goles recibidos", n, m),
            Self::DangerousLoss => {
                tr!("{} de tus {} pérdidas cerca de tu portería acabaron en tiro o gol rival", n, m)
            }
            Self::BlockedShot => tr!("Tiraste con la portería tapada en {} de {} tiros", n, m),
            Self::Crowding => tr!("Te pegaste a un compañero en {} de {} ataques rivales", n, m),
            Self::FreeTeammate => tr!("Tenías un compañero libre en {} de {} pérdidas", n, m),
        }
    }

    pub fn advice(self) -> &'static str {
        match self {
            Self::Ahead => t("Cuando tu equipo pierda el balón, vuelve primero hacia tu portería y luego ve a por él."),
            Self::DangerousLoss => t("En esa zona, despeja o juega hacia la banda antes que arriesgar por el centro."),
            Self::BlockedShot => t("Antes de tirar, muévete para abrir ángulo o pásala a un compañero."),
            Self::Crowding => t("Si un compañero ya presiona, cubre un pase o el camino a tu portería."),
            Self::FreeTeammate => t("Mira dónde están tus compañeros antes de recibir y suéltala antes."),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Check {
    pub rule: Rule,
    pub chances: usize,
    /// Fotograma de cada caso.
    pub moments: Vec<u32>,
    /// Casos seguidos de un gol en contra.
    pub conceded: usize,
}

impl Check {
    pub fn cases(&self) -> usize {
        self.moments.len()
    }

    fn share(&self) -> f64 {
        self.cases() as f64 / self.chances as f64
    }

    pub fn title(&self) -> String {
        self.rule.title(self.cases(), self.chances)
    }
}

/// Revisa las cinco reglas para un jugador (su posición en `stats.players`).
/// No aparecen las que no tienen sentido en esa partida.
pub fn checks(game: &Match, stats: &Stats, player: usize) -> Vec<Check> {
    let me = &stats.players[player];
    let team = me.team;
    let rival = rival(team);
    let mine = |id| me.ids.contains(&id);
    let here = |frame| on(game, frame, team).find(|&(id, _)| mine(id)).map(|(_, spot)| spot);
    let mates = |frame| on(game, frame, team).filter(move |&(id, _)| !mine(id)).map(|(_, spot)| spot);
    let rivals = |frame| on(game, frame, rival).map(|(_, spot)| spot);
    let (own_goal, rival_goal) = (Mouth::of(game, team), Mouth::of(game, rival));
    let length = match (&own_goal, &rival_goal) {
        (Some(own), Some(rival)) => distance(own.center, rival.center),
        _ => 0.0,
    };
    let team_size = average_team_size(game);
    // Goles recibidos: cuándo entraron y cuándo fue el último toque.
    let conceded: Vec<(u32, u32)> = events(stats, rival)
        .filter_map(|e| if let Kind::Goal { touch, .. } = e.kind { Some((e.frame, touch)) } else { None })
        .collect();

    let mut checks = Vec::new();
    let mut add = |rule, chances, moments: Vec<u32>| {
        let punished =
            |&&moment: &&u32| conceded.iter().any(|&(goal, _)| goal >= moment && goal - moment <= CONCEDED_FRAMES);
        let conceded = moments.iter().filter(punished).count();
        checks.push(Check { rule, chances, moments, conceded });
    };

    if let Some(goal) = own_goal.as_ref().filter(|_| team_size <= AHEAD_MAX_TEAM) {
        let present: Vec<_> = conceded.iter().filter_map(|&(_, touch)| Some((touch, here(touch)?))).collect();
        let ahead = |&&(frame, me): &&(u32, &Spot)| {
            distance(me.pos(), goal.center) > distance(game.ball(frame), goal.center) + length * AHEAD_MARGIN
        };
        add(Rule::Ahead, present.len(), present.iter().filter(ahead).map(|&(frame, _)| frame).collect());
    }

    let own_events = || events(stats, team).filter(|e| e.player == player);
    // Cuándo pierde el balón y cuándo lo tocó por última vez.
    let losses: Vec<(u32, u32)> = own_events()
        .filter_map(|e| if let Kind::Loss { touch } = e.kind { Some((e.frame, touch)) } else { None })
        .collect();
    if let (Some(own_goal), Some(rival_goal)) = (&own_goal, &rival_goal) {
        let near: Vec<u32> = losses
            .iter()
            .map(|&(frame, _)| frame)
            .filter(|&frame| distance(game.ball(frame), own_goal.center) < length * NEAR_ZONE)
            .collect();
        let punished = |&loss: &u32| {
            events(stats, rival).any(|e| {
                matches!(e.kind, Kind::Shot { .. } | Kind::Goal { .. })
                    && e.frame >= loss
                    && e.frame - loss <= PUNISHED_FRAMES
            })
        };
        add(Rule::DangerousLoss, near.len(), near.into_iter().filter(punished).collect());

        let shots: Vec<u32> = own_events().filter(|e| matches!(e.kind, Kind::Shot { .. })).map(|e| e.frame).collect();
        let scored = |shot| {
            own_events()
                .any(|e| matches!(e.kind, Kind::Goal { own: false, touch, .. } if e.frame >= shot && touch <= shot))
        };
        let blocked = |&shot: &u32| !scored(shot) && rival_goal.covered(game.ball(shot), rivals(shot)) >= COVERED;
        add(Rule::BlockedShot, shots.len(), shots.into_iter().filter(blocked).collect());
    }

    if team_size > 1.0 {
        let (chances, moments) = crowded_attacks(game, stats, rival, |frame| {
            let me = here(frame)?;
            // En el área propia es normal juntarse.
            let near = |goal: &Mouth| distance(game.ball(frame), goal.center) < length * NEAR_ZONE;
            Some(!own_goal.as_ref().is_some_and(near) && is_crowded(me, mates(frame), || rivals(frame)))
        });
        add(Rule::Crowding, chances, moments);
        let free = |&touch: &u32| has_free_teammate(game.ball(touch), mates(touch), || rivals(touch));
        add(Rule::FreeTeammate, losses.len(), losses.iter().map(|&(_, touch)| touch).filter(free).collect());
    }
    checks
}

/// Los consejos que merece la pena dar, primero los que más goles costaron.
pub fn tips(checks: &[Check]) -> Vec<&Check> {
    let mut tips: Vec<_> = checks.iter().filter(|c| c.rule.is_common(c.cases(), c.chances)).collect();
    tips.sort_by(|a, b| b.conceded.cmp(&a.conceded).then(b.share().total_cmp(&a.share())));
    tips.truncate(MAX_TIPS);
    tips
}

fn events(stats: &Stats, team: Team) -> impl Iterator<Item = &Event> {
    stats.events.iter().filter(move |event| event.team == team)
}

/// Los de un equipo que están en la cancha en un fotograma.
fn on(game: &Match, frame: u32, team: Team) -> impl Iterator<Item = (i32, &Spot)> {
    let spot = move |track: &'_ crate::extract::Track| track.at(frame).is_some_and(|spot| spot.team == team);
    game.tracks.iter().filter(move |track| spot(track)).filter_map(move |track| Some((track.id, track.at(frame)?)))
}

/// Jugadores por equipo, de media, mientras se juega.
pub fn average_team_size(game: &Match) -> f64 {
    let (mut players, mut frames) = (0u32, 0u32);
    for frame in (game.start..=game.end).step_by(FPS as usize) {
        if game.frame(frame).pace == Pace::Playing {
            frames += 1;
            players += game.tracks.iter().filter(|track| track.at(frame).is_some()).count() as u32;
        }
    }
    if frames == 0 { 0.0 } else { f64::from(players) / f64::from(frames) / 2.0 }
}

struct Mouth {
    center: (f64, f64),
    posts: [(f64, f64); 2],
}

impl Mouth {
    fn of(game: &Match, team: Team) -> Option<Self> {
        let goal = goals_of(game, team).next()?;
        let (p0, p1) = (goal.p0, goal.p1);
        Some(Self { center: ((p0.x + p1.x) / 2.0, (p0.y + p1.y) / 2.0), posts: [(p0.x, p0.y), (p1.x, p1.y)] })
    }

    /// Parte de la portería que tapan los rivales, vista desde el balón: de 0 a 1.
    fn covered<'a>(&self, from: (f64, f64), rivals: impl Iterator<Item = &'a Spot>) -> f64 {
        let angle = |p: (f64, f64)| (p.1 - from.1).atan2(p.0 - from.0);
        let middle = angle(self.center);
        let relative = |p| {
            let turn = angle(p) - middle;
            turn.sin().atan2(turn.cos())
        };
        let posts = self.posts.map(relative);
        let (a, b) = (posts[0].min(posts[1]), posts[0].max(posts[1]));
        let limit = distance(from, self.center);
        let mut shadows: Vec<(f64, f64)> = rivals
            .filter_map(|rival| {
                let away = distance(from, rival.pos());
                let side = relative(rival.pos());
                if away >= limit || side.abs() > FRAC_PI_2 {
                    return None;
                }
                let half = (f64::from(rival.radius) / away).min(1.0).asin();
                Some((a.max(side - half), b.min(side + half))).filter(|shadow| shadow.1 > shadow.0)
            })
            .collect();
        shadows.sort_by(|x, y| x.0.total_cmp(&y.0));
        let (mut covered, mut reached) = (0.0, a);
        for (start, end) in shadows {
            covered += (end - f64::max(start, reached)).max(0.0);
            reached = reached.max(end);
        }
        if b > a { covered / (b - a) } else { 0.0 }
    }
}

/// Ataques rivales y, en cada uno, la primera vez que el jugador estuvo pegado a un compañero.
/// `crowded_at` no responde si el jugador no está en la cancha.
fn crowded_attacks(
    game: &Match,
    stats: &Stats,
    rival: Team,
    crowded_at: impl Fn(u32) -> Option<bool>,
) -> (usize, Vec<u32>) {
    let mut moments = Vec::new();
    let (mut chances, mut played, mut close, mut found) = (0, 0, 0, false);
    for (frame, &owner) in (game.start..).zip(&stats.owner) {
        let Some(crowded) = crowded_at(frame).filter(|_| owner == rival) else {
            (played, close, found) = (0, 0, false);
            continue;
        };
        // Un ataque más corto no da tiempo a colocarse.
        played += 1;
        if played == CROWDED_FRAMES {
            chances += 1;
        }
        close = if crowded { close + 1 } else { 0 };
        if close == CROWDED_FRAMES && !found {
            found = true;
            moments.push(frame + 1 - CROWDED_FRAMES);
        }
    }
    (chances, moments)
}

fn is_crowded<'a, R: Iterator<Item = &'a Spot>>(
    me: &Spot,
    mut mates: impl Iterator<Item = &'a Spot>,
    rivals: impl Fn() -> R,
) -> bool {
    // El rival al que cubre alguien, por su orden en la lista.
    let marked = |p: &Spot| {
        let away = rivals().map(|rival| distance(rival.pos(), p.pos())).enumerate();
        away.min_by(|a, b| a.1.total_cmp(&b.1)).filter(|&(_, away)| away < MARKING_DISTANCE).map(|(rival, _)| rival)
    };
    mates.any(|mate| {
        if distance(mate.pos(), me.pos()) >= CROWDED_DISTANCE {
            return false;
        }
        // Cada uno con su rival: están defendiendo bien.
        !matches!((marked(me), marked(mate)), (Some(mine), Some(theirs)) if mine != theirs)
    })
}

fn has_free_teammate<'a, R: Iterator<Item = &'a Spot>>(
    ball: (f64, f64),
    mut mates: impl Iterator<Item = &'a Spot>,
    rivals: impl Fn() -> R,
) -> bool {
    mates.any(|mate| {
        let mate = mate.pos();
        (FREE_NEAR..=FREE_FAR).contains(&distance(ball, mate))
            && rivals().all(|r| distance(r.pos(), mate) >= FREE_SPACE && !cuts_lane(r.pos(), ball, mate))
    })
}

/// Un rival por detrás del balón presiona, pero no corta el pase.
fn cuts_lane(p: (f64, f64), from: (f64, f64), to: (f64, f64)) -> bool {
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    let t = ((p.0 - from.0) * dx + (p.1 - from.1) * dy) / (dx * dx + dy * dy);
    t > 0.0 && t <= 1.0 && distance(p, (from.0 + dx * t, from.1 + dy * t)) < FREE_LANE
}
