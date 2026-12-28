//! Los sonidos de HaxBall en este PC. Se descargan de su web la primera vez que se eligen.

use std::{
    fs,
    path::PathBuf,
    sync::{Arc, Mutex},
    thread,
};

use red::originals::{NAMES, Problem, fetch};

use crate::{lock, settings, sound::Kit};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum State {
    /// Aún no se ha mirado si están.
    #[default]
    Unknown,
    Fetching,
    Ready,
    Failed(Option<Problem>),
}

#[derive(Default, Clone)]
pub struct Originals(Arc<Mutex<State>>);

/// Dónde se guardan.
pub fn folder() -> Option<PathBuf> {
    settings::folder().map(|folder| folder.join("sonidos-haxball"))
}

impl Originals {
    pub fn state(&self) -> State {
        *lock(&self.0)
    }

    /// Los que pueden sonar ya. Si se quieren los de HaxBall y no están, los descarga, y mientras suenan los otros.
    pub fn kit(&self, wanted: Kit) -> Kit {
        if wanted == Kit::Modern {
            return Kit::Modern;
        }
        match self.state() {
            State::Ready => return Kit::Original,
            State::Unknown if have() => *lock(&self.0) = State::Ready,
            State::Unknown => self.fetch(),
            State::Fetching | State::Failed(_) => {}
        }
        Kit::Modern
    }

    pub fn fetch(&self) {
        *lock(&self.0) = State::Fetching;
        let state = Arc::clone(&self.0);
        thread::spawn(move || {
            let result = fetch().map_err(Some).and_then(|sounds| keep(&sounds).ok_or(None));
            *lock(&state) = result.map_or_else(State::Failed, |()| State::Ready);
        });
    }
}

fn have() -> bool {
    folder().is_some_and(|folder| NAMES.iter().all(|name| folder.join(name).is_file()))
}

fn keep(sounds: &[Vec<u8>]) -> Option<()> {
    let folder = folder()?;
    fs::create_dir_all(&folder).ok()?;
    NAMES.iter().zip(sounds).try_for_each(|(name, sound)| fs::write(folder.join(name), sound).ok())
}
