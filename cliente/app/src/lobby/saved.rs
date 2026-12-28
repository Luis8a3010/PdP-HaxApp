//! Las salas guardadas por su enlace, que pueden no salir en la lista pública.

use idiomas::{t, tr};

use egui::{Button, Key, RichText, ScrollArea, TextEdit, Ui};
use red::session::RoomId;

use super::{Choice, Lobby, clean::flagged, link_box};
use crate::{
    clean::{self, strong, text, word},
    settings::{MAX_ROOM_NAME, SavedRoom, Settings},
    theme,
};

/// Lo que se está escribiendo de una sala.
struct Draft {
    /// La que se cambia, si no es nueva.
    old: Option<RoomId>,
    name: String,
    link: String,
    problem: bool,
}

#[derive(Default)]
pub struct Saved {
    /// El cuadro del menú clásico.
    pub open: bool,
    draft: Option<Draft>,
    removing: Option<SavedRoom>,
}

enum Click {
    Enter,
    Edit,
    Remove,
}

pub fn address(room: &RoomId) -> String {
    format!("https://www.haxball.com/play?c={}", room.as_str())
}

impl Lobby {
    /// Hay un cuadro de salas guardadas delante.
    pub fn is_editing(&self) -> bool {
        self.saved.draft.is_some() || self.saved.removing.is_some()
    }

    /// Empieza a guardar una sala nueva, con el enlace que ya se tenga.
    pub(super) fn keep_link(&mut self, link: String) {
        self.saved.draft = Some(Draft { old: None, name: String::new(), link, problem: false });
    }

    /// Lo que se sabe ahora de una sala guardada.
    pub(super) fn state(&self, room: &SavedRoom) -> String {
        let Some(row) = self.rows.iter().find(|row| row.room.id == room.id) else {
            return if self.updated.is_some() { t("No sale en la lista pública").into() } else { String::new() };
        };
        let place = flagged(&row.room.flag);
        let place = if place.is_empty() { place } else { format!("{place}, ") };
        format!("{place}{}", tr!("{} de {} jugadores", row.room.players, row.room.max_players))
    }

    pub(super) fn visit(&self, room: &SavedRoom) -> Choice {
        let listed = self.rows.iter().find(|row| row.room.id == room.id);
        let password = listed.is_some_and(|row| row.room.password);
        Choice::Room { id: room.id.clone(), name: room.name.clone(), password }
    }

    /// El apartado del menú moderno.
    pub fn show_saved(&mut self, ui: &mut Ui, settings: &Settings) -> Option<Choice> {
        self.receive();
        let mut click = None;
        ScrollArea::vertical().id_salt("guardadas").auto_shrink(false).show(ui, |ui| {
            ui.set_max_width(ui.available_width() - 14.0);
            ui.weak(t("Entra con un clic en salas que no salen en la lista. Si el dueño vuelve a abrir la sala, su enlace puede cambiar: aquí lo pones al día."));
            ui.add_space(4.0);
            for room in &settings.saved {
                ui.push_id(room.id.as_str(), |ui| {
                    clean::row(ui, &room.name, &self.state(room), 250.0, |ui| {
                        ui.spacing_mut().item_spacing.x = 18.0;
                        let label = RichText::new(t("Entrar")).font(strong(15.5)).color(clean::INK);
                        let button = Button::new(label).fill(egui::Color32::WHITE).corner_radius(19);
                        if ui.add_sized([92.0, 36.0], button).clicked() {
                            click = Some((Click::Enter, room));
                        }
                        for (name, what) in [(t("Editar"), Click::Edit), (t("Borrar"), Click::Remove)] {
                            if word(ui, name, false, text(15.5)).clicked() {
                                click = Some((what, room));
                            }
                        }
                    });
                });
            }
            ui.add_space(10.0);
            if clean::primary(ui, t("Guardar una sala")).clicked() {
                self.saved.draft = Some(Draft { old: None, name: String::new(), link: String::new(), problem: false });
            }
        });
        click.and_then(|(click, room)| self.on_click(&click, room))
    }

    fn on_click(&mut self, click: &Click, room: &SavedRoom) -> Option<Choice> {
        match click {
            Click::Enter => {
                self.saved.open = false;
                return Some(self.visit(room));
            }
            Click::Edit => {
                let (name, link) = (room.name.clone(), address(&room.id));
                self.saved.draft = Some(Draft { old: Some(room.id.clone()), name, link, problem: false });
            }
            Click::Remove => self.saved.removing = Some(room.clone()),
        }
        None
    }

    /// La lista en el menú clásico, en un cuadro.
    pub(super) fn show_saved_box(&mut self, ui: &Ui, settings: &Settings) -> Option<Choice> {
        if !self.saved.open || self.is_editing() {
            return None;
        }
        let (mut click, mut add) = (None, false);
        let mut close = ui.input(|i| i.key_pressed(Key::Escape));
        theme::dialog(ui, t("Salas guardadas"), 520.0, |ui| {
            if settings.saved.is_empty() {
                ui.weak(t("Guarda el enlace de una sala para volver a ella aunque no salga en la lista."));
            }
            ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                for room in &settings.saved {
                    ui.push_id(room.id.as_str(), |ui| {
                        let line = egui::vec2(ui.available_width(), 42.0);
                        ui.allocate_ui_with_layout(line, egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            for (name, what) in
                                [(t("Entrar"), Click::Enter), (t("Editar"), Click::Edit), (t("Borrar"), Click::Remove)]
                            {
                                if ui.button(name).clicked() {
                                    click = Some((what, room));
                                }
                            }
                            ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                                ui.spacing_mut().item_spacing.y = 1.0;
                                ui.add(egui::Label::new(RichText::new(&room.name).font(theme::bold(15.0))).truncate());
                                ui.add(egui::Label::new(RichText::new(self.state(room)).weak()).truncate());
                            });
                        });
                    });
                }
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                add = ui.button(t("Guardar una sala")).clicked();
                close |= ui.button(t("Cerrar")).clicked();
            });
        });
        if add {
            self.keep_link(String::new());
        }
        self.saved.open = !close;
        click.and_then(|(click, room)| self.on_click(&click, room))
    }

    /// Los cuadros de escribir y de borrar. Devuelve si ha cambiado la lista.
    pub fn ask_saved(&mut self, ui: &Ui, settings: &mut Settings) -> bool {
        let escape = ui.input(|i| i.key_pressed(Key::Escape));
        if let Some(room) = &self.saved.removing {
            let (mut go, mut cancel) = (false, escape);
            theme::dialog(ui, t("Borrar sala"), 340.0, |ui| {
                ui.label(tr!("¿Quitar «{}» de tus salas guardadas?", room.name));
                ui.horizontal(|ui| {
                    go = ui.button(t("Borrar")).clicked();
                    cancel |= ui.button(t("Cancelar")).clicked();
                });
            });
            if go {
                settings.saved.retain(|saved| saved.id != room.id);
            }
            if go || cancel {
                self.saved.removing = None;
            }
            return go;
        }
        let Some(draft) = &mut self.saved.draft else { return false };
        let (mut go, mut cancel) = (false, escape);
        let title = if draft.old.is_some() { t("Editar sala") } else { t("Guardar una sala") };
        theme::dialog(ui, title, 400.0, |ui| {
            let label = ui.label(t("Nombre"));
            let edit =
                TextEdit::singleline(&mut draft.name).char_limit(MAX_ROOM_NAME).hint_text(t("Como tú la llames"));
            let edit = ui.add(edit.desired_width(f32::INFINITY)).labelled_by(label.id);
            go = theme::focus(ui, &edit);
            ui.label(t("Enlace"));
            go |= link_box(ui, &mut draft.link, &mut draft.problem, false);
            ui.horizontal(|ui| {
                go |= ui.button(t("Guardar")).clicked();
                cancel |= ui.button(t("Cancelar")).clicked();
            });
        });
        let room = go.then(|| RoomId::parse(&draft.link)).flatten();
        draft.problem |= go && room.is_none();
        let done = room.is_some();
        if let Some(id) = room {
            settings.keep_room(draft.old.as_ref(), id, &draft.name);
        }
        if done || cancel {
            self.saved.draft = None;
        }
        done
    }
}
