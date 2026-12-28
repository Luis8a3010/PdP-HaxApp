//! Los emoticonos en color, y los alfabetos que no trae ninguna letra cargada. Los dibuja Windows con
//! sus propias letras, y `egui` guarda el resultado: cada signo se dibuja una vez por tamaño.
#![allow(unsafe_code)]

use egui::{
    Color32, ColorImage,
    epaint::text::{
        FontPriority, GlyphBitmap, GlyphRasterizer, GlyphRasterizerRequest, RasterizedGlyph, has_emoji_presentation,
    },
    vec2,
};
use windows::{
    Win32::{
        Graphics::{
            Direct2D::{
                Common::{D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT},
                D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT, D2D1_FACTORY_TYPE_SINGLE_THREADED,
                D2D1_RENDER_TARGET_PROPERTIES, D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE, D2D1CreateFactory, ID2D1Factory,
            },
            DirectWrite::{
                DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_LINE_METRICS, DWRITE_TEXT_METRICS,
                DWRITE_WORD_WRAPPING_NO_WRAP, DWriteCreateFactory, IDWriteFactory,
            },
            Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
            Imaging::{
                CLSID_WICImagingFactory, GUID_WICPixelFormat32bppPBGRA, IWICImagingFactory, WICBitmapCacheOnLoad,
            },
        },
        System::Com::{CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx},
    },
    core::{Result, w},
};
use windows_numerics::Vector2;

/// Un emoticono compuesto lleva unas diez piezas. Los nicks pueden traer cientos.
const MAX_PIECES: usize = 24;
const MAX_POINTS: f32 = 400.0;
/// Sitio de sobra alrededor, para lo que sobresalga.
const EDGE: f32 = 2.0;

pub fn install(context: &egui::Context) {
    let color = |request: &GlyphRasterizerRequest| {
        if has_emoji_presentation(request.cluster) { rasterize(request) } else { None }
    };
    context.set_glyph_rasterizers(vec![
        GlyphRasterizer::new("banderas", crate::flags::rasterize).with_priority(FontPriority::Highest),
        GlyphRasterizer::new("emoticonos", color).with_priority(FontPriority::Highest),
        GlyphRasterizer::new("alfabetos", rasterize),
    ]);
}

/// Si en el texto hay algo que lleva su propio color.
pub fn has_color(text: &str) -> bool {
    has_emoji_presentation(text)
}

struct Tools {
    canvas: ID2D1Factory,
    letters: IDWriteFactory,
    images: IWICImagingFactory,
}

thread_local! {
    static TOOLS: Option<Tools> = Tools::new().ok();
}

fn rasterize(request: &GlyphRasterizerRequest) -> Option<RasterizedGlyph> {
    let GlyphRasterizerRequest { cluster, font_size_px, subpixel_offset_px, .. } = *request;
    if cluster.chars().nth(MAX_PIECES).is_some() || !(1.0..=MAX_POINTS).contains(&font_size_px) {
        return None;
    }
    TOOLS.with(|tools| tools.as_ref()?.draw(cluster, font_size_px, subpixel_offset_px).ok().flatten())
}

impl Tools {
    fn new() -> Result<Self> {
        // SAFETY: llamadas normales a COM. Si el hilo ya lo tenía abierto de otra forma, también vale.
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            Ok(Self {
                canvas: D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?,
                letters: DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?,
                images: CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?,
            })
        }
    }

    fn draw(&self, cluster: &str, points: f32, shift: f32) -> Result<Option<RasterizedGlyph>> {
        let emoji = has_emoji_presentation(cluster);
        let text: Vec<u16> = cluster.encode_utf16().collect();
        let (family, weight) = if emoji {
            (w!("Segoe UI Emoji"), DWRITE_FONT_WEIGHT_NORMAL)
        } else {
            (w!("Segoe UI"), DWRITE_FONT_WEIGHT_SEMI_BOLD)
        };
        // SAFETY: todo se crea y se suelta aquí, y las memorias que Windows rellena miden lo que se le dice.
        unsafe {
            let format = self.letters.CreateTextFormat(
                family,
                None,
                weight,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                points,
                w!(""),
            )?;
            format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            let layout = self.letters.CreateTextLayout(&text, &format, 0.0, 0.0)?;
            let mut metrics = DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut metrics)?;
            let mut line = [DWRITE_LINE_METRICS::default()];
            let mut lines = 0;
            layout.GetLineMetrics(Some(&mut line), &mut lines)?;
            let (advance, tall) = (metrics.widthIncludingTrailingWhitespace, metrics.height);
            if advance > points * 6.0 || tall > points * 4.0 {
                return Ok(None);
            }
            let side = |length: f32| (length + 2.0 * EDGE).ceil() as u32 + 1;
            let [width, height] = [advance, tall].map(side);

            let image =
                self.images.CreateBitmap(width, height, &GUID_WICPixelFormat32bppPBGRA, WICBitmapCacheOnLoad)?;
            let properties = D2D1_RENDER_TARGET_PROPERTIES {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
                ..Default::default()
            };
            let target = self.canvas.CreateWicBitmapRenderTarget(&image, &properties)?;
            let white = target.CreateSolidColorBrush(&D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 1.0 }, None)?;
            target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            target.BeginDraw();
            target.Clear(Some(&D2D1_COLOR_F::default()));
            let at = Vector2 { X: EDGE - metrics.left + shift, Y: EDGE - metrics.top };
            target.DrawTextLayout(at, &layout, &white, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT);
            target.EndDraw(None, None)?;

            let mut bytes = vec![0; (width * height * 4) as usize];
            image.CopyPixels(std::ptr::null(), width * 4, &mut bytes)?;
            let pixels: Vec<_> = bytes
                .as_chunks::<4>()
                .0
                .iter()
                .map(|p| Color32::from_rgba_premultiplied(p[2], p[1], p[0], p[3]))
                .collect();
            let colored = pixels.iter().any(|p| p.r() != p.g() || p.g() != p.b());
            Ok(Some(RasterizedGlyph {
                bitmap: GlyphBitmap {
                    image: ColorImage::new([width as usize, height as usize], pixels),
                    offset_px: vec2(-EDGE, -line[0].baseline - EDGE),
                    is_color: emoji || colored,
                },
                advance_px: advance,
            }))
        }
    }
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
    fn los_emoticonos_salen_en_color_y_los_compuestos_ocupan_un_sitio() {
        let ball = draw("🏆", 32.0).unwrap();
        assert!(ball.bitmap.is_color);
        let colored =
            |glyph: &RasterizedGlyph| glyph.bitmap.image.pixels().iter().filter(|p| p.r().abs_diff(p.b()) > 60).count();
        assert!(colored(&ball) > 100, "{}", colored(&ball));
        // Familia, tono de piel y corazón con su variante: cada uno es un solo dibujo.
        for cluster in ["👨\u{200d}👩\u{200d}👧", "👍🏽", "❤\u{fe0f}"] {
            let glyph = draw(cluster, 32.0).unwrap();
            assert!(glyph.advance_px < 32.0 * 1.6, "{cluster}: {}", glyph.advance_px);
        }
    }

    #[test]
    fn otros_alfabetos_toman_el_color_del_texto() {
        for cluster in ["한", "中", "あ"] {
            let glyph = draw(cluster, 20.0).unwrap();
            assert!(!glyph.bitmap.is_color);
            assert!(glyph.bitmap.image.pixels().iter().any(|p| p.a() > 200), "{cluster}");
        }
    }

    #[test]
    fn lo_desmedido_no_se_dibuja() {
        assert!(draw(&"👨\u{200d}".repeat(200), 32.0).is_none());
        assert!(draw("🏆", 1e9).is_none() && draw("🏆", f32::NAN).is_none());
    }
}
