//! Teclas de juego. Se miran por su posición, para que valgan en cualquier idioma de teclado.

use idiomas::{t, tr};
use nucleo::room::input;
use winit::keyboard::KeyCode;

use crate::music::Press;

/// Lo que se puede hacer jugando, con el nombre que se enseña.
pub const ACTIONS: [(i32, &str); 5] = [
    (input::UP, "Arriba"),
    (input::DOWN, "Abajo"),
    (input::LEFT, "Izquierda"),
    (input::RIGHT, "Derecha"),
    (input::KICK, "Patear"),
];

/// El número de esa tecla, si es de los que acercan la cámara.
pub fn zoom(key: KeyCode) -> Option<u8> {
    use KeyCode::*;
    let digits = [Digit0, Digit1, Digit2, Digit3, Digit4, Digit5, Digit6, Digit7];
    digits.iter().position(|digit| *digit == key).map(|at| at as u8)
}

/// Tienen siempre el mismo uso: chat, menú, pantalla completa y grabar.
const FIXED: [KeyCode; 5] = [KeyCode::Enter, KeyCode::NumpadEnter, KeyCode::Escape, KeyCode::F11, KeyCode::F9];

/// Lo que cambia de cómo se ve el estadio 3D sin dejar de jugar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sight {
    Camera,
    People,
}

/// Cada una, cómo se guarda y cómo se llama.
pub const SIGHTS: [(Sight, &str, &str); 2] =
    [(Sight::Camera, "camara", "Cambiar de cámara"), (Sight::People, "munecos", "Fichas o muñecos")];

#[derive(Debug, Clone, PartialEq)]
pub struct Controls {
    pub game: Vec<(KeyCode, i32)>,
    /// Mensajes que se mandan al chat con una tecla.
    pub messages: Vec<(KeyCode, String)>,
    pub music: Vec<(KeyCode, Press)>,
    pub sights: Vec<(KeyCode, Sight)>,
}

impl Default for Controls {
    fn default() -> Self {
        use KeyCode::*;
        let game = [
            (KeyW, input::UP),
            (ArrowUp, input::UP),
            (KeyS, input::DOWN),
            (ArrowDown, input::DOWN),
            (KeyA, input::LEFT),
            (ArrowLeft, input::LEFT),
            (KeyD, input::RIGHT),
            (ArrowRight, input::RIGHT),
            (KeyX, input::KICK),
            (Space, input::KICK),
            (ControlLeft, input::KICK),
            (ControlRight, input::KICK),
            (ShiftLeft, input::KICK),
            (ShiftRight, input::KICK),
            (Numpad0, input::KICK),
        ];
        let music = vec![(F5, Press::Previous), (F6, Press::Pause), (F7, Press::Next)];
        let sights = vec![(KeyV, Sight::Camera), (KeyB, Sight::People)];
        Self { game: game.into(), messages: Vec::new(), music, sights }
    }
}

impl Controls {
    fn action(&self, key: KeyCode) -> i32 {
        self.game.iter().find(|(k, _)| *k == key).map_or(0, |(_, action)| *action)
    }

    pub fn message(&self, key: KeyCode) -> Option<&str> {
        self.messages.iter().find(|(k, text)| *k == key && !text.trim().is_empty()).map(|(_, text)| text.as_str())
    }

    /// Lo que hace con la música.
    pub fn press(&self, key: KeyCode) -> Option<Press> {
        self.music.iter().find(|(k, _)| *k == key).map(|(_, press)| *press)
    }

    /// Lo que cambia de cómo se ve.
    pub fn sight(&self, key: KeyCode) -> Option<Sight> {
        self.sights.iter().find(|(k, _)| *k == key).map(|(_, sight)| *sight)
    }

    /// Si no tiene ningún uso.
    pub fn is_free(&self, key: KeyCode) -> bool {
        self.action(key) == 0 && self.message(key).is_none() && self.press(key).is_none() && self.sight(key).is_none()
    }

    fn free(&mut self, key: KeyCode) -> bool {
        if FIXED.contains(&key) {
            return false;
        }
        // Una tecla sirve para una sola cosa: manda la última elección.
        self.game.retain(|(k, _)| *k != key);
        self.messages.retain(|(k, _)| *k != key);
        self.music.retain(|(k, _)| *k != key);
        self.sights.retain(|(k, _)| *k != key);
        true
    }

    /// Devuelve `false` si la tecla está reservada.
    pub fn assign(&mut self, key: KeyCode, action: i32) -> bool {
        let free = self.free(key);
        if free {
            self.game.push((key, action));
        }
        free
    }

    /// Una sola tecla para cada cosa de la música.
    pub fn assign_press(&mut self, key: KeyCode, press: Press) -> bool {
        let free = self.free(key);
        if free {
            self.music.retain(|(_, p)| *p != press);
            self.music.push((key, press));
        }
        free
    }

    /// Una sola tecla para cada una.
    pub fn assign_sight(&mut self, key: KeyCode, sight: Sight) -> bool {
        let free = self.free(key);
        if free {
            self.sights.retain(|(_, own)| *own != sight);
            self.sights.push((key, sight));
        }
        free
    }

    pub fn assign_message(&mut self, key: KeyCode, text: String) -> bool {
        let free = self.free(key);
        if free {
            self.messages.push((key, text));
        }
        free
    }
}

/// Las de la fila de arriba, que nunca escriben nada.
pub fn is_function(key: KeyCode) -> bool {
    use KeyCode::*;
    matches!(key, F1 | F2 | F3 | F4 | F5 | F6 | F7 | F8 | F9 | F10 | F11 | F12)
}

/// Nombre corto de una tecla, por su posición en un teclado inglés.
pub fn label(key: KeyCode) -> String {
    let name = format!("{key:?}");
    let known = match key {
        KeyCode::ArrowUp => "↑",
        KeyCode::ArrowDown => "↓",
        KeyCode::ArrowLeft => "←",
        KeyCode::ArrowRight => "→",
        KeyCode::Space => t("Espacio"),
        KeyCode::ControlLeft => t("Ctrl izq."),
        KeyCode::ControlRight => t("Ctrl der."),
        KeyCode::ShiftLeft => t("Mayús izq."),
        KeyCode::ShiftRight => t("Mayús der."),
        KeyCode::AltLeft => "Alt",
        KeyCode::AltRight => "Alt Gr",
        KeyCode::Tab => "Tab",
        KeyCode::Backspace => t("Retroceso"),
        _ => "",
    };
    if !known.is_empty() {
        return known.into();
    }
    match name.strip_prefix("Key").or(name.strip_prefix("Digit")) {
        Some(short) => short.into(),
        None => name.strip_prefix("Numpad").map(|n| tr!("Num {}", n)).unwrap_or(name),
    }
}

/// Las mismas teclas de moverse, giradas esos octavos de vuelta hacia la derecha.
pub fn turned(keys: i32, eighths: u8) -> i32 {
    const AROUND: [i32; 8] = [
        input::UP,
        input::UP | input::RIGHT,
        input::RIGHT,
        input::RIGHT | input::DOWN,
        input::DOWN,
        input::DOWN | input::LEFT,
        input::LEFT,
        input::LEFT | input::UP,
    ];
    let way = |a: i32, b: i32| i32::from(keys & b != 0) - i32::from(keys & a != 0);
    let (x, y) = (way(input::LEFT, input::RIGHT), way(input::UP, input::DOWN));
    let place = [(0, -1), (1, -1), (1, 0), (1, 1), (0, 1), (-1, 1), (-1, 0), (-1, -1)];
    // Dos contrarias a la vez no van a ningún lado: se mandan como están.
    let Some(at) = place.iter().position(|own| *own == (x, y)).filter(|_| eighths > 0) else { return keys };
    keys & !(input::UP | input::DOWN | input::LEFT | input::RIGHT) | AROUND[(at + usize::from(eighths)) % 8]
}

/// Teclas que están pulsadas ahora.
#[derive(Default)]
pub struct Keys {
    held: Vec<KeyCode>,
    sent: i32,
}

impl Keys {
    /// Anota un cambio. Devuelve lo que hay que enviar a la sala, si cambia algo.
    pub fn change(&mut self, controls: &Controls, key: KeyCode, pressed: bool) -> Option<i32> {
        self.held.retain(|&held| held != key);
        if pressed && controls.action(key) != 0 {
            self.held.push(key);
        }
        self.update(controls)
    }

    /// Suelta todo. Al perder la ventana el foco ya no avisan de que se levanta una tecla.
    pub fn release_all(&mut self) -> Option<i32> {
        self.held.clear();
        self.update(&Controls { game: Vec::new(), messages: Vec::new(), music: Vec::new(), sights: Vec::new() })
    }

    fn update(&mut self, controls: &Controls) -> Option<i32> {
        let input = self.held.iter().fold(0, |input, &key| input | controls.action(key));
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
        let (mut keys, controls) = (Keys::default(), Controls::default());
        assert_eq!(keys.change(&controls, KeyCode::KeyX, true), Some(input::KICK));
        assert_eq!(keys.change(&controls, KeyCode::Space, true), None);
        assert_eq!(keys.change(&controls, KeyCode::KeyX, false), None);
        assert_eq!(keys.change(&controls, KeyCode::Space, false), Some(0));
    }

    #[test]
    fn mantener_una_tecla_no_repite_el_envio() {
        let (mut keys, controls) = (Keys::default(), Controls::default());
        assert_eq!(keys.change(&controls, KeyCode::KeyW, true), Some(input::UP));
        assert_eq!(keys.change(&controls, KeyCode::KeyW, true), None);
        assert_eq!(keys.change(&controls, KeyCode::ArrowRight, true), Some(input::UP | input::RIGHT));
        assert_eq!(keys.change(&controls, KeyCode::KeyQ, true), None);
        assert_eq!(keys.release_all(), Some(0));
        assert_eq!(keys.change(&controls, KeyCode::KeyW, false), None);
    }

    #[test]
    fn una_tecla_solo_hace_una_cosa() {
        let mut controls = Controls::default();
        assert!(controls.assign_message(KeyCode::KeyX, "gg".into()));
        assert_eq!((controls.action(KeyCode::KeyX), controls.message(KeyCode::KeyX)), (0, Some("gg")));
        assert!(controls.assign(KeyCode::KeyX, input::UP));
        assert_eq!((controls.action(KeyCode::KeyX), controls.message(KeyCode::KeyX)), (input::UP, None));
        assert!(!controls.assign(KeyCode::Enter, input::UP));
        assert_eq!(controls.action(KeyCode::Enter), 0);
    }

    #[test]
    fn cambiar_las_teclas_con_una_pulsada_no_la_deja_atascada() {
        let (mut keys, mut controls) = (Keys::default(), Controls::default());
        keys.change(&controls, KeyCode::KeyW, true);
        controls.assign(KeyCode::KeyW, input::KICK);
        assert_eq!(keys.change(&controls, KeyCode::KeyW, false), Some(0));
    }

    #[test]
    fn con_la_camara_girada_arriba_es_hacia_delante() {
        let (up, right, kick) = (input::UP, input::RIGHT, input::KICK);
        assert_eq!(turned(up | kick, 0), up | kick);
        assert_eq!(turned(up | kick, 2), right | kick);
        assert_eq!(turned(up, 1), up | right);
        assert_eq!(turned(up | right, 7), up);
        assert_eq!(turned(kick, 5), kick);
        assert_eq!(turned(up | input::DOWN, 3), up | input::DOWN);
        for keys in 0..32 {
            assert_eq!(turned(turned(keys, 3), 5) & kick, keys & kick);
        }
    }

    #[test]
    fn la_tecla_de_la_camara_se_puede_usar_para_otra_cosa() {
        let mut controls = Controls::default();
        assert_eq!(controls.sight(KeyCode::KeyV), Some(Sight::Camera));
        assert!(controls.assign_message(KeyCode::KeyV, "gg".into()));
        assert_eq!(controls.sight(KeyCode::KeyV), None);
        assert!(
            controls.assign_sight(KeyCode::KeyC, Sight::Camera) && controls.assign_sight(KeyCode::KeyN, Sight::Camera)
        );
        assert_eq!((controls.sight(KeyCode::KeyC), controls.sight(KeyCode::KeyN)), (None, Some(Sight::Camera)));
    }

    #[test]
    fn nombres_de_teclas() {
        let names = [KeyCode::KeyW, KeyCode::Digit1, KeyCode::Numpad0, KeyCode::F5, KeyCode::Space].map(label);
        assert_eq!(names, ["W", "1", "Num 0", "F5", "Espacio"]);
    }
}
