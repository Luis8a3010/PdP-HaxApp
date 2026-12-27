//! Lo que se guarda de cada replay para no volver a calcularlo.

use nucleo::stadium::Team;
use serde_json::{Map, Value, json};

use crate::{
    extract::Match,
    stats::{PlayerStats, Stats},
    tips::{Rule, average_team_size, checks},
};

/// Sube con cada cambio en las estadísticas o los consejos: los resúmenes anteriores se recalculan.
const VERSION: u32 = 1;

/// Casos y ocasiones de cada regla, en el orden de `Rule::ALL`. `None` si no se pudo revisar.
pub type Checks = [Option<(u32, u32)>; Rule::ALL.len()];

#[derive(Debug, Clone, PartialEq)]
pub struct PlayerSummary {
    pub name: String,
    pub team: Team,
    pub minutes: f64,
    pub goals: u32,
    pub assists: u32,
    /// `None` si el mapa no tiene porterías reconocibles.
    pub shots: Option<u32>,
    pub passes: u32,
    pub losses: u32,
    pub saves: Option<u32>,
    pub checks: Checks,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MatchSummary {
    pub red: i32,
    pub blue: i32,
    /// Con un decimal.
    pub minutes: f64,
    pub partial: bool,
    pub stadium: String,
    /// Jugadores por equipo, de media.
    pub size: u32,
    /// `None` si el mapa no permite calcular estadísticas.
    pub players: Option<Vec<PlayerSummary>>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Summary {
    /// Mapa de la partida más larga.
    pub stadium: String,
    pub matches: Vec<MatchSummary>,
}

/// Quita los calentamientos: menos de un minuto y sin goles. Si no queda nada, los deja.
pub fn without_warmups(matches: &[Match]) -> Vec<&Match> {
    let played: Vec<_> = matches.iter().filter(|m| m.minutes() >= 1.0 || m.red > 0 || m.blue > 0).collect();
    if played.is_empty() { matches.iter().collect() } else { played }
}

impl Summary {
    pub fn of(matches: &[Match]) -> Self {
        let matches = without_warmups(matches);
        let mut longest: Option<&Match> = None;
        for game in &matches {
            if longest.is_none_or(|longest| game.active_frames() > longest.active_frames()) {
                longest = Some(game);
            }
        }
        Self {
            stadium: longest.map(stadium_name).unwrap_or_default(),
            matches: matches.into_iter().map(MatchSummary::of).collect(),
        }
    }

    pub fn to_json(&self) -> Value {
        let matches: Vec<_> = self.matches.iter().map(MatchSummary::to_json).collect();
        json!({ "version": VERSION, "stadium": self.stadium, "matches": matches })
    }

    /// `None` si es de otra versión o está dañado: hay que volver a calcularlo.
    pub fn from_json(value: &Value) -> Option<Self> {
        (value["version"] == VERSION).then_some(())?;
        Some(Self {
            stadium: text(&value["stadium"])?,
            matches: value["matches"].as_array()?.iter().map(MatchSummary::from_json).collect::<Option<_>>()?,
        })
    }
}

fn stadium_name(game: &Match) -> String {
    game.stadium.name.as_ref().map(ToString::to_string).unwrap_or_default()
}

impl MatchSummary {
    fn of(game: &Match) -> Self {
        let players = Stats::of(game).map(|stats| {
            let played = stats.players.iter().enumerate().filter(|(_, p)| p.minutes > 0.0);
            played.map(|(i, p)| PlayerSummary::of(p, &checks(game, &stats, i))).collect()
        });
        Self {
            red: game.red,
            blue: game.blue,
            minutes: (game.minutes() * 10.0).round() / 10.0,
            partial: game.partial,
            stadium: stadium_name(game),
            size: (average_team_size(game).round() as u32).max(1),
            players,
        }
    }

    fn to_json(&self) -> Value {
        json!({
            "red": self.red, "blue": self.blue, "minutes": self.minutes, "partial": self.partial,
            "stadium": self.stadium, "size": self.size,
            "players": self.players.as_ref().map(|list| list.iter().map(PlayerSummary::to_json).collect::<Vec<_>>()),
        })
    }

    fn from_json(value: &Value) -> Option<Self> {
        let score = |key: &str| i32::try_from(value[key].as_i64()?).ok();
        Some(Self {
            red: score("red")?,
            blue: score("blue")?,
            minutes: minutes(value)?,
            partial: value["partial"].as_bool()?,
            stadium: text(&value["stadium"])?,
            size: count(&value["size"])?,
            players: optional(value.get("players")?, |list| {
                list.as_array()?.iter().map(PlayerSummary::from_json).collect()
            })?,
        })
    }
}

impl PlayerSummary {
    fn of(player: &PlayerStats, found: &[crate::tips::Check]) -> Self {
        let mut checks = Checks::default();
        for check in found {
            checks[check.rule as usize] = Some((check.cases() as u32, check.chances as u32));
        }
        Self {
            name: player.name.clone(),
            team: player.team,
            minutes: player.minutes,
            goals: player.goals,
            assists: player.assists,
            shots: player.shooting.map(|s| s.shots),
            passes: player.passes,
            losses: player.losses,
            saves: player.shooting.map(|s| s.saves),
            checks,
        }
    }

    fn to_json(&self) -> Value {
        let checks = Rule::ALL.iter().zip(&self.checks);
        let checks: Map<_, _> = checks.filter_map(|(rule, c)| Some((rule.key().into(), json!((*c)?)))).collect();
        json!({
            "name": self.name, "team": self.team.id(), "minutes": self.minutes, "goals": self.goals,
            "assists": self.assists, "shots": self.shots, "passes": self.passes, "losses": self.losses,
            "saves": self.saves, "checks": checks,
        })
    }

    fn from_json(value: &Value) -> Option<Self> {
        let number = |key: &str| count(&value[key]);
        let found = value["checks"].as_object()?;
        let mut checks = Checks::default();
        for (rule, check) in Rule::ALL.iter().zip(&mut checks) {
            if let Some(pair) = found.get(rule.key()) {
                let [cases, chances] = pair.as_array()?.as_slice() else { return None };
                *check = Some((count(cases)?, count(chances)?));
            }
        }
        Some(Self {
            name: text(&value["name"])?,
            team: match value["team"].as_u64()? {
                1 => Team::Red,
                2 => Team::Blue,
                _ => return None,
            },
            minutes: minutes(value)?,
            goals: number("goals")?,
            assists: number("assists")?,
            shots: optional(value.get("shots")?, count)?,
            passes: number("passes")?,
            losses: number("losses")?,
            saves: optional(value.get("saves")?, count)?,
            checks,
        })
    }
}

fn text(value: &Value) -> Option<String> {
    value.as_str().map(Into::into)
}

fn count(value: &Value) -> Option<u32> {
    u32::try_from(value.as_u64()?).ok()
}

fn minutes(value: &Value) -> Option<f64> {
    value["minutes"].as_f64().filter(|minutes| *minutes >= 0.0)
}

/// Un `null` es un dato que el mapa no permite calcular; cualquier otra cosa tiene que valer.
fn optional<T>(value: &Value, read: impl Fn(&Value) -> Option<T>) -> Option<Option<T>> {
    if value.is_null() { Some(None) } else { read(value).map(Some) }
}
