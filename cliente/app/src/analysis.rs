//! Análisis: las partidas de los replays, cómo cambia el jugador de una a otra y qué puede mejorar.

mod charts;
mod game;

use idiomas::{Language, t, tr};
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        mpsc::{self, Receiver, TryRecvError},
    },
    thread,
};

use analisis::{
    evolution::{Entry, Metric, Mode, MyMatch, Trend, accuracy, modes, my_match, same_nick, total_checks, trend},
    summary::Checks,
    tips::Rule,
};
use egui::{
    Align, Color32, ComboBox, Key, Layout, Rect, RichText, Role, ScrollArea, Sense, TextEdit, Ui, UiBuilder,
    WidgetInfo, pos2, vec2 as size,
};

use crate::{
    chat::{plain, readable},
    clean::{self, BAD, DIM, GOOD, Plan, QUIET, clipped, strong, tapped, text, wide, word},
    dates, encore,
    library::{Library, Sources, Tape},
    options::{self, action},
    recordings,
    settings::Settings,
    system,
};
use charts::Point;
pub use game::TABS as GAME_TABS;
use game::Viewer;

pub const TABS: [&str; 5] = ["Partidas", "Clips", "Evolución", "Consejos", "Abrir replay"];
const ROW: f32 = 76.0;

/// Lo que se puede seguir: las cuentas del análisis y el acierto de pases.
const MEASURES: [(Option<Metric>, &str); 7] = [
    (None, "Acierto"),
    (Some(Metric::Goals), "Goles"),
    (Some(Metric::Assists), "Asistencias"),
    (Some(Metric::Shots), "Tiros"),
    (Some(Metric::Passes), "Pases"),
    (Some(Metric::Losses), "Pérdidas"),
    (Some(Metric::Saves), "Atajadas"),
];

/// Un número con un decimal, como se escribe aquí.
fn decimal(value: f64) -> String {
    idiomas::decimal(value, 1)
}

fn percent(share: f64) -> String {
    tr!("{} %", format_args!("{:.0}", share * 100.0))
}

fn value(game: &MyMatch, measure: Option<Metric>) -> Option<f64> {
    measure.map_or_else(|| game.accuracy(), |metric| game.values[metric as usize])
}

/// Con el porcentaje cuentan todos los pases por igual, y con lo demás, los minutos.
fn mean<'a>(games: impl Iterator<Item = &'a MyMatch> + Clone, measure: Option<Metric>) -> Option<f64> {
    let total = |metric: Metric| games.clone().filter_map(|g| g.counts[metric as usize]).map(f64::from).sum::<f64>();
    let Some(metric) = measure else { return accuracy(total(Metric::Passes), total(Metric::Losses)) };
    let minutes: f64 = games.clone().filter(|g| g.counts[metric as usize].is_some()).map(|g| g.minutes).sum();
    (minutes > 0.0).then(|| total(metric) / minutes * 10.0)
}

fn show_value(value: f64, measure: Option<Metric>) -> String {
    if measure.is_some() { decimal(value) } else { percent(value) }
}

/// Lo que más se repite, si se repite bastante.
fn worst(checks: &Checks) -> Option<(Rule, u32, u32)> {
    let found = Rule::ALL
        .into_iter()
        .zip(checks)
        .filter_map(|(rule, check)| Some((rule, check.as_ref()?.0, check.as_ref()?.1)));
    let share = |(_, cases, chances): &(Rule, u32, u32)| f64::from(*cases) / f64::from(*chances).max(1.0);
    found
        .filter(|(rule, cases, chances)| rule.is_common(*cases as usize, *chances as usize))
        .max_by(|a, b| share(a).total_cmp(&share(b)))
}

fn mode_name(mode: &Mode) -> String {
    tr!("{}, {} contra {}", map_name(&mode.stadium), mode.size, mode.size)
}

fn map_name(stadium: &str) -> String {
    let name = readable(stadium);
    if name.trim().is_empty() { t("Mapa sin nombre").into() } else { name.trim().into() }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Outcome {
    Won,
    Lost,
    Drawn,
    /// Falta el principio o el final: no se sabe cómo acabó.
    Partial,
}

impl Outcome {
    fn of(game: &MyMatch) -> Self {
        match game.own.cmp(&game.rival) {
            _ if game.partial => Self::Partial,
            std::cmp::Ordering::Greater => Self::Won,
            std::cmp::Ordering::Less => Self::Lost,
            std::cmp::Ordering::Equal => Self::Drawn,
        }
    }

    fn label(self) -> (&'static str, Color32) {
        match self {
            Self::Won => (t("Victoria"), GOOD),
            Self::Lost => (t("Derrota"), BAD),
            Self::Drawn => (t("Empate"), QUIET),
            Self::Partial => (t("Incompleta"), DIM),
        }
    }

    fn headline(self, own: i32, rival: i32) -> String {
        match self {
            Self::Won => tr!("Ganaste {}-{}", own, rival),
            Self::Lost => tr!("Perdiste {}-{}", own, rival),
            Self::Drawn => tr!("Empataste {}-{}", own, rival),
            Self::Partial => tr!("Ibas {}-{}", own, rival),
        }
    }
}

/// Lo que hizo, dicho con palabras.
fn deeds(game: &MyMatch) -> String {
    let count = |metric: Metric| game.counts[metric as usize].unwrap_or(0);
    let some = |n: u32, one: &str, many: &str| match n {
        0 => None,
        1 => Some(one.to_owned()),
        2..=9 => {
            let words = [t("dos"), t("tres"), t("cuatro"), t("cinco"), t("seis"), t("siete"), t("ocho"), t("nueve")];
            Some(format!("{} {many}", words[n as usize - 2]))
        }
        _ => Some(format!("{n} {many}")),
    };
    let goals = some(count(Metric::Goals), t("un gol"), t("goles")).map(|goals| tr!("marcaste {}", goals));
    let assists = some(count(Metric::Assists), t("una asistencia"), t("asistencias")).map(|n| tr!("diste {}", n));
    let saves = some(count(Metric::Saves), t("un tiro"), t("tiros")).map(|saves| tr!("paraste {}", saves));
    let all: Vec<_> = [goals, assists, saves].into_iter().flatten().collect();
    let said = match all.as_slice() {
        [] => return tr!("Jugaste {} minutos.", format_args!("{:.0}", game.minutes.max(1.0))),
        [one] => one.clone(),
        [most @ .., last] => tr!("{} y {}", most.join(", "), last),
    };
    let first = said.chars().next().map_or(String::new(), |c| c.to_uppercase().collect());
    format!("{first}{}.", said.chars().skip(1).collect::<String>())
}

/// Una línea de la lista: una partida, o un replay del que no se pudo sacar ninguna.
struct Row {
    path: PathBuf,
    /// Posición de la partida en su replay.
    index: Option<usize>,
    date: i64,
    title: String,
    map: String,
    score: (i32, i32),
    minutes: f64,
    size: u32,
    /// Falta el principio o el final.
    partial: bool,
    mine: Option<MyMatch>,
    /// Dicho en una palabra y entero.
    problem: Option<(&'static str, String)>,
    search: String,
}

/// Lo que se enseña de la biblioteca. Se rehace solo si cambia algo.
#[derive(Default)]
struct View {
    /// Con qué se hizo: la biblioteca, sus nicks y el idioma.
    made: Option<(u64, Vec<String>, Language)>,
    /// Primero lo más nuevo.
    rows: Vec<Row>,
    /// Las que se pueden comparar, de la más antigua a la más nueva.
    mine: Vec<MyMatch>,
    /// Nicks parecidos a los suyos que salen en los replays.
    alike: Vec<String>,
}

impl View {
    fn new(tapes: &[Tape], nicks: &[String]) -> Self {
        let mut rows = Vec::new();
        for tape in tapes {
            let row = |title: &str, map: String| Row {
                path: tape.path.clone(),
                index: None,
                date: tape.date,
                title: title.to_owned(),
                map,
                score: (0, 0),
                minutes: 0.0,
                size: 0,
                partial: false,
                mine: None,
                problem: None,
                search: String::new(),
            };
            let summary = match &tape.content {
                Ok(summary) if summary.matches.is_empty() => {
                    let problem = Some((t("Vacío"), t("No tiene ninguna partida").into()));
                    rows.push(Row { search: plain(&tape.name), problem, ..row(&tape.name, String::new()) });
                    continue;
                }
                Ok(summary) => summary,
                Err(problem) => {
                    let problem = Some((t("No se abre"), idiomas::retell(problem)));
                    rows.push(Row { search: plain(&tape.name), problem, ..row(&tape.name, String::new()) });
                    continue;
                }
            };
            let entry = Entry { id: &tape.id, date: tape.date, summary };
            for (index, game) in summary.matches.iter().enumerate().rev() {
                let map = map_name(&game.stadium);
                let mine = my_match(&entry, index, game, nicks);
                let score = mine.as_ref().map_or((game.red, game.blue), |mine| (mine.own, mine.rival));
                let players = game.players.iter().flatten().map(|player| player.name.as_str());
                let words: Vec<_> = [tape.name.as_str(), &tape.room, &map].into_iter().chain(players).collect();
                rows.push(Row {
                    index: Some(index),
                    score,
                    minutes: game.minutes,
                    size: game.size,
                    partial: game.partial,
                    mine,
                    search: plain(&words.join(" ")),
                    ..row(if tape.room.is_empty() { &map } else { &tape.room }, map.clone())
                });
            }
        }
        let mine = rows.iter().rev().filter_map(|row| row.mine.clone()).filter(MyMatch::is_comparable).collect();
        Self { made: None, mine, alike: alike(tapes, nicks), rows }
    }

    fn find(&self, game: &MyMatch) -> Option<usize> {
        self.rows
            .iter()
            .position(|row| row.mine.as_ref().is_some_and(|mine| mine.entry == game.entry && mine.index == game.index))
    }
}

/// Un clip guardado.
struct Short {
    path: PathBuf,
    title: String,
    room: String,
    date: i64,
}

/// Los clips de la carpeta, primero el más nuevo.
fn shorts(folder: &Path) -> Vec<Short> {
    let read = |path: PathBuf| {
        let name = path.file_stem()?.to_str()?;
        if path.extension()? != "hbr2" {
            return None;
        }
        let Some((date, rest)) = dates::from_name(name) else {
            // Se le ha cambiado el nombre.
            let date = system::local(path.metadata().ok()?.modified().ok()?);
            return Some(Short { title: readable(name), room: String::new(), date, path });
        };
        let rest = rest.trim_start_matches(|c: char| c.is_ascii_digit()).trim();
        let (who, room) = rest.split_once(" - ").unwrap_or((rest, ""));
        let title = if who.is_empty() || who == t("Gol") { t("Gol").into() } else { tr!("Gol de {}", readable(who)) };
        Some(Short { title, room: readable(room), date, path })
    };
    let files = std::fs::read_dir(folder).into_iter().flatten().flatten();
    let mut all: Vec<_> = files.filter_map(|file| read(file.path())).collect();
    all.sort_by(|a, b| b.date.cmp(&a.date).then_with(|| b.path.cmp(&a.path)));
    all
}

/// Nicks que contienen uno del jugador, como "Luih Banned" para "Luih".
fn alike(tapes: &[Tape], nicks: &[String]) -> Vec<String> {
    let small: Vec<_> =
        nicks.iter().map(|nick| nick.trim().to_lowercase()).filter(|n| n.chars().count() >= 3).collect();
    let games = tapes.iter().filter_map(|tape| tape.content.as_ref().ok()).flat_map(|summary| &summary.matches);
    let names = games.flat_map(|game| game.players.iter().flatten()).map(|player| player.name.trim());
    let mut found: Vec<_> = names
        .filter(|name| !nicks.iter().any(|nick| same_nick(nick, name)))
        .filter(|name| small.iter().any(|nick| name.to_lowercase().contains(nick)))
        .map(ToOwned::to_owned)
        .collect();
    found.sort();
    found.dedup();
    found.truncate(8);
    found
}

enum Picked {
    Files(Vec<PathBuf>),
    Folder(PathBuf),
}

#[derive(Default)]
pub struct Analysis {
    pub library: Library,
    /// Puede haber replays nuevos en el disco.
    stale: bool,
    view: View,
    pub tab: usize,
    /// La partida elegida en la lista.
    chosen: Option<(PathBuf, Option<usize>)>,
    scrolled: f32,
    everyone: bool,
    search: String,
    measure: usize,
    mode: Option<(String, u32)>,
    partial: bool,
    typed: String,
    picking: Option<Receiver<Option<Picked>>>,
    /// Lo último que se añadió: se elige solo cuando esté listo.
    wanted: Option<PathBuf>,
    viewer: Option<Viewer>,
    /// Los clips que hay. Se miran al entrar en su apartado.
    clips: Option<Vec<Short>>,
    /// El que se ha pedido borrar, hasta que se confirme.
    sure: Option<usize>,
}

/// Lo que se cuenta en el menú principal.
pub struct Story {
    pub title: String,
    pub detail: String,
    /// Hay una partida que abrir.
    pub game: bool,
}

impl Analysis {
    pub fn new(cache: Option<PathBuf>) -> Self {
        Self { library: Library::new(cache), stale: true, ..Self::default() }
    }

    /// Puede haber grabaciones nuevas.
    pub fn refresh(&mut self) {
        self.stale = true;
    }

    /// Se está viendo una repetición y hay que dibujar sin parar.
    pub fn is_playing(&self) -> bool {
        self.viewer.as_ref().is_some_and(Viewer::is_playing)
    }

    /// Lo que pasa aunque no se mire. `folder` es la de las grabaciones.
    pub fn update(&mut self, context: &egui::Context, settings: &mut Settings, folder: &Path) -> bool {
        let mut changed = false;
        match self.picking.as_ref().map(Receiver::try_recv) {
            None | Some(Err(TryRecvError::Empty)) => {}
            Some(answer) => {
                self.picking = None;
                changed = answer.ok().flatten().is_some_and(|picked| self.add(picked, settings));
            }
        }
        let mut sources = settings.replays.clone();
        sources.folders.insert(0, folder.to_owned());
        if self.stale || !self.library.is_watching(&sources) {
            self.stale = false;
            let context = context.clone();
            self.library.scan(sources, Arc::new(move || context.request_repaint()));
        }
        self.library.receive();
        let nicks = settings.my_nicks();
        let version = self.library.version;
        let made = Some((version, nicks, idiomas::now()));
        if self.view.made != made {
            self.view = View::new(self.library.tapes(), &settings.my_nicks());
            self.view.made = made;
        }
        if let Some(wanted) = &self.wanted
            && let Some(row) = self.view.rows.iter().find(|row| row.path == *wanted)
        {
            self.everyone |= row.mine.is_none();
            self.chosen = Some((row.path.clone(), row.index));
            self.wanted = None;
        }
        changed
    }

    /// Añade replays o carpetas. Devuelve si había algo nuevo.
    fn add(&mut self, picked: Picked, settings: &mut Settings) -> bool {
        let Sources { folders, files } = &mut settings.replays;
        let (list, paths) = match picked {
            Picked::Files(paths) => (files, paths),
            Picked::Folder(path) => (folders, vec![path]),
        };
        self.search.clear();
        self.tab = 0;
        let before = list.len();
        for path in paths {
            if list.iter().all(|known| *known != path) {
                list.push(path);
            }
        }
        if let Some(file) = files_last(&settings.replays, before) {
            self.wanted = Some(file);
        }
        true
    }

    fn pick(&mut self, context: &egui::Context, folder: bool) {
        if self.picking.is_some() {
            return;
        }
        let (sender, receiver) = mpsc::channel();
        let context = context.clone();
        thread::spawn(move || {
            let dialog = rfd::FileDialog::new();
            let picked = if folder {
                dialog.set_title(t("Añadir una carpeta de replays")).pick_folder().map(Picked::Folder)
            } else {
                let dialog = dialog.set_title(t("Abrir replays")).add_filter(t("Replays de HaxBall"), &["hbr2"]);
                dialog.pick_files().map(Picked::Files)
            };
            let _ = sender.send(picked);
            context.request_repaint();
        });
        self.picking = Some(receiver);
    }

    fn last(&self) -> Option<(&Row, &MyMatch)> {
        self.view.rows.iter().find_map(|row| Some((row, row.mine.as_ref()?)))
    }

    /// Lo que se cuenta de Análisis en el menú principal.
    pub fn story(&self, settings: &Settings) -> Story {
        let working = match self.library.progress() {
            Some((done, total)) => format!("\n{}", tr!("Analizando replays nuevos: {} de {}.", done, total)),
            None => String::new(),
        };
        let story = |title: String, detail: String, game| Story { title, detail: format!("{detail}{working}"), game };
        if let Some((row, game)) = self.last() {
            let tip = worst(&game.checks)
                .map(|(rule, cases, chances)| format!("\n{}.", rule.title(cases as usize, chances as usize)));
            let when = dates::spoken(row.date, system::now()).to_lowercase();
            let detail = tr!("{} Fue {}, en {}.{}", deeds(game), when, row.title, tip.unwrap_or_default());
            return story(Outcome::of(game).headline(game.own, game.rival), detail, true);
        }
        let games = self.view.rows.iter().filter(|row| row.index.is_some()).count();
        if games > 0 {
            let title = if games == 1 { t("Tienes una partida").into() } else { tr!("Tienes {} partidas", games) };
            return story(title, t("No te encuentro en ellas. Di con qué otros nicks juegas.").into(), false);
        }
        if self.library.is_starting() || !working.is_empty() {
            return story(t("Mirando tus replays").into(), String::new(), false);
        }
        let how = if settings.record_matches {
            t("Tus partidas se graban solas: juega una y aquí verás cómo te fue.")
        } else {
            t("Abre tus replays, o graba tus partidas para ver aquí cómo te fue.")
        };
        story(t("Aún no hay partidas").into(), how.into(), false)
    }

    /// Abre la última partida del jugador.
    pub fn open_last(&mut self, context: &egui::Context) {
        if let Some((row, _)) = self.last() {
            let chosen = (row.path.clone(), row.index);
            self.open(chosen, context);
        }
    }

    /// La última partida, un consejo y las anteriores. Devuelve `true` si se abre alguna.
    pub fn recent(&mut self, ui: &mut Ui) -> bool {
        const EARLIER: usize = 3;
        let mut open = None;
        let rows = self.view.rows.iter().filter(|row| row.mine.is_some());
        ui.spacing_mut().item_spacing.y = 2.0;
        ui.label(RichText::new(t("Tu última partida")).font(strong(16.0)).color(QUIET));
        for (i, row) in rows.take(1 + EARLIER).enumerate() {
            let height = if i == 0 { ROW + 6.0 } else { 46.0 };
            if ui.available_height() < height {
                break;
            }
            let clicked = draw_row(ui, row, i == 0, false, height, i == 0).is_some();
            if let (0, Some((rule, cases, chances))) = (i, row.mine.as_ref().and_then(|game| worst(&game.checks))) {
                let tip = format!("{}. {}", rule.title(cases as usize, chances as usize), rule.advice());
                ui.label(RichText::new(tip).font(text(16.0)).color(Color32::WHITE));
                ui.add_space(8.0);
            }
            if clicked {
                open = Some((row.path.clone(), row.index));
            }
        }
        let opened = open.is_some();
        if let Some(chosen) = open {
            self.open(chosen, ui.ctx());
        }
        opened
    }

    pub fn has_recent(&self) -> bool {
        self.last().is_some()
    }

    fn open(&mut self, chosen: (PathBuf, Option<usize>), context: &egui::Context) {
        let row = self.view.rows.iter().find(|row| (&row.path, row.index) == (&chosen.0, chosen.1));
        if let (Some(row), Some(index)) = (row, chosen.1) {
            self.viewer = Some(Viewer::new(row.path.clone(), index, row.title.clone(), context));
            self.chosen = Some(chosen);
        }
    }

    /// La partida abierta. `None` si no hay ninguna.
    pub fn viewer(&mut self) -> Option<&mut Viewer> {
        self.viewer.as_mut()
    }

    pub fn close_viewer(&mut self) {
        self.viewer = None;
    }

    pub fn go(&mut self, tab: usize) {
        self.clips = None;
        self.tab = tab;
        self.typed.clear();
    }

    /// El apartado elegido. Devuelve si han cambiado los ajustes.
    pub fn show(&mut self, ui: &mut Ui, plan: &Plan, settings: &mut Settings, folder: &Path, keys: bool) -> bool {
        let dropped: Vec<_> = ui.input(|i| i.raw.dropped_files.iter().map(|file| file.path().to_owned()).collect());
        let (folders, files): (Vec<_>, Vec<_>) = dropped.into_iter().partition(|path| path.is_dir());
        let mut save = false;
        for picked in folders.into_iter().map(Picked::Folder).chain((!files.is_empty()).then_some(Picked::Files(files)))
        {
            save |= self.add(picked, settings);
        }
        match self.tab {
            0 => self.games(ui, plan, keys),
            1 => save |= self.clips(ui, plan, settings, folder),
            2 => self.evolution(ui, plan),
            3 => self.advice(ui, plan),
            _ => {
                let place = UiBuilder::new().max_rect(plan.main);
                save |= ui.scope_builder(place, |ui| self.sources(ui, settings, folder)).inner;
            }
        }
        save
    }

    /// Por qué no hay nada que enseñar.
    fn empty(&mut self, ui: &mut Ui) {
        ui.add_space(12.0);
        if let Some((done, total)) = self.library.progress() {
            ui.label(tr!("Analizando tus replays: {} de {}. Las partidas irán saliendo aquí.", done, total));
        } else if self.library.is_starting() {
            ui.spinner();
        } else if self.view.rows.is_empty() {
            clean::headline(ui, t("Aún no hay replays"), 21.0);
            ui.label(t("Abre los que tengas, o arrástralos hasta aquí. Se leen donde están y no salen de tu PC."));
            ui.add_space(8.0);
            if clean::primary(ui, t("Añadir una carpeta")).clicked() {
                self.pick(ui.ctx(), true);
            }
        } else if self.view.mine.is_empty() && self.tab != 0 {
            clean::headline(ui, t("No te encuentro"), 21.0);
            ui.label(t("Hace falta una partida donde hayas jugado al menos 3 minutos con uno de tus nicks."));
            ui.add_space(8.0);
            if clean::primary(ui, t("Decir mis nicks")).clicked() {
                self.go(4);
            }
        } else {
            ui.weak(t("Ninguna partida coincide con lo que buscas."));
        }
    }

    // --- Partidas -----------------------------------------------------------------------------

    fn games(&mut self, ui: &mut Ui, plan: &Plan, keys: bool) {
        ui.scope_builder(UiBuilder::new().max_rect(plan.top), |ui| {
            let edit = TextEdit::singleline(&mut self.search).hint_text(t("Buscar por mapa, sala o jugador"));
            let edit = edit.margin(egui::Margin::symmetric(18, 10)).desired_width(plan.top.width());
            ui.add(edit).widget_info(|| WidgetInfo::labeled(Role::TextInput, true, t("Buscar")));
        });
        let filters = plan.main.with_max_y(plan.main.top() + 28.0);
        let any = self.has_recent();
        let mut follow = false;
        ui.scope_builder(UiBuilder::new().max_rect(filters), |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 16.0;
                for (name, everyone) in [(t("Las tuyas"), false), (t("Todas"), true)] {
                    if any && word(ui, name, self.everyone == everyone, text(15.5)).clicked() {
                        (self.everyone, follow) = (everyone, true);
                    }
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if let Some((done, total)) = self.library.progress() {
                        ui.label(RichText::new(tr!("Analizando {} de {}", done, total)).font(text(15.5)).color(QUIET));
                    }
                });
            });
        });
        let words = plain(&self.search);
        let words: Vec<_> = words.split_whitespace().collect();
        let all = self.everyone || !any;
        let shown = |row: &&Row| (all || row.mine.is_some()) && words.iter().all(|word| row.search.contains(word));
        let rows: Vec<_> = self.view.rows.iter().filter(shown).collect();
        let same =
            |row: &Row| self.chosen.as_ref().is_some_and(|(path, index)| (path, *index) == (&row.path, row.index));
        let mut at = rows.iter().position(|row| same(row)).unwrap_or(0);
        let area = plan.main.with_min_y(filters.bottom() + 10.0);
        let mut scroll = ScrollArea::vertical().id_salt("partidas").auto_shrink(false);
        if !rows.is_empty() {
            let pressed = |key| keys && ui.input(|i| i.key_pressed(key));
            let before = at;
            at = (at + usize::from(pressed(Key::ArrowDown))).min(rows.len() - 1);
            at = at.saturating_sub(usize::from(pressed(Key::ArrowUp)));
            if follow || at != before {
                let top = ROW * at as f32;
                let offset = self.scrolled.clamp((top + ROW - area.height()).max(0.0), top);
                scroll = scroll.vertical_scroll_offset(offset);
            }
        }
        let (mut chosen, mut open) = (rows.get(at).map(|row| (row.path.clone(), row.index)), false);
        if let (Some(side), Some(row)) = (plan.side, rows.get(at)) {
            open |= ui.scope_builder(UiBuilder::new().max_rect(side), |ui| detail(ui, row, &self.view)).inner;
        }
        let nothing = rows.is_empty();
        let output = ui.scope_builder(UiBuilder::new().max_rect(area), |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            scroll.show_rows(ui, ROW, rows.len(), |ui, range| {
                for i in range {
                    let row = rows[i];
                    if let Some(opened) = draw_row(ui, row, i == at, plan.side.is_none(), ROW, true) {
                        chosen = Some((row.path.clone(), row.index));
                        open |= opened;
                    }
                }
            })
        });
        self.scrolled = output.inner.state.clamped_offset().y;
        open |= keys && tapped(ui, Key::Enter);
        self.chosen = chosen;
        if nothing {
            ui.scope_builder(UiBuilder::new().max_rect(area), |ui| self.empty(ui));
        } else if let (true, Some(chosen)) = (open, self.chosen.clone()) {
            self.open(chosen, ui.ctx());
        }
    }

    // --- Clips --------------------------------------------------------------------------------

    /// Los goles guardados solos. Devuelve si han cambiado los ajustes.
    fn clips(&mut self, ui: &mut Ui, plan: &Plan, settings: &mut Settings, folder: &Path) -> bool {
        let folder = encore::folder(folder);
        let all = self.clips.get_or_insert_with(|| shorts(&folder));
        let before = (settings.encore, settings.clips);
        let (mut open, mut gone) = (None, None);
        ui.scope_builder(UiBuilder::new().max_rect(plan.main), |ui| {
            ScrollArea::vertical().id_salt("clips").auto_shrink(false).show(ui, |ui| {
                ui.set_max_width(ui.available_width() - 14.0);
                ui.spacing_mut().item_spacing.y = 6.0;
                options::encore(ui, settings);
                ui.add_space(10.0);
                if all.is_empty() {
                    clean::headline(ui, t("Aún no hay clips"), 21.0);
                    ui.label(t("Marca un gol en cualquier sala y saldrá aquí."));
                    return;
                }
                for (i, short) in all.iter().enumerate() {
                    let minutes = short.date.rem_euclid(24 * 60 * 60_000) / 60_000;
                    let day = dates::spoken(short.date, system::now());
                    let when = format!("{day}, {:02}:{:02}", minutes / 60, minutes % 60);
                    let help = if short.room.is_empty() { when } else { format!("{when}, {}", short.room) };
                    clean::row(ui, &short.title, &help, 190.0, |ui| {
                        if ui.button(t("Ver")).clicked() {
                            open = Some(i);
                        }
                        let sure = self.sure == Some(i);
                        let word_ = if sure { t("¿Seguro?") } else { t("Borrar") };
                        if word(ui, word_, sure, strong(15.5)).clicked() {
                            if sure { gone = Some(i) } else { self.sure = Some(i) }
                        }
                    });
                }
                ui.add_space(8.0);
                if ui.button(t("Ver carpeta")).clicked() {
                    recordings::show_folder(&folder);
                }
            });
        });
        if let Some(short) = open.and_then(|i| all.get(i)) {
            self.viewer = Some(Viewer::new(short.path.clone(), 0, short.title.clone(), ui.ctx()));
        }
        if let Some(i) = gone {
            // Si no se puede borrar, sigue en la lista.
            let _ = std::fs::remove_file(&all[i].path);
            (self.clips, self.sure) = (None, None);
        }
        before != (settings.encore, settings.clips)
    }

    // --- Evolución y consejos -----------------------------------------------------------------

    /// Las partidas del mapa y tamaño elegidos: con otros, las cifras no se pueden comparar.
    fn compared(&self) -> (Vec<Mode>, Option<Mode>, Vec<MyMatch>) {
        let usable: Vec<_> = self.view.mine.iter().filter(|game| self.partial || !game.partial).cloned().collect();
        let all = modes(&usable);
        let same =
            |mode: &&Mode| self.mode.as_ref().is_some_and(|(map, size)| mode.stadium == *map && mode.size == *size);
        let mode = all.iter().find(same).or(all.first()).cloned();
        let fits = |game: &MyMatch| mode.as_ref().is_some_and(|m| (&m.stadium, m.size) == (&game.stadium, game.size));
        let games = usable.into_iter().filter(fits).collect();
        (all, mode, games)
    }

    fn mode_picker(&mut self, ui: &mut Ui, all: &[Mode], mode: Option<&Mode>) {
        ui.horizontal(|ui| {
            let count =
                |mode: &Mode| if mode.count == 1 { t("1 partida").into() } else { tr!("{} partidas", mode.count) };
            if let Some(mode) = mode {
                let width = (ui.available_width() - 190.0).clamp(160.0, 420.0);
                let combo = ComboBox::from_id_salt("mapa").width(width).truncate().selected_text(mode_name(mode));
                let style = ui.style().clone();
                combo.show_ui(ui, |ui| {
                    ui.set_style(style);
                    for other in all {
                        let label = format!("{} ({})", mode_name(other), count(other));
                        if ui.selectable_label(other == mode, label).clicked() {
                            self.mode = Some((other.stadium.clone(), other.size));
                        }
                    }
                });
            }
            if self.view.mine.iter().any(|game| game.partial)
                && word(ui, t("Contar incompletas"), self.partial, text(15.5)).clicked()
            {
                self.partial = !self.partial;
            }
        });
    }

    fn evolution(&mut self, ui: &mut Ui, plan: &Plan) {
        let (all, mode, games) = self.compared();
        let measure = MEASURES[self.measure].0;
        if self.view.mine.is_empty() {
            ui.scope_builder(UiBuilder::new().max_rect(plan.main), |ui| self.empty(ui));
            return;
        }
        let now = system::now();
        let points: Vec<_> = games
            .iter()
            .filter_map(|game| {
                let value = value(game, measure)?;
                let label = format!("{}, {}-{}", dates::spoken(game.date, now), game.own, game.rival);
                Some((game, Point { value, label, shown: show_value(value, measure) }))
            })
            .collect();
        let values: Vec<_> = points.iter().map(|(_, point)| point.value).collect();
        let average = mean(games.iter(), measure);
        let mut open = None;
        let about = |ui: &mut Ui| {
            let unit = if measure.is_some() { t("cada 10 min") } else { t("llegan") };
            clean::figure(ui, &average.map_or("-".into(), |mean| show_value(mean, measure)), unit);
            let said = match (values.len(), trend(&values)) {
                (0, _) => t("Este mapa no permite calcularlo."),
                (_, Some(Trend::Up)) => t("Va en aumento."),
                (_, Some(Trend::Down)) => t("Va en descenso."),
                (_, Some(Trend::Flat)) => t("No hay una tendencia clara: los cambios pueden ser casualidad."),
                (_, None) => t("Faltan partidas para ver una tendencia. Hacen falta al menos 5."),
            };
            ui.label(RichText::new(said).font(text(16.5)).color(Color32::WHITE));
            let help = if measure.is_some() {
                t("La media de estas partidas, por cada 10 minutos jugados.")
            } else {
                t("De tus pases: los buenos entre los buenos y las pérdidas, sumando estas partidas.")
            };
            ui.weak(help);
        };
        ui.scope_builder(UiBuilder::new().max_rect(plan.main), |ui| {
            self.mode_picker(ui, &all, mode.as_ref());
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = size(13.0, 0.0);
                for (i, (_, name)) in MEASURES.iter().enumerate() {
                    let name = t(name);
                    if word(ui, name, i == self.measure, strong(16.0)).clicked() {
                        self.measure = i;
                    }
                }
            });
            if mode.is_none() {
                ui.label(t("Solo apareces en partidas incompletas. Puedes contarlas arriba."));
                return;
            }
            ui.add_space(6.0);
            let under = if plan.side.is_none() { 150.0 } else { 34.0 };
            let height = (ui.available_height() - under).max(90.0);
            let (rect, _) = ui.allocate_exact_size(size(ui.available_width(), height), Sense::hover());
            let list: Vec<_> = points.iter().map(|(_, point)| point).collect();
            let top = if measure.is_some() { None } else { Some(1.0) };
            open = charts::line(ui, rect, &list, average, top).map(|i| points[i].0.clone());
            if plan.side.is_none() {
                about(ui);
            } else {
                ui.weak(t("Por orden de fecha. Pulsa un punto para ver la partida."));
            }
        });
        if let Some(side) = plan.side {
            ui.scope_builder(UiBuilder::new().max_rect(side), about);
        }
        if let Some(row) = open.and_then(|game| self.view.find(&game)) {
            let row = &self.view.rows[row];
            self.open((row.path.clone(), row.index), ui.ctx());
        }
    }

    fn advice(&mut self, ui: &mut Ui, plan: &Plan) {
        if self.view.mine.is_empty() {
            ui.scope_builder(UiBuilder::new().max_rect(plan.main), |ui| self.empty(ui));
            return;
        }
        let (all, mode, games) = self.compared();
        let checks = total_checks(games.iter().map(|game| &game.checks));
        let mut found: Vec<_> = Rule::ALL
            .into_iter()
            .zip(checks)
            .filter_map(|(rule, check)| {
                check.filter(|(_, chances)| *chances > 0).map(|(cases, chances)| (rule, cases, chances))
            })
            .map(|(rule, cases, chances)| {
                let common = rule.is_common(cases as usize, chances as usize);
                (rule, cases, chances, f64::from(cases) / f64::from(chances), common)
            })
            .collect();
        found.sort_by(|a, b| b.4.cmp(&a.4).then(b.3.total_cmp(&a.3)));
        let mut open = None;
        let area = plan.side.map_or(plan.main, |side| plan.main.with_max_x(side.right()));
        ui.scope_builder(UiBuilder::new().max_rect(area), |ui| {
            self.mode_picker(ui, &all, mode.as_ref());
            ui.add_space(4.0);
            ScrollArea::vertical().id_salt("consejos").auto_shrink(false).show(ui, |ui| {
                ui.set_max_width((ui.available_width() - 14.0).min(760.0));
                if found.iter().all(|check| !check.4) {
                    ui.label(t("Ningún error se repite lo bastante en estas partidas como para darte un consejo."));
                    ui.add_space(6.0);
                }
                for (rule, cases, chances, share, common) in &found {
                    let color = if *common { Color32::WHITE } else { QUIET };
                    ui.horizontal(|ui| {
                        let (rect, _) = ui.allocate_exact_size(size(96.0, 40.0), Sense::hover());
                        let points = if *common { 30.0 } else { 21.0 };
                        ui.painter().text(
                            rect.left_center(),
                            egui::Align2::LEFT_CENTER,
                            percent(*share),
                            wide(points),
                            color,
                        );
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            ui.label(RichText::new(rule.name()).font(strong(18.0)).color(color));
                            ui.weak(tr!("{} de {}", cases, chances));
                            if *common {
                                ui.label(rule.advice());
                                // Las partidas donde más pasó, para verlo.
                                let mut worst: Vec<_> = games
                                    .iter()
                                    .filter_map(|game| Some((game, game.checks[*rule as usize]?.0)))
                                    .filter(|(_, cases)| *cases > 0)
                                    .collect();
                                worst.sort_by_key(|(_, cases)| std::cmp::Reverse(*cases));
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing.x = 16.0;
                                    ui.weak(t("Donde más pasó:"));
                                    let now = system::now();
                                    for (game, cases) in worst.into_iter().take(3) {
                                        let when = dates::spoken(game.date, now);
                                        let name = format!("{when}, {}-{} ({cases})", game.own, game.rival);
                                        if word(ui, &name, true, strong(15.5)).clicked() {
                                            open = Some(game.clone());
                                        }
                                    }
                                });
                            }
                        });
                    });
                    ui.add_space(10.0);
                }
            });
        });
        if let Some(row) = open.and_then(|game| self.view.find(&game)) {
            let row = &self.view.rows[row];
            self.open((row.path.clone(), row.index), ui.ctx());
            if let Some(viewer) = &mut self.viewer {
                viewer.tab = 3;
            }
        }
    }

    // --- Abrir replay -------------------------------------------------------------------------

    /// De dónde salen los replays y con qué nicks juega. Devuelve si ha cambiado algo.
    fn sources(&mut self, ui: &mut Ui, settings: &mut Settings, folder: &Path) -> bool {
        let mut changed = false;
        ScrollArea::vertical().id_salt("origen").auto_shrink(false).show(ui, |ui| {
            ui.set_max_width(ui.available_width() - 14.0);
            ui.label(t("También puedes arrastrarlos hasta aquí. Se leen donde están y no salen de tu PC."));
            ui.horizontal_wrapped(|ui| {
                if clean::primary(ui, t("Abrir replays")).clicked() {
                    self.pick(ui.ctx(), false);
                }
                if ui
                    .add(egui::Button::new(t("Añadir una carpeta")).min_size(size(0.0, 46.0)).corner_radius(24))
                    .clicked()
                {
                    self.pick(ui.ctx(), true);
                }
            });
            ui.add_space(10.0);
            let count =
                |path: &Path| self.library.tapes().iter().filter(|tape| tape.path.parent() == Some(path)).count();
            let replays = |count: usize| if count == 1 { t("1 replay").into() } else { tr!("{} replays", count) };
            if action(
                ui,
                t("Tus grabaciones"),
                &format!("{}, {}", folder.display(), replays(count(folder))),
                t("Ver carpeta"),
            ) {
                recordings::show_folder(folder);
            }
            let mut gone = None;
            for (i, path) in settings.replays.folders.iter().enumerate() {
                let name = path.file_name().unwrap_or(path.as_os_str()).to_string_lossy();
                let help = if path.is_dir() { replays(count(path)) } else { t("No se encuentra").into() };
                ui.push_id(i, |ui| {
                    if action(ui, &readable(&name), &format!("{}, {help}", path.display()), t("Quitar")) {
                        gone = Some(i);
                    }
                });
            }
            if let Some(i) = gone {
                settings.replays.folders.remove(i);
                changed = true;
            }
            let files = settings.replays.files.len();
            if files > 0 && action(ui, t("Abiertos uno a uno"), &replays(files), t("Quitar de la lista")) {
                settings.replays.files.clear();
                changed = true;
            }
            let help = t("Sin pulsar F9. Las de menos de 30 segundos no se guardan");
            let before = settings.record_matches;
            clean::toggle(ui, &mut settings.record_matches, t("Grabar todas las partidas"), help);
            changed |= settings.record_matches != before;
            ui.add_space(14.0);
            clean::headline(ui, t("Tus nicks"), 19.0);
            ui.label(t("Con ellos te encuentro en los replays. Los de tus perfiles ya cuentan."));
            changed |= self.nicks(ui, settings);
        });
        changed
    }

    fn nicks(&mut self, ui: &mut Ui, settings: &mut Settings) -> bool {
        let before = settings.nicks.clone();
        ui.horizontal_wrapped(|ui| {
            for profile in settings.profiles.iter().filter(|profile| !profile.nick.trim().is_empty()) {
                ui.label(RichText::new(readable(&profile.nick)).font(strong(16.0)).color(Color32::WHITE));
            }
            settings
                .nicks
                .retain(|nick| !ui.button(format!("{}  ×", readable(nick))).on_hover_text(t("Quitar")).clicked());
        });
        let mut add = None;
        ui.horizontal(|ui| {
            let edit = TextEdit::singleline(&mut self.typed).char_limit(40).hint_text(t("Otro nick"));
            let edit = ui.add(edit.margin(egui::Margin::symmetric(14, 8)).desired_width(220.0));
            edit.widget_info(|| WidgetInfo::labeled(Role::TextInput, true, t("Otro nick")));
            let entered = edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            if ui.button(t("Añadir")).clicked() || entered {
                add = Some(std::mem::take(&mut self.typed));
            }
        });
        if !self.view.alike.is_empty() {
            ui.weak(t("En tus replays salen estos, por si también eres tú:"));
            ui.horizontal_wrapped(|ui| {
                for nick in &self.view.alike {
                    if ui.button(format!("+  {}", readable(nick))).clicked() {
                        add = Some(nick.clone());
                    }
                }
            });
        }
        if let Some(nick) = add {
            settings.add_nick(&nick);
        }
        settings.nicks != before
    }
}

fn files_last(sources: &Sources, before: usize) -> Option<PathBuf> {
    sources.files.get(before..).and_then(<[_]>::last).cloned()
}

/// La partida elegida, a la derecha. Devuelve si se quiere abrir.
fn detail(ui: &mut Ui, row: &Row, view: &View) -> bool {
    ui.spacing_mut().item_spacing.y = 6.0;
    let say = |ui: &mut Ui, line: String, color| ui.label(RichText::new(line).font(text(16.5)).color(color));
    if let Some((_, problem)) = &row.problem {
        clean::headline(ui, t("No se puede ver"), 21.0);
        say(ui, problem.clone(), BAD);
        say(ui, row.path.display().to_string(), QUIET);
        return false;
    }
    let about = tr!("{} contra {}, {} minutos", row.size, row.size, decimal(row.minutes));
    let Some(game) = &row.mine else {
        clean::figure(ui, &format!("{}-{}", row.score.0, row.score.1), "");
        say(ui, t("Rojo contra azul").into(), QUIET);
        say(ui, about, QUIET);
        ui.add_space(8.0);
        say(ui, t("No sé quién eres en esta partida. Ábrela, elígete en Jugadores y pulsa «Soy yo».").into(), QUIET);
        ui.add_space(12.0);
        return clean::primary(ui, t("Ver esta partida")).clicked();
    };
    let same = |other: &&MyMatch| (&other.stadium, other.size) == (&game.stadium, game.size);
    let others = view.mine.iter().filter(same).filter(|other| (&other.entry, other.index) != (&game.entry, game.index));
    if let Some(share) = game.accuracy() {
        clean::figure(ui, &percent(share), "");
        let count = |metric: Metric| game.counts[metric as usize].unwrap_or(0);
        let (good, lost) = (count(Metric::Passes), count(Metric::Losses));
        say(ui, tr!("de tus pases llegaron: {} buenos y {} pérdidas.", good, lost), QUIET);
        if let Some(mean) = mean(others.clone(), None) {
            say(ui, tr!("En tus otras partidas de este mapa, el {}.", percent(mean)), QUIET);
        }
    } else {
        clean::figure(ui, &format!("{}-{}", row.score.0, row.score.1), "");
    }
    ui.add_space(6.0);
    say(ui, deeds(game), Color32::WHITE);
    say(ui, about, QUIET);
    if let Some((rule, cases, chances)) = worst(&game.checks) {
        ui.add_space(8.0);
        ui.label(RichText::new(t("Qué mejorar")).font(strong(17.0)).color(Color32::WHITE));
        say(ui, format!("{}.", rule.title(cases as usize, chances as usize)), QUIET);
    }
    ui.add_space(12.0);
    clean::primary(ui, t("Ver esta partida")).clicked()
}

/// Una fila. Devuelve si se ha pulsado y, dentro, si es para abrirla.
/// `alone` pone el botón de abrir en la elegida, porque no hay detalle al lado.
fn draw_row(ui: &mut Ui, row: &Row, chosen: bool, alone: bool, height: f32, full: bool) -> Option<bool> {
    let (rect, _) = ui.allocate_exact_size(size(ui.available_width() - 8.0, height), Sense::hover());
    let id = ui.scope_id().with((&row.path, row.index));
    let response = ui.interact(rect, id, Sense::click());
    let (own, rival) = row.score;
    let when = dates::spoken(row.date, system::now());
    let (state, tone) = match (&row.problem, &row.mine) {
        (Some((state, _)), _) => (*state, BAD),
        (_, Some(game)) => Outcome::of(game).label(),
        _ if row.partial => Outcome::Partial.label(),
        _ => ("", QUIET),
    };
    response.widget_info(|| {
        let text = format!("{} {own}-{rival} {state}, {when}", row.title);
        WidgetInfo::selected(Role::ListBoxOption, true, chosen, text)
    });
    let painter = ui.painter().with_clip_rect(rect.expand(4.0).intersect(ui.clip_rect()));
    let bright = chosen || ui.rect_contains_pointer(rect);
    let color = if bright { Color32::WHITE } else { QUIET };
    let (middle, compact) = (rect.center().y, rect.width() < 420.0);
    let across = if compact { 78.0 } else { 118.0 };
    if row.index.is_some() {
        let points = if chosen && !compact { 36.0 } else { 23.0 };
        let score = clipped(ui, format!("{own}-{rival}"), wide(points), color, across - 8.0);
        painter.galley(pos2(rect.left(), middle - score.size().y / 2.0), score, color);
    }
    let mut open = false;
    let right = if chosen && alone && row.index.is_some() {
        let button = Rect::from_min_max(pos2(rect.right() - 74.0, middle - 19.0), pos2(rect.right(), middle + 19.0));
        let mut inside = ui.new_child(UiBuilder::new().max_rect(button));
        let label = RichText::new(t("Ver")).font(strong(15.5)).color(clean::INK);
        open = inside.put(button, egui::Button::new(label).fill(Color32::WHITE).corner_radius(19)).clicked();
        button.left() - 12.0
    } else {
        painter.text(pos2(rect.right(), middle), egui::Align2::RIGHT_CENTER, state, text(16.5), tone).left() - 14.0
    };
    let left = rect.left() + if row.index.is_some() { across } else { 0.0 };
    let width = right - left;
    let title = clipped(ui, &row.title, strong(if chosen && full { 21.0 } else { 18.0 }), color, width);
    let mut about = when;
    if let Some((_, problem)) = &row.problem {
        about = format!("{about}, {}", problem.to_lowercase());
    } else {
        if row.title != row.map {
            about = format!("{about}, {}", row.map);
        }
        if let Some(share) = row.mine.as_ref().and_then(MyMatch::accuracy) {
            about = tr!("{}, pases {}", about, percent(share));
        }
    }
    let about = clipped(ui, about, text(15.0), if bright { QUIET } else { DIM }, width);
    let top = middle - (title.size().y + about.size().y) / 2.0;
    let under = top + title.size().y;
    painter.galley(pos2(left, top), title, color);
    painter.galley(pos2(left, under), about, QUIET);
    if response.has_focus() {
        painter.rect_stroke(rect, 12.0, (2.0, Color32::WHITE), egui::StrokeKind::Inside);
    }
    if open || response.double_clicked() {
        return Some(true);
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked().then_some(false)
}
