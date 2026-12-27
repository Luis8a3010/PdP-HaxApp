use analisis::{
    evolution::{Entry, Metric, MyMatch, Trend, modes, my_match, my_matches, total_checks, trend},
    summary::{MatchSummary, PlayerSummary, Summary},
};
use nucleo::stadium::Team::{Blue, Red};
use serde_json::{Value, json};

fn player(name: &str) -> PlayerSummary {
    PlayerSummary {
        name: name.into(),
        team: Red,
        minutes: 10.0,
        goals: 1,
        assists: 0,
        shots: Some(2),
        passes: 20,
        losses: 10,
        saves: Some(0),
        checks: Default::default(),
    }
}

fn game(players: Vec<PlayerSummary>) -> MatchSummary {
    MatchSummary {
        red: 1,
        blue: 0,
        minutes: 10.0,
        partial: false,
        stadium: "RS".into(),
        size: 4,
        players: Some(players),
    }
}

/// Un replay por elemento, con su nombre y su fecha.
fn mine(replays: &[(&str, i64, Vec<MatchSummary>)], nicks: &[&str]) -> Vec<MyMatch> {
    let summaries: Vec<_> =
        replays.iter().map(|(_, _, m)| Summary { stadium: "RS".into(), matches: m.clone() }).collect();
    let entries: Vec<_> =
        replays.iter().zip(&summaries).map(|(&(id, date, _), summary)| Entry { id, date, summary }).collect();
    my_matches(&entries, nicks)
}

fn value(game: &MyMatch, metric: Metric) -> Option<f64> {
    game.values[metric as usize]
}

#[test]
fn reune_mis_partidas_en_orden_con_las_cifras_por_cada_10_minutos() {
    let list = mine(
        &[
            ("b", 2, vec![game(vec![PlayerSummary { minutes: 5.0, ..player("Luih") }])]),
            ("a", 1, vec![game(vec![player("ana")]), game(vec![player("ana"), player("luih ")])]),
        ],
        &["Luih"],
    );
    assert_eq!(list.iter().map(|m| (m.entry.as_str(), m.index)).collect::<Vec<_>>(), [("a", 1), ("b", 0)]);
    assert_eq!((value(&list[1], Metric::Passes), value(&list[1], Metric::Goals)), (Some(40.0), Some(2.0)));
}

#[test]
fn acepta_varios_nicks_mios() {
    let replays = [("a", 1, vec![game(vec![player("Luih")])]), ("b", 2, vec![game(vec![player("Luih Banned")])])];
    assert_eq!(mine(&replays, &["Luih", "luih banned"]).len(), 2);
}

#[test]
fn suma_mis_dos_etapas_si_cambie_de_equipo() {
    let mut first = PlayerSummary { minutes: 4.0, passes: 6, ..player("Luih") };
    let mut second = PlayerSummary { minutes: 6.0, passes: 4, team: Blue, ..player("Luih") };
    (first.checks[0], second.checks[0]) = (Some((1, 2)), Some((1, 1)));
    let list = mine(&[("a", 1, vec![game(vec![first, second])])], &["Luih"]);
    assert_eq!((list[0].minutes, value(&list[0], Metric::Passes), list[0].checks[0]), (10.0, Some(10.0), Some((2, 3))));
    // Jugué más tiempo con el azul, que perdió.
    assert_eq!((list[0].own, list[0].rival), (0, 1));
}

#[test]
fn no_adivina_si_dos_jugadores_del_mismo_equipo_tienen_nicks_mios() {
    assert!(mine(&[("a", 1, vec![game(vec![player("Luih"), player("Luih")])])], &["Luih"]).is_empty());
}

#[test]
fn deja_fuera_partidas_muy_cortas_o_sin_estadisticas() {
    let short = game(vec![PlayerSummary { minutes: 2.0, ..player("Luih") }]);
    let unknown = MatchSummary { players: None, ..game(vec![]) };
    assert!(mine(&[("a", 1, vec![short, unknown])], &["Luih"]).is_empty());
}

#[test]
fn un_dato_no_disponible_sigue_sin_estar_disponible() {
    let list = mine(&[("a", 1, vec![game(vec![PlayerSummary { shots: None, ..player("Luih") }])])], &["Luih"]);
    assert_eq!((value(&list[0], Metric::Shots), value(&list[0], Metric::Passes)), (None, Some(20.0)));
}

#[test]
fn separa_los_modos_por_mapa_y_tamano_de_equipo_el_mas_jugado_primero() {
    let me = || vec![player("Luih")];
    let list = mine(
        &[
            ("a", 1, vec![MatchSummary { size: 3, ..game(me()) }]),
            ("b", 2, vec![game(me()), MatchSummary { stadium: "x11".into(), size: 10, ..game(me()) }]),
            ("c", 3, vec![game(me())]),
        ],
        &["Luih"],
    );
    let found = modes(&list);
    let found: Vec<_> = found.iter().map(|m| (m.stadium.as_str(), m.size, m.count)).collect();
    assert_eq!(found, [("RS", 4, 2), ("RS", 3, 1), ("x11", 10, 1)]);
}

#[test]
fn solo_afirma_una_tendencia_si_es_clara() {
    assert_eq!(trend(&[1.0, 2.0, 3.0, 4.0]), None);
    assert_eq!(trend(&[1.0, 2.0, 3.0, 4.0, 5.0]), Some(Trend::Up));
    assert_eq!(trend(&[9.0, 7.0, 6.0, 4.0, 3.0, 1.0]), Some(Trend::Down));
    assert_eq!(trend(&[5.0, 1.0, 4.0, 2.0, 6.0, 3.0]), Some(Trend::Flat));
    assert_eq!(trend(&[2.0; 6]), Some(Trend::Flat));
    assert_eq!(trend(&[0.0, 0.0, 0.0, 0.0, 5.0]), Some(Trend::Flat));
}

#[test]
fn suma_los_errores_de_todas_las_partidas() {
    let (a, b) = ([Some((1, 3)), None, None, None, None], [Some((2, 2)), None, Some((0, 4)), None, None]);
    assert_eq!(total_checks([&a, &b]), [Some((3, 5)), None, Some((0, 4)), None, None]);
}

#[test]
fn un_resumen_guardado_se_recupera_igual() {
    let mut odd = PlayerSummary { shots: None, saves: None, minutes: 1.0 / 3.0, ..player("ñ \"🙂\"") };
    odd.checks[3] = Some((1, 7));
    let summary = Summary {
        stadium: "RS".into(),
        matches: vec![game(vec![player("a"), odd]), MatchSummary { players: None, ..game(vec![]) }],
    };
    let text = summary.to_json().to_string();
    assert_eq!(Summary::from_json(&serde_json::from_str(&text).unwrap()), Some(summary));
}

#[test]
fn un_resumen_antiguo_o_danado_se_descarta() {
    let good = Summary { stadium: "RS".into(), matches: vec![game(vec![player("a")])] }.to_json();
    assert!(Summary::from_json(&good).is_some());
    let broken = |path: &str, value: Value| {
        let mut copy = good.clone();
        *copy.pointer_mut(path).unwrap() = value;
        Summary::from_json(&copy).is_none()
    };
    assert!(broken("/version", json!(0)));
    assert!(broken("/matches", json!({})));
    assert!(broken("/matches/0/red", json!(1e99)));
    assert!(broken("/matches/0/minutes", json!(-1)));
    assert!(broken("/matches/0/players", json!("nadie")));
    assert!(broken("/matches/0/players/0/team", json!(3)));
    assert!(broken("/matches/0/players/0/goals", json!(null)));
    assert!(broken("/matches/0/players/0/shots", json!("dos")));
    assert!(broken("/matches/0/players/0/checks", json!({ "ahead": [1] })));
    for odd in [json!(null), json!([]), json!("texto"), json!({ "version": 1 })] {
        assert_eq!(Summary::from_json(&odd), None);
    }
}

#[test]
fn una_partida_corta_se_reconoce_pero_no_se_compara() {
    let short = game(vec![PlayerSummary { minutes: 1.0, ..player("ana") }]);
    let summary = Summary { stadium: "RS".into(), matches: vec![short.clone()] };
    let entry = Entry { id: "a", date: 1, summary: &summary };
    let found = my_match(&entry, 0, &short, &["ANA "]).unwrap();
    assert_eq!((found.own, found.counts[0], found.values[0]), (1, Some(1), Some(10.0)));
    assert!(!found.is_comparable() && my_matches(&[entry], &["ana"]).is_empty());
    assert!((found.accuracy().unwrap() - 2.0 / 3.0).abs() < 1e-9);
    assert!(my_match(&entry, 0, &game(vec![player("ana"), player("Ana")]), &["ana"]).is_none(), "dos candidatos");
    let still = my_match(&entry, 0, &game(vec![PlayerSummary { passes: 0, losses: 0, ..player("ana") }]), &["ana"]);
    assert_eq!(still.unwrap().accuracy(), None);
}
