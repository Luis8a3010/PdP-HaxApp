//! Qué parte de la cancha se ve.

use nucleo::{
    room::Room,
    stadium::{Vec2, vec2},
};

/// Distancia al borde de la que el jugador no pasa cuando la cámara mira hacia la pelota.
const MARGIN: f64 = 50.0;

#[derive(Default)]
pub struct Camera {
    pos: Option<Vec2>,
}

impl Camera {
    /// Mueve la cámara. `view` es lo que cabe en pantalla, en unidades del mapa.
    pub fn follow(&mut self, room: &Room, me: i32, view: Vec2, seconds: f64) -> Vec2 {
        let target = target(room, me, view);
        let pos = self.pos.unwrap_or(target);
        let pos = pos + (target - pos) * (seconds * 60.0 * 0.04).min(1.0);
        let inside = |pos: f64, view: f64, field: f64| {
            let free = (field - view / 2.0).max(0.0);
            pos.clamp(-free, free)
        };
        let stadium = &room.stadium;
        let pos = vec2(inside(pos.x, view.x, stadium.width), inside(pos.y, view.y, stadium.height));
        // Un mapa con números imposibles no debe dejar la cámara perdida para siempre.
        let pos = if pos.x.is_finite() && pos.y.is_finite() { pos } else { Vec2::default() };
        self.pos = Some(pos);
        pos
    }
}

fn target(room: &Room, me: i32, view: Vec2) -> Vec2 {
    let Some(game) = &room.game else { return Vec2::default() };
    let Some(ball) = game.discs.first().map(|d| d.pos) else { return Vec2::default() };
    let Some(player) = room.player(me).and_then(|p| game.discs.get(p.disc?)).map(|d| d.pos) else { return ball };
    if room.stadium.camera_follow == 1 {
        return player;
    }
    let near = |ball: f64, player: f64, view: f64| {
        let reach = (view / 2.0 - MARGIN).max(0.0);
        ((ball + player) / 2.0).max(player - reach).min(player + reach)
    };
    vec2(near(ball.x, player.x, view.x), near(ball.y, player.y, view.y))
}
