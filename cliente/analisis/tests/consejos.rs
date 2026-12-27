mod escena;

use analisis::{
    stats::Stats,
    tips::{Check, Rule, checks, tips},
};
use escena::*;

/// Revisa a "ana", la jugadora 1: defiende la portería de la izquierda.
fn review(scene: Scene) -> Vec<Check> {
    let game = scene.build();
    let stats = Stats::of(&game).unwrap();
    checks(&game, &stats, stats.players.iter().position(|p| p.name == "ana").unwrap())
}

/// Casos y ocasiones de una regla.
fn count(scene: Scene, rule: Rule) -> Option<(usize, usize)> {
    review(scene).iter().find(|c| c.rule == rule).map(|c| (c.cases(), c.chances))
}

fn moments(scene: Scene, rule: Rule) -> Vec<u32> {
    review(scene).into_iter().find(|c| c.rule == rule).unwrap().moments
}

/// Repite la misma jugada tres veces, con el balón recolocado entre una y otra.
fn thrice<T: Clone>(list: &[T], shift: impl Fn(&mut T) -> &mut u32) -> Vec<T> {
    let repeat = |start| list.iter().cloned().map(move |item| (item, start));
    let moved = [0, 300, 600].into_iter().flat_map(repeat);
    moved
        .map(|(mut item, start)| {
            *shift(&mut item) += start;
            item
        })
        .collect()
}

fn path(points: &[(u32, f64, f64)]) -> Path {
    thrice(points, |p| &mut p.0)
}

fn touches(list: &[(u32, i32, bool)]) -> Vec<(u32, i32, bool)> {
    thrice(list, |t| &mut t.0)
}

fn still(places: &[(i32, f64, f64)]) -> Vec<(i32, Path)> {
    places.iter().map(|&(id, x, y)| (id, vec![(0, x, y)])).collect()
}

/// Gol rival, tres veces: caro remata a 200 de la portería roja.
fn conceded(at: &[(i32, f64, f64)]) -> Scene {
    Scene {
        length: 900,
        ball: path(&[(0, -200.0, 0.0), (100, -200.0, 0.0), (130, -400.0, 0.0), (299, -400.0, 0.0)]),
        touches: touches(&[(100, 3, KICK)]),
        goals: vec![(130, Blue), (430, Blue), (730, Blue)],
        at: still(at),
        ..Scene::default()
    }
}

#[test]
fn avisa_si_estabas_por_delante_del_balon_en_los_goles_recibidos() {
    let found = review(conceded(&[(1, 100.0, 0.0), (2, -350.0, 0.0)]));
    let tips = tips(&found);
    assert_eq!(tips.iter().map(|t| t.rule).collect::<Vec<_>>(), [Rule::Ahead]);
    assert_eq!((tips[0].moments.as_slice(), tips[0].chances, tips[0].conceded), (&[100, 400, 700][..], 3, 3));
    assert_eq!(tips[0].title(), "Quedaste por delante del balón en 3 de 3 goles recibidos");
}

#[test]
fn defender_junto_a_la_porteria_no_es_quedarse_por_delante() {
    assert_eq!(count(conceded(&[(1, -350.0, 0.0)]), Rule::Ahead), Some((0, 3)));
    // Aunque el balón esté algo más cerca.
    assert_eq!(count(conceded(&[(1, -160.0, 30.0)]), Rule::Ahead), Some((0, 3)));
}

#[test]
fn solo_cuenta_los_goles_recibidos_mientras_jugabas() {
    let players = vec![(1, "ana".into(), vec![(0, Red), (350, Out)]), player(3, "caro", Blue)];
    assert_eq!(count(Scene { players, ..conceded(&[(1, 100.0, 0.0)]) }, Rule::Ahead), Some((1, 1)));
}

#[test]
fn en_equipos_grandes_no_exige_que_los_delanteros_esten_detras_del_balon() {
    let mut players = vec![player(1, "ana", Red), player(3, "caro", Blue)];
    for i in 0..9 {
        players.push(player(10 + i, &format!("r{i}"), Red));
        players.push(player(30 + i, &format!("a{i}"), Blue));
    }
    assert_eq!(count(Scene { players, ..conceded(&[(1, 100.0, 0.0)]) }, Rule::Ahead), None);
}

#[test]
fn avisa_de_las_perdidas_cerca_de_tu_porteria_que_acaban_en_tiro() {
    // Ana pierde el balón junto a su portería y caro tira a los dos segundos.
    let lost = |shot: bool| {
        let mut ball = vec![(0, -300.0, 100.0), (140, -300.0, 100.0)];
        if shot {
            ball.extend([(180, -400.0, 0.0), (299, -400.0, 0.0)]);
        }
        let touches = touches(&[(10, 1, KICK), (60, 3, CONTACT), (140, 3, KICK)]);
        Scene { length: 900, ball: path(&ball), touches, ..Scene::default() }
    };
    assert_eq!(moments(lost(true), Rule::DangerousLoss), [60, 360, 660]);
    // Sin consecuencias cuenta como ocasión, no como caso.
    assert_eq!(count(lost(false), Rule::DangerousLoss), Some((0, 3)));
}

#[test]
fn avisa_si_tiras_con_un_rival_tapando_la_porteria() {
    let shots = |at: &[_]| Scene {
        length: 900,
        ball: path(&[(0, 200.0, 0.0), (100, 200.0, 0.0), (140, 400.0, 0.0), (299, 400.0, 0.0)]),
        touches: touches(&[(100, 1, KICK)]),
        at: still(at),
        ..Scene::default()
    };
    let blocked = |at: &[_]| count(shots(at), Rule::BlockedShot);
    assert_eq!(blocked(&[(1, 180.0, 0.0), (3, 260.0, 0.0)]), Some((3, 3)));
    // Un portero en la línea, un rival a un lado o uno detrás del balón no la tapan.
    assert_eq!(blocked(&[(1, 180.0, 0.0), (3, 390.0, 0.0), (4, 260.0, 150.0)]), Some((0, 3)));
    assert_eq!(blocked(&[(1, 180.0, 0.0), (3, 160.0, 0.0)]), Some((0, 3)));
}

fn defending(at: &[(i32, f64, f64)]) -> Scene {
    let touches = vec![(0, 3, KICK), (250, 2, KICK), (300, 3, KICK), (550, 2, KICK), (600, 3, KICK)];
    Scene { length: 900, ball: vec![(0, -100.0, 0.0)], touches, at: still(at), ..Scene::default() }
}

#[test]
fn avisa_si_te_pegas_a_un_companero_una_vez_por_ataque() {
    assert_eq!(moments(defending(&[(1, -200.0, 0.0), (2, -200.0, 40.0)]), Rule::Crowding), [0, 300, 600]);
    // Separarse y volver a juntarse en el mismo ataque no suma otra.
    let at = vec![
        (1, vec![(0, -200.0, 0.0)]),
        (2, vec![(0, -200.0, 40.0), (90, -200.0, 190.0), (120, -200.0, 40.0), (240, -200.0, 190.0)]),
    ];
    assert_eq!(moments(Scene { at, ..defending(&[]) }, Rule::Crowding), [0]);
}

#[test]
fn no_es_pegarse_estar_separado_cruzarse_o_cubrir_cada_uno_al_suyo() {
    let crowding = |scene| count(scene, Rule::Crowding);
    assert_eq!(crowding(defending(&[(1, -200.0, 0.0), (2, -200.0, 190.0)])), Some((0, 3)));
    let at =
        vec![(1, vec![(0, -200.0, 0.0)]), (2, vec![(0, -200.0, 190.0), (100, -200.0, 40.0), (130, -200.0, 190.0)])];
    assert_eq!(crowding(Scene { at, ..defending(&[]) }), Some((0, 3)));
    let marking = [(1, -200.0, 0.0), (2, -200.0, 60.0), (3, -200.0, -50.0), (4, -200.0, 110.0)];
    assert_eq!(crowding(defending(&marking)), Some((0, 3)));
    // Con el balón cerca de la portería propia, juntarse es normal.
    let close = [(1, -200.0, 0.0), (2, -200.0, 40.0)];
    assert_eq!(crowding(Scene { ball: vec![(0, -300.0, 0.0)], ..defending(&close) }), Some((0, 3)));
    // Jugando solo no hay a quién pegarse.
    let players = vec![player(1, "ana", Red), player(3, "caro", Blue)];
    assert_eq!(crowding(Scene { players, ..defending(&close) }), None);
}

fn turnovers(at: &[(i32, f64, f64)]) -> Scene {
    let touches = touches(&[(10, 1, KICK), (60, 3, CONTACT), (150, 3, KICK)]);
    Scene { length: 900, touches, at: still(at), ..Scene::default() }
}

#[test]
fn avisa_de_las_perdidas_con_un_companero_libre_en_el_momento_de_decidir() {
    let at = [(1, -20.0, 0.0), (2, -200.0, 100.0), (3, 60.0, 0.0), (4, 300.0, 0.0)];
    assert_eq!(moments(turnovers(&at), Rule::FreeTeammate), [10, 310, 610]);
}

#[test]
fn un_companero_marcado_o_con_la_linea_de_pase_cortada_no_esta_libre() {
    let free = |at: &[_]| count(turnovers(at), Rule::FreeTeammate);
    assert_eq!(free(&[(2, -200.0, 100.0), (3, -200.0, 140.0), (4, 300.0, 0.0)]), Some((0, 3)));
    assert_eq!(free(&[(2, -300.0, 0.0), (3, -130.0, 0.0), (4, 300.0, 0.0)]), Some((0, 3)));
    assert_eq!(free(&[(2, -300.0, 0.0), (3, -130.0, 60.0), (4, 300.0, 0.0)]), Some((0, 3)));
}

#[test]
fn con_menos_de_tres_casos_no_hay_consejo() {
    let mut scene = conceded(&[(1, 100.0, 0.0)]);
    scene.goals.pop();
    scene.touches.pop();
    let found = review(scene);
    assert_eq!(found.iter().find(|c| c.rule == Rule::Ahead).unwrap().cases(), 2);
    assert!(tips(&found).is_empty());
}

#[test]
fn tres_casos_entre_muchas_ocasiones_no_justifican_un_consejo() {
    let touches = (0..30).flat_map(|i| [(i * 200 + 10, 1, KICK), (i * 200 + 60, 3, CONTACT), (i * 200 + 150, 3, KICK)]);
    // Solo en las tres primeras pérdidas el compañero está libre; después lo marcan.
    let at = vec![
        (1, vec![(0, -20.0, 0.0)]),
        (2, vec![(0, -200.0, 100.0), (600, -200.0, 0.0)]),
        (3, vec![(0, 60.0, 0.0)]),
        (4, vec![(0, 300.0, 0.0), (600, -200.0, 30.0)]),
    ];
    let found = review(Scene { length: 6000, touches: touches.collect(), at, ..Scene::default() });
    let free = found.iter().find(|c| c.rule == Rule::FreeTeammate).unwrap();
    assert_eq!((free.cases(), free.chances), (3, 30));
    assert!(tips(&found).iter().all(|t| t.rule != Rule::FreeTeammate));
}

#[test]
fn muestra_tres_como_maximo_y_primero_los_que_acabaron_en_gol() {
    let check = |rule, cases: u32, chances, conceded| Check { rule, chances, moments: (0..cases).collect(), conceded };
    let all = [
        check(Rule::Ahead, 3, 4, 1),
        check(Rule::DangerousLoss, 4, 5, 0),
        check(Rule::BlockedShot, 9, 9, 0),
        check(Rule::Crowding, 5, 50, 3),
        check(Rule::FreeTeammate, 5, 5, 1),
    ];
    let order: Vec<_> = tips(&all).iter().map(|t| t.rule).collect();
    assert_eq!(order, [Rule::Crowding, Rule::FreeTeammate, Rule::Ahead]);
}

#[test]
fn sin_porterias_solo_revisa_lo_que_no_depende_de_ellas() {
    let found = review(Scene { no_goals: true, ..turnovers(&[]) });
    assert_eq!(found.iter().map(|c| c.rule).collect::<Vec<_>>(), [Rule::Crowding, Rule::FreeTeammate]);
}
