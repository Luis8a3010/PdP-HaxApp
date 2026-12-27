//! Bajar la música en los goles. El volumen de otro programa se deja siempre como estaba: antes de
//! tocarlo queda apuntado en un archivo, por si este se cierra mal. Mientras hay algo apuntado, el
//! archivo es de quien lo escribió, y otra ventana no toca nada.

use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Seek, Write},
    os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

/// Los volúmenes de los demás programas. Las pruebas usan unos de mentira.
pub trait Volumes {
    /// Nada si ese programa ya no está.
    fn get(&mut self, id: &str) -> Option<f32>;
    fn set(&mut self, id: &str, volume: f32) -> bool;
}

/// A cuánto baja, de lo que hubiera.
const LOW: f32 = 0.3;
const HOLD: Duration = Duration::from_millis(3500);
/// Segundos en bajar y en volver.
const DOWN: f32 = 0.25;
const UP: f32 = 1.2;
/// Windows redondea lo que se le pide.
const CLOSE: f32 = 0.02;
const MAX_NOTES: usize = 40;

struct Note {
    id: String,
    before: f32,
    /// Lo último que se puso. Si hay otra cosa, alguien lo ha cambiado a mano.
    set: f32,
}

pub struct Duck {
    /// 1 es sin bajar.
    level: f32,
    until: Option<Instant>,
    last: Option<Instant>,
    path: Option<PathBuf>,
    file: Option<File>,
    live: Vec<Note>,
    /// Lo que no se pudo devolver porque el programa ya no estaba. Se devuelve cuando vuelva.
    owed: Vec<(String, f32)>,
}

fn parse(text: &str) -> Vec<(String, f32)> {
    let line = |line: &str| {
        let (before, id) = line.split_once('\t')?;
        let before: f32 = before.parse().ok()?;
        (!id.is_empty() && (0.0..=1.0).contains(&before)).then(|| (id.to_owned(), before))
    };
    text.lines().filter_map(line).take(MAX_NOTES).collect()
}

impl Duck {
    /// Si la última vez se cerró mal, recoge lo que quedó por devolver.
    pub fn new(folder: Option<&Path>) -> Self {
        let path = folder.map(|folder| folder.join("volumen.txt"));
        let mut duck =
            Self { level: 1.0, until: None, last: None, path, file: None, live: Vec::new(), owed: Vec::new() };
        if let Some(path) = &duck.path
            && let Ok(mut file) = OpenOptions::new().read(true).write(true).share_mode(0).open(path)
        {
            let mut text = String::new();
            let read = Read::by_ref(&mut file).take(64 << 10).read_to_string(&mut text);
            duck.owed = read.map(|_| parse(&text)).unwrap_or_default();
            duck.file = Some(file);
            duck.write();
        }
        duck
    }

    pub fn level(&self) -> f32 {
        self.level
    }

    /// Está bajando, bajada o volviendo.
    pub fn is_active(&self) -> bool {
        self.until.is_some()
    }

    pub fn owes(&self) -> bool {
        !self.owed.is_empty()
    }

    /// Apunta lo que hay por devolver. Sin nada, quita el archivo.
    fn write(&mut self) -> bool {
        let Some(path) = &self.path else { return false };
        if self.live.is_empty() && self.owed.is_empty() {
            if self.file.take().is_some() {
                let _ = fs::remove_file(path);
            }
            return true;
        }
        if self.file.is_none() {
            let _ = path.parent().map(fs::create_dir_all);
            self.file = OpenOptions::new().write(true).create_new(true).share_mode(0).open(path).ok();
        }
        let Some(file) = &mut self.file else { return false };
        let live = self.live.iter().map(|note| (&note.id, note.before));
        let all = live.chain(self.owed.iter().map(|(id, before)| (id, *before)));
        let text: String = all.map(|(id, before)| format!("{before}\t{id}\n")).collect();
        file.rewind().and_then(|()| file.set_len(0)).and_then(|()| file.write_all(text.as_bytes())).is_ok()
            && file.sync_all().is_ok()
    }

    /// Ha habido un gol. `ids` son los volúmenes del programa que suena.
    pub fn goal(&mut self, now: Instant, ids: &[String], volumes: &mut impl Volumes) {
        self.settle(volumes);
        if self.until.is_none() {
            self.last = Some(now);
        }
        self.until = Some(now + HOLD);
        let known = self.live.len();
        for id in ids {
            let used = self.live.iter().any(|note| note.id == *id) || self.owed.iter().any(|(owed, _)| owed == id);
            if used || id.contains(char::is_control) || self.live.len() + self.owed.len() >= MAX_NOTES {
                continue;
            }
            if let Some(before) = volumes.get(id).filter(|before| *before > CLOSE) {
                self.live.push(Note { id: id.clone(), before, set: before });
            }
        }
        // Lo que no se puede apuntar no se toca.
        if self.live.len() > known && !self.write() {
            self.live.truncate(known);
        }
    }

    /// Un paso más del cambio.
    pub fn step(&mut self, now: Instant, volumes: &mut impl Volumes) {
        let Some(until) = self.until else { return };
        let passed = self.last.replace(now).map_or(0.0, |last| now.saturating_duration_since(last).as_secs_f32());
        let range = 1.0 - LOW;
        self.level = if now < until {
            (self.level - passed / DOWN * range).max(LOW)
        } else {
            (self.level + passed / UP * range).min(1.0)
        };
        let done = now >= until && self.level >= 1.0;
        self.apply(volumes);
        if done {
            self.finish();
        }
    }

    fn apply(&mut self, volumes: &mut impl Volumes) {
        let (level, count) = (self.level, self.live.len());
        let mut owed = Vec::new();
        self.live.retain_mut(|note| {
            let wanted = note.before * level;
            match volumes.get(&note.id) {
                Some(now) if (now - note.set).abs() > CLOSE => false,
                Some(_) if (wanted - note.set).abs() < f32::EPSILON => true,
                Some(_) if volumes.set(&note.id, wanted) => {
                    note.set = wanted;
                    true
                }
                _ => {
                    owed.push((note.id.clone(), note.before));
                    false
                }
            }
        });
        self.owed.append(&mut owed);
        if self.live.len() != count {
            self.write();
        }
    }

    fn finish(&mut self) {
        (self.until, self.last, self.level) = (None, None, 1.0);
        self.live.clear();
        self.write();
    }

    /// Devuelve lo que se debía a los programas que han vuelto.
    pub fn settle(&mut self, volumes: &mut impl Volumes) {
        let count = self.owed.len();
        self.owed.retain(|(id, before)| {
            let Some(now) = volumes.get(id) else { return true };
            // Fuera de ahí ya lo ha cambiado alguien, y se queda como lo dejó.
            let ours = now >= before * LOW - CLOSE && now < before - f32::EPSILON;
            ours && !volumes.set(id, *before)
        });
        if self.owed.len() != count {
            self.write();
        }
    }

    /// Al cerrar: todo vuelve ya a su sitio.
    pub fn stop(&mut self, volumes: &mut impl Volumes) {
        self.level = 1.0;
        self.apply(volumes);
        self.finish();
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    #[derive(Default)]
    struct Fake(HashMap<String, f32>);

    impl Fake {
        fn new(volume: f32) -> Self {
            Self([("spotify".to_owned(), volume), ("discord".to_owned(), 0.9)].into())
        }
        fn spotify(&self) -> f32 {
            self.0["spotify"]
        }
    }

    impl Volumes for Fake {
        fn get(&mut self, id: &str) -> Option<f32> {
            self.0.get(id).copied()
        }
        fn set(&mut self, id: &str, volume: f32) -> bool {
            self.0.get_mut(id).map(|now| *now = volume).is_some()
        }
    }

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let folder = std::env::temp_dir().join(format!("haxball-volumen-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&folder);
            fs::create_dir_all(&folder).unwrap();
            Self(folder)
        }
        fn noted(&self) -> bool {
            self.0.join("volumen.txt").exists()
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn run(duck: &mut Duck, volumes: &mut Fake, from: Instant, ms: std::ops::Range<u64>) {
        for ms in ms.step_by(30) {
            duck.step(from + Duration::from_millis(ms), volumes);
        }
    }

    fn ids() -> Vec<String> {
        vec!["spotify".into()]
    }

    #[test]
    fn baja_en_el_gol_y_vuelve_exactamente_a_lo_que_habia() {
        let (folder, start) = (Folder::new("vuelve"), Instant::now());
        let (mut duck, mut volumes) = (Duck::new(Some(&folder.0)), Fake::new(0.73));
        duck.goal(start, &ids(), &mut volumes);
        run(&mut duck, &mut volumes, start, 0..1000);
        assert!((volumes.spotify() - 0.73 * LOW).abs() < 0.001 && folder.noted());
        // Otro gol antes de acabar la alarga, y no toma lo bajado por lo que había.
        duck.goal(start + Duration::from_millis(3000), &ids(), &mut volumes);
        run(&mut duck, &mut volumes, start, 3000..6000);
        assert!((volumes.spotify() - 0.73 * LOW).abs() < 0.001);
        run(&mut duck, &mut volumes, start, 6000..9000);
        assert_eq!((volumes.spotify(), volumes.0["discord"], duck.level()), (0.73, 0.9, 1.0));
        assert!(!duck.is_active() && !folder.noted());
    }

    #[test]
    fn si_se_cambia_a_mano_se_queda_asi() {
        let (folder, start) = (Folder::new("mano"), Instant::now());
        let (mut duck, mut volumes) = (Duck::new(Some(&folder.0)), Fake::new(0.8));
        duck.goal(start, &ids(), &mut volumes);
        run(&mut duck, &mut volumes, start, 0..1000);
        volumes.set("spotify", 0.5);
        run(&mut duck, &mut volumes, start, 1000..8000);
        assert_eq!(volumes.spotify(), 0.5);
        assert!(!folder.noted());
    }

    #[test]
    fn al_cerrar_en_pleno_gol_vuelve_en_el_acto() {
        let (folder, start) = (Folder::new("cerrar"), Instant::now());
        let (mut duck, mut volumes) = (Duck::new(Some(&folder.0)), Fake::new(0.8));
        duck.goal(start, &ids(), &mut volumes);
        run(&mut duck, &mut volumes, start, 0..500);
        duck.stop(&mut volumes);
        assert_eq!((volumes.spotify(), folder.noted()), (0.8, false));
    }

    #[test]
    fn tras_un_cierre_malo_vuelve_al_abrir_y_otra_ventana_no_estorba() {
        let (folder, start) = (Folder::new("malo"), Instant::now());
        let (mut duck, mut volumes) = (Duck::new(Some(&folder.0)), Fake::new(0.8));
        duck.goal(start, &ids(), &mut volumes);
        run(&mut duck, &mut volumes, start, 0..1000);
        // Otra ventana, con esta todavía abierta: ni devuelve ni baja nada.
        let low = volumes.spotify();
        let mut other = Duck::new(Some(&folder.0));
        other.goal(start, &ids(), &mut volumes);
        run(&mut other, &mut volumes, start, 0..1000);
        assert_eq!((other.owes(), volumes.spotify()), (false, low));
        drop((duck, other));

        let mut next = Duck::new(Some(&folder.0));
        let mut closed = Fake::default();
        next.settle(&mut closed);
        assert!(next.owes() && folder.noted(), "el programa no está: se sigue debiendo");
        next.settle(&mut volumes);
        assert_eq!((volumes.spotify(), next.owes(), folder.noted()), (0.8, false, false));
    }

    #[test]
    fn si_el_programa_se_cierra_estando_bajo_se_le_devuelve_cuando_vuelve() {
        let (folder, start) = (Folder::new("vuelto"), Instant::now());
        let (mut duck, mut volumes) = (Duck::new(Some(&folder.0)), Fake::new(0.8));
        duck.goal(start, &ids(), &mut volumes);
        run(&mut duck, &mut volumes, start, 0..1000);
        let low = volumes.0.remove("spotify").unwrap();
        run(&mut duck, &mut volumes, start, 1000..8000);
        assert!(duck.owes() && !duck.is_active() && folder.noted());
        // Windows recuerda el volumen de cada programa: vuelve bajo.
        volumes.0.insert("spotify".into(), low);
        duck.settle(&mut volumes);
        assert_eq!((volumes.spotify(), folder.noted()), (0.8, false));
    }

    #[test]
    fn lo_que_no_se_puede_apuntar_no_se_toca() {
        let (mut duck, mut volumes, start) = (Duck::new(None), Fake::new(0.8), Instant::now());
        duck.goal(start, &ids(), &mut volumes);
        run(&mut duck, &mut volumes, start, 0..1000);
        // La música propia sí baja: no hay nada que devolver.
        assert_eq!((volumes.spotify(), duck.level()), (0.8, LOW));
    }

    #[test]
    fn un_archivo_estropeado_no_cambia_ningun_volumen() {
        assert_eq!(parse("hola\n2\tspotify\nNaN\tx\n0.5\t\n0.5\tbien\n"), [("bien".to_owned(), 0.5)]);
    }
}
