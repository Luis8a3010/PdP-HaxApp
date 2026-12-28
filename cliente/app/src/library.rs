//! Los replays que hay en el disco y lo que se sabe de cada uno. Se leen donde están, sin copiarlos ni moverlos.

use idiomas::t;
use std::{
    collections::{HashMap, HashSet},
    fs::{self, File},
    io::Read,
    ops::ControlFlow,
    panic::{AssertUnwindSafe, catch_unwind},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, Sender, TryRecvError},
    },
    thread::{self, JoinHandle},
    time::{Duration, UNIX_EPOCH},
};

use analisis::{
    extract::{self, Match, extract},
    stats::Stats,
    summary::{Summary, without_warmups},
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::{chat::readable, dates, film::Film, system};

const MAX_BYTES: u64 = 20 << 20;
/// Una carpeta enorme no debe dejar la lista sin fin.
const MAX_FILES: usize = 20_000;
/// Cada cuántos replays nuevos se guarda lo calculado.
const SAVE_EVERY: usize = 25;
const VERSION: u32 = 1;

/// Dónde se buscan replays.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Sources {
    pub folders: Vec<PathBuf>,
    pub files: Vec<PathBuf>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Tape {
    pub path: PathBuf,
    size: u64,
    modified: u64,
    /// SHA-256 del contenido: el mismo replay con dos nombres es uno solo.
    pub id: String,
    /// Cuándo se grabó, en la hora de aquí.
    pub date: i64,
    /// El archivo, sin su extensión.
    pub name: String,
    /// La sala, si el nombre del archivo la dice.
    pub room: String,
    /// Lo que se sacó de él, o por qué no se pudo.
    pub content: Result<Arc<Summary>, String>,
    /// El fallo puede ser pasajero: no se guarda.
    passing: bool,
}

/// Un archivo encontrado, antes de abrirlo.
#[derive(Debug, Clone)]
struct Found {
    path: PathBuf,
    size: u64,
    modified: u64,
    date: i64,
    name: String,
    room: String,
}

impl Found {
    fn new(path: PathBuf) -> Option<Self> {
        let is_replay = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("hbr2"));
        let about = fs::metadata(&path).ok().filter(|about| is_replay && about.is_file())?;
        let modified = about.modified().ok()?;
        let name = path.file_stem()?.to_str()?;
        let dated = dates::from_name(name);
        // Solo las grabaciones de esta app empiezan por la fecha y siguen con la sala.
        let own = dated.filter(|_| name.starts_with(|c: char| c.is_ascii_digit()));
        let room = own.map_or("", |(_, rest)| rest.trim_start_matches(|c: char| c.is_ascii_digit()).trim());
        Some(Self {
            size: about.len(),
            modified: modified.duration_since(UNIX_EPOCH).map_or(0, |since| since.as_millis() as u64),
            date: dated.map_or_else(|| system::local(modified), |(date, _)| date),
            name: readable(name),
            room: readable(room),
            path,
        })
    }

    fn with(self, id: String, content: Result<Arc<Summary>, String>, passing: bool) -> Tape {
        let Self { path, size, modified, date, name, room } = self;
        Tape { path, size, modified, id, date, name, room, content, passing }
    }
}

/// Lo que hay en el disco, primero lo más nuevo.
fn find(sources: &Sources) -> Vec<Found> {
    let inside = |folder: &PathBuf| fs::read_dir(folder).into_iter().flatten().flatten().map(|file| file.path());
    let paths = sources.folders.iter().flat_map(inside).chain(sources.files.iter().cloned());
    let mut seen = HashSet::new();
    let mut found: Vec<_> =
        paths.filter(|path| seen.insert(path.clone())).filter_map(Found::new).take(MAX_FILES).collect();
    found.sort_by(|a, b| b.date.cmp(&a.date).then_with(|| a.path.cmp(&b.path)));
    found
}

fn read(path: &Path) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    let file = File::open(path).and_then(|file| file.take(MAX_BYTES + 1).read_to_end(&mut bytes));
    match file {
        Err(error) => Err(format!("No se pudo leer: {error}")),
        Ok(size) if size as u64 > MAX_BYTES => Err("El archivo supera los 20 MB".into()),
        Ok(_) => Ok(bytes),
    }
}

fn hash(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Saca las partidas. Un fallo del programa con un archivo raro no debe parar a los demás.
fn matches(bytes: &[u8], signals: &Signals) -> Result<Vec<Match>, extract::Error> {
    let work = || extract(bytes, |_| signals.go_on());
    catch_unwind(AssertUnwindSafe(work)).unwrap_or(Err(extract::Error::Replay(replays::Error::Invalid)))
}

/// Lo que la ventana le dice al hilo mientras trabaja.
#[derive(Debug, Clone, Default)]
struct Signals {
    cancel: Arc<AtomicBool>,
    /// Se está jugando: el procesador es para la partida.
    hold: Arc<AtomicBool>,
}

impl Signals {
    /// Espera si hace falta. Se corta si ya no interesa.
    fn go_on(&self) -> ControlFlow<()> {
        loop {
            if self.cancel.load(Ordering::Relaxed) {
                return ControlFlow::Break(());
            }
            if !self.hold.load(Ordering::Relaxed) {
                return ControlFlow::Continue(());
            }
            thread::sleep(Duration::from_millis(100));
        }
    }
}

enum News {
    /// Lo que ya se sabía, y cuántos quedan por mirar.
    Start(Vec<Tape>, usize),
    Tape(Box<Tape>),
}

fn load(cache: &Path) -> HashMap<PathBuf, Value> {
    let text = fs::read_to_string(cache).unwrap_or_default();
    let mut all: Value = serde_json::from_str(&text).unwrap_or_default();
    if all["version"] != VERSION {
        return HashMap::new();
    }
    let Value::Array(list) = all["replays"].take() else { return HashMap::new() };
    list.into_iter().filter_map(|tape| Some((PathBuf::from(tape["ruta"].as_str()?), tape))).collect()
}

/// Lo guardado de un archivo, si sigue siendo el mismo y se entiende.
fn known(found: &Found, saved: &Value) -> Option<Tape> {
    if saved["tamano"] != found.size || saved["modificado"] != found.modified {
        return None;
    }
    let id = saved["id"].as_str().filter(|id| id.len() == 64)?;
    let content = match saved["error"].as_str() {
        Some(error) => Err(error.chars().take(200).collect()),
        None => Ok(Arc::new(Summary::from_json(&saved["resumen"])?)),
    };
    Some(found.clone().with(id.into(), content, false))
}

fn save(cache: &Path, tapes: &[Tape]) {
    let tape = |tape: &Tape| {
        let mut value =
            json!({ "ruta": tape.path.to_str()?, "tamano": tape.size, "modificado": tape.modified, "id": tape.id });
        match &tape.content {
            Ok(summary) => value["resumen"] = summary.to_json(),
            Err(error) => value["error"] = error.as_str().into(),
        }
        Some(value)
    };
    let list: Vec<_> = tapes.iter().filter(|tape| !tape.passing).filter_map(tape).collect();
    let text = json!({ "version": VERSION, "replays": list }).to_string();
    // Si no se puede guardar, se volverá a calcular.
    let draft = cache.with_extension("nuevo");
    if cache.parent().is_some_and(|folder| fs::create_dir_all(folder).is_ok()) && fs::write(&draft, text).is_ok() {
        let _ = fs::rename(draft, cache);
    }
}

fn scan(sources: &Sources, cache: Option<&Path>, signals: &Signals, tell: impl Fn(News)) {
    let mut saved = cache.map(load).unwrap_or_default();
    let before = saved.len();
    let (mut tapes, mut pending) = (Vec::new(), Vec::new());
    for found in find(sources) {
        match saved.remove(&found.path).and_then(|saved| known(&found, &saved)) {
            Some(tape) => tapes.push(tape),
            None => pending.push(found),
        }
    }
    drop(saved);
    let mut changed = tapes.len() != before;
    tell(News::Start(tapes.clone(), pending.len()));
    let mut done: HashMap<String, Result<Arc<Summary>, String>> =
        tapes.iter().map(|tape| (tape.id.clone(), tape.content.clone())).collect();
    for (i, found) in pending.into_iter().enumerate() {
        if signals.go_on().is_break() {
            break;
        }
        let tape = match read(&found.path) {
            // Sin leerlo entero no hay huella: vale la ruta, que tampoco se repite.
            Err(problem) => {
                let id = hash(found.path.as_os_str().as_encoded_bytes());
                found.with(id, Err(problem), true)
            }
            Ok(bytes) => {
                let id = hash(&bytes);
                let content = match done.get(&id) {
                    Some(content) => content.clone(),
                    None => match matches(&bytes, signals) {
                        Err(extract::Error::Cancelled) => break,
                        Err(error) => Err(error.to_string()),
                        Ok(matches) => Ok(Arc::new(Summary::of(&matches))),
                    },
                };
                done.insert(id.clone(), content.clone());
                found.with(id, content, false)
            }
        };
        tapes.push(tape.clone());
        tell(News::Tape(Box::new(tape)));
        changed = true;
        if let (true, Some(cache)) = ((i + 1).is_multiple_of(SAVE_EVERY), cache) {
            save(cache, &tapes);
            changed = false;
        }
    }
    if let (true, Some(cache)) = (changed, cache) {
        save(cache, &tapes);
    }
}

/// Avisa a la ventana de que hay algo nuevo que mirar.
type Wake = Arc<dyn Fn() + Send + Sync>;

struct Work {
    news: Receiver<News>,
    signals: Signals,
    thread: JoinHandle<()>,
}

#[derive(Default)]
pub struct Library {
    /// `None` en las pruebas en salas locales: no se guarda nada.
    cache: Option<PathBuf>,
    sources: Sources,
    /// Sin repetidos y primero lo más nuevo.
    tapes: Vec<Tape>,
    hold: Arc<AtomicBool>,
    work: Option<Work>,
    /// Cuántos quedaban por mirar al empezar, y cuántos se han mirado.
    pending: (usize, usize),
    /// Cambia cada vez que cambia la lista.
    pub version: u64,
}

impl Library {
    pub fn new(cache: Option<PathBuf>) -> Self {
        Self { cache, ..Self::default() }
    }

    pub fn tapes(&self) -> &[Tape] {
        &self.tapes
    }

    /// Cuántos se han mirado y cuántos hay que mirar, mientras se trabaja.
    pub fn progress(&self) -> Option<(usize, usize)> {
        let (total, done) = self.pending;
        (self.work.is_some() && total > 0).then_some((done, total))
    }

    /// Todavía no se sabe ni lo que hay.
    pub fn is_starting(&self) -> bool {
        self.work.is_some() && self.version == 0
    }

    pub fn hold(&self, hold: bool) {
        self.hold.store(hold, Ordering::Relaxed);
    }

    /// Mira otra vez el disco.
    pub fn scan(&mut self, sources: Sources, wake: Wake) {
        let before = self.work.take().map(|work| {
            work.signals.cancel.store(true, Ordering::Relaxed);
            work.thread
        });
        self.sources = sources.clone();
        let signals = Signals { hold: Arc::clone(&self.hold), ..Signals::default() };
        let (sender, news): (Sender<News>, _) = mpsc::channel();
        let (cache, inside) = (self.cache.clone(), signals.clone());
        let thread = thread::spawn(move || {
            // El anterior guarda primero lo que llevaba.
            if let Some(before) = before {
                let _ = before.join();
            }
            scan(&sources, cache.as_deref(), &inside, |news| {
                let _ = sender.send(news);
                wake();
            });
            drop(sender);
            wake();
        });
        self.work = Some(Work { news, signals, thread });
        self.pending = (0, 0);
    }

    pub fn is_watching(&self, sources: &Sources) -> bool {
        self.sources == *sources
    }

    pub fn receive(&mut self) {
        let Some(work) = &self.work else { return };
        let mut changed = false;
        let over = loop {
            match work.news.try_recv() {
                Ok(News::Start(tapes, pending)) => (self.tapes, self.pending, changed) = (tapes, (pending, 0), true),
                Ok(News::Tape(tape)) => {
                    self.tapes.push(*tape);
                    self.pending.1 += 1;
                    changed = true;
                }
                Err(TryRecvError::Empty) => break false,
                Err(TryRecvError::Disconnected) => break true,
            }
        };
        if over {
            self.work = None;
        }
        if changed {
            self.tapes.sort_by(|a, b| b.date.cmp(&a.date).then_with(|| a.path.cmp(&b.path)));
            let mut seen = HashSet::new();
            self.tapes.retain(|tape| seen.insert(tape.id.clone()));
            self.version += 1;
        }
    }

    /// Deja de trabajar y espera a que lo calculado esté en el disco.
    pub fn close(&mut self) {
        if let Some(work) = self.work.take() {
            work.signals.cancel.store(true, Ordering::Relaxed);
            let _ = work.thread.join();
        }
    }
}

/// Una partida lista para verla.
pub struct Opened {
    pub game: Match,
    /// `None` si el mapa no permite calcularlas.
    pub stats: Option<Stats>,
    pub film: Film,
}

/// Una partida que se está abriendo en otro hilo.
pub struct Opening {
    answer: Receiver<Result<Box<Opened>, String>>,
    cancel: Arc<AtomicBool>,
}

impl Drop for Opening {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

impl Opening {
    /// `index` es la posición de la partida en el resumen del replay.
    pub fn new(path: PathBuf, index: usize, wake: Wake) -> Self {
        let (sender, answer) = mpsc::channel();
        let signals = Signals::default();
        let cancel = Arc::clone(&signals.cancel);
        thread::spawn(move || {
            let work = AssertUnwindSafe(|| open(&path, index, &signals));
            let opened = catch_unwind(work).unwrap_or_else(|_| Err(t("No se pudo abrir esta partida").into()));
            let _ = sender.send(opened.map(Box::new));
            wake();
        });
        Self { answer, cancel }
    }

    pub fn poll(&self) -> Option<Result<Box<Opened>, String>> {
        match self.answer.try_recv() {
            Ok(opened) => Some(opened),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Err(t("No se pudo abrir esta partida").into())),
        }
    }
}

fn open(path: &Path, index: usize, signals: &Signals) -> Result<Opened, String> {
    let bytes = read(path)?;
    let matches = matches(&bytes, signals).map_err(|error| error.to_string())?;
    let start = without_warmups(&matches).get(index).map(|game| game.start);
    let game = matches.into_iter().find(|game| Some(game.start) == start);
    let game = game.ok_or(t("El replay ha cambiado y esta partida ya no está"))?;
    let film = Film::open(&bytes, &game).map_err(|error| error.to_string())?;
    Ok(Opened { stats: Stats::of(&game), film, game })
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!("haxball-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }

        fn put(&self, name: &str, bytes: &[u8]) -> PathBuf {
            let path = self.0.join(name);
            fs::write(&path, bytes).unwrap();
            path
        }

        fn cache(&self) -> PathBuf {
            self.0.join("datos/analisis.json")
        }

        fn sources(&self) -> Sources {
            Sources { folders: vec![self.0.clone(), self.0.join("no-existe")], files: Vec::new() }
        }

        /// Lo que queda en la lista, y cuántos ha habido que mirar.
        fn list(&self) -> (Vec<Tape>, usize) {
            let mut library = Library::new(Some(self.cache()));
            library.scan(self.sources(), Arc::new(|| ()));
            while library.work.is_some() {
                library.receive();
                thread::sleep(Duration::from_millis(1));
            }
            (library.tapes, library.pending.0)
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn sample(name: &str) -> Vec<u8> {
        fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("../pruebas").join(name)).unwrap()
    }

    #[test]
    fn un_replay_danado_se_marca_y_no_detiene_a_los_demas() {
        let folder = Folder::new("danados");
        folder.put("2026-01-02 10h00m00 Sala ñ.hbr2", &sample("propio-0.hbr2"));
        folder.put("HBReplay-2026-01-01-10h00m.HBR2", &sample("propio-1.hbr2"));
        folder.put("2025-01-01 10h00m00.hbr2", b"roto");
        folder.put("2024-01-01 10h00m00.hbr2", &vec![0; MAX_BYTES as usize + 1]);
        folder.put("nota.txt", b"ajena");
        let (tapes, looked) = folder.list();
        assert_eq!((tapes.len(), looked), (4, 4));
        assert_eq!((tapes[0].room.as_str(), tapes[1].room.as_str()), ("Sala ñ", ""));
        assert!(tapes[..2].iter().all(|tape| tape.content.as_ref().is_ok_and(|s| !s.matches.is_empty())));
        assert_eq!(tapes[2].content, Err("No es un replay válido".into()));
        assert_eq!(tapes[3].content, Err("El archivo supera los 20 MB".into()));
    }

    #[test]
    fn el_mismo_replay_sale_una_vez_y_no_se_recalcula() {
        let folder = Folder::new("repetidos");
        let first = folder.put("a.hbr2", &sample("propio-0.hbr2"));
        folder.put("b.hbr2", &sample("propio-0.hbr2"));
        let (tapes, looked) = folder.list();
        assert_eq!((tapes.len(), looked), (1, 2));
        let (again, looked) = folder.list();
        assert_eq!((again, looked), (tapes, 0));
        // Si el archivo cambia, lo guardado ya no vale. Si desaparece, no sale.
        fs::write(&first, sample("mapa-0.hbr2")).unwrap();
        assert_eq!((folder.list().0.len(), folder.list().1), (2, 0));
        fs::remove_file(&first).unwrap();
        assert_eq!(folder.list().0.len(), 1);
    }

    #[test]
    fn un_indice_estropeado_se_rehace() {
        let folder = Folder::new("indice");
        folder.put("a.hbr2", &sample("propio-0.hbr2"));
        let (tapes, _) = folder.list();
        let good = fs::read_to_string(folder.cache()).unwrap();
        for bad in [
            String::new(),
            "[]".into(),
            good[..good.len() / 2].into(),
            good.replace("\"version\":1", "\"version\":0"),
            good.replace("\"minutes\":", "\"minutos\":"),
            r#"{"version":1,"replays":[1,{"ruta":2},{"ruta":"x"}]}"#.into(),
        ] {
            fs::write(folder.cache(), bad).unwrap();
            assert_eq!(folder.list(), (tapes.clone(), 1));
        }
        assert_eq!(fs::read_to_string(folder.cache()).unwrap(), good);
    }

    #[test]
    fn espera_durante_una_partida_y_se_puede_cancelar() {
        let folder = Folder::new("espera");
        folder.put("a.hbr2", &sample("propio-0.hbr2"));
        let mut library = Library::new(Some(folder.cache()));
        library.hold(true);
        library.scan(folder.sources(), Arc::new(|| ()));
        thread::sleep(Duration::from_millis(250));
        library.receive();
        assert_eq!((library.tapes().len(), library.progress()), (0, Some((0, 1))));
        library.close();
        assert!(library.progress().is_none() && library.tapes().is_empty());
    }

    #[test]
    fn abre_la_partida_pedida() {
        let folder = Folder::new("abrir");
        let path = folder.put("a.hbr2", &sample("propio-0.hbr2"));
        let signals = Signals::default();
        let opened = open(&path, 0, &signals).unwrap();
        assert_eq!(opened.film.start, opened.game.start + 1);
        assert!((opened.game.end - 1..=opened.game.end).contains(&opened.film.end));
        assert!(open(&path, 99, &signals).is_err());
        assert!(open(&folder.0.join("no.hbr2"), 0, &signals).is_err());
    }
}
