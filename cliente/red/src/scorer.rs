//! Quién ha marcado, según los últimos toques a la pelota.

use nucleo::{room::Room, stadium::Team};

/// Lo que puede tardar en entrar un tiro que un rival ha rozado: medio segundo.
const DEFLECTED: u32 = 30;
/// Un pase más viejo que esto ya no es una asistencia.
const ASSIST: u32 = 600;

#[derive(Debug, Clone, PartialEq)]
pub struct Author {
    pub id: i32,
    pub name: String,
    pub assist: Option<String>,
}

#[derive(Debug, Clone, Copy)]
struct Touch {
    player: i32,
    frame: u32,
    kick: bool,
}

/// Los últimos que tocaron la pelota, el más reciente primero. Los toques seguidos de uno cuentan como uno.
#[derive(Debug, Default)]
pub struct Touches([Option<Touch>; 3]);

impl Touches {
    pub fn touch(&mut self, player: i32, frame: u32, kick: bool) {
        match &mut self.0[0] {
            Some(last) if last.player == player => {
                last.frame = frame;
                last.kick |= kick;
            }
            _ => {
                self.0.rotate_right(1);
                self.0[0] = Some(Touch { player, frame, kick });
            }
        }
    }

    /// Lo de antes del saque ya no cuenta para el gol siguiente.
    pub fn kicked_off(&mut self) {
        self.0[1..].fill(None);
    }

    /// Nadie, si no está claro.
    pub fn author(&self, room: &Room, team: Team, frame: u32) -> Option<Author> {
        let from = |touch: &Touch| room.player(touch.player).filter(|player| player.team == team);
        let [last, before, _] = &self.0;
        let last = last.as_ref()?;
        let at = if from(last).is_some() {
            0
        } else {
            // Un tiro que el rival solo roza sigue siendo de quien tiró.
            let shot = before.as_ref().filter(|shot| shot.kick && !last.kick);
            shot.filter(|_| frame.saturating_sub(last.frame) <= DEFLECTED)?;
            1
        };
        let touch = self.0[at].as_ref()?;
        let name = |touch: &Touch| from(touch)?.name.as_ref().map(ToString::to_string);
        let pass = self.0.get(at + 1).and_then(Option::as_ref);
        let pass = pass.filter(|pass| frame.saturating_sub(pass.frame) <= ASSIST);
        Some(Author { id: touch.player, name: name(touch)?, assist: pass.and_then(name) })
    }
}

#[cfg(test)]
mod tests {
    use nucleo::event::{Action, Event};

    use super::*;

    fn room() -> Room {
        let mut room = Room::new("".into());
        for (id, name, team) in [(1, "Ana", Team::Red), (2, "Beto", Team::Red), (3, "Caro", Team::Blue)] {
            for action in [
                Action::Join { id, name: Some(name.into()), flag: None, avatar: None },
                Action::SetTeam { player: id, team },
            ] {
                room.apply(Event { by: 0, action }, &mut ());
            }
        }
        room
    }

    /// Quién marca y quién asiste si el rojo mete gol en el fotograma 100.
    fn goal(touches: &[(i32, u32, bool)]) -> Option<(String, Option<String>)> {
        let mut all = Touches::default();
        for &(player, frame, kick) in touches {
            all.touch(player, frame, kick);
        }
        all.author(&room(), Team::Red, 1000).map(|author| (author.name, author.assist))
    }

    fn by(name: &str, assist: Option<&str>) -> Option<(String, Option<String>)> {
        Some((name.into(), assist.map(Into::into)))
    }

    #[test]
    fn marca_el_ultimo_y_asiste_el_companero_de_antes() {
        assert_eq!(goal(&[]), None);
        assert_eq!(goal(&[(2, 900, true), (1, 950, false), (1, 980, true)]), by("Ana", Some("Beto")));
        assert_eq!(goal(&[(3, 900, true), (1, 980, true)]), by("Ana", None));
        assert_eq!(goal(&[(2, 100, true), (1, 980, true)]), by("Ana", None));
    }

    #[test]
    fn un_roce_del_rival_no_quita_el_gol_y_uno_en_contra_no_se_achaca_a_nadie() {
        assert_eq!(goal(&[(2, 900, true), (1, 980, true), (3, 990, false)]), by("Ana", Some("Beto")));
        assert_eq!(goal(&[(1, 800, true), (3, 900, false)]), None);
        assert_eq!(goal(&[(1, 980, false), (3, 990, false)]), None);
        assert_eq!(goal(&[(1, 980, true), (3, 990, true)]), None);
        assert_eq!(goal(&[(9, 990, true)]), None);
    }

    #[test]
    fn el_saque_borra_lo_anterior() {
        let mut touches = Touches::default();
        touches.touch(2, 900, true);
        touches.touch(1, 950, true);
        touches.kicked_off();
        let author = touches.author(&room(), Team::Red, 960).unwrap();
        assert_eq!((author.id, author.assist), (1, None));
    }
}
