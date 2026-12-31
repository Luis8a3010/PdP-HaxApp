//! Los sonidos y las texturas de HaxBall en este PC. Se descargan de su web la primera vez que hacen falta.

use std::{
    fs,
    path::PathBuf,
    sync::{Arc, Mutex},
    thread,
};

use red::originals::{NAMES, PICTURES, Problem, fetch, fetch_pictures};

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
pub struct Originals {
    sounds: Arc<Mutex<State>>,
    pictures: Arc<Mutex<State>>,
}

/// Dónde se guardan los sonidos.
pub fn folder() -> Option<PathBuf> {
    settings::folder().map(|folder| folder.join("sonidos-haxball"))
}

pub fn pictures_folder() -> Option<PathBuf> {
    settings::folder().map(|folder| folder.join("texturas-haxball"))
}

impl Originals {
    pub fn state(&self) -> State {
        *lock(&self.sounds)
    }

    /// Los que pueden sonar ya. Si se quieren los de HaxBall y no están, los descarga, y mientras suenan los otros.
    pub fn kit(&self, wanted: Kit) -> Kit {
        if wanted == Kit::Modern {
            return Kit::Modern;
        }
        match self.state() {
            State::Ready => return Kit::Original,
            State::Unknown if have(folder(), &NAMES) => *lock(&self.sounds) = State::Ready,
            State::Unknown => self.fetch(),
            State::Fetching | State::Failed(_) => {}
        }
        Kit::Modern
    }

    pub fn fetch(&self) {
        bring(&self.sounds, fetch, folder(), &NAMES);
    }

    /// Si las texturas ya están en el disco. Si no, las pide una vez, y mientras la cancha es lisa.
    pub fn pictures(&self) -> bool {
        let state = *lock(&self.pictures);
        if state == State::Unknown {
            if have(pictures_folder(), &PICTURES) {
                *lock(&self.pictures) = State::Ready;
                return true;
            }
            bring(&self.pictures, fetch_pictures, pictures_folder(), &PICTURES);
        }
        state == State::Ready
    }

    /// Las del disco no valen: no se vuelve a intentar hasta abrir otra vez, y entonces se piden de nuevo.
    pub fn spoiled(&self) {
        *lock(&self.pictures) = State::Failed(None);
        if let Some(folder) = pictures_folder() {
            PICTURES.iter().for_each(|name| _ = fs::remove_file(folder.join(name)));
        }
    }
}

type Fetch = fn() -> Result<Vec<Vec<u8>>, Problem>;

fn bring(state: &Arc<Mutex<State>>, fetch: Fetch, folder: Option<PathBuf>, names: &'static [&'static str]) {
    *lock(state) = State::Fetching;
    let state = Arc::clone(state);
    thread::spawn(move || {
        let result = fetch().map_err(Some).and_then(|files| keep(folder, names, &files).ok_or(None));
        *lock(&state) = result.map_or_else(State::Failed, |()| State::Ready);
    });
}

fn have(folder: Option<PathBuf>, names: &[&str]) -> bool {
    folder.is_some_and(|folder| names.iter().all(|name| folder.join(name).is_file()))
}

fn keep(folder: Option<PathBuf>, names: &[&str], files: &[Vec<u8>]) -> Option<()> {
    let folder = folder?;
    fs::create_dir_all(&folder).ok()?;
    names.iter().zip(files).try_for_each(|(name, file)| fs::write(folder.join(name), file).ok())
}
