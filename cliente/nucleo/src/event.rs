//! Los mensajes que cambian la sala. Un replay es el estado inicial más estos mensajes.

use std::sync::Arc;

use crate::{
    bytes::{Malformed, Reader, Result, Text, Writer},
    room::{KickRate, Observer, Player, Room, TeamColors},
    stadium::{Stadium, Team},
};

#[derive(Debug, Clone)]
pub struct Event {
    /// Quien lo envía. El 0 es la propia sala.
    pub by: i32,
    pub action: Action,
}

#[derive(Debug, Clone)]
pub enum Action {
    Announcement {
        text: Text,
        color: i32,
        style: u8,
        sound: u8,
    },
    /// 0 si está escribiendo, 1 si ya no.
    ChatIndicator(u8),
    /// Suma de control de la sala según el anfitrión.
    ConsistencyCheck(i32),
    Input(i32),
    Chat(Text),
    Join {
        id: i32,
        name: Option<Text>,
        flag: Option<Text>,
        avatar: Option<Text>,
    },
    Kick {
        player: i32,
        reason: Option<Text>,
        ban: bool,
    },
    StartGame,
    StopGame,
    Pause(bool),
    ScoreLimit(i32),
    TimeLimit(i32),
    SetStadium(Arc<Stadium>),
    SetTeam {
        player: i32,
        team: Team,
    },
    LockTeams(bool),
    SetAdmin {
        player: i32,
        admin: bool,
    },
    AutoTeams,
    Desynced(bool),
    Pings(Vec<i32>),
    SetAvatar(Option<Text>),
    SetColors {
        team: Team,
        colors: TeamColors,
    },
    Reorder {
        players: Vec<i32>,
        to_top: bool,
    },
    SetKickRate {
        min: i32,
        rate: i32,
        burst: i32,
    },
    SetRoomAvatar {
        player: i32,
        avatar: Option<Text>,
    },
    SetDisc(Box<DiscChange>),
    /// Mensajes propios de algunas salas, sin efecto en la partida.
    Other,
}

/// Longitud máxima de un mensaje de chat.
pub const MAX_CHAT: usize = 140;

/// Cambio directo a un disco. Lo que es `None` se queda como estaba.
#[derive(Debug, Clone)]
pub struct DiscChange {
    pub id: i32,
    /// `id` es de un jugador; si no, es la posición del disco en la lista.
    pub of_player: bool,
    /// Posición, velocidad, gravedad, radio, rebote, inverso de la masa y freno.
    pub values: [Option<f32>; 10],
    /// Color, máscara y grupo.
    pub flags: [Option<i32>; 3],
}

/// Lo más largo que admite el protocolo en un anuncio y en el motivo de una expulsión.
pub const MAX_ANNOUNCEMENT: usize = 1000;
pub const MAX_REASON: usize = 100;
/// El mapa más grande posible ocupa unos 80 KB.
const MAX_STADIUM_BYTES: usize = 256 << 10;
/// El estado de la sala guarda el número de jugadores en un byte.
const MAX_PLAYERS: usize = 255;

fn limited(text: Text, max: usize) -> Result<Text> {
    if text.len() > max { Err(Malformed) } else { Ok(text) }
}

fn avatar(r: &mut Reader) -> Result<Option<Text>> {
    let mut text = r.optional_text()?;
    if let Some(text) = &mut text {
        text.truncate(2);
    }
    Ok(text)
}

/// Lee los valores presentes, según los bits de `mask`.
fn present<T, const N: usize>(mask: u16, mut read: impl FnMut() -> Result<T>) -> Result<[Option<T>; N]> {
    let mut values = [const { None }; N];
    for (i, value) in values.iter_mut().enumerate() {
        if mask >> i & 1 != 0 {
            *value = Some(read()?);
        }
    }
    Ok(values)
}

fn cut(text: &Text, max: usize) -> Text {
    let mut text = text.clone();
    text.truncate(max);
    text
}

fn write_present<T: Copy, const N: usize>(values: &[Option<T>; N], mut write: impl FnMut(T)) {
    values.iter().flatten().for_each(|&value| write(value));
}

/// Los bits de los valores presentes, desde `shift`.
fn mask<T, const N: usize>(values: &[Option<T>; N], shift: usize) -> u16 {
    values.iter().enumerate().fold(0, |mask, (i, value)| mask | u16::from(value.is_some()) << (i + shift))
}

impl Action {
    /// Escribe el mensaje. Los textos que no caben se recortan.
    pub fn write(&self, w: &mut Writer) {
        match self {
            Self::Announcement { text, color, style, sound } => {
                w.u8(0);
                w.text(&cut(text, MAX_ANNOUNCEMENT));
                w.i32(*color);
                w.u8(*style);
                w.u8(*sound);
            }
            Self::ChatIndicator(value) => {
                w.u8(1);
                w.u8(*value);
            }
            Self::ConsistencyCheck(sum) => {
                w.u8(2);
                w.varint(4);
                w.i32(*sum);
            }
            Self::Input(input) => {
                w.u8(3);
                w.i32(*input);
            }
            Self::Chat(text) => {
                w.u8(4);
                w.text(&cut(text, MAX_CHAT));
            }
            Self::Join { id, name, flag, avatar } => {
                w.u8(5);
                w.i32(*id);
                for text in [name, flag, avatar] {
                    w.optional_text(text.as_ref());
                }
            }
            Self::Kick { player, reason, ban } => {
                w.u8(6);
                w.i32(*player);
                w.optional_text(reason.as_ref().map(|reason| cut(reason, MAX_REASON)).as_ref());
                w.bool(*ban);
            }
            Self::StartGame => w.u8(7),
            Self::StopGame => w.u8(8),
            Self::Pause(paused) => {
                w.u8(9);
                w.bool(*paused);
            }
            Self::ScoreLimit(limit) | Self::TimeLimit(limit) => {
                w.u8(10);
                w.i32(matches!(self, Self::TimeLimit(_)).into());
                w.i32(*limit);
            }
            Self::SetStadium(stadium) => {
                let mut content = Writer::default();
                stadium.write(&mut content);
                let content = miniz_oxide::deflate::compress_to_vec(&content.into_bytes(), 9);
                w.u8(11);
                // `hbs::parse` rechaza los que no caben.
                w.u16(content.len() as u16);
                w.bytes(&content);
            }
            Self::SetTeam { player, team } => {
                w.u8(12);
                w.i32(*player);
                w.u8(team.id());
            }
            Self::LockTeams(locked) => {
                w.u8(13);
                w.bool(*locked);
            }
            Self::SetAdmin { player, admin } => {
                w.u8(14);
                w.i32(*player);
                w.bool(*admin);
            }
            Self::AutoTeams => w.u8(15),
            Self::Desynced(desynced) => {
                w.u8(16);
                w.bool(*desynced);
            }
            Self::Pings(pings) => {
                w.u8(17);
                w.varint(pings.len() as i32);
                pings.iter().for_each(|&ping| w.varint(ping));
            }
            Self::SetAvatar(avatar) => {
                w.u8(18);
                w.optional_text(avatar.as_ref().map(|avatar| cut(avatar, 2)).as_ref());
            }
            Self::SetColors { team, colors } => {
                w.u8(19);
                w.u8(team.id());
                colors.write(w);
            }
            Self::Reorder { players, to_top } => {
                w.u8(20);
                w.bool(*to_top);
                w.u8(players.len() as u8);
                players.iter().for_each(|&id| w.i32(id));
            }
            Self::SetKickRate { min, rate, burst } => {
                w.u8(21);
                for value in [min, rate, burst] {
                    w.i32(*value);
                }
            }
            Self::SetRoomAvatar { player, avatar } => {
                w.u8(22);
                w.optional_text(avatar.as_ref().map(|avatar| cut(avatar, 2)).as_ref());
                w.i32(*player);
            }
            Self::SetDisc(change) => {
                w.u8(23);
                w.i32(change.id);
                w.bool(change.of_player);
                w.u16(mask(&change.values, 0) | mask(&change.flags, 10));
                write_present(&change.values, |value| w.f32(value));
                write_present(&change.flags, |value| w.i32(value));
            }
            // Solo los conocen algunas salas, y al leerlos no se guarda su contenido.
            Self::Other => debug_assert!(false, "no se puede escribir un mensaje desconocido"),
        }
    }

    pub fn read(r: &mut Reader) -> Result<Self> {
        Ok(match r.u8()? {
            0 => Self::Announcement {
                text: limited(r.text()?, MAX_ANNOUNCEMENT)?,
                color: r.i32()?,
                style: r.u8()?,
                sound: r.u8()?,
            },
            1 => Self::ChatIndicator(r.u8()?),
            2 => {
                let len = r.len()?;
                Self::ConsistencyCheck(Reader::new(r.bytes(len)?).i32()?)
            }
            3 => Self::Input(r.i32()?),
            4 => Self::Chat(limited(r.text()?, MAX_CHAT)?),
            5 => Self::Join {
                id: r.i32()?,
                name: r.optional_text()?,
                flag: r.optional_text()?,
                avatar: r.optional_text()?,
            },
            6 => Self::Kick {
                player: r.i32()?,
                reason: r.optional_text()?.map(|reason| limited(reason, MAX_REASON)).transpose()?,
                ban: r.bool()?,
            },
            7 => Self::StartGame,
            8 => Self::StopGame,
            9 => Self::Pause(r.bool()?),
            10 => match (r.i32()?, r.i32()?) {
                (0, value) => Self::ScoreLimit(value),
                (1, value) => Self::TimeLimit(value),
                _ => Self::Other,
            },
            11 => {
                let len = r.u16()?.into();
                let bytes = miniz_oxide::inflate::decompress_to_vec_with_limit(r.bytes(len)?, MAX_STADIUM_BYTES)
                    .map_err(|_| Malformed)?;
                Self::SetStadium(Stadium::read(&mut Reader::new(&bytes))?)
            }
            12 => Self::SetTeam { player: r.i32()?, team: Team::read(r)? },
            13 => Self::LockTeams(r.bool()?),
            14 => Self::SetAdmin { player: r.i32()?, admin: r.bool()? },
            15 => Self::AutoTeams,
            16 => Self::Desynced(r.bool()?),
            17 => Self::Pings((0..r.len()?).map(|_| r.varint()).collect::<Result<_>>()?),
            18 => Self::SetAvatar(avatar(r)?),
            19 => Self::SetColors { team: Team::read(r)?, colors: TeamColors::read(r)? },
            20 => {
                let to_top = r.bool()?;
                Self::Reorder { to_top, players: (0..r.u8()?).map(|_| r.i32()).collect::<Result<_>>()? }
            }
            21 => Self::SetKickRate { min: r.i32()?, rate: r.i32()?, burst: r.i32()? },
            22 => {
                let avatar = avatar(r)?;
                Self::SetRoomAvatar { player: r.i32()?, avatar }
            }
            23 => {
                let (id, of_player, mask) = (r.i32()?, r.bool()?, r.u16()?);
                let values = present(mask, || r.f32())?;
                Self::SetDisc(Box::new(DiscChange { id, of_player, values, flags: present(mask >> 10, || r.i32())? }))
            }
            24 => {
                r.u32()?;
                r.text()?;
                Self::Other
            }
            25 => {
                let len = r.u32()?;
                r.bytes(usize::try_from(len).map_err(|_| Malformed)?)?;
                Self::Other
            }
            26 => {
                r.i32()?;
                r.text()?;
                Self::Other
            }
            _ => return Err(Malformed),
        })
    }
}

impl Event {
    pub fn read(r: &mut Reader) -> Result<Self> {
        Ok(Self { by: r.u16()?.into(), action: Action::read(r)? })
    }
}

impl Room {
    /// Aplica un mensaje. Si quien lo envía no tiene permiso, no pasa nada.
    pub fn apply(&mut self, event: Event, observer: &mut dyn Observer) {
        let Event { by, action } = event;
        let (is_room, admin) = (by == 0, self.is_admin(by));
        match action {
            Action::Input(input) => {
                if let Some(player) = self.player_mut(by) {
                    player.set_input(input);
                }
            }
            Action::Join { id, name, flag, avatar } if is_room && self.players.len() < MAX_PLAYERS => {
                self.players.push(Player { id, name, flag, avatar, ..Player::default() });
            }
            Action::Kick { player, .. } if admin => self.remove_player(player),
            Action::StartGame if admin => {
                if self.start_game() {
                    observer.game_started();
                }
            }
            Action::StopGame if admin => {
                if self.stop_game() {
                    observer.game_stopped();
                }
            }
            Action::Pause(paused) if admin => {
                if let Some(game) = &mut self.game {
                    game.set_paused(paused);
                }
            }
            Action::ScoreLimit(limit) if admin && self.game.is_none() => self.score_limit = limit.clamp(0, 99),
            Action::TimeLimit(limit) if admin && self.game.is_none() => self.time_limit = limit.clamp(0, 99),
            Action::SetStadium(stadium) if admin && self.game.is_none() => self.stadium = stadium,
            Action::SetTeam { player, team } if admin || player == by && !self.teams_locked && self.game.is_none() => {
                self.set_team(player, team);
            }
            Action::LockTeams(locked) if admin => self.teams_locked = locked,
            Action::SetAdmin { player, admin: value } if admin && player != 0 => {
                if let Some(player) = self.player_mut(player) {
                    player.admin = value;
                }
            }
            Action::AutoTeams if admin => self.auto_teams(),
            Action::Desynced(desynced) => {
                if let Some(player) = self.player_mut(by) {
                    player.desynced = desynced;
                }
            }
            Action::Pings(pings) if is_room => {
                for (player, ping) in self.players.iter_mut().zip(pings) {
                    player.ping = ping;
                }
            }
            Action::ChatIndicator(value @ (0 | 1)) => {
                if let Some(player) = self.player_mut(by) {
                    player.typing = value == 0;
                }
            }
            Action::SetAvatar(avatar) => {
                if let Some(player) = self.player_mut(by) {
                    player.avatar = avatar;
                }
            }
            Action::SetColors { team, colors } if admin => match team {
                Team::Red => self.colors[0] = colors,
                Team::Blue => self.colors[1] = colors,
                Team::Spectators => {}
            },
            Action::Reorder { players, to_top } if is_room => self.reorder(&players, to_top),
            Action::SetKickRate { min, rate, burst } if admin => {
                let rate = rate.clamp(0, 255);
                self.kick_rate = KickRate { min: min.clamp(0, 255), rate, max: rate * burst.clamp(0, 100) };
            }
            Action::SetRoomAvatar { player, avatar } if is_room => {
                if let Some(player) = self.player_mut(player) {
                    player.room_avatar = avatar;
                }
            }
            Action::SetDisc(change) if is_room => self.change_disc(&change),
            // Sin permiso, o sin efecto en la partida.
            _ => {}
        }
    }

    /// Reparte espectadores: dos si los equipos están igualados, uno al más pequeño si no.
    fn auto_teams(&mut self) {
        let count = |team| self.players.iter().filter(|p| p.team == team).count();
        let (red, blue) = (count(Team::Red), count(Team::Blue));
        let mut waiting = self.players.iter().filter(|p| p.team == Team::Spectators).map(|p| p.id);
        let (first, second) = (waiting.next(), waiting.next());
        let Some(first) = first else { return };
        if red != blue {
            self.set_team(first, if blue > red { Team::Red } else { Team::Blue });
        } else if let Some(second) = second {
            self.set_team(first, Team::Red);
            self.set_team(second, Team::Blue);
        }
    }

    fn reorder(&mut self, ids: &[i32], to_top: bool) {
        let mut moved = Vec::new();
        for &id in ids {
            if let Some(at) = self.players.iter().position(|p| p.id == id) {
                moved.push(self.players.remove(at));
            }
        }
        let at = if to_top { 0 } else { self.players.len() };
        self.players.splice(at..at, moved);
    }

    fn change_disc(&mut self, change: &DiscChange) {
        let index = if change.of_player {
            self.player(change.id).and_then(|p| p.disc)
        } else {
            usize::try_from(change.id).ok()
        };
        let Some(disc) = self.game.as_mut().zip(index).and_then(|(game, i)| game.discs.get_mut(i)) else {
            return;
        };
        let numbers = [
            &mut disc.pos.x,
            &mut disc.pos.y,
            &mut disc.speed.x,
            &mut disc.speed.y,
            &mut disc.gravity.x,
            &mut disc.gravity.y,
            &mut disc.radius,
            &mut disc.b_coef,
            &mut disc.inv_mass,
            &mut disc.damping,
        ];
        for (number, value) in numbers.into_iter().zip(change.values) {
            if let Some(value) = value {
                *number = value.into();
            }
        }
        let [color, mask, group] = change.flags;
        disc.color = color.map_or(disc.color, |color| color as u32);
        disc.mask = mask.unwrap_or(disc.mask);
        disc.group = group.unwrap_or(disc.group);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn written(action: &Action) -> Vec<u8> {
        let mut w = Writer::default();
        action.write(&mut w);
        w.into_bytes()
    }

    #[test]
    fn todo_mensaje_se_lee_como_se_escribio() {
        let text = |text: &str| Some(Text::from(text));
        let stadium = Stadium { builtin: None, ..(*Stadium::builtins()[4]).clone() };
        let mut values = [None; 10];
        (values[0], values[9]) = (Some(1.5), Some(-0.25));
        let actions = [
            Action::Announcement { text: "hola ñ 🙂".into(), color: -1, style: 2, sound: 1 },
            Action::ChatIndicator(1),
            Action::ConsistencyCheck(-77),
            Action::Input(17),
            Action::Chat("hola".into()),
            Action::Join { id: 3, name: text("Ana"), flag: None, avatar: text("10") },
            Action::Kick { player: 3, reason: text("afk"), ban: true },
            Action::Kick { player: 3, reason: None, ban: false },
            Action::StartGame,
            Action::StopGame,
            Action::Pause(true),
            Action::ScoreLimit(5),
            Action::TimeLimit(7),
            Action::SetStadium(Arc::new(stadium)),
            Action::SetTeam { player: 3, team: Team::Blue },
            Action::LockTeams(true),
            Action::SetAdmin { player: 3, admin: true },
            Action::AutoTeams,
            Action::Desynced(true),
            Action::Pings(vec![0, 40, 300]),
            Action::SetAvatar(None),
            Action::SetColors { team: Team::Red, colors: TeamColors { angle: 9, text: 1, stripes: vec![2, 3] } },
            Action::Reorder { players: vec![3, 1], to_top: true },
            Action::SetKickRate { min: 2, rate: 15, burst: 3 },
            Action::SetRoomAvatar { player: 3, avatar: text("x") },
            Action::SetDisc(Box::new(DiscChange { id: 2, of_player: true, values, flags: [None, Some(4), None] })),
        ];
        for action in actions {
            let bytes = written(&action);
            let mut r = Reader::new(&bytes);
            let read = Action::read(&mut r).unwrap_or_else(|_| panic!("{action:?}"));
            assert!(r.is_empty(), "{action:?}");
            assert_eq!(format!("{read:?}"), format!("{action:?}"));
            assert_eq!(written(&read), bytes);
        }
    }

    #[test]
    fn recorta_lo_que_no_cabe() {
        let long = Text::from("ñ".repeat(2000).as_str());
        for action in [
            Action::Chat(long.clone()),
            Action::SetAvatar(Some(long.clone())),
            Action::Kick { player: 1, reason: Some(long.clone()), ban: false },
            Action::Announcement { text: long, color: 0, style: 0, sound: 0 },
        ] {
            assert!(Action::read(&mut Reader::new(&written(&action))).is_ok());
        }
    }
}
