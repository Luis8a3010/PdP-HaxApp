//! Las piezas del menú limpio: texto sobre la cancha, sin cajas.

use egui::{
    Align, Align2, Button, Color32, CornerRadius, FontFamily, FontId, Frame, Galley, Id, Key, Label, Layout, Margin,
    Painter, Popup, Rect, Response, RichText, Role, Sense, Shape, Slider, Stroke, Style, TextStyle, TextWrapMode, Ui,
    UiBuilder, WidgetInfo, WidgetText,
    emath::TSTransform,
    pos2,
    style::HandleShape,
    text::{LayoutJob, TextWrapping},
    vec2 as size,
};
use idiomas::{t, tr};
use std::{ops::RangeInclusive, sync::Arc};

use crate::look::Rgb;

pub const TEXT: &str = "limpia";
pub const STRONG: &str = "limpia-negrita";
pub const WIDE: &str = "ancha";
pub const NARROW: &str = "estrecha";
/// Las del modo Clásico.
pub const PLAIN: &str = "abierta";
pub const PLAIN_BOLD: &str = "abierta-negrita";

type Coords = &'static [(&'static [u8; 4], f32)];

/// Las letras propias: su nombre, el archivo y el grosor y ancho que se usan de él.
pub const LETTERS: [(&str, &[u8], Coords); 6] = [
    (TEXT, include_bytes!("../letras/SchibstedGrotesk.ttf"), &[(b"wght", 450.0)]),
    (STRONG, include_bytes!("../letras/SchibstedGrotesk.ttf"), &[(b"wght", 700.0)]),
    (WIDE, include_bytes!("../letras/Archivo.ttf"), &[(b"wght", 800.0), (b"wdth", 125.0)]),
    (NARROW, include_bytes!("../letras/Archivo.ttf"), &[(b"wght", 700.0), (b"wdth", 72.0)]),
    (PLAIN, include_bytes!("../letras/OpenSans.ttf"), &[(b"wght", 400.0)]),
    (PLAIN_BOLD, include_bytes!("../letras/OpenSans.ttf"), &[(b"wght", 700.0)]),
];

/// Lo que se lee sobre blanco.
pub const INK: Color32 = Color32::from_rgb(0x14, 0x18, 0x1a);
pub const RED: Color32 = Color32::from_rgb(0xe5, 0x53, 0x3d);
pub const BLUE: Color32 = Color32::from_rgb(0x4a, 0x80, 0xd9);
pub const GOOD: Color32 = Color32::from_rgb(0x8f, 0xdc, 0xae);
pub const BAD: Color32 = Color32::from_rgb(0xf3, 0x9a, 0x8a);
pub const GOLD: Color32 = Color32::from_rgb(0xe3, 0xc2, 0x6b);
/// Texto que acompaña, y opciones sin elegir.
pub const QUIET: Color32 = Color32::from_rgb(0xc6, 0xcd, 0xca);
pub const DIM: Color32 = Color32::from_rgb(0x9b, 0xa3, 0x9f);
/// Botones y cajas donde se escribe.
pub const GLASS: Color32 = Color32::from_rgb(0x36, 0x3f, 0x3c);
pub const GLASS_HOVER: Color32 = Color32::from_rgb(0x4a, 0x55, 0x51);
const PANEL: Color32 = Color32::from_rgb(0x16, 0x1d, 0x1b);

const ROUND: CornerRadius = CornerRadius::same(24);

fn font(points: f32, name: &str) -> FontId {
    FontId::new(points, FontFamily::Name(name.into()))
}

pub fn text(points: f32) -> FontId {
    font(points, TEXT)
}

pub fn strong(points: f32) -> FontId {
    font(points, STRONG)
}

/// La letra ancha de los títulos. Va siempre en mayúsculas, salvo las unidades.
pub fn wide(points: f32) -> FontId {
    font(points, WIDE)
}

/// La de los marcadores.
pub fn narrow(points: f32) -> FontId {
    font(points, NARROW)
}

/// Pone este aspecto a todo lo que se dibuje en `ui`.
pub fn dress(ui: &mut Ui) {
    dress_style(ui.style_mut());
}

fn dress_style(style: &mut Style) {
    for (kind, font) in [
        (TextStyle::Body, text(16.0)),
        (TextStyle::Button, strong(15.5)),
        (TextStyle::Small, text(14.0)),
        (TextStyle::Heading, wide(21.0)),
    ] {
        style.text_styles.insert(kind, font);
    }
    style.spacing.item_spacing = size(10.0, 10.0);
    style.spacing.button_padding = size(18.0, 8.0);
    style.spacing.interact_size.y = 36.0;
    style.spacing.slider_width = 150.0;
    style.spacing.slider_rail_height = 5.0;
    let visuals = &mut style.visuals;
    visuals.window_corner_radius = ROUND;
    visuals.window_fill = PANEL;
    visuals.extreme_bg_color = GLASS;
    visuals.selection.bg_fill = Color32::from_rgb(0xe9, 0xed, 0xeb);
    visuals.selection.stroke = Stroke::new(1.0, INK);
    visuals.weak_text_color = Some(QUIET);
    visuals.slider_trailing_fill = true;
    visuals.handle_shape = HandleShape::Circle;
    let widgets = &mut visuals.widgets;
    for (widget, fill) in [
        (&mut widgets.inactive, GLASS),
        (&mut widgets.hovered, GLASS_HOVER),
        (&mut widgets.active, GLASS_HOVER),
        (&mut widgets.open, GLASS_HOVER),
    ] {
        (widget.weak_bg_fill, widget.bg_fill) = (fill, fill);
        widget.corner_radius = CornerRadius::same(18);
        widget.fg_stroke.color = Color32::WHITE;
        widget.expansion = 0.0;
    }
}

/// Lo que se despliega al pulsar algo.
pub fn popup(response: &Response, content: impl FnOnce(&mut Ui)) {
    let frame = Frame::new().fill(PANEL).corner_radius(18).inner_margin(Margin::same(12));
    Popup::menu(response).style(dress_style as fn(&mut Style)).frame(frame).show(|ui| {
        ui.spacing_mut().item_spacing.y = 6.0;
        content(ui);
    });
}

pub fn is_dressed(ui: &Ui) -> bool {
    ui.visuals().window_corner_radius == ROUND
}

/// El fondo de los cuadros.
pub fn frame() -> Frame {
    Frame::new().fill(PANEL).corner_radius(ROUND).inner_margin(Margin::same(24))
}

/// El fondo de un panel que va encima de la imagen.
pub fn panel_shape(rect: Rect) -> egui::epaint::RectShape {
    egui::epaint::RectShape::filled(rect, 20.0, Color32::from_rgba_unmultiplied(0x10, 0x16, 0x14, 222))
}

/// Una pulsación nueva: mantener la tecla no cuenta.
pub fn tapped(ui: &Ui, wanted: Key) -> bool {
    ui.input(|i| {
        let is =
            |e: &egui::Event| matches!(e, egui::Event::Key { key, pressed: true, repeat: false, .. } if *key == wanted);
        i.events.iter().any(is)
    })
}

/// Texto en una línea, recortado si no cabe.
pub fn clipped(ui: &Ui, text: impl Into<String>, font: FontId, color: Color32, width: f32) -> Arc<Galley> {
    let text = WidgetText::from(RichText::new(text).font(font.clone()).color(color));
    text.into_galley(ui, Some(TextWrapMode::Truncate), width.max(10.0), font)
}

/// Lo mismo, sin una interfaz donde apoyarse.
pub fn shorten(painter: &Painter, text: String, font: FontId, color: Color32, width: f32) -> Arc<Galley> {
    let mut job = LayoutJob::simple_singleline(text, font, color);
    job.wrap = TextWrapping::truncate_at_width(width.max(10.0));
    painter.layout_job(job)
}

pub fn headline(ui: &mut Ui, text: &str, points: f32) -> Response {
    ui.add(Label::new(RichText::new(text.to_uppercase()).font(wide(points)).color(Color32::WHITE)).wrap())
}

/// Una cifra grande con sus unidades más pequeñas al lado.
pub fn figure(ui: &mut Ui, value: &str, unit: &str) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let value = ui.label(RichText::new(value).font(wide(52.0)).color(Color32::WHITE));
        let unit = clipped(ui, unit, wide(22.0), Color32::WHITE, ui.available_width());
        // Las dos se apoyan en la misma línea.
        let (rect, _) = ui.allocate_exact_size(size(unit.size().x, value.rect.height()), Sense::hover());
        ui.painter().galley(pos2(rect.left(), rect.bottom() - unit.size().y - 8.0), unit, Color32::WHITE);
    });
}

/// La acción principal de cada pantalla.
pub fn primary(ui: &mut Ui, text: &str) -> Response {
    let text = RichText::new(text).font(strong(16.5)).color(INK);
    let button = Button::new(text).fill(Color32::WHITE).corner_radius(24).min_size(size(0.0, 46.0));
    let response = ui.scope(|ui| {
        ui.spacing_mut().button_padding.x = 26.0;
        ui.add(button)
    });
    pointed(ui, response.inner, 24.0)
}

/// La mano al pasar, y un aro donde está el teclado.
fn pointed(ui: &Ui, response: Response, radius: f32) -> Response {
    if response.has_focus() {
        let ring = Stroke::new(2.0, Color32::WHITE);
        ui.painter().rect_stroke(response.rect.expand(3.0), radius + 3.0, ring, egui::StrokeKind::Outside);
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Texto que se pulsa. Lo encendido va en blanco y lo demás, apagado.
pub fn word(ui: &mut Ui, text: &str, on: bool, letter: FontId) -> Response {
    let galley = ui.painter().layout_no_wrap(text.to_owned(), letter, Color32::PLACEHOLDER);
    let height = galley.size().y.max(28.0);
    let (rect, response) = ui.allocate_exact_size(size(galley.size().x, height), Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::Button, true, on, text));
    let color = if on || response.hovered() { Color32::WHITE } else { DIM };
    ui.painter().galley(pos2(rect.left(), rect.center().y - galley.size().y / 2.0), galley, color);
    pointed(ui, response, 6.0)
}

/// Las opciones de un apartado, en columna. La elegida crece. Devuelve la que se pulsa.
pub fn nav(ui: &mut Ui, area: Rect, items: &[&str], chosen: usize, letters: [f32; 2], step: f32) -> Option<usize> {
    let mut clicked = None;
    for (i, name) in items.iter().enumerate() {
        let top = area.top() + step * i as f32;
        let id = ui.scope_id().with(("opcion", *name));
        let share = ui.ctx().animate_bool_with_time(id, i == chosen, 0.14);
        let [small, big] = letters;
        // Quieta se dibuja con su letra. A medio camino se estira la grande, sin crear letras nuevas.
        let points = if share == 0.0 { small } else { big };
        let scale = if share == 0.0 { 1.0 } else { (small + (big - small) * share) / big };
        let galley = ui.painter().layout_no_wrap(name.to_uppercase(), wide(points), Color32::PLACEHOLDER);
        let drawn = galley.size() * scale;
        let rect = Rect::from_min_size(pos2(area.left(), top), size(drawn.x.min(area.width()), step));
        let response = ui.interact(rect, id, Sense::click());
        response.widget_info(|| WidgetInfo::selected(Role::Tab, true, i == chosen, *name));
        let color = if response.hovered() { Color32::WHITE } else { DIM.lerp_to_gamma(Color32::WHITE, share) };
        let mut shape = Shape::galley(egui::Pos2::ZERO, galley, color);
        shape.transform(TSTransform::new(size(rect.left(), rect.center().y - drawn.y / 2.0), scale));
        ui.painter().add(shape);
        if pointed(ui, response, 6.0).clicked() {
            clicked = Some(i);
        }
    }
    clicked
}

/// Las mismas opciones en una o varias filas, para ventanas estrechas.
pub fn nav_row(ui: &mut Ui, items: &[&str], chosen: usize) -> Option<usize> {
    let mut clicked = None;
    let height = std::mem::replace(&mut ui.spacing_mut().interact_size.y, 28.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = size(20.0, 2.0);
        for (i, name) in items.iter().enumerate() {
            if word(ui, &name.to_uppercase(), i == chosen, wide(14.5)).clicked() {
                clicked = Some(i);
            }
        }
    });
    ui.spacing_mut().interact_size.y = height;
    clicked
}

/// Las teclas que valen, abajo a la izquierda. Las que no caben no salen.
pub fn foot(ui: &Ui, area: Rect, keys: &[(&str, &str)]) {
    let painter = ui.painter();
    let mut x = area.left();
    for (key, text_) in keys {
        let key = painter.layout_no_wrap((*key).into(), strong(13.5), INK);
        let label = painter.layout_no_wrap((*text_).into(), text(15.5), QUIET);
        let pill = Rect::from_min_size(pos2(x, area.top()), size(key.size().x + 20.0, 27.0));
        let end = pill.right() + 9.0 + label.size().x;
        if end > area.right() {
            return;
        }
        painter.rect_filled(pill, 14.0, Color32::from_white_alpha(230));
        painter.galley(pill.center() - key.size() / 2.0, key, INK);
        painter.galley(pos2(pill.right() + 9.0, pill.center().y - label.size().y / 2.0), label, QUIET);
        x = end + 26.0;
    }
}

/// Un ajuste: su nombre y su explicación a la izquierda, y a la derecha lo que se cambia.
/// `width` es lo que ocupa eso; si no cabe al lado, va debajo.
pub fn row(ui: &mut Ui, name: &str, help: &str, width: f32, control: impl FnOnce(&mut Ui)) {
    let all = ui.available_width();
    let beside = width < all * 0.62;
    let room = if beside { all - width - 18.0 } else { all };
    let lay = |text: &str, font, color| ui.painter().layout(text.to_owned(), font, color, room);
    let title = lay(name, strong(17.0), Color32::WHITE);
    let help = (!help.is_empty()).then(|| lay(help, text(14.5), QUIET));
    let words = title.size().y + help.as_ref().map_or(0.0, |h| h.size().y + 1.0);
    let height = if beside { words.max(36.0) } else { words + 42.0 };
    let (rect, _) = ui.allocate_exact_size(size(all, height + 10.0), Sense::hover());
    let top = if beside { rect.center().y - words / 2.0 } else { rect.top() + 3.0 };
    let under = top + title.size().y + 1.0;
    ui.painter().galley(pos2(rect.left(), top), title, Color32::WHITE);
    if let Some(help) = help {
        ui.painter().galley(pos2(rect.left(), under), help, QUIET);
    }
    let (place, layout) = if beside {
        (rect.with_min_x(rect.right() - width), Layout::right_to_left(Align::Center))
    } else {
        (rect.with_min_y(rect.bottom() - 40.0), Layout::left_to_right(Align::Center))
    };
    let mut inside = ui.new_child(UiBuilder::new().max_rect(place).layout(layout).id_salt(name));
    control(&mut inside);
}

pub fn switch(ui: &mut Ui, on: &mut bool, name: &str) -> Response {
    let (rect, mut response) = ui.allocate_exact_size(size(46.0, 26.0), Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    response.widget_info(|| WidgetInfo::selected(Role::CheckBox, ui.is_enabled(), *on, name));
    let share = ui.ctx().animate_bool_with_time(response.id, *on, 0.12);
    let fill = GLASS_HOVER.lerp_to_gamma(RED, share);
    ui.painter().rect_filled(rect, 13.0, fill);
    let knob = pos2(egui::lerp(rect.left() + 13.0..=rect.right() - 13.0, share), rect.center().y);
    let tone = if ui.is_enabled() { Color32::WHITE } else { DIM };
    ui.painter().circle_filled(knob, 10.0, tone);
    pointed(ui, response, 13.0)
}

pub fn toggle(ui: &mut Ui, on: &mut bool, name: &str, help: &str) {
    row(ui, name, help, 46.0, |ui| {
        switch(ui, on, name);
    });
}

const SLIDER: f32 = 236.0;

pub fn slider(ui: &mut Ui, slider: Slider, name: &str, help: &str) {
    row(ui, name, help, SLIDER, |ui| {
        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
            let response = ui.add(slider);
            response.widget_info(|| WidgetInfo::labeled(Role::Slider, true, name));
        });
    });
}

pub fn percent(ui: &mut Ui, value: &mut f32, range: RangeInclusive<f32>, name: &str, help: &str) {
    let parse = |text: &str| text.trim().trim_end_matches('%').trim().parse::<f64>().ok().map(|v| v / 100.0);
    let bar = Slider::new(value, range)
        .custom_formatter(|v, _| tr!("{} %", format_args!("{:.0}", v * 100.0)))
        .custom_parser(parse);
    slider(ui, bar, name, help);
}

/// Una de varias, escritas una al lado de otra.
pub fn choice<T: Copy + PartialEq>(ui: &mut Ui, value: &mut T, all: &[(T, &str)], name: &str, help: &str) {
    const GAP: f32 = 18.0;
    let long = |text: &str| ui.painter().layout_no_wrap(text.to_owned(), strong(16.0), Color32::WHITE).size().x;
    let width = all.iter().map(|(_, text)| long(text) + GAP).sum::<f32>();
    row(ui, name, help, width, |ui| {
        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = GAP;
            for (option, text) in all {
                if word(ui, text, value == option, strong(16.0)).clicked() {
                    *value = *option;
                }
            }
        });
    });
}

/// Un color: unos cuantos a mano, y el último para elegir cualquiera.
pub fn color(ui: &mut Ui, value: &mut Rgb, ready: &[Rgb], name: &str) {
    row(ui, name, "", 34.0 * ready.len() as f32 + 50.0, |ui| {
        ui.spacing_mut().interact_size = size(40.0, 26.0);
        ui.color_edit_button_srgb(value).on_hover_text(t("Otro color"));
        ui.spacing_mut().item_spacing.x = 8.0;
        for (i, shown) in ready.iter().enumerate().rev() {
            let (rect, response) = ui.allocate_exact_size(size(26.0, 26.0), Sense::click());
            response
                .widget_info(|| WidgetInfo::selected(Role::Button, true, value == shown, format!("{name} {}", i + 1)));
            let [r, g, b] = *shown;
            ui.painter().circle(
                rect.center(),
                12.0,
                Color32::from_rgb(r, g, b),
                Stroke::new(1.0, Color32::from_white_alpha(70)),
            );
            if value == shown {
                ui.painter().circle_stroke(rect.center(), 15.0, Stroke::new(2.0, Color32::WHITE));
            }
            if pointed(ui, response, 13.0).clicked() {
                *value = *shown;
            }
        }
    });
}

/// Un disco como los de la partida.
pub fn disc(painter: &Painter, center: egui::Pos2, radius: f32, fill: Color32, avatar: &str) {
    painter.circle(center, radius, fill, Stroke::new((radius * 0.12).max(1.5), Color32::from_rgb(12, 14, 14)));
    let points = radius * if avatar.chars().count() > 1 { 0.95 } else { 1.1 };
    painter.text(center, Align2::CENTER_CENTER, avatar, strong(points), Color32::WHITE);
}

/// Un avatar de dos caracteres. Sin él se usa la primera letra del nick.
pub fn avatar<'a>(nick: &'a str, avatar: &'a str) -> &'a str {
    let first = nick.chars().next().map_or("", |c| &nick[..c.len_utf8()]);
    if avatar.trim().is_empty() { first } else { avatar }
}

/// Quién juega, arriba a la derecha. Sirve para cambiarlo.
pub fn me(ui: &mut Ui, right: egui::Pos2, nick: &str, letters: &str) -> Response {
    let name = clipped(ui, nick, strong(16.5), Color32::WHITE, 170.0);
    let rect = Rect::from_min_max(right - size(name.size().x + 52.0, 18.0), right + size(0.0, 18.0));
    let response = ui.interact(rect, Id::unique("quien-juega"), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, tr!("Cambiar nick: {}", nick)));
    let color = if response.hovered() { Color32::WHITE } else { QUIET };
    ui.painter().galley_with_override_text_color(pos2(rect.left(), right.y - name.size().y / 2.0), name, color);
    disc(ui.painter(), pos2(right.x - 17.0, right.y), 15.0, RED, avatar(nick, letters));
    pointed(ui, response, 18.0).on_hover_text(t("Cambiar nick"))
}

/// La flecha y el nombre del apartado, arriba a la izquierda.
pub fn back(ui: &mut Ui, left: egui::Pos2, name: &str) -> bool {
    let label = clipped(ui, name, strong(17.0), Color32::WHITE, ui.max_rect().width() * 0.45);
    let rect = Rect::from_min_max(left - size(0.0, 18.0), left + size(label.size().x + 46.0, 18.0));
    let response = ui.interact(rect, Id::unique("volver"), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, t("Volver")));
    let center = pos2(left.x + 16.0, left.y);
    ui.painter().circle_filled(center, 16.0, if response.hovered() { GLASS_HOVER } else { GLASS });
    let arrow = [size(2.5, -7.0), size(-4.5, 0.0), size(2.5, 7.0)].map(|p| center + p);
    ui.painter().line(arrow.to_vec(), Stroke::new(2.4, Color32::WHITE));
    ui.painter().galley(pos2(left.x + 46.0, left.y - label.size().y / 2.0), label, Color32::WHITE);
    pointed(ui, response, 18.0).clicked()
}

/// Cómo se reparte la ventana dentro de un apartado.
#[derive(Debug, Clone, Copy)]
pub struct Plan {
    /// A media altura de la primera línea: volver y quién juega.
    pub left: egui::Pos2,
    pub right: egui::Pos2,
    /// La primera línea, entre los dos.
    pub top: Rect,
    pub nav: Rect,
    /// Las opciones van en fila, arriba.
    pub narrow: bool,
    pub main: Rect,
    /// El detalle de lo elegido, si cabe.
    pub side: Option<Rect>,
    pub foot: Rect,
}

impl Plan {
    /// `rows` son las filas que ocupan las opciones cuando no van en columna.
    pub fn new(area: Rect, rows: f32) -> Self {
        let margin = (area.width() * 0.056).clamp(22.0, 72.0);
        let low = area.height() < 560.0;
        let inner = Rect::from_min_max(area.min + size(margin, 0.0), area.max - size(margin.min(48.0), 0.0));
        let line = area.top() + if low { 32.0 } else { 58.0 };
        let foot = Rect::from_min_max(
            pos2(inner.left(), area.bottom() - if low { 38.0 } else { 58.0 }),
            pos2(inner.right(), area.bottom() - 8.0),
        );
        let body = Rect::from_min_max(
            pos2(inner.left(), line + if low { 34.0 } else { 62.0 }),
            pos2(inner.right(), foot.top() - 14.0),
        );
        let narrow = area.width() < 900.0;
        let (nav, rest) = if narrow {
            let split = body.top() + rows * 30.0;
            (body.with_max_y(split), body.with_min_y(split + 12.0))
        } else {
            let split = body.left() + (area.width() * 0.225).clamp(200.0, 300.0);
            (body.with_max_x(split), body.with_min_x(split + 28.0))
        };
        let side = (area.width() >= 1200.0).then(|| rest.with_min_x(rest.right() - 262.0));
        let main = side.map_or(rest, |side| rest.with_max_x(side.left() - (area.width() * 0.055).min(70.0)));
        let from = if narrow { inner.left() + 170.0 } else { main.left() };
        let top =
            Rect::from_min_max(pos2(from, line - 21.0), pos2(main.right().min(inner.right() - 240.0), line + 21.0));
        Self { left: pos2(inner.left(), line), right: pos2(inner.right(), line), top, nav, narrow, main, side, foot }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn todo_cabe_en_cualquier_ventana() {
        for (width, height) in [
            (640.0, 420.0),
            (800.0, 600.0),
            (900.0, 500.0),
            (1040.0, 700.0),
            (1100.0, 720.0),
            (1280.0, 720.0),
            (1920.0, 800.0),
        ] {
            let area = Rect::from_min_size(pos2(0.0, 0.0), size(width, height));
            let plan = Plan::new(area, 2.0);
            let parts = [plan.top, plan.nav, plan.main, plan.foot];
            for (i, part) in parts.iter().copied().chain(plan.side).enumerate() {
                assert!(area.contains_rect(part) && part.is_positive(), "{width}: {plan:?}");
                assert!(parts.iter().take(i.min(4)).all(|other| !other.intersects(part)), "{width}: {plan:?}");
            }
            assert!(plan.main.width() >= 380.0 && plan.main.height() >= 200.0, "{width}: {plan:?}");
        }
    }

    #[test]
    fn el_avatar_vacio_usa_la_primera_letra() {
        assert_eq!((avatar("ñandú", " "), avatar("Luih", "10"), avatar("", "")), ("ñ", "10", ""));
    }
}
