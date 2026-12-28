//! Los últimos segundos de partida, para repetir un gol o guardarlo.

use std::collections::VecDeque;

use nucleo::{room::Room, stadium::Team};
use replays::recorder::Recorder;

use crate::{scorer::Author, sync::Recording};

/// Lo que se guarda antes del gol, como poco, y cada cuánto se empieza otra toma, en fotogramas.
const LEAD: u32 = 9 * 60;
const STEP: u32 = 4 * 60;
/// Cuándo se da la repetición, y cuándo el clip entero.
const SOON: u32 = 33;
const LATE: u32 = 2 * 60;

/// Una jugada de gol grabada.
pub struct Clip {
    pub recording: Recording,
    pub team: Team,
    pub author: Option<Author>,
    /// Es para repetirla ahora mismo: acaba nada más entrar la pelota.
    pub instant: bool,
}

struct Goal {
    frame: u32,
    team: Team,
    author: Option<Author>,
    shown: bool,
}

/// Graba sin parar en tomas escalonadas, y tira las que ya no hacen falta.
#[derive(Default)]
pub struct Reel {
    wanted: bool,
    /// Primero la más larga.
    takes: VecDeque<Recorder>,
    goals: Vec<Goal>,
    done: Vec<Clip>,
}

impl Reel {
    pub fn want(&mut self, wanted: bool) {
        self.wanted = wanted;
        if !wanted {
            *self = Self::default();
        }
    }

    /// La sala ha cambiado de golpe: lo grabado ya no lleva hasta ella.
    pub fn cut(&mut self) {
        self.takes.clear();
        self.goals.clear();
    }

    pub fn event(&mut self, frame: u32, by: i32, bytes: &[u8]) {
        self.takes.iter_mut().for_each(|take| take.event(frame, by, bytes));
    }

    /// `frame` es el fotograma al que se llega con el gol.
    pub fn goal(&mut self, frame: u32, team: Team, author: Option<Author>) {
        if self.wanted {
            self.takes.iter_mut().for_each(|take| take.goal(frame, team));
            self.goals.push(Goal { frame, team, author, shown: false });
        }
    }

    /// Se llama en cada fotograma, antes de aplicar lo que llegue en él.
    pub fn tick(&mut self, room: &Room, frame: u32) {
        if !self.wanted {
            return;
        }
        let over = room.game.is_none();
        if let Some(take) = self.takes.front() {
            let clip = |goal: &Goal, instant| Clip {
                recording: Recording::new(take.clone(), frame),
                team: goal.team,
                author: goal.author.clone(),
                instant,
            };
            for goal in &mut self.goals {
                if !goal.shown && (over || frame >= goal.frame + SOON) {
                    goal.shown = true;
                    self.done.push(clip(goal, true));
                }
            }
            for goal in self.goals.extract_if(.., |goal| over || frame >= goal.frame + LATE) {
                self.done.push(clip(&goal, false));
            }
        }
        if over || self.takes.back().is_some_and(Recorder::full) {
            return self.cut();
        }
        if self.takes.back().is_none_or(|take| take.frames(frame) >= STEP) {
            self.takes.push_back(Recorder::new(room, frame));
        }
        while self.takes.get(1).is_some_and(|take| take.frames(frame) >= LEAD) {
            self.takes.pop_front();
        }
    }

    pub fn take(&mut self) -> Vec<Clip> {
        std::mem::take(&mut self.done)
    }
}

#[cfg(test)]
mod tests {
    use nucleo::{
        event::{Action, DiscChange, Event},
        room::Observer,
    };
    use replays::Replay;

    use super::*;

    struct Seen(Option<Team>);
    impl Observer for Seen {
        fn goal(&mut self, scorer: Team) {
            self.0 = Some(scorer);
        }
    }

    /// Una partida donde se marca en el fotograma que se diga. Devuelve los clips.
    fn play(reel: &mut Reel, frames: u32, shoot: u32, stop: Option<u32>) -> Vec<Clip> {
        let mut room = Room::new("".into());
        let apply = |room: &mut Room, reel: &mut Reel, frame, action: Action| {
            let event = Event { by: 0, action };
            let mut bytes = nucleo::bytes::Writer::default();
            event.action.write(&mut bytes);
            reel.event(frame, 0, &bytes.into_bytes());
            room.apply(event, &mut ());
        };
        for action in [
            Action::Join { id: 1, name: Some("Luih".into()), flag: None, avatar: None },
            Action::SetTeam { player: 1, team: Team::Red },
            Action::StartGame,
        ] {
            apply(&mut room, reel, 1000, action);
        }
        let mut clips = Vec::new();
        for frame in 1000..1000 + frames {
            if frame == 1000 + shoot {
                let mut values = [None; 10];
                (values[2], values[3]) = (Some(12.0), Some(0.0));
                let shot = DiscChange { id: 0, of_player: false, values, flags: [None; 3] };
                apply(&mut room, reel, frame, Action::SetDisc(Box::new(shot)));
            }
            if stop == Some(frame - 1000) {
                apply(&mut room, reel, frame, Action::StopGame);
            }
            let mut seen = Seen(None);
            room.step(&mut seen);
            if let Some(team) = seen.0 {
                let author = Author { id: 1, name: "Luih".into(), assist: None };
                reel.goal(frame + 1, team, Some(author));
            }
            reel.tick(&room, frame + 1);
            clips.extend(reel.take());
        }
        clips
    }

    #[test]
    fn cada_gol_da_una_repeticion_y_un_clip_que_se_abren() {
        let mut reel = Reel::default();
        reel.want(true);
        let clips = play(&mut reel, 1500, 900, None);
        assert_eq!(clips.iter().map(|clip| clip.instant).collect::<Vec<_>>(), [true, false]);
        for clip in clips {
            assert_eq!((clip.team, clip.author.unwrap().name.as_str()), (Team::Red, "Luih"));
            let after = if clip.instant { SOON } else { LATE };
            let mut replay = Replay::open(&clip.recording.into_file()).unwrap();
            let (goal, team) = replay.goals()[0];
            assert_eq!((replay.total_frames() - goal, team), (after, Team::Blue));
            assert!((LEAD - LATE..=LEAD + STEP).contains(&goal), "{goal}");
            // Al repetirlo, la pelota entra en el mismo fotograma.
            let mut seen = Seen(None);
            while seen.0.is_none() && replay.step(&mut seen) {}
            assert_eq!((seen.0, replay.frame()), (Some(Team::Red), goal));
        }
    }

    #[test]
    fn si_la_partida_se_para_tras_el_gol_se_guarda_lo_que_haya() {
        let mut reel = Reel::default();
        reel.want(true);
        let clips = play(&mut reel, 200, 60, Some(125));
        assert_eq!(clips.len(), 2);
        assert!(reel.takes.is_empty() && reel.goals.is_empty());
    }

    #[test]
    fn sin_pedirlo_no_se_graba_nada() {
        let mut reel = Reel::default();
        assert!(play(&mut reel, 1500, 900, None).is_empty() && reel.takes.is_empty());
        reel.want(true);
        play(&mut reel, 3000, 9999, None);
        assert!(reel.takes.len() <= 4, "{}", reel.takes.len());
    }
}
