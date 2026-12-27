//! Lo que se recuerda entre una vez y otra. La identidad va aparte, cifrada por Windows.

use std::{fs, path::PathBuf};

use red::identity::Identity;
use serde_json::{Value, json};

pub const MAX_NICK: usize = 25;
pub const VIEW_WIDTH: std::ops::RangeInclusive<f32> = 300.0..=2400.0;

#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    pub nick: String,
    pub avatar: String,
    /// Ancho de cancha que cabe en la ventana, en unidades del mapa.
    pub view_width: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Self { nick: String::new(), avatar: String::new(), view_width: 900.0 }
    }
}

impl Settings {
    fn path() -> Option<PathBuf> {
        Some(PathBuf::from(std::env::var_os("APPDATA")?).join("haxball-cliente").join("ajustes.json"))
    }

    pub fn load() -> Self {
        Self::path().and_then(|path| fs::read_to_string(path).ok()).map(|text| Self::parse(&text)).unwrap_or_default()
    }

    /// Un archivo dañado o de otra versión no impide abrir: lo que falte toma su valor inicial.
    fn parse(text: &str) -> Self {
        let value: Value = serde_json::from_str(text).unwrap_or_default();
        let mut settings = Self::default();
        if let Some(nick) = value["nick"].as_str() {
            settings.nick = nick.chars().take(MAX_NICK).collect();
        }
        if let Some(avatar) = value["avatar"].as_str() {
            settings.avatar = avatar.chars().take(2).collect();
        }
        if let Some(width) = value["vista"].as_f64() {
            settings.view_width = (width as f32).clamp(*VIEW_WIDTH.start(), *VIEW_WIDTH.end());
        }
        settings
    }

    fn text(&self) -> String {
        json!({ "nick": self.nick, "avatar": self.avatar, "vista": self.view_width }).to_string()
    }

    pub fn save(&self) {
        // Si no se puede guardar, se juega igual.
        if let Some(path) = Self::path()
            && let Some(folder) = path.parent()
            && fs::create_dir_all(folder).is_ok()
        {
            let _ = fs::write(path, self.text());
        }
    }
}

/// La identidad guardada en el Administrador de credenciales de Windows. La primera vez se crea.
/// Si Windows no deja leerla, se usa una de un solo uso, sin tocar la guardada.
pub fn identity() -> Identity {
    let Ok(entry) = keyring::Entry::new("haxball-cliente", "identidad") else { return Identity::generate() };
    match entry.get_password() {
        Ok(secret) => Identity::parse(&secret).unwrap_or_else(Identity::generate),
        Err(keyring::Error::NoEntry) => {
            let identity = Identity::generate();
            let _ = entry.set_password(&identity.secret());
            identity
        }
        Err(_) => Identity::generate(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn se_guarda_y_se_recupera() {
        let settings = Settings { nick: "ñandú 🙂".into(), avatar: "10".into(), view_width: 1200.0 };
        assert_eq!(Settings::parse(&settings.text()), settings);
    }

    #[test]
    fn un_archivo_danado_no_impide_abrir() {
        for text in ["", "{", "[]", r#"{"nick":3,"vista":"x"}"#] {
            assert_eq!(Settings::parse(text), Settings::default());
        }
        let odd = Settings::parse(&json!({ "nick": "a".repeat(99), "vista": 1e9 }).to_string());
        assert_eq!((odd.nick.len(), odd.view_width), (MAX_NICK, *VIEW_WIDTH.end()));
    }
}
