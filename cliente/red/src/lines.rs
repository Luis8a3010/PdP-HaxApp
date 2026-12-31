//! Cuándo está fuera el balón en Real Soccer.
//!
//! La sala lo da por salido unas 12 unidades después de la raya, cuando ya ha llegado allí de verdad. Lo que
//! se dibuja va adelantado: con mucha extrapolación enseña salidas que luego alguien evita. Aquí el balón
//! se queda pegado a la raya hasta que la partida confirmada pasa ese límite. Solo cambia lo que se ve.

use nucleo::{
    room::{Room, phase},
    stadium::Vec2,
};

/// Medio ancho y medio alto de la cancha, y lo que hay que pasarse de la raya para que cuente. Medido en
/// partidas guardadas: Real Soccer ONE, y Revolution y sus copias.
const FIELDS: [(f64, f64, f64); 2] = [(1150.0, 670.0, 12.0), (1150.0, 600.0, 11.5)];

struct Lines {
    half: Vec2,
    beyond: f64,
    /// Hasta qué altura es portería.
    mouth: f64,
}

/// Dónde está el balón de verdad, si el mapa es de los que se conocen.
pub struct Sure(Option<(Lines, Vec2)>);

impl Sure {
    pub fn new(room: &Room) -> Self {
        Self(Self::find(room))
    }

    fn find(room: &Room) -> Option<(Lines, Vec2)> {
        let stadium = &room.stadium;
        let game = room.game.as_ref().filter(|game| game.phase == phase::PLAYING)?;
        if !stadium.name.as_ref()?.to_string().to_lowercase().contains("real soccer") {
            return None;
        }
        let back = &stadium.background;
        let &(x, y, beyond) = FIELDS.iter().find(|(x, y, _)| (back.width, back.height) == (*x, *y))?;
        let mouth = stadium.goals.iter().flat_map(|goal| [goal.p0.y.abs(), goal.p1.y.abs()]).fold(0.0, f64::max);
        Some((Lines { half: Vec2 { x, y }, beyond, mouth }, game.discs.first()?.pos))
    }

    /// Si el balón de `room` se ve fuera y todavía no lo está, lo deja tocando la raya.
    pub fn hold(&self, room: &mut Room) {
        let Some((lines, sure)) = &self.0 else { return };
        let Some(ball) = room.game.as_mut().and_then(|game| game.discs.first_mut()) else { return };
        let radius = ball.radius;
        let held = |shown: f64, sure: f64, half: f64| {
            if sure.abs() <= half + lines.beyond { shown.clamp(-half - radius, half + radius) } else { shown }
        };
        // Lo que va a la portería es un gol, no una salida.
        if ball.pos.y.abs() > lines.mouth {
            ball.pos.x = held(ball.pos.x, sure.x, lines.half.x);
        }
        ball.pos.y = held(ball.pos.y, sure.y, lines.half.y);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use nucleo::{
        event::{Action, Event},
        stadium::{Goal, Team, vec2},
    };

    use super::*;

    fn room(name: &str, ball: Vec2) -> Room {
        let mut room = Room::new("".into());
        room.apply(Event { by: 0, action: Action::StartGame }, &mut ());
        let stadium = Arc::make_mut(&mut room.stadium);
        stadium.name = Some(name.into());
        (stadium.background.width, stadium.background.height) = (1150.0, 670.0);
        stadium.goals = vec![Goal { p0: vec2(1160.0, -124.0), p1: vec2(1160.0, 124.0), team: Team::Blue }];
        let game = room.game.as_mut().unwrap();
        game.phase = phase::PLAYING;
        (game.discs[0].pos, game.discs[0].radius) = (ball, 8.0);
        room
    }

    /// Dónde se ve un balón que está en `sure` y se adelanta hasta `shown`.
    fn seen(name: &str, sure: Vec2, shown: Vec2) -> (f64, f64) {
        let mut ahead = room(name, shown);
        Sure::new(&room(name, sure)).hold(&mut ahead);
        let pos = ahead.game.unwrap().discs[0].pos;
        (pos.x, pos.y)
    }

    #[test]
    fn el_balon_solo_se_ve_fuera_cuando_cuenta() {
        let map = "Real Soccer ONE";
        // Adelantado se sale por la banda, y de verdad aún no.
        assert_eq!(seen(map, vec2(0.0, 640.0), vec2(10.0, 700.0)), (10.0, 678.0));
        assert_eq!(seen(map, vec2(0.0, -681.0), vec2(10.0, -681.0)), (10.0, -678.0));
        // Ya ha salido.
        assert_eq!(seen(map, vec2(0.0, 683.0), vec2(10.0, 700.0)), (10.0, 700.0));
        // Por el fondo igual, menos en la portería.
        assert_eq!(seen(map, vec2(1100.0, 300.0), vec2(1180.0, 300.0)), (1158.0, 300.0));
        assert_eq!(seen(map, vec2(1100.0, 50.0), vec2(1180.0, 50.0)), (1180.0, 50.0));
        // Dentro no se toca nada, ni en los mapas que no se conocen.
        assert_eq!(seen(map, vec2(0.0, 600.0), vec2(10.0, 660.0)), (10.0, 660.0));
        assert_eq!(seen("Futsal", vec2(0.0, 640.0), vec2(10.0, 700.0)), (10.0, 700.0));
    }
}
