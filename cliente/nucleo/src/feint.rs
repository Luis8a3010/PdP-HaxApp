//! Las fakes: enseñar que se patea con la pelota cerca y soltar sin llegar a darle.

use crate::room::{Observer, Room, input, phase};

/// Hueco entre el jugador y la pelota. Más lejos, pulsar patear no engaña a nadie.
const REACH: f64 = 24.0;

/// Quién tiene patear pulsado sin haber dado a nada, y si la pelota le ha pasado cerca.
#[derive(Debug, Clone, Default)]
pub struct Feints(Vec<(i32, bool)>);

impl Feints {
    /// Se llama después de cada fotograma.
    pub fn look(&mut self, room: &Room, observer: &mut dyn Observer) {
        let Some(game) = room.game.as_ref().filter(|game| game.phase == phase::PLAYING) else {
            return self.0.clear();
        };
        self.0.retain(|&(id, near)| {
            let Some(player) = room.player(id).filter(|player| player.disc.is_some()) else { return false };
            // Quien da a algo deja de patear con la tecla todavía pulsada.
            if near && !player.kicking && player.input & input::KICK == 0 {
                observer.faked(id);
            }
            player.kicking
        });
        let Some(ball) = game.discs.first() else { return };
        for player in room.players.iter().filter(|player| player.kicking) {
            let Some(own) = player.disc.and_then(|disc| game.discs.get(disc)) else { continue };
            let away = ball.pos - own.pos;
            let near = away.dot(away).sqrt() - ball.radius - own.radius < REACH;
            match self.0.iter_mut().find(|(id, _)| *id == player.id) {
                Some((_, seen)) => *seen |= near,
                None => self.0.push((player.id, near)),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        event::{Action, Event},
        stadium::{Team, vec2},
    };

    #[derive(Default)]
    struct Seen(Vec<&'static str>);
    impl Observer for Seen {
        fn ball_kicked(&mut self, _: i32) {
            self.0.push("patada");
        }
        fn faked(&mut self, _: i32) {
            self.0.push("fake");
        }
    }

    #[test]
    fn se_avisa_de_una_fake_y_no_de_una_patada() {
        let mut room = Room::new("".into());
        for action in [
            Action::Join { id: 1, name: None, flag: None, avatar: None },
            Action::SetTeam { player: 1, team: Team::Red },
            Action::StartGame,
        ] {
            room.apply(Event { by: 0, action }, &mut ());
        }
        let own = room.player(1).unwrap().disc.unwrap();
        let game = room.game.as_mut().unwrap();
        game.phase = phase::PLAYING;
        let place = |room: &mut Room, gap: f64| {
            let discs = &mut room.game.as_mut().unwrap().discs;
            discs[0].pos = discs[own].pos + vec2(discs[0].radius + discs[own].radius + gap, 0.0);
            discs[0].speed = vec2(0.0, 0.0);
        };
        let mut feints = Feints::default();
        let mut play = |gap: f64, keys: &[i32]| {
            place(&mut room, gap);
            let mut seen = Seen::default();
            for key in keys {
                room.apply(Event { by: 1, action: Action::Input(*key) }, &mut ());
                for _ in 0..4 {
                    room.step(&mut seen);
                    feints.look(&room, &mut seen);
                }
            }
            seen.0
        };
        assert_eq!(play(15.0, &[input::KICK, 0]), ["fake"]);
        assert_eq!(play(80.0, &[input::KICK, 0]), Vec::<&str>::new());
        assert_eq!(play(1.0, &[input::KICK, 0]), ["patada"]);
        assert_eq!(play(15.0, &[input::RIGHT, 0]), Vec::<&str>::new());
    }
}
