//! Goles, tiros, pases, pérdidas, atajadas y posesión, a partir de los toques al balón.

use std::collections::HashMap;

use nucleo::stadium::{Goal as GoalLine, Team};

use crate::{
    FPS, distance,
    extract::{Match, Pace, Touch, Track},
};

/// Un salto del balón mayor que este en un fotograma es una recolocación.
const JUMP_DISTANCE: f64 = 25.0;
/// El rival debe conservar el balón este tiempo, y no solo rozarlo, para que sea una pérdida.
const LOSS_FRAMES: u32 = FPS / 2;
/// Un tiro debe llegar a la línea de gol en este tiempo.
const SHOT_FRAMES: f64 = 2.0 * FPS as f64;
/// Parte del ancho de la portería por fuera de cada poste que aún cuenta como tiro.
const SHOT_MARGIN: f64 = 0.5;
/// Un gol este tiempo después del toque del rival anula la atajada.
const SAVE_FRAMES: u32 = FPS;
/// El choque de un jugador justo tras su propia patada es parte de ella.
const OWN_CONTACT_FRAMES: u32 = 6;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// `touch` es el fotograma del último toque.
    Goal {
        own: bool,
        assist: Option<usize>,
        touch: u32,
    },
    Shot {
        on_target: bool,
    },
    Save,
    Pass,
    /// `touch` es el último toque de quien la pierde.
    Loss {
        touch: u32,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Event {
    pub kind: Kind,
    pub frame: u32,
    /// En un gol, el equipo que marca, aunque sea en propia.
    pub team: Team,
    /// Posición en `players`.
    pub player: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Shooting {
    pub shots: u32,
    pub on_target: u32,
    pub saves: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PlayerStats {
    /// Un jugador que sale y vuelve a entrar cambia de id.
    pub ids: Vec<i32>,
    pub name: String,
    pub team: Team,
    pub minutes: f64,
    pub goals: u32,
    pub own_goals: u32,
    pub assists: u32,
    pub touches: u32,
    pub passes: u32,
    pub losses: u32,
    /// `None` si el mapa no tiene porterías reconocibles.
    pub shooting: Option<Shooting>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TeamStats {
    pub goals: u32,
    /// De 0 a 1, o `None` si nadie tocó el balón.
    pub possession: Option<f64>,
    pub touches: u32,
    pub passes: u32,
    pub losses: u32,
    pub shooting: Option<Shooting>,
}

#[derive(Debug, Clone)]
pub struct Stats {
    /// Por orden de fotograma.
    pub events: Vec<Event>,
    pub players: Vec<PlayerStats>,
    /// Rojo y azul.
    pub teams: [TeamStats; 2],
    /// Equipo que tiene el balón en cada fotograma; nadie en saques y pausas.
    pub owner: Vec<Team>,
}

impl Stats {
    /// `None` si el mapa no tiene un único balón: no se sabría de cuál hablar.
    pub fn of(game: &Match) -> Option<Self> {
        if game.ball_count != 1 {
            return None;
        }
        let has_goals = [Team::Red, Team::Blue].iter().all(|&team| goals_of(game, team).next().is_some());
        let mut rows = Rows::of(game, has_goals);
        let mut plays = Plays::new(game, &rows, has_goals);
        plays.run();
        let Plays { events, possession, owner, .. } = plays;
        let mut events: Vec<Event> = events.into_iter().flatten().collect();
        events.sort_by_key(|event| event.frame);

        for event in &events {
            let player = &mut rows.players[event.player];
            match event.kind {
                Kind::Pass => player.passes += 1,
                Kind::Loss { .. } => player.losses += 1,
                Kind::Goal { own: true, .. } => player.own_goals += 1,
                Kind::Goal { own: false, assist, .. } => {
                    player.goals += 1;
                    if let Some(assist) = assist {
                        rows.players[assist].assists += 1;
                    }
                }
                Kind::Shot { on_target } => {
                    if let Some(shooting) = &mut player.shooting {
                        shooting.shots += 1;
                        shooting.on_target += u32::from(on_target);
                    }
                }
                Kind::Save => {
                    if let Some(shooting) = &mut player.shooting {
                        shooting.saves += 1;
                    }
                }
            }
        }
        for touch in &game.touches {
            if let Some(row) = rows.of_touch(game, touch) {
                rows.players[row].touches += 1;
            }
        }
        let total = possession[0] + possession[1];
        let teams = [Team::Red, Team::Blue].map(|team| {
            let own = || rows.players.iter().filter(move |p| p.team == team);
            let shooting = |of: fn(&Shooting) -> u32| own().filter_map(|p| p.shooting.as_ref()).map(of).sum();
            TeamStats {
                goals: game.goals.iter().filter(|goal| goal.team == team).count() as u32,
                possession: (total > 0).then(|| f64::from(possession[side(team)]) / f64::from(total)),
                touches: own().map(|p| p.touches).sum(),
                passes: own().map(|p| p.passes).sum(),
                losses: own().map(|p| p.losses).sum(),
                shooting: has_goals.then(|| Shooting {
                    shots: shooting(|s| s.shots),
                    on_target: shooting(|s| s.on_target),
                    saves: shooting(|s| s.saves),
                }),
            }
        });
        Some(Self { events, players: rows.players, teams, owner })
    }
}

fn side(team: Team) -> usize {
    usize::from(team == Team::Blue)
}

pub(crate) fn rival(team: Team) -> Team {
    if team == Team::Red { Team::Blue } else { Team::Red }
}

pub(crate) fn goals_of(game: &Match, team: Team) -> impl Iterator<Item = &GoalLine> {
    game.stadium.goals.iter().filter(move |goal| goal.team == team)
}

/// Una fila por nick y equipo. Dos jugadores con el mismo nick a la vez van aparte.
struct Rows {
    players: Vec<PlayerStats>,
    index: HashMap<(i32, Team), usize>,
}

impl Rows {
    fn of(game: &Match, has_goals: bool) -> Self {
        struct Stint<'a> {
            track: &'a Track,
            team: Team,
            first: u32,
            last: u32,
            playing: u32,
        }
        let mut stints = Vec::new();
        for track in &game.tracks {
            for team in [Team::Red, Team::Blue] {
                let mut stint: Option<Stint> = None;
                for (frame, _) in (track.first..).zip(&track.spots).filter(|(_, spot)| spot.team == team) {
                    let stint = stint.get_or_insert(Stint { track, team, first: frame, last: frame, playing: 0 });
                    stint.last = frame;
                    stint.playing += u32::from(game.frame(frame).pace == Pace::Playing);
                }
                stints.extend(stint);
            }
        }
        stints.sort_by_key(|stint| stint.first);

        let mut players: Vec<PlayerStats> = Vec::new();
        // Nick tal como llegó y último fotograma de cada fila.
        let mut rows = Vec::new();
        let mut index = HashMap::new();
        for Stint { track, team, first, last, playing } in stints {
            let same = |&(row, &(name, until)): &(usize, &(_, u32))| {
                name == &track.name && players[row].team == team && until < first
            };
            let row = rows.iter().enumerate().find(same).map(|(row, _)| row).unwrap_or_else(|| {
                players.push(PlayerStats {
                    ids: Vec::new(),
                    name: track.name.to_string(),
                    team,
                    minutes: 0.0,
                    goals: 0,
                    own_goals: 0,
                    assists: 0,
                    touches: 0,
                    passes: 0,
                    losses: 0,
                    shooting: has_goals.then(Shooting::default),
                });
                rows.push((&track.name, last));
                players.len() - 1
            });
            rows[row].1 = last;
            players[row].ids.push(track.id);
            players[row].minutes += f64::from(playing) / f64::from(FPS * 60);
            index.insert((track.id, team), row);
        }
        Self { players, index }
    }

    fn of_touch(&self, game: &Match, touch: &Touch) -> Option<usize> {
        let track = game.tracks.iter().find(|track| track.id == touch.player)?;
        // El último toque puede caer en el fotograma que se quedó la partida siguiente.
        let spot = track.at(touch.frame.min(game.end))?;
        self.index.get(&(touch.player, spot.team)).copied()
    }
}

#[derive(Clone, Copy)]
struct LastTouch {
    row: usize,
    team: Team,
    kick: bool,
    frame: u32,
    /// Con este toque se sacó.
    restart: bool,
    /// Posición del tiro en `events`.
    shot: Option<usize>,
}

/// Tiro a puerta tocado por un rival, a la espera de saber si entra.
struct Deflected {
    shot: LastTouch,
    previous: Option<usize>,
    row: usize,
    team: Team,
    frame: u32,
}

/// Cambio de equipo a la espera de saber si el rival conserva el balón.
struct Turnover {
    from: LastTouch,
    previous: Option<usize>,
    loss: bool,
    frame: u32,
    held: u32,
    firm: bool,
}

/// Recorre la partida y convierte los toques en jugadas.
struct Plays<'a> {
    game: &'a Match,
    rows: &'a Rows,
    has_goals: bool,
    /// Color del balón en juego, si el mapa lo cambia para avisar de un saque.
    live_color: Option<u32>,
    /// Un tiro que acaba en un compañero se borra, y los demás conservan su sitio.
    events: Vec<Option<Event>>,
    possession: [u32; 2],
    owner: Vec<Team>,
    last: Option<LastTouch>,
    /// Último compañero distinto que tocó antes, sin que el rival llegara a conservar el balón.
    previous: Option<usize>,
    deflected: Option<Deflected>,
    turnover: Option<Turnover>,
}

impl<'a> Plays<'a> {
    fn new(game: &'a Match, rows: &'a Rows, has_goals: bool) -> Self {
        // Los mapas de Real Soccer colorean el balón mientras se espera un saque.
        let mut colors = HashMap::new();
        for frame in &game.frames {
            *colors.entry(frame.color).or_insert(0) += 1;
        }
        let live_color = colors.into_iter().find(|&(_, frames)| frames * 2 > game.frames.len()).map(|(color, _)| color);
        Self {
            game,
            rows,
            has_goals,
            live_color,
            events: Vec::new(),
            possession: [0; 2],
            owner: vec![Team::Spectators; game.frames.len()],
            last: None,
            previous: None,
            deflected: None,
            turnover: None,
        }
    }

    fn run(&mut self) {
        let game = self.game;
        let mut touches = game.touches.iter().peekable();
        let mut goals = game.goals.iter().peekable();
        let mut was_dead = false;
        for (at, state) in game.frames.iter().enumerate() {
            let frame = game.start + at as u32;
            let dead = self.is_dead(frame);
            if dead && !was_dead || self.jumped(frame) {
                self.break_play();
            }
            // El color se apaga con la propia patada de saque.
            while let Some(touch) = touches.next_if(|touch| touch.frame <= frame) {
                self.touch(touch, dead || was_dead);
            }
            was_dead = dead;

            if state.pace == Pace::Playing
                && !dead
                && let Some(holder) = self.last
            {
                self.possession[side(holder.team)] += 1;
                self.owner[at] = holder.team;
                // Un roce suelto solo desvía el balón: para conservarlo hay que patearlo o volver a tocarlo.
                if let Some(turnover) = &mut self.turnover {
                    turnover.held += 1;
                    if turnover.held > LOSS_FRAMES && turnover.firm {
                        self.settle_turnover();
                    }
                }
            }
            if self.deflected.as_ref().is_some_and(|d| frame - d.frame > SAVE_FRAMES) {
                self.settle_deflected();
            }
            while let Some(goal) = goals.next_if(|goal| goal.frame <= frame) {
                self.goal(frame, goal.team);
            }
        }
        self.settle_deflected();
    }

    /// El balón espera un saque.
    fn is_dead(&self, frame: u32) -> bool {
        self.live_color.is_some_and(|live| self.game.frame(frame).color != live)
    }

    /// El balón se recolocó en este fotograma.
    fn jumped(&self, frame: u32) -> bool {
        distance(self.game.ball(frame), self.game.ball(frame.saturating_sub(1))) > JUMP_DISTANCE
    }

    fn add(&mut self, kind: Kind, frame: u32, team: Team, player: usize) -> usize {
        self.events.push(Some(Event { kind, frame, team, player }));
        self.events.len() - 1
    }

    fn settle_deflected(&mut self) {
        if let Some(Deflected { row, team, frame, .. }) = self.deflected.take() {
            self.add(Kind::Save, frame, team, row);
        }
    }

    fn settle_turnover(&mut self) {
        if let Some(Turnover { from, frame, loss: true, .. }) = self.turnover.take() {
            self.add(Kind::Loss { touch: from.frame }, frame, from.team, from.row);
        }
    }

    fn break_play(&mut self) {
        self.settle_deflected();
        self.last = None;
        self.previous = None;
        self.turnover = None;
    }

    fn touch(&mut self, touch: &Touch, dead: bool) {
        let Some(row) = self.rows.of_touch(self.game, touch) else { return };
        let team = self.rows.players[row].team;
        let Touch { frame, kick, .. } = *touch;
        let last = self.last;
        let own_kick = |last: LastTouch| last.row == row && last.kick && frame - last.frame <= OWN_CONTACT_FRAMES;
        if !kick && last.is_some_and(own_kick) {
            return;
        }

        if dead {
            self.previous = None;
        } else if let Some(last) = last {
            if last.team != team {
                self.change_team(last, row, team, frame, kick);
            } else {
                if let Some(turnover) = &mut self.turnover {
                    turnover.firm = true;
                }
                if last.row != row {
                    if last.kick {
                        // Lo que recibe un compañero es un pase, aunque fuera hacia la portería.
                        if let Some(shot) = last.shot {
                            self.events[shot] = None;
                        }
                        self.add(Kind::Pass, last.frame, team, last.row);
                    }
                    self.previous = Some(last.row);
                }
            }
        }
        let restart = dead || last.is_some_and(|last| last.row == row && last.restart && !last.kick);
        // Mientras se espera el saque solo importa la patada que pone el balón en juego.
        let shot = if !kick || !self.has_goals || dead && self.is_dead(frame + 10) {
            None
        } else {
            aim(self.game, frame, team).map(|on_target| self.add(Kind::Shot { on_target }, frame, team, row))
        };
        self.last = Some(LastTouch { row, team, kick, frame, restart, shot });
    }

    fn change_team(&mut self, last: LastTouch, row: usize, team: Team, frame: u32, kick: bool) {
        if self.deflected.as_ref().is_some_and(|d| d.team != team) {
            self.settle_deflected();
        }
        let shot = last.shot.and_then(|shot| self.events[shot]);
        if shot.is_some_and(|shot| shot.kind == Kind::Shot { on_target: true }) {
            self.deflected = Some(Deflected { shot: last, previous: self.previous, row, team, frame });
        }
        if let Some(turnover) = self.turnover.take() {
            // El balón volvió antes de tiempo: era un rebote y la jugada sigue.
            self.previous = if turnover.from.row == row { turnover.previous } else { Some(turnover.from.row) };
        } else {
            let loss = last.shot.is_none() && !last.restart;
            self.turnover = Some(Turnover { from: last, previous: self.previous, loss, frame, held: 0, firm: kick });
            self.previous = None;
        }
    }

    fn goal(&mut self, frame: u32, team: Team) {
        let (mut author, mut assist) = (self.last, self.previous);
        if self.last.is_some_and(|last| last.team != team)
            && let Some(deflected) = self.deflected.take_if(|d| frame - d.frame <= SAVE_FRAMES)
        {
            // Un tiro a puerta que un rival solo rozó sigue siendo de quien tiró.
            (author, assist) = (Some(deflected.shot), deflected.previous);
        }
        // El equipo que marca le quitó el balón a su rival justo antes.
        if self.turnover.as_ref().is_some_and(|turnover| turnover.from.team != team) {
            self.settle_turnover();
        }
        if let (Some(author), Some(last)) = (author, self.last) {
            let own = author.team != team;
            if !own && self.has_goals {
                let kind = Kind::Shot { on_target: true };
                match author.shot {
                    Some(shot) => {
                        if let Some(shot) = &mut self.events[shot] {
                            shot.kind = kind;
                        }
                    }
                    None => _ = self.add(kind, author.frame, team, author.row),
                }
            }
            let assist = assist.filter(|_| !own);
            self.add(Kind::Goal { own, assist, touch: last.frame }, frame, team, author.row);
        }
        self.break_play();
    }
}

/// Adónde va una patada si nadie más toca el balón: `Some(true)` a puerta, `Some(false)` cerca.
fn aim(game: &Match, frame: u32, team: Team) -> Option<bool> {
    let (from, next) = (game.ball(frame + 1), game.ball(frame + 2));
    let to_goal = |team| {
        let center = |goal: &GoalLine| ((goal.p0.x + goal.p1.x) / 2.0, (goal.p0.y + goal.p1.y) / 2.0);
        goals_of(game, team).map(|goal| distance(center(goal), from)).fold(f64::INFINITY, f64::min)
    };
    if to_goal(rival(team)) >= to_goal(team) {
        return None;
    }
    let damping = game.ball_damping;
    let reach = if damping < 1.0 { (1.0 - damping.powf(SHOT_FRAMES)) / (1.0 - damping) } else { SHOT_FRAMES };
    let path = ((next.0 - from.0) * reach, (next.1 - from.1) * reach);
    let mut near = None;
    for along in goals_of(game, rival(team)).filter_map(|goal| crossing(goal, from, path)) {
        if (0.0..=1.0).contains(&along) {
            return Some(true);
        }
        if (-SHOT_MARGIN..=1.0 + SHOT_MARGIN).contains(&along) {
            near = Some(false);
        }
    }
    near
}

/// Punto de la línea de gol por el que pasa el recorrido: 0 y 1 son los postes.
fn crossing(goal: &GoalLine, from: (f64, f64), path: (f64, f64)) -> Option<f64> {
    let line = goal.p1 - goal.p0;
    let det = path.0 * line.y - path.1 * line.x;
    if det == 0.0 {
        return None;
    }
    let (dx, dy) = (goal.p0.x - from.0, goal.p0.y - from.1);
    let travelled = (dx * line.y - dy * line.x) / det;
    (0.0..=1.0).contains(&travelled).then(|| (dx * path.1 - dy * path.0) / det)
}

/// Lo que corrió un jugador con el balón en juego, en largos de cancha. `None` si el mapa no dice cuánto mide.
pub fn run(game: &Match, player: &PlayerStats) -> Option<f64> {
    let (ground, whole) = (game.stadium.background.width, game.stadium.width);
    let length = 2.0 * if ground > 0.0 { ground } else { whole };
    let mut total = 0.0;
    for track in game.tracks.iter().filter(|track| player.ids.contains(&track.id)) {
        for (frame, pair) in (track.first + 1..).zip(track.spots.windows(2)) {
            let same = pair.iter().all(|spot| spot.team == player.team);
            let step = distance(pair[0].pos(), pair[1].pos());
            // Un salto es una recolocación, no una carrera.
            if same && game.frame(frame).pace == Pace::Playing && step < JUMP_DISTANCE {
                total += step;
            }
        }
    }
    (length.is_finite() && length > 0.0).then(|| total / length)
}

/// Parte del tiempo en juego que un jugador pasó en cada zona, de izquierda a derecha y de arriba abajo.
#[derive(Debug, Clone, PartialEq)]
pub struct Heatmap {
    pub columns: usize,
    pub rows: usize,
    pub cells: Vec<f64>,
    /// Desde el centro hasta el borde.
    pub width: f64,
    pub height: f64,
}

const COLUMNS: usize = 24;
/// Un mapa absurdo no debe pedir una tabla infinita.
const MAX_ROWS: f64 = 240.0;

pub fn heatmap(game: &Match, player: &PlayerStats) -> Heatmap {
    let stadium = &game.stadium;
    // Hay mapas sin fondo definido: se usa el tamaño del estadio.
    let or = |background: f64, stadium| if background == 0.0 { stadium } else { background };
    let (width, height) = (or(stadium.background.width, stadium.width), or(stadium.background.height, stadium.height));
    let rows = (COLUMNS as f64 * height / width).round();
    // Un mapa sin tamaño da `NaN`, que `clamp` dejaría pasar.
    let rows = if rows.is_nan() { 1 } else { rows.clamp(1.0, MAX_ROWS) as usize };
    let mut cells = vec![0u32; COLUMNS * rows];
    let index = |value: f64, half: f64, size: usize| {
        (((value + half) / (2.0 * half) * size as f64).floor().max(0.0) as usize).min(size - 1)
    };
    let mut total = 0;
    for track in game.tracks.iter().filter(|track| player.ids.contains(&track.id)) {
        for (frame, spot) in (track.first..).zip(&track.spots) {
            let (x, y) = spot.pos();
            if spot.team != player.team || game.frame(frame).pace != Pace::Playing || x.is_nan() || y.is_nan() {
                continue;
            }
            cells[index(y, height, rows) * COLUMNS + index(x, width, COLUMNS)] += 1;
            total += 1;
        }
    }
    let cells = cells.into_iter().map(|count| f64::from(count) / f64::from(total.max(1))).collect();
    Heatmap { columns: COLUMNS, rows, cells, width, height }
}
