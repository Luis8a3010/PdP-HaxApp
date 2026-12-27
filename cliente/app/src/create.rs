//! Crear una sala propia.

use egui::{Align2, Button, Color32, Key, RichText, Slider, TextEdit, Ui};

use crate::{
    settings::{MAX_ROOM_NAME, ROOM_PLAYERS, Settings},
    theme,
};

const MAX_PASSWORD: usize = 30;

/// Lo escrito hasta ahora. La contraseña no se recuerda de una vez para otra.
#[derive(Default)]
pub struct Create {
    pub password: String,
}

pub enum Outcome {
    Open,
    Cancel,
}

impl Create {
    pub fn show(&mut self, ui: &mut Ui, settings: &mut Settings) -> Option<Outcome> {
        let (mut go, mut cancel) = (false, ui.input(|i| i.key_pressed(Key::Escape)));
        egui::Window::new("Crear sala")
            .title_bar(false)
            .resizable(false)
            .collapsible(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ui.ctx(), |ui| {
                ui.set_width(380.0);
                ui.heading("Crear sala");
                let label = ui.label("Nombre");
                let edit = TextEdit::singleline(&mut settings.room_name).char_limit(MAX_ROOM_NAME);
                ui.add(edit.desired_width(f32::INFINITY)).labelled_by(label.id);
                password_box(ui, &mut self.password);
                ui.horizontal(|ui| {
                    let label = ui.label("Plazas");
                    ui.add(Slider::new(&mut settings.room_players, ROOM_PLAYERS)).labelled_by(label.id);
                });
                ui.checkbox(&mut settings.room_listed, "Enseñarla en la lista pública");
                let who = if settings.room_listed {
                    "La verá cualquiera, con tu país y una distancia aproximada"
                } else {
                    "Solo entrará quien tenga el enlace"
                };
                ui.label(RichText::new(who).color(theme::QUIET).small());
                ui.add_space(4.0);
                let ready = !settings.room_name.trim().is_empty();
                go = ready && ui.input(|i| i.key_pressed(Key::Enter));
                ui.horizontal(|ui| {
                    let button = Button::new(RichText::new("Crear").color(Color32::WHITE)).fill(theme::ACCENT);
                    go |= ui.add_enabled(ready, button).clicked();
                    cancel |= ui.button("Cancelar").clicked();
                });
            });
        if go { Some(Outcome::Open) } else { cancel.then_some(Outcome::Cancel) }
    }
}

/// Una contraseña a la vista: es para dársela a otros.
pub fn password_box(ui: &mut Ui, password: &mut String) -> egui::Response {
    let label = ui.label("Contraseña");
    let edit = TextEdit::singleline(password).char_limit(MAX_PASSWORD).hint_text("Sin contraseña");
    ui.add(edit.desired_width(f32::INFINITY)).labelled_by(label.id)
}
