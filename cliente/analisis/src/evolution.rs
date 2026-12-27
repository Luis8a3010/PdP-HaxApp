//! Cómo cambia un jugador de una partida a otra.

use nucleo::stadium::Team;

use crate::summary::{Checks, MatchSummary, PlayerSummary, Summary};

/// Con menos minutos, las cifras por cada 10 minutos se disparan.
pub const MIN_MINUTES: f64 = 3.0;
const MIN_MATCHES: usize = 5;
/// Valor crítico de una normal para un 95 % de confianza.
const CONFIDENCE: f64 = 1.96;

/// Un replay ya resumido.
#[derive(Debug, Clone, Copy)]
pub struct Entry<'a> {
    pub id: &'a str,
    /// Cuándo se grabó, en milisegundos.
    pub date: i64,
    pub summary: &'a Summary,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Metric {
    Goals,
    Assists,
    Shots,
    Passes,
    Losses,
    Saves,
}

impl Metric {
    pub const ALL: [Self; 6] = [Self::Goals, Self::Assists, Self::Shots, Self::Passes, Self::Losses, Self::Saves];

    fn of(self, player: &PlayerSummary) -> Option<u32> {
        match self {
            Self::Goals => Some(player.goals),
            Self::Assists => Some(player.assists),
            Self::Shots => player.shots,
            Self::Passes => Some(player.passes),
            Self::Losses => Some(player.losses),
            Self::Saves => player.saves,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct MyMatch {
    pub entry: String,
    /// Posición de la partida en su replay.
    pub index: usize,
    pub date: i64,
    pub stadium: String,
    pub size: u32,
    pub partial: bool,
    pub minutes: f64,
    /// Goles de mi equipo y del rival, según dónde jugué más tiempo.
    pub own: i32,
    pub rival: i32,
    /// En el orden de `Metric::ALL`. `None` si el mapa no permite calcularlo.
    pub counts: [Option<u32>; Metric::ALL.len()],
    /// Por cada 10 minutos jugados, en el orden de `Metric::ALL`.
    /// `None` si el mapa no permite calcularlo.
    pub values: [Option<f64>; Metric::ALL.len()],
    pub checks: Checks,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mode {
    pub stadium: String,
    pub size: u32,
    pub count: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trend {
    Up,
    Down,
    Flat,
}

pub fn same_nick(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

/// Partidas del usuario, de la más antigua a la más reciente. Las muy cortas no se comparan.
pub fn my_matches(entries: &[Entry], nicks: &[impl AsRef<str>]) -> Vec<MyMatch> {
    let mut found = Vec::new();
    for entry in entries {
        for (index, game) in entry.summary.matches.iter().enumerate() {
            found.extend(my_match(entry, index, game, nicks).filter(MyMatch::is_comparable));
        }
    }
    found.sort_by(|a, b| (a.date, &a.entry, a.index).cmp(&(b.date, &b.entry, b.index)));
    found
}

/// Lo que hizo el usuario en una partida. `None` si no jugó o no se sabe quién es.
pub fn my_match(entry: &Entry, index: usize, game: &MatchSummary, nicks: &[impl AsRef<str>]) -> Option<MyMatch> {
    let is_me = |p: &&PlayerSummary| p.minutes > 0.0 && nicks.iter().any(|nick| same_nick(nick.as_ref(), &p.name));
    let mine: Vec<_> = game.players.iter().flatten().filter(is_me).collect();
    // Dos filas del mismo equipo son dos personas, y no se sabe cuál es el usuario.
    let ambiguous = [Team::Red, Team::Blue].iter().any(|&t| mine.iter().filter(|p| p.team == t).count() > 1);
    if ambiguous || mine.is_empty() {
        return None;
    }
    let minutes = mine.iter().map(|p| p.minutes).sum::<f64>();
    // Con los mismos minutos en los dos equipos, cuenta el primero.
    let in_blue =
        mine.iter().rev().max_by(|a, b| a.minutes.total_cmp(&b.minutes)).is_some_and(|p| p.team == Team::Blue);
    let (own, rival) = if in_blue { (game.blue, game.red) } else { (game.red, game.blue) };
    let counts = Metric::ALL
        .map(|metric| mine.iter().map(|p| metric.of(p)).try_fold(0u32, |sum, count| Some(sum.saturating_add(count?))));
    Some(MyMatch {
        entry: entry.id.into(),
        index,
        date: entry.date,
        stadium: game.stadium.clone(),
        size: game.size,
        partial: game.partial,
        minutes,
        own,
        rival,
        counts,
        values: counts.map(|count| Some(f64::from(count?) / minutes * 10.0)),
        checks: total_checks(mine.iter().map(|p| &p.checks)),
    })
}

impl MyMatch {
    pub fn is_comparable(&self) -> bool {
        self.minutes >= MIN_MINUTES
    }

    /// Pases buenos entre pases buenos y pérdidas, de 0 a 1. `None` si no hubo ninguno.
    pub fn accuracy(&self) -> Option<f64> {
        let [passes, losses] = [Metric::Passes, Metric::Losses].map(|m| self.counts[m as usize].map(f64::from));
        accuracy(passes?, losses?)
    }
}

pub fn accuracy(passes: f64, losses: f64) -> Option<f64> {
    (passes + losses > 0.0).then(|| passes / (passes + losses))
}

pub fn total_checks<'a>(list: impl IntoIterator<Item = &'a Checks>) -> Checks {
    let mut total = Checks::default();
    for checks in list {
        for (sum, check) in total.iter_mut().zip(checks) {
            if let Some((cases, chances)) = check {
                let (a, b) = sum.unwrap_or_default();
                *sum = Some((a.saturating_add(*cases), b.saturating_add(*chances)));
            }
        }
    }
    total
}

/// Mapas y tamaños de equipo jugados, el más frecuente primero.
pub fn modes(matches: &[MyMatch]) -> Vec<Mode> {
    let mut modes: Vec<Mode> = Vec::new();
    for MyMatch { stadium, size, .. } in matches {
        match modes.iter_mut().find(|mode| mode.stadium == *stadium && mode.size == *size) {
            Some(mode) => mode.count += 1,
            None => modes.push(Mode { stadium: stadium.clone(), size: *size, count: 1 }),
        }
    }
    modes.sort_by_key(|mode| std::cmp::Reverse(mode.count));
    modes
}

/// Prueba de Mann-Kendall. `None` si hay muy pocas partidas para afirmar nada.
pub fn trend(values: &[f64]) -> Option<Trend> {
    if values.len() < MIN_MATCHES {
        return None;
    }
    let mut score = 0i64;
    for (i, a) in values.iter().enumerate() {
        score += values[i + 1..].iter().map(|b| i64::from(b > a) - i64::from(b < a)).sum::<i64>();
    }
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    let spread = |k: usize| {
        let k = k as f64;
        k * (k - 1.0) * (2.0 * k + 5.0)
    };
    let ties: f64 = sorted.chunk_by(|a, b| a == b).map(|tie| spread(tie.len())).sum();
    let variance = (spread(values.len()) - ties) / 18.0;
    if variance <= 0.0 || (score.abs() - 1) as f64 / variance.sqrt() < CONFIDENCE {
        return Some(Trend::Flat);
    }
    Some(if score > 0 { Trend::Up } else { Trend::Down })
}
