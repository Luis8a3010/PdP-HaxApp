//! Las banderas de los países, que Windows no trae. Se dibujan como un emoticono más, así que salen en
//! cualquier texto: las listas, los nombres de sala, los nicks y el chat.

use std::sync::LazyLock;

use egui::{
    Color32, ColorImage,
    epaint::text::{GlyphBitmap, GlyphRasterizerRequest, RasterizedGlyph},
    vec2,
};

/// Todas juntas, en filas de 16 y en el orden de `codigos.txt`. Salen de `banderas/generar.mjs`.
static PICTURE: &[u8] = include_bytes!("../banderas/banderas.png");
static CODES: &str = include_str!("../banderas/codigos.txt");
const WIDTH: usize = 40;
const HEIGHT: usize = 30;
const COLUMNS: usize = 16;
/// La letra A de las que forman las banderas.
const FIRST: u32 = 0x1F1E6;
/// Alto de la bandera respecto al de la letra.
const TALL: f32 = 0.86;
const LARGEST: f32 = 400.0;

static ALL: LazyLock<Option<image::RgbImage>> =
    LazyLock::new(|| Some(image::load_from_memory(PICTURE).ok()?.into_rgb8()));

fn find(code: &str) -> Option<usize> {
    CODES.as_bytes().chunks(2).position(|known| known == code.as_bytes())
}

/// El texto que se ve como la bandera de ese país, si la hay.
pub fn text(code: &str) -> Option<String> {
    let code = code.trim().to_ascii_lowercase();
    find(&code)?;
    code.bytes().map(|letter| char::from_u32(FIRST + u32::from(letter - b'a'))).collect()
}

/// El país de una bandera escrita con sus dos letras.
fn code(cluster: &str) -> Option<String> {
    let letter = |c: char| u8::try_from(u32::from(c).checked_sub(FIRST)?).ok().filter(|n| *n < 26);
    let code: String = cluster.chars().map(|c| Some(char::from(b'a' + letter(c)?))).collect::<Option<_>>()?;
    (code.len() == 2).then_some(code)
}

pub fn rasterize(request: &GlyphRasterizerRequest) -> Option<RasterizedGlyph> {
    let points = request.font_size_px;
    if !(1.0..=LARGEST).contains(&points) {
        return None;
    }
    let at = find(&code(request.cluster)?)?;
    let all = ALL.as_ref()?;
    let (left, top) = (at % COLUMNS * WIDTH, at / COLUMNS * HEIGHT);
    let height = (points * TALL).round().max(1.0);
    let width = (height * 4.0 / 3.0).round();
    let step = HEIGHT as f32 / height;
    let round = height * 0.14;
    let mut pixels = Vec::with_capacity((width * height) as usize);
    for y in 0..height as usize {
        for x in 0..width as usize {
            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
            // Lo que se sale de la esquina redondeada.
            let corner = vec2((px - width / 2.0).abs() - width / 2.0, (py - height / 2.0).abs() - height / 2.0);
            let outside = (corner + vec2(round, round)).max(egui::Vec2::ZERO).length() - round;
            let color = average(all, [left as f32 + px * step, top as f32 + py * step], step, [left, top]);
            pixels.push(color.gamma_multiply((0.5 - outside).clamp(0.0, 1.0)));
        }
    }
    let side = (points * 0.06).round();
    Some(RasterizedGlyph {
        bitmap: GlyphBitmap {
            image: ColorImage::new([width as usize, height as usize], pixels),
            // Centrada con las mayúsculas.
            offset_px: vec2(side, -(points * 0.35 + height / 2.0).round()),
            is_color: true,
        },
        advance_px: width + 2.0 * side,
    })
}

/// La media de lo que cae dentro de un punto de la pantalla, sin pisar la bandera de al lado.
fn average(all: &image::RgbImage, center: [f32; 2], step: f32, corner: [usize; 2]) -> Color32 {
    let half = step.max(1.0) / 2.0;
    let mut sum = [0.0; 3];
    let mut total = 0.0;
    let span = |i: usize| (center[i] - half).floor() as i32..(center[i] + half).ceil() as i32;
    let cover = |i: usize, at: i32| (center[i] + half).min(at as f32 + 1.0) - (center[i] - half).max(at as f32);
    let inside = |i: usize, at: i32, length: usize| at.clamp(corner[i] as i32, (corner[i] + length - 1) as i32) as u32;
    for y in span(1) {
        for x in span(0) {
            let weight = cover(0, x) * cover(1, y);
            let pixel = all.get_pixel(inside(0, x, WIDTH), inside(1, y, HEIGHT));
            for (sum, value) in sum.iter_mut().zip(pixel.0) {
                *sum += f32::from(value) * weight;
            }
            total += weight;
        }
    }
    let [r, g, b] = sum.map(|sum| (sum / total).round() as u8);
    Color32::from_rgb(r, g, b)
}

#[cfg(test)]
mod tests {
    use egui::FontFamily;

    use super::*;

    fn draw(cluster: &str, points: f32) -> Option<RasterizedGlyph> {
        let family = &FontFamily::Proportional;
        rasterize(&GlyphRasterizerRequest { cluster, family, font_size_px: points, subpixel_offset_px: 0.0 })
    }

    #[test]
    fn cada_codigo_tiene_su_bandera() {
        let all = ALL.as_ref().unwrap();
        assert_eq!(all.width() as usize, WIDTH * COLUMNS);
        assert_eq!(all.height() as usize, HEIGHT * (CODES.len() / 2).div_ceil(COLUMNS));
        assert_eq!(text("EC").as_deref(), Some("🇪🇨"));
        assert_eq!((text("zz"), text(""), text("e"), text("ñ")), (None, None, None, None));
    }

    #[test]
    fn se_dibuja_la_del_pais_escrito() {
        // Francia: azul, blanco y rojo.
        let flag = draw("🇫🇷", 20.0).unwrap();
        let [width, height] = flag.bitmap.image.resolution();
        let at = |x: usize| flag.bitmap.image[(x, height / 2)];
        assert!(at(width / 6).b() > at(width / 6).r());
        assert!(at(width / 2).g() > 240);
        assert!(at(width * 5 / 6).r() > at(width * 5 / 6).b());
        // Las esquinas van redondeadas.
        assert!(flag.bitmap.image[(0, 0)].a() < 128);
    }

    #[test]
    fn lo_que_no_es_una_bandera_se_deja_pasar() {
        for cluster in ["", "a", "🇪", "🇿🇿", "🇪🇨🇪", "🏆"] {
            assert!(draw(cluster, 20.0).is_none(), "{cluster}");
        }
        assert!(draw("🇫🇷", 1e9).is_none() && draw("🇫🇷", f32::NAN).is_none());
        assert!(draw("🇫🇷", 1.0).is_some() && draw("🇫🇷", 400.0).is_some());
    }
}
