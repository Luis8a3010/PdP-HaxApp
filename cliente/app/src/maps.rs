//! Elegir, ver y guardar mapas.

use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc,
        mpsc::{self, Receiver, TryRecvError},
    },
    thread,
};

use egui::{Align2, Button, Color32, RichText, ScrollArea, Sense, TextEdit, Ui, vec2 as size};
use nucleo::{
    event::{Action, Event},
    hbs,
    room::Room,
    stadium::{Stadium, Vec2},
};

use crate::{chat::plain, field, recordings, theme};

/// Un mapa con todo al máximo ocupa mucho menos.
const MAX_FILE: u64 = 8 << 20;
const MAX_LISTED: usize = 5000;

pub enum Picked {
    Use(Arc<Stadium>),
    Close,
}

#[derive(Clone, PartialEq)]
enum Source {
    Official(usize),
    File(PathBuf),
}

pub struct Maps {
    folder: PathBuf,
    files: Vec<PathBuf>,
    search: String,
    chosen: Option<(Source, Result<Preview, String>)>,
    opening: Option<Receiver<Option<PathBuf>>>,
}

/// Un mapa con la pelota puesta, para poder dibujarlo.
struct Preview {
    room: Room,
}

impl Preview {
    fn new(stadium: Arc<Stadium>) -> Self {
        let mut room = Room::new("".into());
        for action in [Action::SetStadium(stadium), Action::StartGame] {
            room.apply(Event { by: 0, action }, &mut ());
        }
        Self { room }
    }

    fn draw(&self, ui: &mut Ui, area: egui::Vec2) {
        let (rect, _) = ui.allocate_exact_size(area, Sense::hover());
        let stadium = &self.room.stadium;
        let fit = |available: f32, half: f64| available / (half.max(1.0) as f32 * 2.1);
        let scale = fit(rect.width(), stadium.width).min(fit(rect.height(), stadium.height));
        field::draw(&ui.painter_at(rect), &self.room, 0, Vec2::default(), scale);
    }
}

fn is_map(path: &Path) -> bool {
    path.extension().is_some_and(|e| ["hbs", "json", "json5"].iter().any(|known| e.eq_ignore_ascii_case(known)))
}

fn read(path: &Path) -> Result<Arc<Stadium>, String> {
    let unreadable = |_| "No se puede leer el archivo".to_owned();
    if fs::metadata(path).map_err(unreadable)?.len() > MAX_FILE {
        return Err("El archivo es demasiado grande para ser un mapa".into());
    }
    let bytes = fs::read(path).map_err(unreadable)?;
    let text = String::from_utf8_lossy(&bytes);
    hbs::parse(text.trim_start_matches('\u{feff}')).map(Arc::new).map_err(|problem| problem.to_string())
}

/// Guarda el mapa de la sala. Devuelve el nombre del archivo.
pub fn save(folder: &Path, stadium: &Stadium) -> Result<String, String> {
    if stadium.builtin.is_some() {
        return Err("Los mapas oficiales ya los tienes".into());
    }
    if !stadium.can_be_stored {
        return Err("Quien hizo este mapa no permite guardarlo".into());
    }
    let name = recordings::safe_name(&name(stadium));
    let name = if name.is_empty() { "mapa" } else { &name };
    recordings::write(folder, name, "hbs", hbs::export(stadium).as_bytes())
        .map_err(|error| format!("No se pudo guardar el mapa: {error}"))
}

pub fn name(stadium: &Stadium) -> String {
    stadium.name.as_ref().map(ToString::to_string).unwrap_or_default()
}

impl Maps {
    pub fn new(folder: PathBuf) -> Self {
        let mut maps = Self { folder, files: Vec::new(), search: String::new(), chosen: None, opening: None };
        maps.list();
        maps
    }

    fn list(&mut self) {
        let entries = fs::read_dir(&self.folder).into_iter().flatten().flatten().take(MAX_LISTED);
        self.files = entries.map(|entry| entry.path()).filter(|path| is_map(path)).collect();
        self.files.sort_by_key(|path| plain(&title(path)));
    }

    pub fn open(&mut self, path: PathBuf) {
        let read = if is_map(&path) { read(&path) } else { Err("Eso no es un mapa: hace falta un .hbs".into()) };
        self.chosen = Some((Source::File(path), read.map(Preview::new)));
    }

    /// Pregunta por un archivo con la ventana de Windows, sin parar la partida.
    fn ask(&mut self, context: &egui::Context) {
        let (sender, receiver) = mpsc::channel();
        let context = context.clone();
        thread::spawn(move || {
            let dialog = rfd::FileDialog::new().set_title("Abrir un mapa");
            let _ = sender.send(dialog.add_filter("Mapas de HaxBall", &["hbs", "json", "json5"]).pick_file());
            context.request_repaint();
        });
        self.opening = Some(receiver);
    }

    fn receive(&mut self) {
        match self.opening.as_ref().map(Receiver::try_recv) {
            None | Some(Err(TryRecvError::Empty)) => {}
            Some(answer) => {
                self.opening = None;
                if let Ok(Some(path)) = answer {
                    self.open(path);
                }
            }
        }
    }

    /// `playing`: con la partida en marcha no se puede cambiar de mapa.
    pub fn show(&mut self, ui: &mut Ui, playing: bool) -> Option<Picked> {
        self.receive();
        let screen = ui.max_rect();
        let (width, height) = ((screen.width() - 80.0).min(820.0), (screen.height() - 170.0).clamp(150.0, 420.0));
        let mut picked = None;
        egui::Window::new("Elegir mapa")
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, size(0.0, 0.0))
            .show(ui.ctx(), |ui| {
                ui.set_width(width);
                ui.horizontal(|ui| {
                    ui.heading("Elegir mapa");
                    ui.add(TextEdit::singleline(&mut self.search).hint_text("Buscar mapa").desired_width(200.0));
                });
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(240.0);
                        ScrollArea::vertical().max_height(height).min_scrolled_height(height).auto_shrink(false).show(
                            ui,
                            |ui| {
                                if self.choices(ui) {
                                    picked = self.usable(playing).map(Picked::Use);
                                }
                            },
                        );
                    });
                    ui.vertical(|ui| {
                        let area = size(ui.available_width(), height - 30.0);
                        match &self.chosen {
                            Some((_, Ok(preview))) => {
                                preview.draw(ui, area);
                                ui.label(RichText::new(name(&preview.room.stadium)).strong());
                            }
                            Some((_, Err(problem))) => {
                                ui.colored_label(theme::BAD, problem);
                            }
                            None => {
                                ui.weak("Elige un mapa para verlo. También puedes soltar un archivo sobre la ventana");
                            }
                        }
                    });
                });
                ui.horizontal(|ui| {
                    let usable = self.usable(playing);
                    let button = Button::new(RichText::new("Usar este mapa").color(Color32::WHITE)).fill(theme::ACCENT);
                    if ui.add_enabled(usable.is_some(), button).clicked() {
                        picked = usable.map(Picked::Use);
                    }
                    if ui.add_enabled(self.opening.is_none(), Button::new("Abrir archivo…")).clicked() {
                        self.ask(ui.ctx());
                    }
                    if ui.button("Carpeta de mapas").clicked() {
                        recordings::show_folder(&self.folder);
                    }
                    if ui.button("Cancelar").clicked() {
                        picked = Some(Picked::Close);
                    }
                    if playing {
                        ui.weak("Para la partida para cambiar de mapa");
                    }
                });
            });
        picked
    }

    fn usable(&self, playing: bool) -> Option<Arc<Stadium>> {
        let (_, Ok(preview)) = self.chosen.as_ref()? else { return None };
        (!playing).then(|| Arc::clone(&preview.room.stadium))
    }

    /// La lista. Devuelve si se eligió uno con doble clic.
    fn choices(&mut self, ui: &mut Ui) -> bool {
        let search = plain(&self.search);
        let (mut clicked, mut double) = (None, false);
        let mut row = |ui: &mut Ui, source: Source, text: String| {
            if !plain(&text).contains(&search) {
                return;
            }
            let selected = self.chosen.as_ref().is_some_and(|(chosen, _)| *chosen == source);
            let response = ui.add(Button::selectable(selected, text).truncate().min_size(size(230.0, 0.0)));
            double |= response.double_clicked();
            if response.clicked() && !selected {
                clicked = Some(source);
            }
        };
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.weak("Mis mapas");
        for path in &self.files {
            row(ui, Source::File(path.clone()), title(path));
        }
        if self.files.is_empty() {
            ui.label(RichText::new("Copia aquí tus archivos .hbs con «Carpeta de mapas»").color(theme::QUIET).small());
        }
        ui.add_space(8.0);
        ui.weak("Oficiales");
        for (i, stadium) in Stadium::builtins().iter().enumerate() {
            row(ui, Source::Official(i), name(stadium));
        }
        match clicked {
            Some(Source::File(path)) => self.open(path),
            Some(Source::Official(i)) => {
                let preview = Preview::new(Arc::clone(&Stadium::builtins()[i]));
                self.chosen = Some((Source::Official(i), Ok(preview)));
            }
            None => {}
        }
        double
    }
}

fn title(path: &Path) -> String {
    path.file_stem().unwrap_or_default().to_string_lossy().into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guarda_abre_y_explica_los_mapas_danados() {
        let folder = std::env::temp_dir().join(format!("haxball-mapas-{}", std::process::id()));
        let text = r#"{ name: "Ñandú: 1/2", width: 300, height: 100, bg: {}, discs: [], vertexes: [], }"#;
        let mut stadium = hbs::parse(text).unwrap();
        let saved = [(); 2].map(|()| save(&folder, &stadium));
        stadium.can_be_stored = false;
        let forbidden = save(&folder, &stadium);
        fs::write(folder.join("roto.hbs"), "\u{feff}{ name: 'x', width: }").unwrap();
        fs::write(folder.join("nota.txt"), "x").unwrap();
        let mut maps = Maps::new(folder.clone());
        let names: Vec<_> = maps.files.iter().map(|f| title(f)).collect();
        let mut open = |name: &str| {
            maps.open(folder.join(name));
            let playing = maps.usable(true).is_some();
            (maps.usable(false).map(|s| super::name(&s)), playing)
        };
        let opened = ["Ñandú 1 2.hbs", "roto.hbs", "nota.txt", "no-existe.hbs"].map(&mut open);
        fs::remove_dir_all(&folder).unwrap();
        assert_eq!(saved, [Ok("Ñandú 1 2.hbs".into()), Ok("Ñandú 1 2 (2).hbs".into())]);
        assert!(forbidden.is_err() && save(&folder, &Stadium::builtins()[0]).is_err());
        assert_eq!(names, ["Ñandú 1 2", "Ñandú 1 2 (2)", "roto"]);
        assert_eq!(opened, [(Some("Ñandú: 1/2".into()), false), (None, false), (None, false), (None, false)]);
    }
}
