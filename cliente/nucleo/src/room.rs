//! La sala: jugadores, reglas y partida en curso.

use std::{f64::consts::SQRT_2, sync::Arc};

use crate::{
    bytes::{Malformed, Reader, Result, Text, Writer},
    physics::{self, Touch},
    stadium::{Disc, Stadium, Team, Vec2, group, vec2},
};

/// Teclas pulsadas, un bit cada una.
pub mod input {
    pub const UP: i32 = 1;
    pub const DOWN: i32 = 2;
    pub const LEFT: i32 = 4;
    pub const RIGHT: i32 = 8;
    pub const KICK: i32 = 16;
}

/// Lo que ocurre durante la partida. Cada aviso llega en el fotograma en que pasa.
pub trait Observer {
    fn game_started(&mut self) {}
    fn game_stopped(&mut self) {}
    /// La pelota se mueve por primera vez tras el saque.
    fn kicked_off(&mut self) {}
    fn goal(&mut self, _scorer: Team) {}
    fn game_won(&mut self, _winner: Team) {}
    fn ball_kicked(&mut self, _player: i32) {}
    /// Enseñó que pateaba y no llegó a darle. Lo avisa `feint`, no la partida.
    fn faked(&mut self, _player: i32) {}
    fn collision(&mut self, _a: Touch, _b: Touch) {}
}
impl Observer for () {}

#[derive(Debug, Clone, Default)]
pub struct Player {
    pub id: i32,
    pub name: Option<Text>,
    pub team: Team,
    pub admin: bool,
    pub flag: Option<Text>,
    pub avatar: Option<Text>,
    /// Avatar puesto por la sala: tapa al del jugador.
    pub room_avatar: Option<Text>,
    /// El jugador se ha desincronizado.
    pub desynced: bool,
    pub input: i32,
    /// Pulsó patear y todavía no ha dado a nada.
    pub kicking: bool,
    /// Fotogramas hasta poder patear de nuevo, y patadas seguidas que le quedan.
    pub kick_cooldown: i32,
    pub kick_allowance: i32,
    /// Orden de salida dentro de su equipo.
    pub spawn: i32,
    /// Posición de su disco en la partida.
    pub disc: Option<usize>,
    /// El último dato que mandó la sala. No forma parte del estado guardado.
    pub ping: i32,
    /// Está escribiendo en el chat. Tampoco se guarda.
    pub typing: bool,
    /// Número del protocolo sin uso conocido. Se conserva para que la suma de control cuadre.
    pub(crate) reserved: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KickRate {
    pub min: i32,
    pub rate: i32,
    pub max: i32,
}

#[derive(Debug, Clone, Default)]
pub struct TeamColors {
    pub angle: u8,
    pub text: i32,
    pub stripes: Vec<i32>,
}

impl TeamColors {
    pub(crate) fn read(r: &mut Reader) -> Result<Self> {
        let (angle, text, count) = (r.u8()?, r.i32()?, r.u8()?);
        if count > 3 {
            return Err(Malformed);
        }
        Ok(Self { angle, text, stripes: (0..count).map(|_| r.i32()).collect::<Result<_>>()? })
    }
    pub(crate) fn write(&self, w: &mut Writer) {
        w.u8(self.angle);
        w.i32(self.text);
        w.u8(self.stripes.len() as u8);
        self.stripes.iter().for_each(|&color| w.i32(color));
    }
}

/// Fases de la partida, con los números del protocolo.
pub mod phase {
    pub const KICKOFF: i32 = 0;
    pub const PLAYING: i32 = 1;
    pub const AFTER_GOAL: i32 = 2;
    pub const ENDED: i32 = 3;
}

#[derive(Debug, Clone)]
pub struct Game {
    pub discs: Vec<Disc>,
    pub phase: i32,
    /// Fotogramas que quedan de la celebración o de la pantalla final.
    pub countdown: i32,
    pub red: i32,
    pub blue: i32,
    /// Segundos jugados.
    pub time: f64,
    /// 120 en pausa. Al reanudar baja hasta 0 antes de seguir.
    pub pause: i32,
    /// Quien recibió el último gol, y por tanto saca.
    pub kickoff_team: Team,
}

const PAUSED: i32 = 120;
const DIAGONAL: f64 = 1.0 / SQRT_2;

#[derive(Debug, Clone)]
pub struct Room {
    pub name: Option<Text>,
    pub teams_locked: bool,
    pub score_limit: i32,
    /// En minutos.
    pub time_limit: i32,
    pub kick_rate: KickRate,
    pub stadium: Arc<Stadium>,
    pub game: Option<Game>,
    pub players: Vec<Player>,
    pub colors: [TeamColors; 2],
}

/// Colores con los que empieza una sala.
fn team_colors(color: i32) -> TeamColors {
    TeamColors { angle: 0, text: 0xffffff, stripes: vec![color] }
}

impl Room {
    /// Una sala vacía, con los ajustes con los que HaxBall crea las suyas.
    pub fn new(name: Text) -> Self {
        Self {
            name: Some(name),
            teams_locked: false,
            score_limit: 3,
            time_limit: 3,
            kick_rate: KickRate { min: 2, rate: 0, max: 1 },
            stadium: Arc::clone(&Stadium::builtins()[0]),
            game: None,
            players: Vec::new(),
            colors: [team_colors(0xe56e56), team_colors(0x5689e5)],
        }
    }

    pub fn read(r: &mut Reader) -> Result<Self> {
        let name = r.optional_text()?;
        let teams_locked = r.bool()?;
        let (score_limit, time_limit) = (r.i32()?, r.i32()?);
        let kick_rate = KickRate { max: r.i16()?.into(), rate: r.u8()?.into(), min: r.u8()?.into() };
        let stadium = Stadium::read(r)?;
        let mut game = if r.bool()? { Some(Game::read(r)?) } else { None };
        let players = (0..r.u8()?).map(|_| Player::read(r, game.as_mut())).collect::<Result<_>>()?;
        let colors = [TeamColors::read(r)?, TeamColors::read(r)?];
        Ok(Self { name, teams_locked, score_limit, time_limit, kick_rate, stadium, game, players, colors })
    }

    pub fn write(&self, w: &mut Writer) {
        w.optional_text(self.name.as_ref());
        w.bool(self.teams_locked);
        w.i32(self.score_limit);
        w.i32(self.time_limit);
        w.i16(self.kick_rate.max as i16);
        w.u8(self.kick_rate.rate as u8);
        w.u8(self.kick_rate.min as u8);
        self.stadium.write(w);
        w.bool(self.game.is_some());
        if let Some(game) = &self.game {
            game.write(w);
        }
        w.u8(self.players.len() as u8);
        self.players.iter().for_each(|p| p.write(w));
        self.colors.iter().for_each(|c| c.write(w));
    }

    /// Suma con la que los jugadores comprueban que ven la misma partida.
    pub fn checksum(&self) -> i32 {
        let mut w = Writer::default();
        self.write(&mut w);
        let bytes = w.into_bytes();
        bytes.as_chunks().0.iter().fold(0, |sum, &word| sum ^ i32::from_be_bytes(word))
    }

    pub fn player(&self, id: i32) -> Option<&Player> {
        self.players.iter().find(|p| p.id == id)
    }

    pub(crate) fn player_mut(&mut self, id: i32) -> Option<&mut Player> {
        self.players.iter_mut().find(|p| p.id == id)
    }

    /// El 0 es la propia sala, que siempre puede.
    pub(crate) fn is_admin(&self, id: i32) -> bool {
        id == 0 || self.player(id).is_some_and(|p| p.admin)
    }

    pub(crate) fn start_game(&mut self) -> bool {
        if self.game.is_some() {
            return false;
        }
        self.leave_field();
        self.game = Some(Game {
            discs: self.stadium.discs.clone(),
            phase: phase::KICKOFF,
            countdown: 0,
            red: 0,
            blue: 0,
            time: 0.0,
            pause: 0,
            kickoff_team: Team::Red,
        });
        self.reset_positions();
        true
    }

    pub(crate) fn stop_game(&mut self) -> bool {
        let stopped = self.game.take().is_some();
        if stopped {
            self.leave_field();
        }
        stopped
    }

    fn leave_field(&mut self) {
        for p in &mut self.players {
            p.disc = None;
            p.spawn = 0;
        }
    }

    pub(crate) fn set_team(&mut self, id: i32, team: Team) {
        let Some(at) = self.players.iter().position(|p| p.id == id && p.team != team) else {
            return;
        };
        let mut player = self.players.remove(at);
        player.team = team;
        self.players.push(player);
        let last = self.players.len() - 1;
        if self.game.is_some() {
            self.remove_disc(last);
            self.spawn_player(last);
            let taken = |spawn| self.players[..last].iter().any(|p| p.team == team && p.spawn == spawn);
            let free = (1..).find(|&spawn| !taken(spawn)).expect("hay menos jugadores que números");
            self.players[last].spawn = free;
        }
    }

    pub(crate) fn remove_player(&mut self, id: i32) {
        // La sala no se puede expulsar a sí misma.
        if let Some(at) = self.players.iter().position(|p| p.id == id && id != 0) {
            self.remove_disc(at);
            self.players.remove(at);
        }
    }

    fn remove_disc(&mut self, player: usize) {
        let (Some(game), Some(removed)) = (&mut self.game, self.players[player].disc) else {
            return;
        };
        game.discs.remove(removed);
        for p in &mut self.players {
            p.disc = match p.disc {
                Some(disc) if disc == removed => None,
                Some(disc) if disc > removed => Some(disc - 1),
                disc => disc,
            };
        }
    }

    /// Coloca al jugador en la línea de fondo, o lo saca si es espectador.
    fn spawn_player(&mut self, at: usize) {
        if self.players[at].team == Team::Spectators {
            return self.remove_disc(at);
        }
        let (stadium, player) = (&self.stadium, &mut self.players[at]);
        let Some(game) = &mut self.game else { return };
        let physics = &stadium.player_physics;
        let team = player.team;
        player.input = 0;
        let spawns = if team == Team::Red { &stadium.red_spawns } else { &stadium.blue_spawns };
        let disc = Disc {
            pos: spawns.last().copied().unwrap_or(vec2(team.side() * stadium.width, 0.0)),
            speed: Vec2::default(),
            gravity: physics.gravity,
            radius: physics.radius,
            b_coef: physics.b_coef,
            inv_mass: physics.inv_mass,
            damping: physics.damping,
            color: 0,
            mask: PLAYER_MASK,
            group: team.group() | physics.group,
            player: Some(player.id),
        };
        match player.disc {
            Some(index) => game.discs[index] = disc,
            None => {
                player.disc = Some(game.discs.len());
                game.discs.push(disc);
            }
        }
    }

    /// Prepara un saque: pelota al centro y cada jugador a su sitio.
    fn reset_positions(&mut self) {
        let stadium = Arc::clone(&self.stadium);
        let Some(game) = &mut self.game else { return };
        game.phase = phase::KICKOFF;
        let moved = if stadium.full_kickoff_reset { stadium.discs.len() } else { 1 };
        for (disc, original) in game.discs.iter_mut().zip(&stadium.discs[..moved]) {
            *disc = Disc { player: disc.player, ..original.clone() };
        }
        let mut placed = [0; 3];
        for at in 0..self.players.len() {
            self.spawn_player(at);
            let (player, Some(game)) = (&mut self.players[at], &mut self.game) else {
                return;
            };
            let (team, Some(disc)) = (player.team, player.disc) else {
                continue;
            };
            let count = &mut placed[team as usize];
            let spawns = if team == Team::Red { &stadium.red_spawns } else { &stadium.blue_spawns };
            game.discs[disc].pos = match spawns.get(*count).or(spawns.last()) {
                Some(&spawn) => spawn,
                None => {
                    // 0, 1, -1, 2, -2… El primero queda en -0, como en el original.
                    let row = (*count).div_ceil(2) as f64;
                    let row = if *count % 2 == 0 { -row } else { row };
                    vec2(stadium.spawn_distance * team.side(), 55.0 * row)
                }
            };
            *count += 1;
            player.spawn = *count as i32;
        }
    }

    /// Avanza un fotograma.
    pub fn step(&mut self, observer: &mut dyn Observer) {
        self.step_fraction(1.0, observer);
    }

    /// Avanza menos de un fotograma. Solo para dibujar: el resultado no sirve para seguir jugando.
    pub fn step_fraction(&mut self, fraction: f64, observer: &mut dyn Observer) {
        let Some(game) = &mut self.game else { return };
        if game.pause > 0 {
            if game.pause < PAUSED {
                game.pause -= 1;
            }
            return;
        }
        for player in &mut self.players {
            if let Some(disc) = player.disc {
                kick(player, disc, &mut game.discs, &self.stadium, self.kick_rate, observer);
                accelerate(player, &mut game.discs[disc], &self.stadium);
            }
        }
        // Los goles se deciden con el tramo que recorre cada pelota en este paso.
        let mut balls = [(0, Vec2::default()); 256];
        let mut count = 0;
        for (i, disc) in game.discs.iter().enumerate() {
            if disc.group & group::SCORE != 0 && count < balls.len() {
                balls[count] = (i, disc.pos);
                count += 1;
            }
        }
        physics::step(&mut game.discs, &self.stadium, fraction, |a, b| observer.collision(a, b));
        self.apply_rules(&balls[..count], observer);
    }

    fn apply_rules(&mut self, balls: &[(usize, Vec2)], observer: &mut dyn Observer) {
        let Some(game) = &mut self.game else { return };
        let time_over = |game: &Game| {
            self.time_limit > 0 && game.time >= 60.0 * f64::from(self.time_limit) && game.red != game.blue
        };
        let mask_players = |game: &mut Game, mask| {
            for disc in self.players.iter().filter_map(|p| p.disc) {
                game.discs[disc].mask = mask;
            }
        };
        match game.phase {
            phase::KICKOFF => {
                mask_players(game, PLAYER_MASK | game.kickoff_team.kickoff_mask());
                if game.discs.first().is_some_and(|ball| 0.0 < ball.speed.dot(ball.speed)) {
                    game.phase = phase::PLAYING;
                    observer.kicked_off();
                }
            }
            phase::PLAYING => {
                game.time += 0.016666666666666666;
                mask_players(game, PLAYER_MASK);
                let goal = balls.iter().find_map(|&(ball, from)| {
                    self.stadium.goals.iter().find(|goal| goal.crossed(game.discs[ball].pos, from))
                });
                if let Some(goal) = goal {
                    game.phase = phase::AFTER_GOAL;
                    game.countdown = 150;
                    game.kickoff_team = goal.team;
                    let scorer = if goal.team == Team::Red { Team::Blue } else { Team::Red };
                    let score = if scorer == Team::Blue { &mut game.blue } else { &mut game.red };
                    *score = score.wrapping_add(1);
                    observer.goal(scorer);
                } else if time_over(game) {
                    game.finish(observer);
                }
            }
            phase::AFTER_GOAL => {
                game.countdown = game.countdown.saturating_sub(1);
                if game.countdown <= 0 {
                    let reached = self.score_limit > 0 && game.red.max(game.blue) >= self.score_limit;
                    if reached || time_over(game) {
                        game.finish(observer);
                    } else {
                        self.reset_positions();
                    }
                }
            }
            phase::ENDED => {
                game.countdown = game.countdown.saturating_sub(1);
                if game.countdown <= 0 && self.stop_game() {
                    observer.game_stopped();
                }
            }
            _ => {}
        }
    }
}

const PLAYER_MASK: i32 = 39;

fn kick(
    player: &mut Player,
    own: usize,
    discs: &mut [Disc],
    stadium: &Stadium,
    rate: KickRate,
    observer: &mut dyn Observer,
) {
    if player.input & input::KICK == 0 {
        player.kicking = false;
    }
    if player.kick_cooldown > 0 {
        player.kick_cooldown -= 1;
    }
    if player.kick_allowance < rate.max {
        player.kick_allowance += 1;
    }
    if !player.kicking || player.kick_cooldown > 0 || player.kick_allowance < 0 {
        return;
    }
    let physics = &stadium.player_physics;
    let mut kicked = false;
    for target in 0..discs.len() {
        if target == own || discs[target].group & group::KICK == 0 {
            continue;
        }
        let delta = discs[target].pos - discs[own].pos;
        let distance = delta.dot(delta).sqrt();
        if distance - discs[target].radius - discs[own].radius >= 4.0 {
            continue;
        }
        let direction = vec2(delta.x / distance, delta.y / distance);
        for (disc, strength) in [(target, physics.kick_strength), (own, -physics.kickback)] {
            let disc = &mut discs[disc];
            disc.speed = disc.speed + direction * strength * disc.inv_mass;
        }
        kicked = true;
    }
    if kicked {
        observer.ball_kicked(player.id);
        player.kicking = false;
        player.kick_cooldown = rate.min;
        player.kick_allowance -= rate.rate;
    }
}

fn accelerate(player: &Player, disc: &mut Disc, stadium: &Stadium) {
    let physics = &stadium.player_physics;
    let axis = |plus, minus| f64::from(i8::from(player.input & plus != 0) - i8::from(player.input & minus != 0));
    let mut push = vec2(axis(input::RIGHT, input::LEFT), axis(input::DOWN, input::UP));
    if push.x != 0.0 && push.y != 0.0 {
        push = push * DIAGONAL;
    }
    if push != Vec2::default() {
        disc.speed =
            disc.speed + push * if player.kicking { physics.kicking_acceleration } else { physics.acceleration };
    }
    disc.damping = if player.kicking { physics.kicking_damping } else { physics.damping };
}

impl Game {
    fn read(r: &mut Reader) -> Result<Self> {
        Ok(Self {
            discs: (0..r.u8()?).map(|_| Disc::read(r)).collect::<Result<_>>()?,
            countdown: r.i32()?,
            phase: r.i32()?,
            red: r.i32()?,
            blue: r.i32()?,
            time: r.f64()?,
            pause: r.i32()?,
            kickoff_team: Team::read(r)?,
        })
    }

    fn write(&self, w: &mut Writer) {
        w.u8(self.discs.len() as u8);
        self.discs.iter().for_each(|d| d.write(w));
        for value in [self.countdown, self.phase, self.red, self.blue] {
            w.i32(value);
        }
        w.f64(self.time);
        w.i32(self.pause);
        w.u8(self.kickoff_team.id());
    }

    /// Parada del todo, no en la cuenta atrás para seguir.
    pub fn is_paused(&self) -> bool {
        self.pause == PAUSED
    }

    pub(crate) fn set_paused(&mut self, paused: bool) {
        if paused {
            self.pause = PAUSED;
        } else if self.pause == PAUSED {
            self.pause -= 1;
        }
    }

    fn finish(&mut self, observer: &mut dyn Observer) {
        self.countdown = 300;
        self.phase = phase::ENDED;
        observer.game_won(if self.red > self.blue { Team::Red } else { Team::Blue });
    }
}

impl Player {
    pub(crate) fn set_input(&mut self, input: i32) {
        if self.input & input::KICK == 0 && input & input::KICK != 0 {
            self.kicking = true;
        }
        self.input = input;
    }

    fn read(r: &mut Reader, game: Option<&mut Game>) -> Result<Self> {
        let mut player = Self {
            admin: r.bool()?,
            spawn: r.i32()?,
            avatar: r.optional_text()?,
            room_avatar: r.optional_text()?,
            desynced: r.bool()?,
            flag: r.optional_text()?,
            reserved: r.i32()?,
            name: r.optional_text()?,
            input: r.i32()?,
            id: r.varint()?,
            kicking: r.bool()?,
            kick_allowance: r.i16()?.into(),
            kick_cooldown: r.u8()?.into(),
            team: Team::read(r)?,
            disc: None,
            ping: 0,
            typing: false,
        };
        if let (Ok(index), Some(game)) = (usize::try_from(r.i16()?), game)
            && let Some(disc) = game.discs.get_mut(index)
        {
            disc.player = Some(player.id);
            player.disc = Some(index);
        }
        Ok(player)
    }

    fn write(&self, w: &mut Writer) {
        w.bool(self.admin);
        w.i32(self.spawn);
        w.optional_text(self.avatar.as_ref());
        w.optional_text(self.room_avatar.as_ref());
        w.bool(self.desynced);
        w.optional_text(self.flag.as_ref());
        w.i32(self.reserved);
        w.optional_text(self.name.as_ref());
        w.i32(self.input);
        w.varint(self.id);
        w.bool(self.kicking);
        w.i16(self.kick_allowance as i16);
        w.u8(self.kick_cooldown as u8);
        w.u8(self.team.id());
        w.i16(self.disc.map_or(-1, |disc| disc as i16));
    }
}
