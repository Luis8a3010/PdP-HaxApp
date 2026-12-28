//! El ánimo del público: un murmullo que sube con el peligro y estalla con el gol.

use nucleo::{
    room::{Room, phase},
    stadium::Team,
};

/// Lo que se oye sin que pase nada.
const MURMUR: f32 = 0.06;
/// Lo que se mantiene arriba antes de empezar a calmarse, en segundos, y lo que baja en cada uno.
const HOLD: f64 = 0.5;
const CALM: f32 = 0.4;

#[derive(Default)]
pub struct Crowd {
    level: f32,
    hold: f64,
}

impl Crowd {
    /// Cuánto ruge ahora, de 0 a 1. Sube de golpe y se calma despacio.
    pub fn follow(&mut self, room: &Room, seconds: f64) -> f32 {
        let wanted = mood(room);
        if wanted >= self.level {
            (self.level, self.hold) = (wanted, HOLD);
        } else {
            self.hold -= seconds;
            if self.hold <= 0.0 {
                self.level = (self.level - seconds as f32 * CALM).max(wanted);
            }
        }
        self.level
    }
}

fn mood(room: &Room) -> f32 {
    let Some(game) = room.game.as_ref().filter(|game| !game.is_paused()) else { return 0.0 };
    match game.phase {
        phase::AFTER_GOAL => 1.0,
        phase::ENDED => 0.6,
        phase::PLAYING if breakaway(room) => 0.5,
        phase::PLAYING => MURMUR + 0.35 * closeness(room).powi(2),
        _ => MURMUR,
    }
}

/// Lo cerca que está la pelota de una portería: 1 encima de ella.
fn closeness(room: &Room) -> f32 {
    let Some(ball) = room.game.as_ref().and_then(|g| g.discs.first()) else { return 0.0 };
    let away = |goal: &nucleo::stadium::Goal| {
        let away = (goal.p0 + goal.p1) * 0.5 - ball.pos;
        away.dot(away).sqrt()
    };
    let nearest = room.stadium.goals.iter().map(away).fold(f64::INFINITY, f64::min);
    let close = 1.0 - nearest / (room.stadium.width.max(1.0) * 0.6);
    if close.is_finite() { close.clamp(0.0, 1.0) as f32 } else { 0.0 }
}

/// Alguien lleva la pelota más allá del último rival.
fn breakaway(room: &Room) -> bool {
    const NEAR: f64 = 80.0;
    let Some(game) = &room.game else { return false };
    let Some(ball) = game.discs.first() else { return false };
    let of = |team| {
        let players = room.players.iter().filter(move |player| player.team == team);
        players.filter_map(|player| game.discs.get(player.disc?)).map(|disc| disc.pos)
    };
    [(Team::Red, Team::Blue, 1.0), (Team::Blue, Team::Red, -1.0)].into_iter().any(|(attack, defense, side)| {
        let last = of(defense).map(|pos| pos.x * side).fold(f64::NEG_INFINITY, f64::max);
        let free = |pos: nucleo::stadium::Vec2| {
            let away = pos - ball.pos;
            pos.x * side > last && away.dot(away).sqrt() < NEAR
        };
        // Sin rivales no hay emoción.
        last.is_finite() && ball.pos.x * side > last.max(20.0) && of(attack).any(free)
    })
}

#[cfg(test)]
mod tests {
    use nucleo::{
        event::{Action, Event},
        stadium::vec2,
    };

    use super::*;

    /// Uno contra uno, con la pelota y los dos jugadores a esa altura del campo.
    fn play(ball: f64, red: f64, blue: f64) -> Room {
        let mut room = Room::new("".into());
        let mut apply = |action| room.apply(Event { by: 0, action }, &mut ());
        for (id, team) in [(1, Team::Red), (2, Team::Blue)] {
            apply(Action::Join { id, name: None, flag: None, avatar: None });
            apply(Action::SetTeam { player: id, team });
        }
        apply(Action::StartGame);
        let discs: Vec<_> = room.players.iter().filter_map(|p| p.disc).collect();
        let game = room.game.as_mut().unwrap();
        game.phase = phase::PLAYING;
        for (disc, x) in [(0, ball), (discs[0], red), (discs[1], blue)] {
            game.discs[disc].pos = vec2(x, 0.0);
        }
        room
    }

    #[test]
    fn sube_con_el_peligro_y_estalla_con_el_gol() {
        let (calm, near) = (mood(&play(0.0, -50.0, 50.0)), mood(&play(300.0, 250.0, 340.0)));
        let alone = mood(&play(200.0, 190.0, 100.0));
        let mut goal = play(0.0, -50.0, 50.0);
        goal.game.as_mut().unwrap().phase = phase::AFTER_GOAL;
        assert!(MURMUR <= calm && calm < near && near < alone && alone < mood(&goal), "{calm} {near} {alone}");
        // En la otra dirección es igual, y volver hacia la propia portería no emociona.
        assert_eq!(mood(&play(-200.0, -100.0, -190.0)), alone);
        assert!(!breakaway(&play(-200.0, -190.0, -100.0)));
        assert_eq!(mood(&Room::new("".into())), 0.0);
    }

    #[test]
    fn se_calma_despacio() {
        let (mut crowd, mut goal) = (Crowd::default(), play(0.0, -50.0, 50.0));
        goal.game.as_mut().unwrap().phase = phase::AFTER_GOAL;
        assert_eq!(crowd.follow(&goal, 0.01), 1.0);
        let calm = play(0.0, -50.0, 50.0);
        assert_eq!(crowd.follow(&calm, 0.3), 1.0);
        let after = crowd.follow(&calm, 1.0);
        assert!((0.4..0.9).contains(&after), "{after}");
        assert!((0..50).map(|_| crowd.follow(&calm, 0.1)).last().unwrap() < 0.15);
    }

    #[test]
    fn un_mapa_imposible_no_da_ruido() {
        let mut room = play(f64::NAN, 0.0, 0.0);
        assert!(mood(&room).is_finite());
        std::sync::Arc::make_mut(&mut room.stadium).goals.clear();
        assert!(mood(&room).is_finite());
    }
}
