//! El hilo de dibujo. La sincronía vertical lo hace esperar; las teclas no pasan por aquí.

use idiomas::tr;
use std::{
    sync::{Arc, atomic::Ordering, mpsc::Receiver},
    time::{Duration, Instant},
};

use egui::ViewportId;
use winit::{
    event::WindowEvent,
    window::{Fullscreen, Window},
};

use crate::{
    Shared, arena,
    gl::{Gl, Target},
    keys::Sight,
    lock,
    screen::Screen,
    settings::FrameRate,
    theme,
};

pub enum Message {
    Window(WindowEvent),
    Fullscreen,
    Record,
    Pause,
    /// La cámara de ese número del teclado.
    Camera(u8),
    /// Otra cámara del estadio, u otra manera de ver a los jugadores.
    Sight(Sight),
    /// Hay algo nuevo que mirar.
    Wake,
    Quit,
}

pub fn run(
    window: &Arc<Window>,
    target: Target,
    shared: Arc<Shared>,
    messages: &Receiver<Message>,
) -> Result<(), String> {
    let size = window.inner_size();
    let mut gl = Gl::new(target, size.into()).map_err(|e| tr!("Tu tarjeta gráfica o su controlador no tienen OpenGL 2.1. Instala el controlador del fabricante y vuelve a abrir la app. ({})", e))?;
    lock(&shared.drawing).card = gl.card();
    let mut painter = egui_glow::Painter::new(Arc::clone(&gl.api), "", None, false).map_err(|e| e.to_string())?;
    let context = egui::Context::default();
    theme::apply(&context);
    let mut input = egui_winit::State::new(
        context.clone(),
        ViewportId::ROOT,
        window,
        Some(window.scale_factor() as f32),
        None,
        Some(painter.max_texture_side()),
    );
    let mut screen = Screen::new(Arc::clone(&shared), &context);
    let mut visible = false;
    let mut fullscreen = false;
    let mut frame_rate = FrameRate::Screen;
    let mut last = Instant::now();
    let mut shown = Instant::now();
    let mut monitor = (Instant::now(), 60.0);
    let mut wait = Duration::ZERO;
    let mut zoom = 1.0;
    loop {
        if let (true, FrameRate::Limit(limit)) = (screen.animated(), frame_rate) {
            // Se espera antes de mirar las teclas, para dibujar con lo último que haya.
            std::thread::sleep((last + Duration::from_secs(1) / limit).saturating_duration_since(Instant::now()));
        }
        last = Instant::now();
        // En la pantalla de entrada se duerme hasta que pase algo.
        let first = if wait.is_zero() { messages.try_recv().ok() } else { messages.recv_timeout(wait).ok() };
        for message in first.into_iter().chain(messages.try_iter()) {
            match message {
                Message::Window(event) => {
                    let _ = input.on_window_event(window, &event);
                }
                Message::Fullscreen => screen.toggle_fullscreen(),
                Message::Record => screen.toggle_recording(),
                Message::Pause => screen.toggle_pause(),
                Message::Camera(key) => screen.set_camera(key),
                Message::Sight(sight) => screen.change_sight(sight),
                Message::Wake => {}
                Message::Quit => {
                    screen.quit();
                    arena::tidy(&gl.api, true);
                    painter.destroy();
                    return Ok(());
                }
            }
        }
        let size = window.inner_size();
        if size.width == 0 || size.height == 0 {
            // Minimizada no se dibuja, pero el chat sigue sonando y las partidas se guardan.
            screen.update(&context);
            wait = Duration::from_millis(100);
            continue;
        }
        if fullscreen != screen.fullscreen() {
            fullscreen = screen.fullscreen();
            window.set_fullscreen(fullscreen.then_some(Fullscreen::Borderless(None)));
        }
        if frame_rate != screen.frame_rate() {
            frame_rate = screen.frame_rate();
            gl.wait_for_screen(frame_rate == FrameRate::Screen);
        }
        let native = window.scale_factor() as f32;
        let wanted = screen.zoom(egui::vec2(size.width as f32, size.height as f32) / native);
        if zoom != wanted {
            zoom = wanted;
            context.set_zoom_factor(zoom);
        }
        let mut output = context.run_ui(input.take_egui_input(window), |ui| screen.show(ui));
        input.handle_platform_output(window, output.platform_output);
        let full: [u32; 2] = size.into();
        let size = gl.begin(full, screen.resolution());
        let scale = output.pixels_per_point * size[0] as f32 / full[0] as f32;
        let primitives = context.tessellate(output.shapes, scale);
        painter.clear(size, theme::BACKGROUND.to_normalized_gamma_f32());
        painter.paint_and_update_textures(size, scale, &primitives, &mut output.textures_delta);
        gl.present(full, frame_rate == FrameRate::Screen).map_err(|e| e.to_string())?;
        arena::tidy(&gl.api, false);
        if screen.closing {
            screen.quit();
            arena::tidy(&gl.api, true);
            painter.destroy();
            return Ok(());
        }
        shared.drawn();
        let time = shown.elapsed().as_secs_f32();
        shown = Instant::now();
        if screen.animated() && !shared.hidden.load(Ordering::Relaxed) {
            // La ventana puede pasar a otro monitor.
            if monitor.0 <= shown {
                let rate = window.current_monitor().and_then(|m| m.refresh_rate_millihertz());
                monitor = (shown + Duration::from_secs(2), rate.map_or(60.0, |rate| rate as f32 / 1000.0));
            }
            screen.measured(time, monitor.1);
        }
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
