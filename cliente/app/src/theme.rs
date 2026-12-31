//! Colores, letras y medidas de la interfaz.

use std::sync::Arc;

use egui::epaint::text::VariationCoords;
use egui::{
    Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Frame, Id, Key, Label, Margin, Painter,
    Response, RichText, Sense, Shape, Stroke, TextStyle, Ui, pos2, vec2,
};
use nucleo::stadium::Team;

use crate::{clean, emoji};

pub const BACKGROUND: Color32 = Color32::from_rgb(0x1a, 0x21, 0x25);
/// Donde van las listas y lo que se escribe.
pub const DARK: Color32 = Color32::from_rgb(0x11, 0x16, 0x19);
pub const RAISED: Color32 = Color32::from_rgb(0x24, 0x49, 0x67);
pub const HOVER: Color32 = Color32::from_rgb(0x2f, 0x5e, 0x85);
pub const PRESSED: Color32 = Color32::from_rgb(0x19, 0x34, 0x49);
/// Filas de una lista, al pasar por encima y elegidas.
pub const ROW_HOVER: Color32 = Color32::from_rgb(0x2f, 0x3c, 0x43);
pub const SELECTED: Color32 = Color32::from_rgb(0x3a, 0x49, 0x52);
pub const LINE: Color32 = Color32::from_rgb(0xc1, 0x35, 0x35);
pub const TEXT: Color32 = Color32::WHITE;
pub const QUIET: Color32 = Color32::from_rgb(0xa9, 0xb6, 0xbf);
pub const BAD: Color32 = Color32::from_rgb(255, 150, 130);
pub const GOLD: Color32 = Color32::from_rgb(0xff, 0xdb, 0x72);
/// Los avisos del chat.
pub const NOTICE: Color32 = Color32::from_rgb(0x8e, 0xd2, 0xab);

/// El nombre de un equipo, legible sobre los botones.
pub fn team(team: Team) -> Color32 {
    match team {
        Team::Red => Color32::from_rgb(0xff, 0x86, 0x86),
        Team::Blue => Color32::from_rgb(0xb7, 0xb7, 0xff),
        Team::Spectators => TEXT,
    }
}

/// La letra de los marcadores y los avatares.
pub fn heavy(points: f32) -> FontId {
    FontId::new(points, FontFamily::Name("gruesa".into()))
}

/// Un título con su raya roja debajo.
pub fn title(ui: &mut Ui, text: &str) {
    ui.add(Label::new(RichText::new(text).font(bold(19.0)).color(TEXT)).truncate());
    line(ui);
}

pub fn line(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 3.0), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, LINE);
    ui.add_space(4.0);
}

/// El fondo de los cuadros.
pub fn frame() -> Frame {
    Frame::new().fill(BACKGROUND).corner_radius(5).inner_margin(Margin::symmetric(14, 10))
}

/// Un cuadro en medio de la ventana.
pub fn dialog(ui: &Ui, name: &str, width: f32, content: impl FnOnce(&mut Ui)) {
    let clean = clean::is_dressed(ui);
    let frame = if clean { clean::frame() } else { frame() };
    // Lo de detrás se oscurece y no se puede tocar.
    egui::Modal::new(Id::unique(name)).frame(frame).backdrop_color(Color32::from_black_alpha(130)).show(
        ui.ctx(),
        |ui| {
            ui.set_width(width.min(ui.ctx().content_rect().width() - 60.0));
            if clean {
                clean::dress(ui);
                clean::headline(ui, name, 21.0);
            } else {
                title(ui, name);
            }
            content(ui);
        },
    );
}

/// Pone el cursor en la única caja de un cuadro. Devuelve si se pulsó Enter en ella.
pub fn focus(ui: &Ui, edit: &Response) -> bool {
    if ui.memory(|m| m.focused().is_none()) && !edit.lost_focus() {
        edit.request_focus();
    }
    edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))
}

/// Las franjas que hay detrás de los menús.
pub fn stripes(painter: &Painter) {
    let rect = painter.clip_rect();
    painter.rect_filled(rect, 0.0, Color32::from_rgb(0x72, 0x80, 0x59));
    let (width, height) = (58.0, rect.height());
    let mut x = rect.left();
    while x < rect.right() + height {
        let points = [(x, 0.0), (x + width, 0.0), (x + width - height, height), (x - height, height)];
        let points = points.map(|(x, y)| pos2(x, rect.top() + y));
        let color = Color32::from_rgb(0x7b, 0x8a, 0x60);
        painter.add(Shape::convex_polygon(points.to_vec(), color, Stroke::NONE));
        x += 2.0 * width;
    }
}

pub fn bold(points: f32) -> FontId {
    FontId::new(points, FontFamily::Name("negrita".into()))
}

/// Las letras de HaxBall: la del chat, su negrita y la de los nombres.
pub fn plain(points: f32) -> FontId {
    FontId::new(points, FontFamily::Name(clean::PLAIN.into()))
}

pub fn plain_bold(points: f32) -> FontId {
    FontId::new(points, FontFamily::Name(clean::PLAIN_BOLD.into()))
}

pub fn arial(points: f32) -> FontId {
    FontId::new(points, FontFamily::Name("arial".into()))
}

/// El tamaño de las banderas de las listas.
pub fn flag() -> FontId {
    FontId::proportional(17.0)
}

pub fn apply(context: &egui::Context) {
    context.set_theme(egui::Theme::Dark);
    context.set_fonts(fonts());
    emoji::install(context);
    context.all_styles_mut(|style| {
        style.spacing.item_spacing = vec2(8.0, 8.0);
        style.spacing.button_padding = vec2(12.0, 6.0);
        style.spacing.interact_size.y = 28.0;
        style.text_styles.insert(TextStyle::Body, FontId::proportional(14.5));
        style.text_styles.insert(TextStyle::Button, bold(14.0));
        style.text_styles.insert(TextStyle::Small, FontId::proportional(12.0));
        style.text_styles.insert(TextStyle::Heading, bold(20.0));
        let visuals = &mut style.visuals;
        visuals.panel_fill = BACKGROUND;
        visuals.window_fill = BACKGROUND;
        visuals.window_stroke = Stroke::NONE;
        visuals.window_corner_radius = CornerRadius::same(5);
        visuals.extreme_bg_color = DARK;
        visuals.selection.bg_fill = HOVER;
        visuals.selection.stroke = Stroke::new(1.0, Color32::WHITE);
        visuals.hyperlink_color = Color32::from_rgb(130, 175, 250);
        visuals.weak_text_color = Some(QUIET);
        let widgets = &mut visuals.widgets;
        widgets.noninteractive.fg_stroke.color = TEXT;
        for (widget, fill) in
            [(&mut widgets.inactive, RAISED), (&mut widgets.hovered, HOVER), (&mut widgets.active, PRESSED)]
        {
            (widget.weak_bg_fill, widget.bg_fill) = (fill, fill);
            widget.fg_stroke.color = TEXT;
            widget.corner_radius = CornerRadius::same(5);
        }
    });
}

/// Las letras de Windows primero, y las de `egui` para lo que les falte. De lo demás se ocupa `emoji`. El menú limpio trae las suyas.
fn fonts() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    for (name, bytes, coords) in clean::LETTERS {
        let mut data = FontData::from_static(bytes);
        data.tweak.coords = VariationCoords::new(coords.iter().map(|&(tag, value)| (tag, value)));
        fonts.font_data.insert(name.into(), Arc::new(data));
    }
    let folder = std::env::var_os("WINDIR").map(std::path::PathBuf::from).unwrap_or_default().join("Fonts");
    let mut load = |name: &str| {
        let bytes = std::fs::read(folder.join(name)).ok()?;
        fonts.font_data.insert(name.into(), Arc::new(FontData::from_owned(bytes)));
        Some(name.to_owned())
    };
    let files = ["segoeui.ttf", "segoeuib.ttf", "ariblk.ttf", "seguisym.ttf", "arial.ttf"];
    let [normal, bold, black, symbols, arial] = files.map(&mut load);
    let family = fonts.families.entry(FontFamily::Proportional).or_default();
    family.extend(symbols);
    let mut heavy = family.clone();
    family.splice(0..0, normal);
    let light = family.clone();
    heavy.splice(0..0, bold);
    let mut heaviest = heavy.clone();
    heaviest.splice(0..0, black);
    for (name, ..) in clean::LETTERS {
        let rest = if [clean::TEXT, clean::PLAIN].contains(&name) { &light } else { &heavy };
        let family = std::iter::once(name.to_owned()).chain(rest.iter().cloned()).collect();
        fonts.families.insert(FontFamily::Name(name.into()), family);
    }
    fonts.families.insert(FontFamily::Name("arial".into()), arial.into_iter().chain(light).collect());
    fonts.families.insert(FontFamily::Name("negrita".into()), heavy);
    fonts.families.insert(FontFamily::Name("gruesa".into()), heaviest);
    fonts
}
