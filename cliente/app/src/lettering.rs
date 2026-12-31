//! Las letras de la partida: qué fuente, tamaño y color llevan los números, los nombres y el chat.

use std::{ops::RangeInclusive, sync::Arc};

use egui::{Align2, Color32, ComboBox, FontData, FontFamily, FontId, Galley, Painter, Pos2, Ui, Vec2 as Size};
use idiomas::t;
use serde_json::{Value, json};

use crate::{
    clean, emoji,
    look::Rgb,
    settings::{flag, number},
    theme,
};

/// Lo grande que es un número respecto a lo normal.
pub const NUMBER_SIZE: RangeInclusive<f32> = 0.5..=1.5;
/// El de un número normal, en radios de la ficha. El mismo que en HaxBall.
const NUMBER: f32 = 1.0625;
/// Lo más ancho que puede ser, en radios. Lo que no cabe se encoge.
const WIDEST: f32 = 1.62;
/// Con la letra de HaxBall, lo que se ve de su ficha.
const WHOLE: f32 = 2.0;
pub const CHAT_SIZE: RangeInclusive<f32> = 11.0..=22.0;
const DARK: Color32 = Color32::from_rgb(0x0c, 0x0f, 0x0e);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Face {
    /// La que trae cada cosa.
    #[default]
    Usual,
    Heavy,
    Wide,
    Narrow,
    Modern,
    Tall,
    Road,
    Round,
    Classic,
    Typewriter,
    Comic,
    Hand,
}

/// Cada fuente: cómo se guarda, cómo se llama y de dónde sale. Las que no son del programa son de
/// Windows, y se leen de su carpeta al elegirlas.
pub const FACES: [(Face, &str, &str, From); 12] = [
    (Face::Usual, "normal", "De siempre", From::Family("")),
    (Face::Heavy, "gruesa", "Gruesa", From::Family("gruesa")),
    (Face::Wide, "ancha", "Ancha", From::Family(clean::WIDE)),
    (Face::Narrow, "estrecha", "Estrecha", From::Family(clean::NARROW)),
    (Face::Modern, "moderna", "Moderna", From::Family(clean::STRONG)),
    (Face::Tall, "alta", "Alta", From::Windows("impact.ttf")),
    (Face::Road, "tecnica", "Técnica", From::Windows("bahnschrift.ttf")),
    (Face::Round, "redonda", "Redonda", From::Windows("trebucbd.ttf")),
    (Face::Classic, "clasica", "Con remates", From::Windows("georgiab.ttf")),
    (Face::Typewriter, "maquina", "De máquina", From::Windows("consolab.ttf")),
    (Face::Comic, "comic", "De cómic", From::Windows("comicbd.ttf")),
    (Face::Hand, "mano", "A mano", From::Windows("segoeprb.ttf")),
];

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum From {
    Family(&'static str),
    Windows(&'static str),
}

impl Face {
    pub fn name(self) -> &'static str {
        t(FACES[self as usize].2)
    }

    /// Esta fuente a ese tamaño. La primera vez se lee, y mientras tanto se ve `usual`.
    pub fn font(self, context: &egui::Context, points: f32, usual: FontId) -> FontId {
        let (.., key, _, from) = FACES[self as usize];
        let file = match from {
            From::Family("") => return FontId { size: points, ..usual },
            From::Family(name) => return FontId::new(points, FontFamily::Name(name.into())),
            From::Windows(file) => file,
        };
        let family = FontFamily::Name(key.into());
        if context.fonts(|fonts| fonts.definitions().families.contains_key(&family)) {
            return FontId::new(points, family);
        }
        load(context, family, file);
        FontId { size: points, ..usual }
    }

    pub fn read(value: &Value) -> Self {
        FACES.iter().find(|(_, key, ..)| value == key).map_or(Self::Usual, |(face, ..)| *face)
    }

    pub fn key(self) -> &'static str {
        FACES[self as usize].1
    }
}

/// Añade una fuente de Windows. Si no está, en su sitio queda la gruesa.
fn load(context: &egui::Context, family: FontFamily, file: &str) {
    let mut fonts = context.fonts(|fonts| fonts.definitions().clone());
    let mut all = fonts.families.get(&theme::heavy(1.0).family).cloned().unwrap_or_default();
    let folder = std::env::var_os("WINDIR").map(std::path::PathBuf::from).unwrap_or_default().join("Fonts");
    if let Ok(bytes) = std::fs::read(folder.join(file)) {
        fonts.font_data.insert(file.into(), Arc::new(FontData::from_owned(bytes)));
        all.insert(0, file.into());
    }
    fonts.families.insert(family, all);
    context.set_fonts(fonts);
}

/// Cómo se escribe algo.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ink {
    pub face: Face,
    /// Respecto a lo normal.
    pub size: f32,
    /// Sin color propio, el de siempre.
    pub color: Option<Rgb>,
    /// Lo grueso que es el borde. Con 0 no hay.
    pub edge: f32,
}

impl Default for Ink {
    fn default() -> Self {
        Self { face: Face::Usual, size: 1.0, color: None, edge: 0.0 }
    }
}

impl Ink {
    /// El número de una skin, que siempre se ha escrito con borde.
    pub const SKIN: Self = Self { face: Face::Usual, size: 1.0, color: None, edge: 0.5 };

    pub fn read(value: &Value) -> Self {
        let mut ink = Self { face: Face::read(&value["letra"]), ..Self::default() };
        number(&value["tamano"], &mut ink.size, &NUMBER_SIZE);
        number(&value["borde"], &mut ink.edge, &(0.0..=1.0));
        ink.color = serde_json::from_value(value["color"].clone()).ok();
        ink
    }

    pub fn write(&self) -> Value {
        json!({ "letra": self.face.key(), "tamano": self.size, "color": self.color, "borde": self.edge })
    }

    fn color(&self, usual: Color32) -> Color32 {
        self.color.map_or(usual, |[r, g, b]| Color32::from_rgb(r, g, b))
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lettering {
    /// Los números y avatares de las fichas.
    pub number: Ink,
    /// Los nombres. Su tamaño es el de `Look::name_size`.
    pub name: Ink,
    /// Cada nombre, del color de su equipo.
    pub team_names: bool,
    pub chat: Face,
    pub chat_size: f32,
}

impl Default for Lettering {
    fn default() -> Self {
        let ink = Ink::default();
        Self { number: ink, name: ink, team_names: false, chat: Face::Usual, chat_size: 14.0 }
    }
}

impl Lettering {
    pub fn read(value: &Value) -> Self {
        let mut all = Self {
            number: Ink::read(&value["numeros"]),
            name: Ink::read(&value["nombres"]),
            chat: Face::read(&value["chat"]),
            ..Self::default()
        };
        flag(&value["nombres_equipo"], &mut all.team_names);
        number(&value["tamano_chat"], &mut all.chat_size, &CHAT_SIZE);
        all
    }

    pub fn write(&self) -> Value {
        json!({
            "numeros": self.number.write(),
            "nombres": self.name.write(),
            "nombres_equipo": self.team_names,
            "chat": self.chat.key(),
            "tamano_chat": self.chat_size,
        })
    }

    /// El color de un nombre.
    pub fn name_color(&self, team: Color32) -> Color32 {
        if self.team_names { lighter(team) } else { self.name.color(Color32::WHITE) }
    }
}

/// Un color de equipo, aclarado para que se lea sobre el césped.
fn lighter(color: Color32) -> Color32 {
    let [r, g, b, _] = color.to_array();
    let up = |part: u8| part + ((255 - part) as f32 * 0.45) as u8;
    Color32::from_rgb(up(r), up(g), up(b))
}

/// El número de una ficha de ese radio. Siempre cabe dentro. Si `gray`, casi sin color.
pub fn write_number(painter: &Painter, at: Pos2, radius: f32, text: &str, ink: &Ink, usual: Color32, gray: bool) {
    if text.is_empty() || !radius.is_finite() {
        return;
    }
    let points = (radius * NUMBER * ink.size).clamp(4.0, 220.0);
    // Al acercarse la ficha a la cámara, cada tamaño serían letras nuevas: basta con enteros.
    let points = if points > 14.0 { points.round() } else { (points * 2.0).round() / 2.0 };
    let lay = |points: f32| {
        let font = ink.face.font(painter.ctx(), points, theme::heavy(points));
        painter.layout_no_wrap(text.to_owned(), font, Color32::PLACEHOLDER)
    };
    let mut galley = lay(points);
    let usual_face = ink.face == Face::Usual;
    let most = radius * if usual_face { WHOLE } else { WIDEST };
    if galley.size().x > most {
        galley = lay((points * most / galley.size().x).max(3.0).floor());
    }
    let color = ink.color(usual);
    let color = if gray { Color32::from_gray((color.intensity() * 170.0) as u8) } else { color };
    let mut corner = Align2::CENTER_CENTER.anchor_size(at, galley.size()).min;
    if usual_face && !emoji::has_color(text) {
        // HaxBall apoya las letras a doce partes de treinta y dos del centro.
        let points = galley.job.sections.first().map_or(points, |section| section.format.font_id.size);
        corner.y = at.y + points / NUMBER * 0.375 - baseline(&galley);
    }
    outline(painter, corner, galley, color, ink.edge * 0.17 * points, text);
}

/// A qué distancia de lo alto del texto se apoya su primera línea.
pub fn baseline(galley: &Galley) -> f32 {
    galley.rows.first().and_then(|row| Some(row.pos.y + row.glyphs.first()?.pos.y)).unwrap_or_default()
}

/// Un nombre debajo de su ficha. `shadow` le da la sombra de los modos con volumen.
pub fn write_name(painter: &Painter, at: Pos2, points: f32, text: &str, ink: &Ink, color: Color32, shadow: bool) {
    let font = ink.face.font(painter.ctx(), points, FontId::proportional(points));
    let galley = painter.layout_no_wrap(text.to_owned(), font, Color32::PLACEHOLDER);
    if shadow && ink.edge == 0.0 {
        let corner = Align2::CENTER_TOP.anchor_size(at, galley.size()).min;
        painter.galley(corner + Size::splat(1.0), galley.clone(), Color32::from_black_alpha(190));
    }
    let corner = Align2::CENTER_TOP.anchor_size(at, galley.size()).min;
    outline(painter, corner, galley, color, ink.edge * 0.17 * points, text);
}

/// Un texto con su borde.
pub fn outline(painter: &Painter, corner: Pos2, galley: Arc<Galley>, color: Color32, edge: f32, text: &str) {
    // En grande, con pocas copias el borde saldría a escalones. Un emoticono no cambia de color: sus
    // copias se verían como manchas.
    let copies = match edge {
        ..0.3 => 0,
        _ if emoji::has_color(text) => 0,
        3.0.. => 24,
        _ => 8,
    };
    // Unas letras oscuras llevan el borde claro.
    let around = if color.intensity() < 0.3 { Color32::from_gray(236) } else { DARK };
    for i in 0..copies {
        let away = Size::angled(i as f32 * std::f32::consts::TAU / copies as f32) * edge.max(1.0);
        painter.galley(corner + away, galley.clone(), around);
    }
    painter.galley(corner, galley, color);
}

/// Elegir una fuente de la lista.
pub fn pick_face(ui: &mut Ui, face: &mut Face, name: &str) {
    clean::row(ui, name, "", 170.0, |ui| {
        ComboBox::from_id_salt(name).selected_text(face.name()).width(150.0).show_ui(ui, |ui| {
            for (option, ..) in FACES {
                ui.selectable_value(face, option, option.name());
            }
        });
    });
}

/// Todo lo que se puede cambiar de unas letras. `size` dice si también su tamaño.
pub fn edit(ui: &mut Ui, ink: &mut Ink, size: bool, color: bool) {
    pick_face(ui, &mut ink.face, t("Letra"));
    if size {
        clean::percent(ui, &mut ink.size, NUMBER_SIZE, t("Tamaño de la letra"), "");
    }
    if color {
        let mut own = ink.color.is_some();
        clean::toggle(ui, &mut own, t("Letra de otro color"), "");
        if own != ink.color.is_some() {
            ink.color = own.then_some([0xff, 0xdb, 0x72]);
        }
        if let Some(color) = &mut ink.color {
            let ready = [[0xff, 0xdb, 0x72], [0xff, 0xff, 0xff], [0x14, 0x18, 0x1a], [0x8f, 0xdc, 0xae]];
            clean::color(ui, color, &ready, t("Color de la letra"));
        }
    }
    clean::percent(ui, &mut ink.edge, 0.0..=1.0, t("Borde de la letra"), "");
}

#[cfg(test)]
mod tests {
    use egui::{Rect, Shape, pos2, vec2};

    use super::*;

    fn paint(draw: impl Fn(&Painter)) -> Vec<Shape> {
        let context = egui::Context::default();
        theme::apply(&context);
        let screen = Some(Rect::from_min_size(Pos2::ZERO, vec2(400.0, 400.0)));
        let mut last = Vec::new();
        // La primera vez que se usa una fuente aún se está leyendo.
        for _ in 0..3 {
            let input = egui::RawInput { screen_rect: screen, ..Default::default() };
            let mut output = context.run_ui(input, |ui| draw(ui.painter()));
            output.textures_delta.clear();
            last = output.shapes.into_iter().map(|clipped| clipped.shape).collect();
        }
        last
    }

    fn texts(shapes: &[Shape]) -> Vec<&egui::epaint::TextShape> {
        shapes.iter().filter_map(|shape| if let Shape::Text(text) = shape { Some(text) } else { None }).collect()
    }

    #[test]
    fn un_numero_cabe_en_su_ficha_con_cualquier_letra() {
        for (face, ..) in FACES {
            for (radius, text) in [(15.0, "88"), (9.0, "WW"), (60.0, "WW"), (30.0, "7")] {
                let ink = Ink { face, size: 1.5, ..Ink::default() };
                let shapes =
                    paint(|painter| write_number(painter, pos2(200.0, 200.0), radius, text, &ink, DARK, false));
                let wide = texts(&shapes)[0].galley.size().x;
                assert!(wide > 0.0 && wide <= radius * if face == Face::Usual { WHOLE } else { WIDEST } + 1.0, "{face:?} {radius} {text}: {wide}");
            }
        }
    }

    #[test]
    fn el_borde_se_pinta_debajo_y_solo_si_se_pide() {
        let count = |edge: f32| {
            let ink = Ink { edge, color: Some([250, 200, 0]), ..Ink::default() };
            let shapes = paint(|painter| write_number(painter, pos2(200.0, 200.0), 20.0, "9", &ink, DARK, false));
            let texts = texts(&shapes);
            assert_eq!(texts.last().unwrap().fallback_color, Color32::from_rgb(250, 200, 0));
            texts.len()
        };
        assert_eq!((count(0.0), count(0.5)), (1, 9));
    }

    #[test]
    fn se_guarda_y_un_archivo_danado_no_lo_estropea() {
        let ink = Ink { face: Face::Tall, size: 0.8, color: Some([1, 2, 3]), edge: 0.25 };
        let all = Lettering { number: ink, name: Ink::SKIN, team_names: true, chat: Face::Comic, chat_size: 17.0 };
        assert_eq!(Lettering::read(&all.write()), all);
        assert_eq!(Lettering::read(&Value::Null), Lettering::default());
        let odd = json!({ "numeros": { "letra": 7, "tamano": 1e30, "color": [900], "borde": -3 }, "tamano_chat": "x" });
        let read = Lettering::read(&odd);
        assert_eq!(read, Lettering { number: Ink { size: 1.5, ..Ink::default() }, ..Lettering::default() });
        for (i, (face, ..)) in FACES.iter().enumerate() {
            assert_eq!(*face as usize, i);
        }
    }
}
