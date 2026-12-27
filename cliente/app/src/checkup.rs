//! La revisión del PC: lo que puede estar frenando la partida. Solo mira; lo único que cambia es el
//! plan de energía, si se pulsa el botón, y se devuelve al cerrar.

use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};

use crate::{
    lock,
    system::{self, Link, Plan},
};

/// Lo que se sabe del dibujo de la partida.
#[derive(Debug, Clone, Default)]
pub struct Drawing {
    /// La tarjeta que dibuja, según ella misma.
    pub card: String,
    /// Imágenes por segundo de la última partida, y las que debería dar.
    pub fps: f32,
    pub target: f32,
    /// Lo que ha quitado el piloto automático.
    pub removed: Option<&'static str>,
}

impl Drawing {
    /// El nombre de la tarjeta, sin las siglas que añade el controlador.
    pub fn card(&self) -> &str {
        self.card.split('/').next().unwrap_or_default().trim()
    }
}

#[derive(Debug, Clone, Default)]
pub struct Report {
    pub plan: Option<Plan>,
    pub can_boost: bool,
    pub link: Option<Link>,
    /// Megabits por segundo de todo el PC: lo que baja y lo que sube.
    pub traffic: Option<[f64; 2]>,
    /// Memoria propia de cada tarjeta gráfica.
    pub cards: Vec<(String, usize)>,
}

/// Mira el PC una vez por segundo mientras se enseña. Se para al soltarlo.
pub struct Checkup(Arc<Mutex<Report>>);

impl Checkup {
    pub fn start() -> Self {
        let report = Arc::new(Mutex::new(Report::default()));
        let shown = Arc::downgrade(&report);
        // Aparte, para no parar el dibujo si Windows tarda.
        thread::spawn(move || {
            let cards = system::cards();
            let can_boost = system::plan_name(system::HIGH).is_some();
            let mut last = None;
            while let Some(report) = shown.upgrade() {
                let (network, now) = (system::network(), Instant::now());
                let traffic = network.and_then(|network| {
                    let (before, at): (system::Network, Instant) = last.replace((network, now))?;
                    let seconds = (now - at).as_secs_f64();
                    Some([(before.received, network.received), (before.sent, network.sent)].map(|(from, to)| {
                        // Al cambiar de red la cuenta empieza otra vez.
                        to.saturating_sub(from) as f64 * 8e-6 / seconds
                    }))
                });
                *lock(&report) = Report {
                    plan: system::plan(),
                    can_boost,
                    link: network.map(|network| network.link),
                    traffic,
                    cards: cards.clone(),
                };
                drop(report);
                thread::sleep(Duration::from_secs(1));
            }
        });
        Self(report)
    }

    pub fn report(&self) -> Report {
        lock(&self.0).clone()
    }
}

/// Otra tarjeta más potente que la que está dibujando, si la hay.
pub fn better_card<'a>(drawing: &str, cards: &'a [(String, usize)]) -> Option<&'a str> {
    let used = |name: &str| !drawing.is_empty() && (drawing.contains(name) || name.contains(drawing));
    let memory = cards.iter().find(|(name, _)| used(name))?.1;
    let (name, most) = cards.iter().max_by_key(|(_, memory)| *memory)?;
    // Las integradas también reservan algo: tiene que ser claramente más.
    (*most > (1 << 30) && *most > memory * 2).then_some(name)
}

/// Los planes de energía de Windows. Las pruebas usan unos de mentira, para no cambiar los del PC.
pub trait Power {
    fn now(&self) -> Option<u128>;
    fn set(&self, id: u128) -> bool;
    fn has(&self, id: u128) -> bool;
}

#[derive(Default)]
pub struct Windows;

impl Power for Windows {
    fn now(&self) -> Option<u128> {
        system::plan().map(|plan| plan.id)
    }
    fn set(&self, id: u128) -> bool {
        system::set_plan(id)
    }
    fn has(&self, id: u128) -> bool {
        system::plan_name(id).is_some()
    }
}

/// El cambio de plan de energía. El que había queda apuntado en un archivo, por si el programa se
/// cierra mal, y ese archivo lo tiene cogido quien hizo el cambio: otra ventana no lo toca.
#[derive(Default)]
pub struct Boost<P = Windows> {
    power: P,
    before: Option<(File, PathBuf, u128)>,
}

impl<P: Power> Boost<P> {
    pub fn is_on(&self) -> bool {
        self.before.is_some()
    }

    fn path(folder: &Path) -> PathBuf {
        folder.join("energia.txt")
    }

    /// Pone el de alto rendimiento. No hace nada si no puede apuntar antes el que había.
    pub fn start(&mut self, folder: &Path) -> bool {
        let Some(before) = self.power.now().filter(|now| *now != system::HIGH && !self.is_on()) else {
            return false;
        };
        let path = Self::path(folder);
        let _ = fs::create_dir_all(folder);
        let Ok(mut file) = OpenOptions::new().write(true).create_new(true).share_mode(0).open(&path) else {
            return false;
        };
        let noted = write!(file, "{before:032x}").and_then(|()| file.sync_all()).is_ok();
        if noted && self.power.set(system::HIGH) {
            self.before = Some((file, path, before));
            return true;
        }
        drop(file);
        let _ = fs::remove_file(path);
        false
    }

    /// Vuelve al de antes. Si no se puede, queda apuntado para la próxima vez que se abra.
    pub fn stop(&mut self) {
        if let Some((file, path, before)) = self.before.take()
            && self.give_back(before)
        {
            drop(file);
            let _ = fs::remove_file(path);
        }
    }

    /// Al abrir: si la última vez se cerró mal, lo deja como estaba.
    pub fn recover(&self, folder: &Path) {
        let path = Self::path(folder);
        // Si otra ventana lo está usando, no deja abrirlo.
        let Ok(mut file) = OpenOptions::new().read(true).share_mode(0).open(&path) else { return };
        let mut text = String::new();
        let read = Read::by_ref(&mut file).take(64).read_to_string(&mut text);
        let before = read.ok().and_then(|_| u128::from_str_radix(text.trim(), 16).ok());
        if before.is_none_or(|before| self.give_back(before)) {
            drop(file);
            let _ = fs::remove_file(path);
        }
    }

    /// Si entretanto se eligió otro a mano, ese se queda.
    fn give_back(&self, before: u128) -> bool {
        match self.power.now() {
            // Si el de antes ya no existe, no hay a dónde volver.
            Some(system::HIGH) => self.power.set(before) || !self.power.has(before),
            Some(_) => true,
            None => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{cell::Cell, rc::Rc};

    use super::*;

    #[derive(Clone)]
    struct Fake(Rc<Cell<u128>>);

    impl Power for Fake {
        fn now(&self) -> Option<u128> {
            Some(self.0.get())
        }
        fn set(&self, id: u128) -> bool {
            if self.has(id) {
                self.0.set(id);
            }
            self.has(id)
        }
        fn has(&self, id: u128) -> bool {
            [1, 2, system::HIGH].contains(&id)
        }
    }
    #[test]
    fn avisa_solo_si_hay_otra_tarjeta_claramente_mejor() {
        let cards = [("Intel(R) UHD Graphics".to_owned(), 128 << 20), ("NVIDIA GeForce RTX 5060".to_owned(), 8 << 30)];
        assert_eq!(better_card("Intel(R) UHD Graphics", &cards), Some("NVIDIA GeForce RTX 5060"));
        assert_eq!(better_card("NVIDIA GeForce RTX 5060", &cards), None);
        assert_eq!(better_card("Intel(R) UHD Graphics", &cards[..1]), None);
        // Si no se sabe con cuál dibuja, mejor callar.
        assert_eq!((better_card("", &cards), better_card("Otra", &cards), better_card("x", &[])), (None, None, None));
        let drawing = Drawing { card: "NVIDIA GeForce RTX 5060/PCIe/SSE2".into(), ..Drawing::default() };
        assert_eq!(drawing.card(), "NVIDIA GeForce RTX 5060");
    }

    #[test]
    fn el_plan_vuelve_al_cerrar_y_tambien_si_se_cerro_mal() {
        let folder = std::env::temp_dir().join(format!("haxball-energia-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        let plan = Rc::new(Cell::new(1));
        let boost = || Boost { power: Fake(Rc::clone(&plan)), before: None };
        let mut first = boost();
        assert!(first.start(&folder) && first.is_on());
        assert_eq!(plan.get(), system::HIGH);
        // Otra ventana ni lo repite ni lo deshace.
        assert!(!boost().start(&folder));
        boost().recover(&folder);
        assert_eq!(plan.get(), system::HIGH);
        first.stop();
        assert_eq!(plan.get(), 1);

        // Cerrarse mal es soltar el archivo sin devolver nada.
        assert!(first.start(&folder));
        drop(first);
        assert_eq!(plan.get(), system::HIGH);
        boost().recover(&folder);
        assert_eq!(plan.get(), 1);

        // Lo que se elija a mano mientras tanto manda.
        let mut second = boost();
        assert!(second.start(&folder));
        plan.set(2);
        second.stop();
        assert_eq!(plan.get(), 2);

        // Un archivo estropeado no cambia nada, y se quita.
        fs::write(folder.join("energia.txt"), "ñ").unwrap();
        boost().recover(&folder);
        assert_eq!((plan.get(), fs::read_dir(&folder).unwrap().count()), (2, 0));
        fs::remove_dir(folder).unwrap();
    }
}
