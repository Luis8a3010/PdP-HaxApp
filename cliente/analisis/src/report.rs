//! Todas las cifras de un replay en JSON, para compararlas con las de `arbitro/analisis.mjs`.

use serde_json::{Map, Value, json};

use crate::{
    evolution::{Entry, Metric, Trend, modes, my_matches, total_checks, trend},
    extract::{Error, Match, extract},
    stats::{Event, Kind, PlayerStats, Shooting, Stats, TeamStats, heatmap},
    summary::{Checks, Summary},
    tips::{Rule, checks, tips},
};

/// Un replay que no se puede leer también es un resultado: debe fallar igual en los dos lados.
pub fn report(file: &[u8]) -> Value {
    match extract(file, |_| std::ops::ControlFlow::Continue(())) {
        Ok(matches) => json!({
            "matches": matches.iter().map(match_report).collect::<Vec<_>>(),
            "summary": Summary::of(&matches).to_json(),
        }),
        Err(Error::Replay(error)) => json!({ "error": error.to_string() }),
        Err(Error::Cancelled) => unreachable!("nadie lo canceló"),
    }
}

fn match_report(game: &Match) -> Value {
    let goals: Vec<_> = game.goals.iter().map(|g| json!([g.frame, g.team.id(), g.red, g.blue])).collect();
    let touches: Vec<_> = game.touches.iter().map(|t| json!([t.frame, t.player, u8::from(t.kick)])).collect();
    let last = game.frame(game.end);
    json!({
        "start": game.start, "end": game.end, "red": game.red, "blue": game.blue, "partial": game.partial,
        "active": game.active_frames(), "ballCount": game.ball_count, "clock": last.clock,
        "ball": [last.x, last.y, last.color], "goals": goals, "touches": touches,
        "stats": Stats::of(game).map(|stats| stats_report(game, &stats)),
    })
}

fn stats_report(game: &Match, stats: &Stats) -> Value {
    // Tramos de posesión: equipo y fotogramas.
    let owner: Vec<_> = stats.owner.chunk_by(|a, b| a == b).map(|run| json!([run[0].id(), run.len()])).collect();
    let players: Vec<_> = stats.players.iter().enumerate().map(|(i, p)| player_report(p, game, stats, i)).collect();
    json!({
        "events": stats.events.iter().map(event_report).collect::<Vec<_>>(),
        "owner": owner,
        "players": players,
        "teams": stats.teams.iter().map(team_report).collect::<Vec<_>>(),
    })
}

fn event_report(event: &Event) -> Value {
    let (name, detail) = match event.kind {
        Kind::Goal { own, assist, touch } => ("goal", json!([own, assist, touch])),
        Kind::Shot { on_target } => ("shot", json!(on_target)),
        Kind::Save => ("save", Value::Null),
        Kind::Pass => ("pass", Value::Null),
        Kind::Loss { touch } => ("loss", json!(touch)),
    };
    json!([name, event.frame, event.team.id(), event.player, detail])
}

fn shooting(shooting: Option<Shooting>) -> Value {
    json!(shooting.map(|s| [s.shots, s.on_target, s.saves]))
}

fn team_report(team: &TeamStats) -> Value {
    json!({
        "goals": team.goals, "possession": team.possession, "touches": team.touches, "passes": team.passes,
        "losses": team.losses, "shooting": shooting(team.shooting),
    })
}

fn player_report(p: &PlayerStats, game: &Match, stats: &Stats, index: usize) -> Value {
    let checks = checks(game, stats, index);
    let tips: Vec<_> = tips(&checks).iter().map(|c| json!([c.rule.key(), c.title(), c.rule.advice()])).collect();
    let heat = heatmap(game, p);
    // Solo las zonas pisadas: posición y parte del tiempo.
    let cells: Vec<_> = heat.cells.iter().enumerate().filter(|(_, share)| **share > 0.0).collect();
    json!({
        "ids": p.ids, "name": p.name, "team": p.team.id(), "minutes": p.minutes, "goals": p.goals,
        "ownGoals": p.own_goals, "assists": p.assists, "touches": p.touches, "passes": p.passes,
        "losses": p.losses, "shooting": shooting(p.shooting),
        "checks": checks.iter()
            .map(|c| json!([c.rule.key(), c.cases(), c.chances, c.moments, c.conceded])).collect::<Vec<_>>(),
        "tips": tips,
        "heat": { "columns": heat.columns, "rows": heat.rows, "cells": cells },
    })
}

/// Lo que se enseñaría a cada nick si esos replays fueran los suyos.
pub fn evolution_report(entries: &[Entry]) -> Value {
    let mut nicks: Vec<&str> = entries
        .iter()
        .flat_map(|entry| &entry.summary.matches)
        .flat_map(|game| game.players.iter().flatten())
        .map(|p| p.name.as_str())
        .collect();
    nicks.sort_unstable();
    nicks.dedup();
    let report = nicks.into_iter().map(|nick| (nick.to_owned(), nick_report(entries, nick)));
    Value::Object(report.collect::<Map<_, _>>())
}

fn nick_report(entries: &[Entry], nick: &str) -> Value {
    let matches = my_matches(entries, &[nick]);
    let list = matches.iter().map(|m| {
        json!([
            m.entry,
            m.index,
            m.stadium,
            m.size,
            m.partial,
            m.minutes,
            [m.own, m.rival],
            m.values,
            by_rule(&m.checks)
        ])
    });
    let trends = (0..Metric::ALL.len()).map(|metric| {
        let values: Vec<f64> = matches.iter().filter_map(|m| m.values[metric]).collect();
        trend(&values).map(|trend| match trend {
            Trend::Up => "up",
            Trend::Down => "down",
            Trend::Flat => "flat",
        })
    });
    json!({
        "matches": list.collect::<Vec<_>>(),
        "modes": modes(&matches).iter().map(|m| json!([m.stadium, m.size, m.count])).collect::<Vec<_>>(),
        "trends": trends.collect::<Vec<_>>(),
        "checks": by_rule(&total_checks(matches.iter().map(|m| &m.checks))),
    })
}

fn by_rule(checks: &Checks) -> Value {
    let found = Rule::ALL.iter().zip(checks).filter_map(|(rule, c)| Some((rule.key().to_owned(), json!((*c)?))));
    Value::Object(found.collect())
}

/// Todo lo que no coincide. Los decimales pueden variar en la última cifra que da el PC.
pub fn differences(own: &Value, expected: &Value) -> Vec<String> {
    let mut found = Vec::new();
    collect(String::new(), own, expected, &mut found);
    found
}

fn collect(path: String, own: &Value, expected: &Value, found: &mut Vec<String>) {
    let same = match (own, expected) {
        (Value::Object(a), Value::Object(b)) if a.keys().eq(b.keys()) => {
            a.iter().zip(b.values()).for_each(|((key, a), b)| collect(format!("{path}/{key}"), a, b, found));
            true
        }
        (Value::Array(a), Value::Array(b)) if a.len() == b.len() => {
            a.iter().zip(b).enumerate().for_each(|(i, (a, b))| collect(format!("{path}/{i}"), a, b, found));
            true
        }
        (Value::Number(a), Value::Number(b)) => match (a.as_f64(), b.as_f64()) {
            (Some(a), Some(b)) => (a - b).abs() <= 1e-12 * a.abs().max(b.abs()),
            _ => false,
        },
        _ => own == expected,
    };
    if !same {
        let short = |value: &Value| value.to_string().chars().take(200).collect::<String>();
        found.push(format!("{path}: {} y no {}", short(own), short(expected)));
    }
}
