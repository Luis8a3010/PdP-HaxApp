//! El hilo de dibujo. La sincronía vertical lo hace esperar; las teclas no pasan por aquí.

use std::{
    sync::{Arc, atomic::Ordering, mpsc::Receiver},
    time::{Duration, Instant},
};

use egui::{FontData, FontDefinitions, FontFamily, ViewportId};
use winit::{event::WindowEvent, window::Window};

use crate::{
    Shared,
    gl::{Gl, Target},
    screen::Screen,
};

pub enum Message {
    Window(WindowEvent),
    Quit,
}

pub fn run(
    window: &Arc<Window>,
    target: Target,
    shared: Arc<Shared>,
    messages: &Receiver<Message>,
) -> Result<(), String> {
    let size = window.inner_size();
    let gl = Gl::new(target, size.into()).map_err(|e| format!("No se pudo abrir OpenGL: {e}"))?;
    let mut painter = egui_glow::Painter::new(Arc::clone(&gl.api), "", None, false).map_err(|e| e.to_string())?;
    let context = egui::Context::default();
    context.set_theme(egui::Theme::Dark);
    context.set_fonts(fonts());
    let mut input = egui_winit::State::new(
        context.clone(),
        ViewportId::ROOT,
        window,
        Some(window.scale_factor() as f32),
        None,
        Some(painter.max_texture_side()),
    );
    let mut screen = Screen::new(Arc::clone(&shared));
    let mut visible = false;
    let mut wait = Duration::ZERO;
    loop {
        // En la pantalla de entrada se duerme hasta que pase algo.
        let first = if wait.is_zero() { messages.try_recv().ok() } else { messages.recv_timeout(wait).ok() };
        for message in first.into_iter().chain(messages.try_iter()) {
            match message {
                Message::Window(event) => {
                    let _ = input.on_window_event(window, &event);
                }
                Message::Quit => {
                    screen.save();
                    painter.destroy();
                    return Ok(());
                }
            }
        }
        let size = window.inner_size();
        if size.width == 0 || size.height == 0 {
            wait = Duration::from_millis(100);
            continue;
        }
        let mut output = context.run_ui(input.take_egui_input(window), |ui| screen.show(ui));
        input.handle_platform_output(window, output.platform_output);
        let size: [u32; 2] = size.into();
        let primitives = context.tessellate(output.shapes, output.pixels_per_point);
        painter.clear(size, [0.1, 0.11, 0.13, 1.0]);
        painter.paint_and_update_textures(size, output.pixels_per_point, &primitives, &mut output.textures_delta);
        gl.present().map_err(|e| e.to_string())?;
        shared.drawn();
        if !visible {
            visible = true;
            window.set_visible(true);
        }
        let repaint = output.viewport_output.get(&ViewportId::ROOT).map_or(Duration::MAX, |v| v.repaint_delay);
        wait = if screen.animated() { Duration::ZERO } else { repaint.min(Duration::from_secs(1)) };
        if shared.hidden.load(Ordering::Relaxed) {
            // Tapada del todo, Windows no frena el dibujo.
            wait = wait.max(Duration::from_millis(50));
        }
    }
}

/// Las letras de Windows primero, y las de `egui` para lo que les falte.
fn fonts() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    let folder = std::env::var_os("WINDIR").map(std::path::PathBuf::from).unwrap_or_default().join("Fonts");
    for (at, name) in ["segoeui.ttf", "seguisym.ttf"].into_iter().enumerate() {
        if let Ok(bytes) = std::fs::read(folder.join(name)) {
            fonts.font_data.insert(name.into(), Arc::new(FontData::from_owned(bytes)));
            let family = fonts.families.entry(FontFamily::Proportional).or_default();
            family.insert(if at == 0 { 0 } else { family.len() }, name.into());
        }
    }
    fonts
}

/// Medidas de rendimiento, en milisegundos.
#[derive(Default)]
pub struct Meter {
    /// Primera tecla que todavía no se ha visto en pantalla, y si la imagen en curso ya la incluye.
    pending: Option<(Instant, bool)>,
    last_frame: Option<Instant>,
    pub first_frame: Option<Instant>,
    pub frames: Vec<f64>,
    pub delays: Vec<f64>,
}

impl Meter {
    /// Unos minutos de datos bastan; más, solo gastaría memoria.
    const MAX: usize = 100_000;

    pub fn key(&mut self, at: Instant) {
        self.pending.get_or_insert((at, false));
    }

    pub fn about_to_draw(&mut self) {
        if let Some((_, included)) = &mut self.pending {
            *included = true;
        }
    }

    pub fn drawn(&mut self, now: Instant) {
        self.first_frame.get_or_insert(now);
        let ms = |since: Instant| (now - since).as_secs_f64() * 1000.0;
        if let Some(last) = self.last_frame.replace(now)
            && self.frames.len() < Self::MAX
        {
            self.frames.push(ms(last));
        }
        if let Some((at, true)) = self.pending {
            self.pending = None;
            if self.delays.len() < Self::MAX {
                self.delays.push(ms(at));
            }
        }
    }
}

pub fn percentile(values: &[f64], share: f64) -> f64 {
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    let at = (sorted.len().saturating_sub(1)) as f64 * share;
    sorted.get(at.round() as usize).copied().unwrap_or(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_retraso_cuenta_hasta_la_imagen_que_incluye_la_tecla() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let mut meter = Meter::default();
        meter.about_to_draw();
        meter.key(at(0));
        // Esta imagen se empezó antes de pulsar: no cuenta.
        meter.drawn(at(5));
        assert!(meter.delays.is_empty());
        meter.about_to_draw();
        meter.drawn(at(20));
        assert_eq!((meter.delays, meter.frames), (vec![20.0], vec![15.0]));
    }

    #[test]
    fn percentiles() {
        assert_eq!(percentile(&[], 0.5), 0.0);
        assert_eq!(percentile(&[3.0, 1.0, 2.0], 0.5), 2.0);
        assert_eq!(percentile(&[3.0, 1.0, 2.0], 1.0), 3.0);
    }
}
