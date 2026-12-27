// Los tramos de una escena son listas, aunque casi siempre lleven uno.
#![allow(clippy::single_range_in_vec_init)]

mod escena;

use analisis::stats::{Kind, PlayerStats, Stats, heatmap, run};
use escena::*;

fn stats(scene: Scene) -> Stats {
    Stats::of(&scene.build()).unwrap()
}

fn row<'a>(stats: &'a Stats, name: &str) -> &'a PlayerStats {
    stats.players.iter().find(|p| p.name == name).unwrap()
}

/// Tiros, tiros a puerta y atajadas.
fn shooting(stats: &Stats, name: &str) -> [u32; 3] {
    let s = row(stats, name).shooting.unwrap();
    [s.shots, s.on_target, s.saves]
}

fn kinds(stats: &Stats) -> Vec<(Kind, u32)> {
    stats.events.iter().map(|e| (e.kind, e.frame)).collect()
}

fn touches(touches: &[(u32, i32, bool)]) -> Scene {
    Scene { touches: touches.to_vec(), ..Scene::default() }
}

#[test]
fn un_pase_es_una_patada_que_recibe_un_companero() {
    let ball = vec![(0, 0.0, 0.0), (10, 0.0, 0.0), (60, -50.0, 100.0)];
    let s = stats(Scene { ball, ..touches(&[(10, 1, KICK), (60, 2, CONTACT)]) });
    let ana = row(&s, "ana");
    assert_eq!((ana.passes, ana.losses, ana.touches), (1, 0, 1));
    assert_eq!(kinds(&s), [(Kind::Pass, 10)]);
}

#[test]
fn un_roce_sin_patada_no_es_un_pase() {
    assert_eq!(row(&stats(touches(&[(10, 1, CONTACT), (60, 2, CONTACT)])), "ana").passes, 0);
}

#[test]
fn el_choque_del_mismo_jugador_justo_tras_su_patada_no_anula_el_pase() {
    let s = stats(touches(&[(10, 1, KICK), (12, 1, CONTACT), (60, 2, CONTACT)]));
    assert_eq!(row(&s, "ana").passes, 1);
}

#[test]
fn pierde_el_balon_quien_lo_toco_por_ultima_vez_si_el_rival_lo_conserva() {
    let s = stats(touches(&[(10, 1, KICK), (60, 3, CONTACT), (120, 3, KICK)]));
    assert_eq!((row(&s, "ana").passes, row(&s, "ana").losses), (0, 1));
    assert_eq!(kinds(&s), [(Kind::Loss { touch: 10 }, 60)]);
}

#[test]
fn un_rebote_que_vuelve_enseguida_al_equipo_no_es_una_perdida() {
    let s = stats(touches(&[(10, 1, KICK), (60, 3, CONTACT), (75, 2, CONTACT)]));
    assert_eq!((row(&s, "ana").passes, row(&s, "ana").losses, row(&s, "caro").losses), (0, 0, 0));
}

#[test]
fn una_pausa_no_convierte_un_rebote_en_perdida() {
    let s = Scene { paused: vec![65..165], ..touches(&[(10, 1, KICK), (60, 3, CONTACT), (175, 2, CONTACT)]) };
    assert_eq!(row(&stats(s), "ana").losses, 0);
}

#[test]
fn desviar_el_balon_con_el_cuerpo_no_es_ganarlo_ni_perderlo() {
    let s = stats(touches(&[(10, 3, KICK), (60, 1, CONTACT), (130, 3, CONTACT), (190, 3, KICK)]));
    assert!(s.players.iter().all(|p| p.losses == 0));
}

#[test]
fn despejar_de_una_patada_si_le_quita_el_balon_al_rival() {
    assert_eq!(row(&stats(touches(&[(10, 3, KICK), (60, 1, KICK), (130, 3, CONTACT)])), "caro").losses, 1);
}

#[test]
fn un_tiro_a_puerta_que_toca_un_rival_es_una_atajada_y_no_una_perdida() {
    let ball = vec![(0, 200.0, 0.0), (10, 200.0, 0.0), (40, 380.0, 0.0), (41, 380.0, 0.0)];
    let s = stats(Scene { ball, ..touches(&[(10, 1, KICK), (40, 3, CONTACT), (90, 3, KICK)]) });
    assert_eq!((shooting(&s, "ana"), row(&s, "ana").losses), ([1, 1, 0], 0));
    assert_eq!(shooting(&s, "caro"), [0, 0, 1]);
}

#[test]
fn un_tiro_que_pasa_cerca_del_poste_cuenta_pero_no_va_a_puerta() {
    let ball = vec![(0, 200.0, 0.0), (10, 200.0, 0.0), (50, 400.0, 80.0)];
    assert_eq!(shooting(&stats(Scene { ball, ..touches(&[(10, 1, KICK)]) }), "ana"), [1, 0, 0]);
}

#[test]
fn no_es_tiro_si_va_muy_desviado_no_llega_o_sale_del_campo_propio() {
    let shots = |x: f64, dx: f64, dy: f64| {
        let ball = vec![(0, x, 0.0), (10, x, 0.0), (50, x + dx, dy)];
        stats(Scene { ball, ..touches(&[(10, 1, KICK)]) }).teams[0].shooting.unwrap().shots
    };
    assert_eq!(shots(200.0, 200.0, 0.0), 1);
    assert_eq!(shots(200.0, 200.0, 160.0), 0);
    assert_eq!(shots(200.0, 20.0, 0.0), 0);
    assert_eq!(shots(-100.0, 300.0, 0.0), 0);
    assert_eq!(shots(200.0, -200.0, 0.0), 0);
}

#[test]
fn un_envio_hacia_la_porteria_que_recibe_un_companero_es_un_pase() {
    let ball = vec![(0, 200.0, 0.0), (10, 200.0, 0.0), (40, 350.0, 0.0)];
    let s = stats(Scene { ball, ..touches(&[(10, 1, KICK), (40, 2, CONTACT)]) });
    assert_eq!((shooting(&s, "ana"), row(&s, "ana").passes), ([0, 0, 0], 1));
}

#[test]
fn da_el_gol_al_ultimo_que_toco_y_la_asistencia_al_companero_anterior() {
    let ball = vec![(0, 200.0, 100.0), (40, 200.0, 0.0), (70, 400.0, 0.0)];
    let goals = vec![(70, Red)];
    let s = stats(Scene { ball, goals, ..touches(&[(10, 1, KICK), (38, 2, CONTACT), (40, 2, KICK)]) });
    assert_eq!((row(&s, "beto").goals, shooting(&s, "beto")), (1, [1, 1, 0]));
    assert_eq!((row(&s, "ana").assists, row(&s, "ana").goals), (1, 0));
    let goal = s.events.last().unwrap();
    assert_eq!((goal.kind, goal.player), (Kind::Goal { own: false, assist: Some(0), touch: 40 }, 1));
}

#[test]
fn la_asistencia_sobrevive_a_un_rebote_pero_no_a_que_el_rival_conserve_el_balon() {
    let assists = |goal, list: &[_]| {
        let s = Scene { ball: vec![(0, 200.0, 0.0)], goals: vec![(goal, Red)], ..touches(list) };
        row(&stats(s), "ana").assists
    };
    assert_eq!(assists(70, &[(10, 1, KICK), (20, 3, CONTACT), (40, 2, KICK)]), 1);
    assert_eq!(assists(90, &[(10, 1, KICK), (30, 2, KICK), (50, 3, CONTACT), (70, 2, KICK)]), 1);
    assert_eq!(assists(100, &[(10, 1, KICK), (20, 3, CONTACT), (40, 3, KICK), (70, 2, KICK)]), 0);
}

#[test]
fn un_gol_sin_trayectoria_de_tiro_tambien_cuenta_como_tiro_a_puerta() {
    let s = stats(Scene { ball: vec![(0, 390.0, 0.0)], goals: vec![(50, Red)], ..touches(&[(40, 1, CONTACT)]) });
    assert_eq!((row(&s, "ana").goals, shooting(&s, "ana")), (1, [1, 1, 0]));
}

#[test]
fn el_gol_tras_el_toque_de_un_rival_es_en_propia_y_no_suma_al_que_marca() {
    let s = stats(Scene { ball: vec![(0, 380.0, 0.0)], goals: vec![(60, Red)], ..touches(&[(50, 3, KICK)]) });
    let caro = row(&s, "caro");
    assert_eq!((caro.own_goals, caro.goals, shooting(&s, "caro")[0]), (1, 0, 0));
    let goal = s.events.last().unwrap();
    assert_eq!((goal.kind, goal.team), (Kind::Goal { own: true, assist: None, touch: 50 }, Red));
}

#[test]
fn un_tiro_a_puerta_que_roza_un_rival_y_entra_es_del_que_tiro_sin_atajada() {
    let ball = vec![(0, 200.0, 0.0), (10, 200.0, 0.0), (40, 400.0, 0.0)];
    let s = stats(Scene { ball, goals: vec![(40, Red)], ..touches(&[(10, 1, KICK), (36, 3, CONTACT)]) });
    assert_eq!((row(&s, "ana").goals, shooting(&s, "ana")[0]), (1, 1));
    assert_eq!((shooting(&s, "caro")[2], row(&s, "caro").own_goals), (0, 0));
}

#[test]
fn un_gol_sin_toques_conocidos_no_se_atribuye_a_nadie() {
    let s = stats(Scene { goals: vec![(60, Red)], ..Scene::default() });
    assert_eq!((s.events.len(), s.teams[0].goals), (0, 1));
}

#[test]
fn un_saque_corta_la_jugada() {
    let ball = vec![(0, 0.0, 0.0), (30, 0.0, 190.0), (31, 50.0, 200.0)];
    let list = [(10, 1, KICK), (90, 2, KICK), (99, 2, KICK), (150, 3, CONTACT), (190, 3, KICK)];
    let s = stats(Scene { ball, dead: vec![31..100], ..touches(&list) });
    assert_eq!((row(&s, "ana").passes, row(&s, "ana").losses, row(&s, "beto").losses), (0, 0, 0));
}

#[test]
fn un_saque_que_recibe_un_companero_es_un_pase() {
    let s = Scene { dead: vec![0..100], ball: vec![(0, 0.0, 200.0)], ..touches(&[(99, 1, KICK), (130, 2, CONTACT)]) };
    assert_eq!(row(&stats(s), "ana").passes, 1);
}

#[test]
fn perder_el_balon_justo_al_sacar_no_es_una_perdida() {
    // El color se apaga en el mismo fotograma de la patada.
    let losses = |dead| {
        let s = Scene { dead: vec![0..dead], ..touches(&[(99, 1, KICK), (130, 3, CONTACT), (190, 3, KICK)]) };
        row(&stats(s), "ana").losses
    };
    assert_eq!((losses(99), losses(50)), (0, 1));
}

#[test]
fn un_salto_del_balon_corta_la_jugada_aunque_no_cambie_de_color() {
    let ball = vec![(0, 0.0, 0.0), (30, 0.0, 0.0), (31, 200.0, 100.0)];
    assert_eq!(row(&stats(Scene { ball, ..touches(&[(10, 1, KICK), (60, 2, CONTACT)]) }), "ana").passes, 0);
}

#[test]
fn ignora_el_color_si_el_mapa_lo_usa_para_otra_cosa() {
    let mut game = touches(&[(10, 1, KICK), (60, 2, CONTACT)]).build();
    for (i, frame) in game.frames.iter_mut().enumerate() {
        frame.color = i as u32 / 5 % 3;
    }
    assert_eq!(row(&Stats::of(&game).unwrap(), "ana").passes, 1);
}

#[test]
fn reparte_la_posesion_por_el_ultimo_toque_sin_saques_ni_pausas() {
    let list = [(0, 1, KICK), (100, 3, KICK), (250, 3, KICK)];
    let s = stats(Scene { length: 400, paused: vec![120..170], dead: vec![200..250], ..touches(&list) });
    // Rojo: 0-100. Azul: 100-120, 170-200 y 250-400.
    assert_eq!(s.teams.map(|team| (team.possession.unwrap() * 300.0).round()), [100.0, 200.0]);
}

#[test]
fn sin_toques_no_hay_posesion_que_mostrar() {
    assert_eq!(stats(Scene::default()).teams.map(|team| team.possession), [None, None]);
}

#[test]
fn separa_al_que_cambia_de_equipo_y_une_al_que_vuelve_a_entrar() {
    let s = stats(Scene {
        players: vec![
            (1, "ana".into(), vec![(0, Red), (100, Blue)]),
            (2, "beto".into(), vec![(0, Red), (50, Out)]),
            (5, "beto".into(), vec![(0, Out), (200, Red)]),
        ],
        ..touches(&[(10, 1, KICK), (150, 1, KICK), (250, 5, KICK)])
    });
    let rows: Vec<_> =
        s.players.iter().map(|p| (p.name.as_str(), p.team, p.touches, (p.minutes * 3600.0).round())).collect();
    assert_eq!(rows, [("ana", Red, 1, 100.0), ("beto", Red, 1, 150.0), ("ana", Blue, 1, 200.0)]);
    assert_eq!(s.players[1].ids, [2, 5]);
}

#[test]
fn no_junta_a_dos_jugadores_con_el_mismo_nick_a_la_vez() {
    let players = vec![player(1, "ana", Red), player(2, "ana", Red)];
    let s = stats(Scene { players, ..touches(&[(10, 1, KICK), (60, 2, CONTACT)]) });
    assert_eq!(s.players.iter().map(|p| p.passes).collect::<Vec<_>>(), [1, 0]);
}

#[test]
fn sin_porterias_no_inventa_tiros_ni_atajadas() {
    let s = stats(Scene { no_goals: true, ..touches(&[(10, 1, KICK), (60, 2, KICK)]) });
    assert_eq!((s.teams[0].shooting, s.teams[0].passes, row(&s, "ana").shooting), (None, 1, None));
}

#[test]
fn sin_un_unico_balon_no_hay_estadisticas() {
    for ball_count in [0, 2] {
        let mut game = Scene::default().build();
        game.ball_count = ball_count;
        assert!(Stats::of(&game).is_none());
    }
}

#[test]
fn los_totales_del_equipo_son_la_suma_de_sus_jugadores() {
    let list = [(10, 1, KICK), (60, 2, KICK), (120, 3, KICK), (180, 4, KICK), (240, 3, KICK)];
    let [red, blue] = stats(touches(&list)).teams;
    assert_eq!((red.passes, red.losses, blue.passes, blue.losses), (1, 1, 2, 0));
}

#[test]
fn el_mapa_de_calor_reparte_el_tiempo_en_juego_sin_pausas_y_sin_salirse() {
    let at = vec![(1, vec![(0, -399.0, -199.0), (30, 9999.0, 9999.0), (60, 0.0, 0.0)])];
    let paused = vec![60..100];
    let game = Scene { length: 100, players: vec![player(1, "ana", Red)], at, paused, ..Scene::default() }.build();
    let map = heatmap(&game, &Stats::of(&game).unwrap().players[0]);
    assert_eq!((map.columns, map.rows, map.cells.len()), (24, 12, 24 * 12));
    assert_eq!((map.cells[0], *map.cells.last().unwrap(), map.cells.iter().sum::<f64>()), (0.5, 0.5, 1.0));
}

#[test]
fn un_mapa_sin_tamano_o_imposible_no_pide_una_tabla_infinita() {
    let game = Scene::default().build();
    let player = &Stats::of(&game).unwrap().players[0];
    for (width, height) in [(0.0, 0.0), (0.0, 5.0), (1e-300, 1e300), (f64::NAN, 1.0), (-1.0, 5.0), (1.0, f64::INFINITY)]
    {
        let mut odd = game.clone();
        let mut stadium = (*odd.stadium).clone();
        (stadium.width, stadium.height) = (width, height);
        (stadium.background.width, stadium.background.height) = (width, height);
        odd.stadium = stadium.into();
        let map = heatmap(&odd, player);
        assert!(map.rows >= 1 && map.cells.len() <= 24 * 240, "{width} x {height}");
    }
}

#[test]
fn el_recorrido_va_en_largos_de_cancha_y_no_cuenta_saltos_ni_pausas() {
    // 200 unidades corriendo, un salto al otro lado y 100 más en pausa. La cancha mide 800.
    let place = |frame: u32| match frame {
        0..=100 => (frame, f64::from(frame) * 2.0, 0.0),
        _ => (frame, -300.0, f64::from(frame - 101) * 2.0),
    };
    let at = vec![(1, (0..160).map(place).collect())];
    let paused = vec![101..160];
    let game = Scene { length: 160, players: vec![player(1, "ana", Red)], at, paused, ..Scene::default() }.build();
    let ana = &Stats::of(&game).unwrap().players[0];
    assert!((run(&game, ana).unwrap() - 0.25).abs() < 1e-6, "{:?}", run(&game, ana));
    let mut odd = game.clone();
    let mut stadium = (*odd.stadium).clone();
    (stadium.width, stadium.background.width) = (0.0, f64::NAN);
    odd.stadium = stadium.into();
    assert_eq!(run(&odd, ana), None);
}
