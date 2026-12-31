//! La barra de arriba a la derecha, en la partida: grabar, escribir, el sonido, los ajustes y el menú.
//!
//! Con el menú moderno flota y se apaga mientras se juega. Con el clásico es una pieza pegada a la esquina.

use egui::{
    Align2, Area, Color32, CornerRadius, Id, Order, Painter, Pos2, Rect, Response, Role, Sense, Shape, Stroke, Ui,
    Vec2 as Size, WidgetInfo, pos2, vec2 as size,
};
use idiomas::t;

use crate::{clean, theme};

/// Lo que se puede pulsar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pressed {
    Record,
    Chat,
    Sound,
    Options,
    Menu,
}

/// Cómo está la partida, para dibujar la barra.
#[derive(Clone, Copy)]
pub struct State {
    pub modern: bool,
    pub recording: bool,
    pub muted: bool,
    /// Están abiertos los niveles de sonido.
    pub open: bool,
    /// El menú está abierto: la barra no se apaga.
    pub menu: bool,
}

/// Por debajo de este ancho solo cabe el botón del menú, por el marcador.
const NARROW: f32 = 1010.0;

/// Lo que ocupa la barra desde la derecha, con lo que la separa del borde.
pub const fn room(width: f32) -> f32 {
    if width < NARROW { 96.0 } else { 282.0 }
}

fn draw(painter: &Painter, what: Pressed, center: Pos2, ink: Color32, state: State) {
    let at = |x: f32, y: f32| center + size(x, y);
    let pen = Stroke::new(1.5, ink);
    let line = |from: Pos2, to: Pos2| painter.line_segment([from, to], pen);
    match what {
        Pressed::Record => {
            let share = f32::from(ink.a()) / 255.0;
            let red = Color32::from_rgb(0xf0, 0x5a, 0x44).gamma_multiply(share);
            if state.recording {
                painter.circle_filled(center, 9.0, red);
                painter.rect_filled(Rect::from_center_size(center, size(7.0, 7.0)), 1.5, ink);
            } else {
                painter.circle(center, 5.5, red, Stroke::new(1.5, ink));
            }
        }
        Pressed::Chat => {
            let shape = [(-7.0, -6.0), (7.0, -6.0), (7.0, 4.0), (-2.0, 4.0), (-6.0, 7.5), (-6.0, 4.0), (-7.0, 4.0)];
            painter.add(Shape::closed_line(shape.map(|(x, y)| at(x, y)).to_vec(), pen));
        }
        Pressed::Sound => {
            let cone = [(-7.5, -2.5), (-4.5, -2.5), (-0.5, -6.0), (-0.5, 6.0), (-4.5, 2.5), (-7.5, 2.5)];
            painter.add(Shape::closed_line(cone.map(|(x, y)| at(x, y)).to_vec(), pen));
            if state.muted {
                line(at(2.5, -2.5), at(7.5, 2.5));
                line(at(7.5, -2.5), at(2.5, 2.5));
                return;
            }
            for radius in [3.4, 6.6] {
                let arc = (-4..=4).map(|i| at(0.8, 0.0) + Size::angled(i as f32 * 0.2) * radius).collect();
                painter.add(Shape::line(arc, pen));
            }
        }
        Pressed::Options => {
            painter.circle_stroke(center, 2.6, pen);
            // Ocho dientes, con sus hombros.
            let teeth = (0..32).map(|i| {
                let radius = if (i + 1) % 4 < 2 { 8.0 } else { 5.9 };
                center + Size::angled((i as f32 + 0.5) * std::f32::consts::TAU / 32.0) * radius
            });
            painter.add(Shape::closed_line(teeth.collect(), Stroke::new(1.4, ink)));
        }
        Pressed::Menu => {
            for y in [-4.5, 0.0, 4.5] {
                line(at(-6.5, y), at(6.5, y));
            }
        }
    }
}

/// Dibuja la barra. Devuelve dónde está el botón del sonido y lo que se ha pulsado.
pub fn show(ui: &mut Ui, full: Rect, state: State) -> (Rect, Option<Pressed>) {
    let letters = if state.modern { clean::strong(14.0) } else { theme::bold(14.0) };
    let name = ui.painter().layout_no_wrap(t("Menú").into(), letters, Color32::PLACEHOLDER);
    let help = if state.recording { t("Dejar de grabar") } else { t("Grabar") };
    let mut parts = vec![
        (Pressed::Record, help, "F9"),
        (Pressed::Chat, t("Escribir en el chat"), "Enter"),
        (Pressed::Sound, t("Sonido"), ""),
        (Pressed::Options, t("Ajustes"), ""),
        (Pressed::Menu, t("Menú"), "Esc"),
    ];
    if full.width() < NARROW {
        parts.drain(..4);
    }
    // En una ventana muy estrecha el menú se queda en su dibujo.
    let worded = full.width() >= 760.0 || !state.modern;
    let (tall, each) = if state.modern { (36.0, 38.0) } else { (34.0, 38.0) };
    let last = if worded { name.size().x + 54.0 } else { tall };
    let wide = each * (parts.len() - 1) as f32 + last;
    let bar = if state.modern {
        let high = tall + 8.0;
        let gap = if worded { 16.0 } else { 8.0 };
        Rect::from_min_size(full.right_top() + size(-gap - wide - 8.0, gap), size(wide + 8.0, high))
    } else {
        Rect::from_min_size(full.right_top() - size(wide, 0.0), size(wide, tall))
    };
    let near = ui.input(|i| i.pointer.hover_pos()).is_some_and(|at| bar.expand(28.0).contains(at));
    let lit = near || state.open || state.menu;
    let light = if state.modern { ui.ctx().animate_bool_with_time(Id::unique("barra"), lit, 0.16) } else { 1.0 };
    let painter = ui.painter().clone();
    let mix = |from: f32, to: f32| from + (to - from) * light;
    let corner = CornerRadius { sw: 6, ..CornerRadius::ZERO };
    if state.modern {
        let back = Color32::from_rgb(0x16, 0x1d, 0x1b).gamma_multiply(mix(0.42, 0.84));
        painter.rect_filled(bar, bar.height() / 2.0, back);
    } else {
        painter.rect_filled(bar, corner, theme::RAISED);
    }
    let (mut left, mut pressed, mut sound) = (bar.left() + if state.modern { 4.0 } else { 0.0 }, None, bar);
    let count = parts.len();
    for (i, (what, help, key)) in parts.into_iter().enumerate() {
        let wide = if what == Pressed::Menu { last } else { each };
        let rect = Rect::from_min_size(pos2(left, bar.center().y - tall / 2.0), size(wide, tall));
        left += wide;
        let response = ui.interact(rect, ui.scope_id().with(("barra", i + 5 - count)), Sense::CLICK);
        response.widget_info(|| WidgetInfo::labeled(Role::Button, true, help));
        let (over, down) = (response.hovered(), response.is_pointer_button_down_on());
        let mut ink = Color32::WHITE;
        if state.modern {
            let white = what == Pressed::Menu || what == Pressed::Sound && state.open;
            let shape = if what == Pressed::Menu { rect } else { Rect::from_center_size(rect.center(), size(36.0, 36.0)) };
            let fill = match (white, over) {
                (true, true) => Color32::from_rgb(0xdd, 0xe3, 0xe0),
                (true, false) => Color32::WHITE.gamma_multiply(mix(0.14, 1.0)),
                (false, true) => Color32::from_white_alpha(if down { 66 } else { 44 }),
                _ => Color32::TRANSPARENT,
            };
            painter.rect_filled(shape, shape.height() / 2.0, fill);
            let dark = white && light > 0.5;
            ink = if dark { clean::INK } else { Color32::WHITE.gamma_multiply(mix(0.75, 1.0)) };
        } else {
            let edge = if i == 0 { corner } else { CornerRadius::ZERO };
            if down || what == Pressed::Sound && state.open {
                painter.rect_filled(rect, edge, theme::PRESSED);
            } else if over {
                painter.rect_filled(rect, edge, theme::HOVER);
            }
            if i > 0 {
                painter.vline(rect.left(), rect.y_range(), (1.0, Color32::from_rgb(0x1b, 0x38, 0x4f)));
            }
        }
        let spot = if what == Pressed::Menu && worded { rect.left() + 24.0 } else { rect.center().x };
        draw(&painter, what, pos2(spot, rect.center().y), ink, state);
        if what == Pressed::Menu && worded {
            painter.galley(pos2(rect.left() + 39.0, rect.center().y - name.size().y / 2.0), name.clone(), ink);
        }
        if what == Pressed::Sound {
            sound = rect;
        }
        if response.clicked() {
            pressed = Some(what);
        }
        if over {
            let help = if key.is_empty() { help.to_owned() } else { format!("{help} ({key})") };
            response.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(help);
        }
    }
    (sound, pressed)
}

/// Un nivel de sonido, con su nombre.
fn level(ui: &mut Ui, name: &str, value: &mut f32, modern: bool) -> Response {
    let (rect, _) = ui.allocate_exact_size(size(ui.available_width(), 32.0), Sense::hover());
    let font = if modern { clean::text(14.0) } else { egui::FontId::proportional(14.0) };
    let words = clean::clipped(ui, name, font.clone(), Color32::WHITE, 76.0);
    ui.painter().galley(pos2(rect.left(), rect.center().y - words.size().y / 2.0), words, Color32::WHITE);
    let track = Rect::from_x_y_ranges(rect.left() + 92.0..=rect.right() - 44.0, rect.y_range());
    let response = ui.interact(track.expand2(size(8.0, 0.0)), ui.scope_id().with(name), Sense::CLICK | Sense::DRAG);
    response.widget_info(|| WidgetInfo::slider(true, f64::from(*value), name));
    if let Some(at) = response.interact_pointer_pos() {
        *value = ((at.x - track.left()) / track.width()).clamp(0.0, 1.0);
    }
    let (line, knob) = (track.center().y, track.left() + track.width() * *value);
    let rail = Rect::from_x_y_ranges(track.x_range(), line - 2.0..=line + 2.0);
    let full = if modern { Color32::WHITE } else { Color32::from_rgb(0x5a, 0x9c, 0xcf) };
    ui.painter().rect_filled(rail, 2.0, Color32::from_white_alpha(50));
    ui.painter().rect_filled(rail.with_max_x(knob), 2.0, full);
    ui.painter().circle_filled(pos2(knob, line), if response.hovered() { 8.0 } else { 7.0 }, Color32::WHITE);
    let part = format!("{:.0} %", *value * 100.0);
    ui.painter().text(rect.right_center(), Align2::RIGHT_CENTER, part, font, theme::QUIET);
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Los niveles, debajo de su botón. Devuelve si hay que cerrarlos.
pub fn sounds(ui: &Ui, button: Rect, modern: bool, levels: &mut [(&str, &mut f32)]) -> bool {
    let wide = 300.0;
    let corner = pos2(button.center().x - wide / 2.0, button.bottom() + if modern { 14.0 } else { 6.0 });
    let left = corner.x.min(ui.max_rect().right() - wide - 16.0);
    let area = Area::new(Id::unique("niveles")).order(Order::Foreground).fixed_pos(pos2(left, corner.y));
    let shown = area.show(ui.ctx(), |ui| {
        let frame = if modern {
            egui::Frame::new().fill(Color32::from_rgba_unmultiplied(0x16, 0x1d, 0x1b, 238)).corner_radius(20)
        } else {
            let edge = Stroke::new(1.0, theme::EDGE);
            egui::Frame::new().fill(theme::BACKGROUND).stroke(edge).corner_radius(6)
        };
        frame.inner_margin(egui::Margin::symmetric(20, 12)).show(ui, |ui| {
            ui.set_width(wide - 40.0);
            ui.spacing_mut().item_spacing.y = 4.0;
            for (name, value) in levels {
                level(ui, name, value, modern);
            }
        });
    });
    let outside = |at: Pos2| !shown.response.rect.contains(at) && !button.contains(at);
    ui.input(|i| i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(outside))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deja_sitio_al_marcador() {
        for width in [640.0, 800.0, 1010.0, 1280.0, 1920.0] {
            // La barra más ancha de los marcadores de HaxBall, centrada.
            assert!(width / 2.0 - 221.5 >= room(width) || width < 700.0, "{width}");
        }
    }
}
