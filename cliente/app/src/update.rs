//! Avisa de que hay una versión nueva, cuenta qué trae y, si se quiere, cambia el programa por ella.
//!
//! Nunca se cambia nada sin pulsar el botón, y lo descargado se comprueba antes de usarlo.

use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};

use egui::{Color32, Context, Key, ProgressBar, RichText, ScrollArea, Ui};
use idiomas::{t, tr};
use red::releases::{Release, Source, Version, unpack};

use crate::{clean, lock, system, theme};

/// La página de donde se descarga a mano.
const PAGE: &str = "https://github.com/Luis8a3010/PdP-HaxApp/releases/latest";
/// Cada cuánto se vuelve a mirar con el programa abierto.
const EVERY: Duration = Duration::from_secs(6 * 60 * 60);
/// Cómo se llama el programa dentro del ZIP.
const PROGRAM: &str = "PdP HaxApp.exe";
/// Lo que va a su lado, y solo se cambia si ya estaba.
const BESIDE: [&str; 2] = ["LICENSES.txt", "README.txt"];

pub fn current() -> Version {
    Version::parse(env!("CARGO_PKG_VERSION")).expect("la versión son tres números")
}

#[derive(Clone, Default)]
enum State {
    #[default]
    Unknown,
    Looking,
    /// No hay otra más nueva.
    Latest,
    Found(Release),
    /// Lo que va descargado, de 0 a 1.
    Loading(Release, f32),
    /// El programa ya es el nuevo: falta volver a abrirlo.
    Ready(PathBuf),
    /// Por qué no se pudo, y con qué versión si ya se sabía.
    Failed(Option<Release>, String),
}

#[derive(Clone, Default)]
pub struct Updates {
    state: Arc<Mutex<State>>,
    source: Source,
    looked: Arc<Mutex<Option<Instant>>>,
    /// El jugador ha dicho que más tarde.
    later: Arc<Mutex<bool>>,
}

impl Updates {
    pub fn new(source: Source) -> Self {
        Self { source, ..Self::default() }
    }

    /// Mira de vez en cuando. Si falla no se dice nada: nadie lo había pedido.
    pub fn watch(&self, context: &Context) {
        let due = lock(&self.looked).is_none_or(|at| at.elapsed() > EVERY);
        if due && matches!(*lock(&self.state), State::Unknown | State::Latest) {
            self.look(context, false);
        }
    }

    /// Mira porque se ha pedido.
    pub fn ask(&self, context: &Context) {
        *lock(&self.later) = false;
        if !matches!(*lock(&self.state), State::Looking | State::Loading(..) | State::Ready(_)) {
            self.look(context, true);
        }
    }

    fn look(&self, context: &Context, asked: bool) {
        *lock(&self.looked) = Some(Instant::now());
        *lock(&self.state) = State::Looking;
        let (updates, context) = (self.clone(), context.clone());
        thread::spawn(move || {
            *lock(&updates.state) = match updates.source.latest() {
                Ok(release) if release.version > current() => State::Found(release),
                Ok(_) => State::Latest,
                Err(problem) if asked => State::Failed(None, problem.to_string()),
                Err(_) => State::Unknown,
            };
            context.request_repaint();
        });
    }

    fn fetch(&self, release: Release, context: &Context) {
        *lock(&self.state) = State::Loading(release.clone(), 0.0);
        let (updates, context) = (self.clone(), context.clone());
        thread::spawn(move || {
            let result = updates.source.download(&release, |part| {
                if let State::Loading(_, done) = &mut *lock(&updates.state) {
                    *done = part;
                }
            });
            let mut state = lock(&updates.state);
            // Se canceló mientras llegaba.
            if !matches!(*state, State::Loading(..)) {
                return;
            }
            let changed = result.map_err(|problem| problem.to_string()).and_then(|zip| {
                let exe = std::env::current_exe().map_err(|e| e.to_string())?;
                install(&zip, &exe).map_err(|e| tr!("No se pudo cambiar el programa en su carpeta: {}", e))?;
                if let Some(folder) = exe.parent() {
                    system::set_installed_version(folder, &release.version.to_string());
                }
                Ok(exe)
            });
            *state = changed.map_or_else(|why| State::Failed(Some(release), why), State::Ready);
            drop(state);
            context.request_repaint();
        });
    }

    /// El programa nuevo, cuando ya solo falta cerrar este y abrirlo.
    pub fn ready(&self) -> Option<PathBuf> {
        if let State::Ready(exe) = &*lock(&self.state) { Some(exe.clone()) } else { None }
    }

    /// Si hay un cuadro delante de los menús.
    pub fn is_open(&self) -> bool {
        !*lock(&self.later)
            && matches!(*lock(&self.state), State::Found(_) | State::Loading(..) | State::Failed(Some(_), _))
    }

    /// Cómo está, en una línea, para los ajustes.
    pub fn status(&self) -> String {
        match &*lock(&self.state) {
            State::Unknown => t("Las versiones nuevas se publican en GitHub").into(),
            State::Looking => t("Mirando si hay otra…").into(),
            State::Latest => t("Es la última").into(),
            State::Found(release) | State::Loading(release, _) | State::Failed(Some(release), _) => {
                tr!("Ya está la {}. Pulsa el botón para ver qué trae", release.version)
            }
            State::Ready(_) => t("Lista. Se usará al volver a abrir el programa").into(),
            State::Failed(None, why) => why.clone(),
        }
    }

    /// El aviso, encima de los menús.
    pub fn show(&self, ui: &mut Ui) {
        if !self.is_open() {
            return;
        }
        let state = lock(&self.state).clone();
        let (release, done, why) = match state {
            State::Found(release) => (release, None, None),
            State::Loading(release, done) => (release, Some(done), None),
            State::Failed(Some(release), why) => (release, None, Some(why)),
            _ => return,
        };
        let (mut go, mut later) = (false, ui.input(|i| i.key_pressed(Key::Escape)));
        theme::dialog(ui, &tr!("Versión {} disponible", release.version), 560.0, |ui| {
            ui.label(tr!("Tienes la {}. Esto es lo que trae la nueva:", current()));
            ui.add_space(6.0);
            ScrollArea::vertical().max_height(ui.ctx().content_rect().height() * 0.45).show(ui, |ui| {
                let points = release.improvements(idiomas::now());
                if points.is_empty() {
                    ui.label(t("Mejoras y correcciones"));
                }
                for point in points {
                    ui.horizontal_top(|ui| {
                        ui.label("•");
                        ui.add(egui::Label::new(RichText::new(point).color(Color32::WHITE)).wrap());
                    });
                }
            });
            ui.add_space(8.0);
            if let Some(done) = done {
                ui.add(ProgressBar::new(done).show_percentage());
                ui.horizontal(|ui| {
                    ui.label(t("Descargando… Al acabar, el programa se cierra y se vuelve a abrir solo"));
                });
                later |= ui.button(t("Cancelar")).clicked();
                ui.ctx().request_repaint_after(Duration::from_millis(100));
                return;
            }
            if let Some(why) = &why {
                ui.colored_label(theme::BAD, why);
            }
            ui.horizontal(|ui| {
                let text = if why.is_some() { t("Volver a intentarlo") } else { t("Actualizar y reiniciar") };
                go = if clean::is_dressed(ui) { clean::primary(ui, text) } else { ui.button(text) }.clicked();
                if why.is_some() && ui.button(t("Descargarla a mano")).clicked() {
                    system::open_web(PAGE);
                }
                later |= ui.button(t("Más tarde")).clicked();
            });
        });
        if go {
            self.fetch(release, ui.ctx());
        } else if later {
            *lock(&self.later) = true;
            let mut state = lock(&self.state);
            // Si justo acaba de cambiarse, ya no hay nada que cancelar.
            if !matches!(*state, State::Ready(_)) {
                *state = State::Found(release);
            }
        }
    }
}

fn aside(exe: &Path, ending: &str) -> PathBuf {
    let mut name = exe.file_name().unwrap_or_default().to_os_string();
    name.push(ending);
    exe.with_file_name(name)
}

/// Cambia `exe` por el que viene en el ZIP. Si algo falla, se queda el que estaba.
fn install(zip: &[u8], exe: &Path) -> io::Result<()> {
    let program = unpack(zip, PROGRAM).filter(|program| program.starts_with(b"MZ"));
    let program = program.ok_or_else(|| io::Error::other(t("La descarga no trae el programa")))?;
    let (new, old) = (aside(exe, ".nuevo"), aside(exe, ".viejo"));
    let _ = fs::remove_file(&old);
    fs::write(&new, program)?;
    // Windows no deja escribir en un programa abierto, pero sí cambiarle el nombre.
    let changed = fs::rename(exe, &old).and_then(|()| {
        fs::rename(&new, exe).inspect_err(|_| {
            let _ = fs::rename(&old, exe);
        })
    });
    if let Err(error) = changed {
        let _ = fs::remove_file(&new);
        return Err(error);
    }
    for name in BESIDE {
        let file = exe.with_file_name(name);
        if let Some(content) = unpack(zip, name).filter(|_| file.is_file()) {
            // Son textos: si no se pueden cambiar, el programa funciona igual.
            let _ = fs::write(file, content);
        }
    }
    Ok(())
}

/// Quita el programa anterior, que mientras se cerraba no se podía borrar.
pub fn tidy() {
    let Ok(exe) = std::env::current_exe() else { return };
    let old = aside(&exe, ".viejo");
    if !old.exists() {
        return;
    }
    thread::spawn(move || {
        for _ in 0..20 {
            if fs::remove_file(&old).is_ok() {
                return;
            }
            thread::sleep(Duration::from_millis(500));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Un ZIP sin comprimir con un solo archivo.
    fn zip(name: &str, content: &[u8]) -> Vec<u8> {
        let mut zip = b"PK\x03\x04".to_vec();
        zip.extend([0; 22]);
        zip.extend((name.len() as u16).to_le_bytes());
        zip.extend([0; 2]);
        zip.extend(name.as_bytes());
        zip.extend(content);
        let start = zip.len() as u32;
        let len = (content.len() as u32).to_le_bytes();
        zip.extend(b"PK\x01\x02");
        zip.extend([0; 16]);
        zip.extend(len);
        zip.extend(len);
        zip.extend((name.len() as u16).to_le_bytes());
        zip.extend([0; 16]);
        zip.extend(name.as_bytes());
        zip.extend(b"PK\x05\x06\0\0\0\0\x01\0\x01\0\0\0\0\0");
        zip.extend(start.to_le_bytes());
        zip.extend([0; 2]);
        zip
    }

    fn folder(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("pdp-actualizar-{name}-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        folder
    }

    #[test]
    fn cambia_el_programa_y_guarda_el_anterior() {
        let folder = folder("bien");
        let exe = folder.join("lo que sea.exe");
        fs::write(&exe, b"MZ viejo").unwrap();
        install(&zip("PdP HaxApp\\PdP HaxApp.exe", b"MZ nuevo"), &exe).unwrap();
        assert_eq!(fs::read(&exe).unwrap(), b"MZ nuevo");
        assert_eq!(fs::read(aside(&exe, ".viejo")).unwrap(), b"MZ viejo");
        // Otra vez, con el anterior todavía ahí.
        install(&zip("PdP HaxApp.exe", b"MZ otro"), &exe).unwrap();
        assert_eq!(fs::read(&exe).unwrap(), b"MZ otro");
        assert!(!aside(&exe, ".nuevo").exists());
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn si_no_se_puede_se_queda_el_que_estaba() {
        let folder = folder("mal");
        let exe = folder.join("app.exe");
        fs::write(&exe, b"MZ viejo").unwrap();
        for wrong in [zip("otro.exe", b"MZ x"), zip(PROGRAM, b"<html>"), Vec::new()] {
            assert!(install(&wrong, &exe).is_err());
        }
        // El sitio del anterior está ocupado por algo que no se puede quitar.
        fs::create_dir_all(aside(&exe, ".viejo").join("x")).unwrap();
        assert!(install(&zip(PROGRAM, b"MZ nuevo"), &exe).is_err());
        assert_eq!(fs::read(&exe).unwrap(), b"MZ viejo");
        assert!(!aside(&exe, ".nuevo").exists());
        fs::remove_dir_all(folder).unwrap();
    }
}
