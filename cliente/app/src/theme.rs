//! Colores, letras y medidas de la interfaz.

use std::sync::Arc;

use egui::{Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Stroke, TextStyle, vec2};

pub const BACKGROUND: Color32 = Color32::from_rgb(24, 27, 33);
pub const RAISED: Color32 = Color32::from_rgb(33, 37, 45);
pub const HOVER: Color32 = Color32::from_rgb(43, 48, 58);
pub const SELECTED: Color32 = Color32::from_rgb(44, 66, 104);
pub const ACCENT: Color32 = Color32::from_rgb(64, 118, 214);
pub const TEXT: Color32 = Color32::from_rgb(226, 230, 238);
pub const QUIET: Color32 = Color32::from_rgb(156, 164, 178);
pub const BAD: Color32 = Color32::from_rgb(255, 150, 130);
pub const GOOD: Color32 = Color32::from_rgb(140, 210, 150);
pub const GOLD: Color32 = Color32::from_rgb(240, 196, 90);

pub fn bold(points: f32) -> FontId {
    FontId::new(points, FontFamily::Name("negrita".into()))
}

pub fn apply(context: &egui::Context) {
    context.set_theme(egui::Theme::Dark);
    context.set_fonts(fonts());
    context.all_styles_mut(|style| {
        style.spacing.item_spacing = vec2(8.0, 8.0);
        style.spacing.button_padding = vec2(12.0, 6.0);
        style.spacing.interact_size.y = 28.0;
        style.text_styles.insert(TextStyle::Body, FontId::proportional(14.5));
        style.text_styles.insert(TextStyle::Button, FontId::proportional(14.5));
        style.text_styles.insert(TextStyle::Small, FontId::proportional(12.0));
        style.text_styles.insert(TextStyle::Heading, bold(20.0));
        let visuals = &mut style.visuals;
        visuals.panel_fill = BACKGROUND;
        visuals.window_fill = Color32::from_rgb(28, 32, 39);
        visuals.window_stroke = Stroke::new(1.0, Color32::from_rgb(58, 64, 76));
        visuals.extreme_bg_color = Color32::from_rgb(17, 19, 24);
        visuals.selection.bg_fill = ACCENT;
        visuals.selection.stroke = Stroke::new(1.0, Color32::WHITE);
        visuals.hyperlink_color = Color32::from_rgb(130, 175, 250);
        visuals.weak_text_color = Some(QUIET);
        let widgets = &mut visuals.widgets;
        widgets.noninteractive.fg_stroke.color = TEXT;
        for (widget, fill) in
            [(&mut widgets.inactive, RAISED), (&mut widgets.hovered, HOVER), (&mut widgets.active, SELECTED)]
        {
            (widget.weak_bg_fill, widget.bg_fill) = (fill, fill);
            widget.fg_stroke.color = TEXT;
            widget.corner_radius = CornerRadius::same(5);
        }
        visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, Color32::from_rgb(52, 58, 70));
    });
}

/// Las letras de Windows primero, y las de `egui` para lo que les falte.
fn fonts() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    let folder = std::env::var_os("WINDIR").map(std::path::PathBuf::from).unwrap_or_default().join("Fonts");
    let mut load = |name: &str| {
        let bytes = std::fs::read(folder.join(name)).ok()?;
        fonts.font_data.insert(name.into(), Arc::new(FontData::from_owned(bytes)));
        Some(name.to_owned())
    };
    let [normal, bold, symbols, emoji] = ["segoeui.ttf", "segoeuib.ttf", "seguisym.ttf", "seguiemj.ttf"].map(&mut load);
    let family = fonts.families.entry(FontFamily::Proportional).or_default();
    family.extend(symbols);
    family.extend(emoji);
    let mut heavy = family.clone();
    family.splice(0..0, normal);
    heavy.splice(0..0, bold);
    fonts.families.insert(FontFamily::Name("negrita".into()), heavy);
    fonts
}
