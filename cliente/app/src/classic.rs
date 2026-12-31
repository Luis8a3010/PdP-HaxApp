//! El modo Clásico: la cancha, los nombres, el marcador y los rótulos con las medidas de HaxBall.
//!
//! Las texturas no van con el programa: las trae `originals` de la web del juego. Sin ellas, la cancha es lisa.

use std::sync::Arc;

use egui::{
    Align2, Color32, ColorImage, Context, CornerRadius, Id, Painter, Pos2, Rect, TextureHandle,
    TextureOptions, TextureWrapMode, Vec2 as Size, epaint::RectShape, pos2, vec2 as size,
};

use red::link::{Monitor, Probe};

use crate::{
    lettering::{baseline, outline},
    look::Look,
    originals::{self, Originals},
    theme,
};

/// Unidades del mapa que ocupa cada punto de una textura.
const GRAIN: f32 = 2.0;
/// Lo que mide la caja de un nombre, su letra y la distancia de su línea al centro de la ficha.
const NAME: f32 = 80.0;
const LETTER: f32 = 13.0;
const UNDER: f32 = 30.5;

/// Una textura y su copia casi sin color, para la pausa.
type Pair = [TextureHandle; 2];

pub struct Paint {
    pub grass: Pair,
    /// La pista de hockey, y lo que la rodea.
    pub rink: Pair,
    pub yard: Pair,
    pub typing: TextureHandle,
}

fn place() -> Id {
    Id::unique("pinturas-haxball")
}

/// Las texturas, si ya están.
pub fn paint(context: &Context) -> Option<Arc<Paint>> {
    context.data(|data| data.get_temp(place()))
}

/// Las carga en cuanto están en el disco. Si faltan, las pide.
pub fn prepare(context: &Context, originals: &Originals) {
    if paint(context).is_none() && originals.pictures() {
        match originals::pictures_folder().and_then(|folder| load(context, |name| std::fs::read(folder.join(name)).ok())) {
            Some(paint) => context.data_mut(|data| {
                data.insert_temp(place(), Arc::new(paint));
            }),
            None => originals.spoiled(),
        }
    }
}

fn load(context: &Context, read: impl Fn(&str) -> Option<Vec<u8>>) -> Option<Paint> {
    let image = |name: &str| {
        let image = image::load_from_memory_with_format(&read(name)?, image::ImageFormat::Png).ok()?.into_rgba8();
        let wide = [image.width() as usize, image.height() as usize];
        (wide.iter().all(|side| (1..=512).contains(side))).then(|| ColorImage::from_rgba_unmultiplied(wide, &image))
    };
    let tiles = TextureOptions { wrap_mode: TextureWrapMode::Repeat, ..TextureOptions::NEAREST };
    let pair = |name: &str| {
        let plain = image(name)?;
        let dull = ColorImage::new(plain.resolution(), plain.pixels().iter().map(|pixel| dull(*pixel)).collect());
        Some([plain, dull].map(|image| context.load_texture(name, image, tiles)))
    };
    Some(Paint {
        grass: pair("grass.png")?,
        rink: pair("concrete.png")?,
        yard: pair("concrete2.png")?,
        typing: context.load_texture("typing.png", image("typing.png")?, TextureOptions::LINEAR),
    })
}

/// Con un 70 % menos de color, como la partida en pausa.
pub fn dull(color: Color32) -> Color32 {
    let [r, g, b, a] = color.to_array();
    let light = 0.2126 * f32::from(r) + 0.7152 * f32::from(g) + 0.0722 * f32::from(b);
    let [r, g, b] = [r, g, b].map(|part| (f32::from(part) * 0.3 + light * 0.7).round() as u8);
    Color32::from_rgba_premultiplied(r, g, b, a)
}

/// Un trozo de suelo con su dibujo repetido. `origin` es el centro del mapa en la pantalla.
pub fn pave(painter: &Painter, rect: Rect, corner: f32, origin: Pos2, scale: f32, paint: &Pair, dull: bool) {
    let texture = &paint[usize::from(dull)];
    // Sin esquinas redondas basta con lo que se ve.
    let rect = if corner > 0.0 { rect } else { rect.intersect(painter.clip_rect()) };
    if !rect.is_positive() || scale <= 0.0 {
        return;
    }
    let [wide, high] = texture.resolution().map(|side| side as f32 * GRAIN * scale);
    let at = |point: Pos2| pos2((point.x - origin.x) / wide, (point.y - origin.y) / high);
    let shape = RectShape::filled(rect, corner, Color32::WHITE)
        .with_texture(texture.id(), Rect::from_min_max(at(rect.min), at(rect.max)))
        .with_round_to_pixels(false);
    painter.add(shape);
}

/// El nombre debajo de su ficha: centrado, y si no cabe en su caja, cortado por la derecha.
pub fn name(painter: &Painter, center: Pos2, scale: f32, text: &str, look: &Look, color: Color32) {
    let (ink, part) = (&look.letters.name, look.name_size / LETTER);
    let points = look.name_size * scale;
    if !(1.0..400.0).contains(&points) || !center.is_finite() {
        return;
    }
    let font = ink.face.font(painter.ctx(), points, theme::arial(points));
    let galley = painter.layout_no_wrap(text.to_owned(), font, Color32::PLACEHOLDER);
    let (wide, most) = (galley.size().x, NAME * scale * part);
    let line = center.y + (16.0 + (UNDER - 16.0) * part) * scale;
    let fits = wide <= most;
    let left = if fits { center.x - wide / 2.0 } else { center.x - most / 2.0 + scale * part };
    let corner = pos2(left, line - baseline(&galley));
    let cut = Rect::from_x_y_ranges(center.x - most / 2.0..=center.x + most / 2.0, painter.clip_rect().y_range());
    let own = if fits { painter.clone() } else { painter.with_clip_rect(cut.intersect(painter.clip_rect())) };
    outline(&own, corner, galley, color, ink.edge * 0.17 * points, text);
}

/// El globo de quien está escribiendo. Devuelve si lo ha podido pintar.
pub fn bubble(painter: &Painter, center: Pos2, scale: f32) -> bool {
    let Some(paint) = paint(painter.ctx()) else { return false };
    let own = paint.typing.resolution_vec2();
    let rect = Rect::from_min_size(center + size(-own.x / 2.0, -35.0) * scale, own * scale);
    painter.image(paint.typing.id(), rect, Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)), Color32::WHITE);
    true
}

/// El marcador: los dos cuadros con sus goles, el hueco del tiempo extra y el reloj.
pub fn score(painter: &Painter, teams: [Color32; 2], goals: [i32; 2], clock: &str, warn: Option<f64>, extra: Option<&str>) {
    let top = painter.clip_rect().center_top();
    let bar = Rect::from_min_size(top - size(221.5, 0.0), size(443.0, 35.0));
    painter.rect_filled(bar, CornerRadius { sw: 5, se: 5, ..CornerRadius::ZERO }, theme::BACKGROUND);
    let font = theme::heavy(20.0);
    let line = bar.center().y;
    let text = |x: f32, align: Align2, text: &str, color: Color32| {
        painter.text(pos2(bar.left() + x, line), align, text, font.clone(), color);
    };
    for (x, color) in [(16.5, teams[0]), (116.2, teams[1])] {
        painter.rect_filled(Rect::from_center_size(pos2(bar.left() + x, line), size(23.0, 23.0)), 5.0, color);
    }
    text(45.5, Align2::CENTER_CENTER, &goals[0].to_string(), Color32::WHITE);
    text(66.3, Align2::CENTER_CENTER, "-", Color32::WHITE);
    text(87.2, Align2::CENTER_CENTER, &goals[1].to_string(), Color32::WHITE);
    // Va y viene entre blanco y rojo claro, tres décimas en cada sentido.
    let share = warn.map_or(0.0, |time| {
        let turn = (time / 0.3).rem_euclid(2.0);
        turn.min(2.0 - turn) as f32
    });
    let color = Color32::WHITE.lerp_to_gamma(Color32::from_rgb(255, 128, 128), share);
    // Cada cifra en su hueco, para que no bailen; los dos puntos ocupan menos.
    let mut right = bar.right() - 5.0;
    for own in clock.chars().rev() {
        let wide = if own.is_ascii_digit() { 15.0 } else { 6.7 };
        painter.text(pos2(right - wide / 2.0, line), Align2::CENTER_CENTER, own, font.clone(), color);
        right -= wide;
    }
    if let Some(words) = extra {
        text(351.0, Align2::RIGHT_CENTER, words, Color32::WHITE);
    }
}

/// Lo que mide el cuadro de las medidas.
pub const STATS: Size = size(108.0, 119.0);

/// Ping, imágenes por segundo y la gráfica verde. Lo que haya que avisar va encima.
pub fn stats(painter: &Painter, corner: Pos2, lines: &[(String, Color32)], monitor: &Monitor) -> Rect {
    let high = STATS.y + 21.0 * lines.len().saturating_sub(2) as f32;
    let rect = Rect::from_min_size(corner - size(0.0, high), size(STATS.x, high));
    painter.rect_filled(rect, 0.0, theme::BACKGROUND.gamma_multiply(0.3));
    for (i, (text, color)) in lines.iter().enumerate() {
        let at = rect.left_top() + size(4.0, 14.5 + 21.0 * i as f32);
        for shift in [size(1.0, 1.0), size(0.0, 1.0)] {
            painter.text(at + shift, Align2::LEFT_CENTER, text, theme::plain(14.0), Color32::BLACK);
        }
        painter.text(at, Align2::LEFT_CENTER, text, theme::plain(14.0), *color);
    }
    let graph = Rect::from_min_size(rect.left_bottom() + size(4.0, -73.0), size(100.0, 64.0));
    let wide = graph.width() / 32.0;
    for (i, probe) in monitor.probes.iter().rev().map(|(_, probe)| *probe).take(32).enumerate() {
        let (delay, color) = match probe {
            Probe::Answered(delay) => (delay, Color32::from_rgb(0x32, 0xff, 0x32)),
            Probe::Lost => (150.0, Color32::from_rgb(0xc1, 0x35, 0x35)),
        };
        let tall = ((delay as f32 * 64.0 / 400.0).clamp(1.0, 64.0)).round();
        let right = graph.right() - i as f32 * wide;
        painter.rect_filled(Rect::from_min_max(pos2(right - wide, graph.bottom() - tall), pos2(right, graph.bottom())), 0.0, color);
    }
    rect
}

/// Segundos que tarda en pasar un rótulo, y lo que se retrasa su segunda línea.
const BANNER: f32 = 2.31;
const DELAY: f32 = 0.05;

/// Un rótulo de dos líneas, `since` segundos después de salir. Devuelve si sigue en pantalla.
pub fn banner(painter: &Painter, clear: Rect, lines: [&str; 2], color: Color32, since: f32) -> bool {
    rows(painter, clear, lines, color, |row| {
        let time = since / BANNER - DELAY * row as f32;
        let side = if row == 0 { 1.0 } else { -1.0 };
        (180.0 * side * curve(&SHIFT, time), curve(&FADE, time).clamp(0.0, 1.0))
    });
    since < BANNER * (1.0 + DELAY)
}

/// La pausa, y lo que falta para reanudar: de 120 a 0.
pub fn paused(painter: &Painter, clear: Rect, lines: [&str; 2], pause: i32) {
    rows(painter, clear, lines, Color32::WHITE, |_| (0.0, 1.0));
    if pause != 120 {
        let wide = 200.0 * pause as f32 / 120.0;
        let bar = Rect::from_center_size(clear.center() + size(0.0, 110.0), size(wide, 20.0));
        painter.rect_filled(bar, 0.0, Color32::WHITE);
    }
}

fn rows(painter: &Painter, clear: Rect, lines: [&str; 2], color: Color32, place: impl Fn(usize) -> (f32, f32)) {
    // Siempre del mismo tamaño, salvo que la ventana sea muy estrecha.
    let points = (clear.width() / 9.0).clamp(18.0, 70.0);
    for (row, line) in lines.into_iter().enumerate() {
        let (shift, seen) = place(row);
        let at = clear.center() + size(shift, points * (row as f32 - 0.5));
        for (away, color) in [(points * 0.1, Color32::BLACK), (0.0, color)] {
            let at = at + size(away, away);
            painter.text(at, Align2::CENTER_CENTER, line, theme::heavy(points), color.gamma_multiply(seen));
        }
    }
}

/// Tramos de una curva suave: cuándo empieza, desde dónde y con qué pendiente, y hasta dónde llega y con cuál.
type Curve = [(f32, [f32; 4]); 3];

const FADE: Curve = [(0.0, [0.0, 2.0, 1.0, 0.0]), (0.35, [1.0, 0.0, 1.0, 0.0]), (0.7, [1.0, 0.0, 0.0, 0.0])];
const SHIFT: Curve = [(0.0, [-1.0, 3.0, 0.0, 0.0]), (0.35, [0.0, 0.0, 0.0, 0.0]), (0.65, [0.0, 0.0, 1.0, 3.0])];

fn curve(parts: &Curve, time: f32) -> f32 {
    if time <= 0.0 {
        return parts[0].1[0];
    }
    if time >= 1.0 {
        return parts[2].1[2];
    }
    let at = parts.iter().rposition(|(from, _)| *from <= time).unwrap_or(0);
    let (from, [start, rise, end, fall]) = parts[at];
    let until = parts.get(at + 1).map_or(1.0, |(next, _)| *next);
    let x = (time - from) / (until - from);
    let (x2, x3) = (x * x, x * x * x);
    (2.0 * x3 - 3.0 * x2 + 1.0) * start + (x3 - 2.0 * x2 + x) * rise + (3.0 * x2 - 2.0 * x3) * end + (x3 - x2) * fall
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_rotulo_entra_se_para_y_se_va() {
        assert_eq!((curve(&SHIFT, -1.0), curve(&FADE, 0.0)), (-1.0, 0.0));
        assert_eq!((curve(&SHIFT, 0.5), curve(&FADE, 0.5)), (0.0, 1.0));
        assert_eq!((curve(&SHIFT, 2.0), curve(&FADE, 1.0)), (1.0, 0.0));
        for i in 1..100 {
            let (a, b) = (i as f32 / 100.0, (i - 1) as f32 / 100.0);
            for parts in [&SHIFT, &FADE] {
                assert!((curve(parts, a) - curve(parts, b)).abs() < 0.12, "da un salto en {a}");
            }
        }
    }

    #[test]
    fn unas_texturas_danadas_no_se_usan() {
        let context = Context::default();
        assert!(load(&context, |_| None).is_none());
        assert!(load(&context, |_| Some(b"\x89PNG no".to_vec())).is_none());
        let mut png = std::io::Cursor::new(Vec::new());
        image::RgbaImage::new(4, 4).write_to(&mut png, image::ImageFormat::Png).unwrap();
        let png = png.into_inner();
        assert!(load(&context, |_| Some(png.clone())).is_some());
        assert!(load(&context, |name| (name != "typing.png").then(|| png.clone())).is_none());
    }

    #[test]
    fn la_pausa_quita_casi_todo_el_color() {
        let [r, g, b, _] = dull(Color32::from_rgb(229, 110, 86)).to_array();
        // Medido en HaxBall.
        assert_eq!((r, g, b), (162, 126, 119));
        assert_eq!(dull(Color32::from_gray(90)), Color32::from_gray(90));
    }
}
