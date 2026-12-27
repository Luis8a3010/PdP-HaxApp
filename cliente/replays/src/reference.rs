//! Compara la simulación con las huellas que `arbitro/huellas.mjs` saca de node-haxball.

use nucleo::{
    room::{Observer, Room},
    stadium::Team,
};

use crate::Replay;

/// Huella de todo lo que influye en la partida. Debe ser idéntica a la de `huellas.mjs`.
struct Hash(u32);

impl Hash {
    fn int(&mut self, value: i32) {
        self.0 = (self.0 ^ value as u32).wrapping_mul(16_777_619);
        self.0 ^= self.0 >> 15;
    }
    fn double(&mut self, value: f64) {
        let bits = if value.is_nan() { 0x7ff8 << 48 } else { value.to_bits() };
        self.int(bits as i32);
        self.int((bits >> 32) as i32);
    }
}

fn fingerprint(room: &Room) -> i32 {
    let mut h = Hash(2_166_136_261);
    let rate = room.kick_rate;
    for value in [room.score_limit, room.time_limit, rate.min, rate.rate, rate.max, room.teams_locked.into()] {
        h.int(value);
    }
    h.int(room.game.is_some().into());
    if let Some(game) = &room.game {
        h.int(game.discs.len() as i32);
        for d in &game.discs {
            for v in [d.pos, d.speed, d.gravity] {
                h.double(v.x);
                h.double(v.y);
            }
            for value in [d.radius, d.b_coef, d.inv_mass, d.damping] {
                h.double(value);
            }
            h.int(d.color as i32);
            h.int(d.mask);
            h.int(d.group);
        }
        for value in [game.countdown, game.phase, game.red, game.blue, game.pause, game.kickoff_team.id().into()] {
            h.int(value);
        }
        h.double(game.time);
    }
    h.int(room.players.len() as i32);
    for p in &room.players {
        for value in [
            p.id,
            p.team.id().into(),
            p.spawn,
            p.input,
            p.kicking.into(),
            p.kick_allowance,
            p.kick_cooldown,
            p.admin.into(),
            p.disc.map_or(-1, |disc| disc as i32),
        ] {
            h.int(value);
        }
    }
    h.0 as i32
}

struct Expected<'a> {
    frames: &'a [[u8; 4]],
    checksums: &'a [[u8; 4]],
    goals: &'a [[u8; 4]],
}

impl<'a> Expected<'a> {
    fn parse(bytes: &'a [u8]) -> Option<Self> {
        let (words, []) = bytes.as_chunks::<4>() else { return None };
        let take = |words: &'a [[u8; 4]], width: usize| {
            let (count, rest) = words.split_first()?;
            rest.split_at_checked(u32::from_le_bytes(*count) as usize * width)
        };
        let (frames, rest) = take(words, 1)?;
        let (checksums, rest) = take(rest, 2)?;
        let (goals, rest) = take(rest, 2)?;
        rest.is_empty().then_some(Self { frames, checksums, goals })
    }
}

#[derive(Default)]
struct Goals(Vec<Team>);
impl Observer for Goals {
    fn goal(&mut self, scorer: Team) {
        self.0.push(scorer);
    }
}

/// Lo que se comprobó, si todo coincide.
#[derive(Debug, Default, Clone, Copy)]
pub struct Checked {
    pub frames: usize,
    pub checksums: usize,
    pub goals: usize,
}

/// Simula el replay entero. El error explica la primera diferencia.
pub fn compare(mut replay: Replay, expected: &[u8]) -> Result<Checked, String> {
    let expected = Expected::parse(expected).ok_or("la huella está dañada")?;
    if replay.total_frames() as usize != expected.frames.len() {
        return Err(format!("dura {} fotogramas y no {}", replay.total_frames(), expected.frames.len()));
    }
    let int = |word: &[u8; 4]| i32::from_le_bytes(*word);
    let mut checksums = expected.checksums.as_chunks::<2>().0.iter().map(|pair| pair.each_ref().map(int)).peekable();
    let mut goals = Vec::new();
    for hash in expected.frames {
        let mut scored = Goals::default();
        replay.step(&mut scored);
        let frame = replay.frame() as i32;
        if fingerprint(replay.room()) != int(hash) {
            return Err(format!("la partida se separa en el fotograma {frame}"));
        }
        if let Some([_, checksum]) = checksums.next_if(|&[at, _]| at == frame)
            && replay.room().checksum() != checksum
        {
            return Err(format!("la suma de control no coincide en el fotograma {frame}"));
        }
        goals.extend(scored.0.into_iter().map(|team| [frame, team.id().into()]));
    }
    if checksums.next().is_some() {
        return Err("quedan sumas de control sin comprobar".into());
    }
    let wanted: Vec<_> = expected.goals.as_chunks::<2>().0.iter().map(|pair| pair.each_ref().map(int)).collect();
    if goals != wanted {
        return Err(format!("los goles son {goals:?} y no {wanted:?}"));
    }
    // Estos los apuntó el juego que grabó la partida, no node-haxball. HaxBall usa el
    // fotograma anterior a la simulación y node-haxball el posterior.
    let agree = |goal: &[i32; 2], &(frame, conceded): &(u32, Team)| {
        (0..=1).contains(&(goal[0] - frame as i32)) && goal[1] + i32::from(conceded.id()) == 3
    };
    let recorded = replay.goals();
    if goals.len() != recorded.len() || !goals.iter().zip(recorded).all(|(goal, noted)| agree(goal, noted)) {
        return Err(format!("los goles son {goals:?} y el archivo apunta {recorded:?}"));
    }
    Ok(Checked { frames: expected.frames.len(), checksums: expected.checksums.len() / 2, goals: goals.len() })
}
