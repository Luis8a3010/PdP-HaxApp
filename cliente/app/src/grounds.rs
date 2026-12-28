//! La pantalla Estadios: se ve cada uno por fuera, dando la vuelta, y se elige dónde se juega.

use std::{sync::Arc, time::Duration};

use egui::{
    Align2, Color32, ColorImage, Image, Key, Painter, Rect, RichText, Role, ScrollArea, Sense, TextureHandle,
    TextureOptions, Ui, UiBuilder, WidgetInfo, pos2, vec2 as size,
};
use idiomas::t;
use nucleo::{room::Room, stadium::Stadium, stadium::Vec2};

use crate::{
    arena::{self, Extra, VENUES, Venue},
    backdrop::Mask,
    clean::{self, BAD, GOLD, Plan, QUIET, strong, tapped, text, toggle},
    dresser::moved,
    field::{Shot, depth::Effects},
    look::{Look, Mode},
    options::sights,
    settings::Settings,
    skin::Wardrobe,
};

pub const TABS: [&str; 3] = ["Todos", "Europa", "América"];

/// Una foto pequeña de cada uno, sacada con el propio programa.
macro_rules! pictures {
    ($($name:literal),*) => { [$(include_bytes!(concat!("../estadios/", $name, ".jpg")) as &[u8]),*] };
}
static PICTURES: [&[u8]; VENUES.len()] = pictures!(
    "original",
    "camp_nou",
    "bernabeu",
    "wembley",
    "old_trafford",
    "munich",
    "dortmund",
    "san_siro",
    "maracana",
    "bombonera",
    "azteca"
);

#[derive(Default)]
pub struct Grounds {
    pub tab: usize,
    /// El que se mira, que puede no ser donde se juega.
    venue: Option<Venue>,
    pictures: [Option<TextureHandle>; VENUES.len()],
    sample: Option<(Room, Effects)>,
}

impl Grounds {
    /// Al salir se olvida lo que se miraba sin llegar a usarlo.
    pub fn close(&mut self) {
        *self = Self { tab: self.tab, ..Self::default() };
    }

    fn texture(&mut self, ui: &Ui, venue: Venue) -> Option<&TextureHandle> {
        let at = VENUES.iter().position(|(v, ..)| *v == venue)?;
        if self.pictures[at].is_none() {
            let picture = image::load_from_memory(PICTURES[at]).ok()?.into_rgb8();
            let sides = [picture.width() as usize, picture.height() as usize];
            let picture = ColorImage::from_rgb(sides, picture.as_raw());
            self.pictures[at] = Some(ui.ctx().load_texture(venue.key(), picture, TextureOptions::LINEAR));
        }
        self.pictures[at].as_ref()
    }

    /// La foto de uno, llenando `rect` sin deformarse.
    pub fn picture(&mut self, ui: &Ui, rect: Rect, venue: Venue, radius: u8) {
        let Some(texture) = self.texture(ui, venue) else { return };
        let (own, wanted) = (texture.resolution_vec2(), rect.size());
        let k = (wanted.x / own.x).max(wanted.y / own.y).max(1e-3);
        let seen = Rect::from_center_size(pos2(0.5, 0.5), wanted / (own * k));
        Image::new(texture).uv(seen).corner_radius(radius).paint_at(ui, rect);
    }

    /// El estadio entero, dando la vuelta.
    fn stroll(&mut self, ui: &Ui, rect: Rect, venue: Venue, settings: &Settings, mask: Mask) {
        if arena::broken() {
            return self.picture(ui, rect, venue, 22);
        }
        let (room, effects) = self.sample.get_or_insert_with(|| {
            let mut room = Room::new("".into());
            if let Some(map) =
                Stadium::builtins().iter().find(|map| map.name.as_ref().is_some_and(|name| name.to_string() == "Big"))
            {
                room.stadium = Arc::clone(map);
            }
            (room, Effects::default())
        });
        let mut look = Look::new(Mode::Experimental);
        let own = settings.look();
        (look.red, look.blue) = (own.red, own.blue);
        if let Some(depth) = settings.looks[Mode::Experimental as usize].depth {
            look.depth = Some(depth);
        }
        let extra = Extra { venue, neural: false, ..Extra::default() };
        let shot = Shot { camera: Vec2::default(), scale: 1.0, clear: rect };
        let turn = arena::stroll(ui.input(|i| i.time));
        let painter = ui.painter_at(rect);
        effects.draw_real(&painter, room, -1, &shot, &look, &Wardrobe::default(), &extra, Some(turn));
        mask.round(&ui.painter_at(rect.expand(1.0)), rect, 22.0);
        // Es un paseo: no hace falta ir a todo lo que da la pantalla.
        ui.ctx().request_repaint_after(Duration::from_millis(25));
    }

    pub fn show(&mut self, ui: &mut Ui, plan: &Plan, settings: &mut Settings, keys: bool, mask: Mask) {
        let all: Vec<Venue> = VENUES
            .iter()
            .map(|(venue, ..)| *venue)
            .filter(|venue| match self.tab {
                1 => !venue.is_american() && *venue != Venue::Original,
                2 => venue.is_american(),
                _ => true,
            })
            .collect();
        let mut venue = self.venue.unwrap_or(settings.extra.venue);
        if !all.contains(&venue) {
            venue = all[0];
        }
        const ACROSS: usize = 3;
        if keys {
            let at = all.iter().position(|v| *v == venue).unwrap_or(0);
            venue = all[moved(ui, at, all.len(), ACROSS)];
        }
        let high = (plan.main.width() * 0.5).min(plan.main.height() * 0.56).max(120.0);
        let top = plan.main.with_max_y(plan.main.top() + high);
        self.stroll(ui, top, venue, settings, mask);

        let mut clicked = None;
        let below = plan.main.with_min_y(top.bottom() + 12.0);
        ui.scope_builder(UiBuilder::new().max_rect(below), |ui| {
            ScrollArea::vertical().id_salt(("estadios", self.tab)).auto_shrink(false).show(ui, |ui| {
                ui.set_max_width(ui.available_width() - 14.0);
                if plan.side.is_none() {
                    self.adjust(ui, venue, settings);
                    ui.add_space(12.0);
                }
                clicked = self.grid(ui, &all, venue, ACROSS);
            });
        });
        let venue = clicked.unwrap_or(venue);
        if let Some(side) = plan.side {
            ui.scope_builder(UiBuilder::new().max_rect(side), |ui| self.adjust(ui, venue, settings));
        }
        if keys && tapped(ui, Key::Enter) {
            choose(settings, venue);
        }
        self.venue = Some(venue);
    }

    fn grid(&mut self, ui: &mut Ui, all: &[Venue], chosen: Venue, across: usize) -> Option<Venue> {
        const GAP: f32 = 12.0;
        let width = (ui.available_width() - GAP * (across - 1) as f32) / across as f32;
        let high = width * 0.5 + 34.0;
        let lines = all.len().div_ceil(across) as f32;
        let (whole, _) = ui.allocate_exact_size(size(ui.available_width(), lines * high), Sense::hover());
        let mut clicked = None;
        for (i, venue) in all.iter().enumerate() {
            let corner = whole.min + size((i % across) as f32 * (width + GAP), (i / across) as f32 * high);
            let rect = Rect::from_min_size(corner, size(width, high - 6.0));
            let response = ui.interact(rect, ui.scope_id().with(venue.key()), Sense::click());
            let on = *venue == chosen;
            response.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, on, venue.name()));
            let photo = rect.with_max_y(rect.top() + width * 0.5);
            let arrows = [Key::ArrowUp, Key::ArrowDown, Key::ArrowLeft, Key::ArrowRight];
            if on && ui.input(|i| arrows.iter().any(|key| i.key_pressed(*key))) {
                ui.scroll_to_rect(rect, None);
            }
            if ui.is_rect_visible(rect) {
                self.picture(ui, photo, *venue, 14);
                let bright = on || response.hovered() || response.has_focus();
                if bright {
                    let line = egui::Stroke::new(if on { 2.5 } else { 1.0 }, Color32::WHITE);
                    ui.painter().rect_stroke(photo, 14.0, line, egui::StrokeKind::Inside);
                }
                let (font, color) = if on { (strong(15.0), Color32::WHITE) } else { (text(15.0), QUIET) };
                let color = if bright { Color32::WHITE } else { color };
                let name = clean::clipped(ui, venue.name(), font, color, width);
                let at = pos2(photo.center().x - name.size().x / 2.0, photo.bottom() + 4.0);
                ui.painter().galley(at, name, color);
            }
            if response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                clicked = Some(*venue);
            }
        }
        clicked
    }

    /// De dónde es, y jugar en él.
    fn adjust(&self, ui: &mut Ui, venue: Venue, settings: &mut Settings) {
        clean::headline(ui, venue.name(), 23.0);
        ui.label(RichText::new(venue.about()).font(text(16.0)).color(QUIET));
        ui.add_space(8.0);
        let used = settings.extra.stadium && settings.extra.venue == venue;
        let label = if used { t("En uso") } else { t("Usar este") };
        if ui.add_enabled_ui(!used, |ui| clean::primary(ui, label)).inner.clicked() {
            choose(settings, venue);
        }
        ui.add_space(8.0);
        let mut on = settings.extra.stadium;
        toggle(ui, &mut on, t("Estadio 3D"), t("Apagado, se juega solo con la cancha"));
        if on != settings.extra.stadium {
            settings.set_arena(on);
        }
        if on {
            sights(ui, &mut settings.extra);
        }
        if arena::broken() {
            ui.label(RichText::new(t("Tu tarjeta gráfica no puede con el estadio 3D")).color(BAD));
        } else if on && settings.mode != Mode::Experimental {
            ui.label(RichText::new(t("Solo se ve con los gráficos en Experimental")).color(GOLD));
            if clean::word(ui, t("Cambiar a Experimental"), true, strong(16.0)).clicked() {
                settings.mode = Mode::Experimental;
            }
        }
    }
}

fn choose(settings: &mut Settings, venue: Venue) {
    settings.extra.venue = venue;
    settings.set_arena(true);
}

/// El que se usa, para la portada.
pub fn showcase(painter: &Painter, rect: Rect, settings: &Settings) {
    if !settings.extra.stadium {
        painter.text(
            rect.left_bottom() + size(14.0, -12.0),
            Align2::LEFT_BOTTOM,
            t("Apagado"),
            strong(16.0),
            Color32::WHITE,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hay_una_foto_de_cada_estadio() {
        for (picture, (venue, ..)) in PICTURES.iter().zip(VENUES) {
            let picture = image::load_from_memory(picture).unwrap();
            assert!(picture.width() >= 320 && picture.height() >= 160, "{venue:?}");
        }
    }

    #[test]
    fn usar_un_estadio_lo_enciende() {
        let mut settings = Settings::default();
        choose(&mut settings, Venue::Wembley);
        assert!(settings.extra.stadium && settings.extra.venue == Venue::Wembley);
        // Desde arriba del todo no se vería nada de lo que se levanta.
        assert!(settings.looks[Mode::Experimental as usize].depth.unwrap().tilt >= 0.4);
        // Los gráficos no se cambian solos.
        assert_eq!(settings.mode, Settings::default().mode);
    }
}
