//! Teclas de juego. Se miran por su posición, para que valgan en cualquier idioma de teclado.

use nucleo::room::input;
use winit::keyboard::KeyCode;

fn action(key: KeyCode) -> i32 {
    match key {
        KeyCode::KeyW | KeyCode::ArrowUp => input::UP,
        KeyCode::KeyS | KeyCode::ArrowDown => input::DOWN,
        KeyCode::KeyA | KeyCode::ArrowLeft => input::LEFT,
        KeyCode::KeyD | KeyCode::ArrowRight => input::RIGHT,
        KeyCode::KeyX
        | KeyCode::Space
        | KeyCode::ControlLeft
        | KeyCode::ControlRight
        | KeyCode::ShiftLeft
        | KeyCode::ShiftRight
        | KeyCode::Numpad0 => input::KICK,
        _ => 0,
    }
}

/// Teclas que están pulsadas ahora.
#[derive(Default)]
pub struct Keys {
    held: Vec<KeyCode>,
    sent: i32,
}

impl Keys {
    /// Anota un cambio. Devuelve lo que hay que enviar a la sala, si cambia algo.
    pub fn change(&mut self, key: KeyCode, pressed: bool) -> Option<i32> {
        if action(key) == 0 {
            return None;
        }
        self.held.retain(|&held| held != key);
        if pressed {
            self.held.push(key);
        }
        self.update()
    }

    /// Suelta todo. Al perder la ventana el foco ya no avisan de que se levanta una tecla.
    pub fn release_all(&mut self) -> Option<i32> {
        self.held.clear();
        self.update()
    }

    fn update(&mut self) -> Option<i32> {
        let input = self.held.iter().fold(0, |input, &key| input | action(key));
        (input != self.sent).then(|| {
            self.sent = input;
            input
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dos_teclas_para_lo_mismo_no_se_pisan() {
        let mut keys = Keys::default();
        assert_eq!(keys.change(KeyCode::KeyX, true), Some(input::KICK));
        assert_eq!(keys.change(KeyCode::Space, true), None);
        assert_eq!(keys.change(KeyCode::KeyX, false), None);
        assert_eq!(keys.change(KeyCode::Space, false), Some(0));
    }

    #[test]
    fn mantener_una_tecla_no_repite_el_envio() {
        let mut keys = Keys::default();
        assert_eq!(keys.change(KeyCode::KeyW, true), Some(input::UP));
        assert_eq!(keys.change(KeyCode::KeyW, true), None);
        assert_eq!(keys.change(KeyCode::ArrowRight, true), Some(input::UP | input::RIGHT));
        assert_eq!(keys.change(KeyCode::KeyQ, true), None);
        assert_eq!(keys.release_all(), Some(0));
        assert_eq!(keys.change(KeyCode::KeyW, false), None);
    }
}
