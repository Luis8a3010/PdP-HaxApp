//! Abre OpenGL en el hilo de dibujo.
#![allow(unsafe_code)]

use idiomas::t;
use std::{ffi::CString, num::NonZeroU32, sync::Arc};

use glow::HasContext;
use glutin::{
    config::ConfigTemplateBuilder,
    context::{ContextAttributesBuilder, PossiblyCurrentContext},
    display::{Display, DisplayApiPreference},
    prelude::*,
    surface::{Surface, SurfaceAttributesBuilder, SwapInterval, WindowSurface},
};
use winit::{
    raw_window_handle::{HasWindowHandle, RawDisplayHandle, RawWindowHandle, Win32WindowHandle, WindowsDisplayHandle},
    window::Window,
};

type Failure = Box<dyn std::error::Error + Send + Sync>;

/// La ventana, en una forma que puede pasar de un hilo a otro.
#[derive(Clone, Copy)]
pub struct Target {
    window: std::num::NonZeroIsize,
    instance: Option<std::num::NonZeroIsize>,
}

impl Target {
    pub fn new(window: &Window) -> Result<Self, Failure> {
        match window.window_handle()?.as_raw() {
            RawWindowHandle::Win32(handle) => Ok(Self { window: handle.hwnd, instance: handle.hinstance }),
            _ => Err(t("solo funciona en Windows").into()),
        }
    }
}

pub struct Gl {
    pub api: Arc<glow::Context>,
    surface: Surface<WindowSurface>,
    context: PossiblyCurrentContext,
    /// Imagen aparte, más pequeña que la ventana, para dibujar con menos resolución.
    small: Option<Small>,
}

struct Small {
    size: [u32; 2],
    buffer: glow::Framebuffer,
    color: glow::Renderbuffer,
}

impl Gl {
    /// La ventana de `target` debe seguir abierta mientras exista el resultado.
    pub fn new(target: Target, size: [u32; 2]) -> Result<Self, Failure> {
        let mut handle = Win32WindowHandle::new(target.window);
        handle.hinstance = target.instance;
        let window = RawWindowHandle::Win32(handle);
        let [width, height] = size.map(|side| NonZeroU32::new(side).unwrap_or(NonZeroU32::MIN));
        // SAFETY: `target` sale de una ventana abierta y el hilo de dibujo termina antes de cerrarla.
        // El contexto se usa solo en este hilo.
        unsafe {
            let display = Display::new(
                RawDisplayHandle::Windows(WindowsDisplayHandle::new()),
                DisplayApiPreference::Wgl(Some(window)),
            )?;
            // Solo se dibuja en plano: profundidad, plantilla y muestras extra serían memoria perdida.
            let template = ConfigTemplateBuilder::new()
                .with_depth_size(0)
                .with_stencil_size(0)
                .with_alpha_size(0)
                .compatible_with_native_window(window)
                .build();
            let config = display
                .find_configs(template)?
                .min_by_key(|c| (c.num_samples(), c.depth_size(), c.stencil_size()))
                .ok_or(t("sin OpenGL"))?;
            let context = display.create_context(&config, &ContextAttributesBuilder::new().build(Some(window)))?;
            let attributes = SurfaceAttributesBuilder::<WindowSurface>::new().build(window, width, height);
            let surface = display.create_window_surface(&config, &attributes)?;
            let context = context.make_current(&surface)?;
            // Sin sincronía vertical se vería cortada, pero se puede jugar.
            let _ = surface.set_swap_interval(&context, SwapInterval::Wait(NonZeroU32::MIN));
            let api = glow::Context::from_loader_function(|name| {
                CString::new(name).map_or(std::ptr::null(), |name| display.get_proc_address(&name))
            });
            crate::arena::ready(&|name| {
                CString::new(name).map_or(std::ptr::null(), |name| display.get_proc_address(&name))
            });
            Ok(Self { api: Arc::new(api), surface, context, small: None })
        }
    }

    /// La tarjeta gráfica que está dibujando.
    pub fn card(&self) -> String {
        // SAFETY: el contexto es de este hilo.
        unsafe { self.api.get_parameter_string(glow::RENDERER) }
    }

    /// Con sincronía vertical, cada imagen espera a que el monitor pueda enseñarla.
    pub fn wait_for_screen(&self, wanted: bool) {
        let interval = if wanted { SwapInterval::Wait(NonZeroU32::MIN) } else { SwapInterval::DontWait };
        let _ = self.surface.set_swap_interval(&self.context, interval);
    }

    /// Prepara dónde dibujar una ventana de tamaño `full`. Devuelve el tamaño real del dibujo.
    pub fn begin(&mut self, full: [u32; 2], resolution: f32) -> [u32; 2] {
        let size = full.map(|side| ((side as f32 * resolution).round() as u32).clamp(1, side));
        if self.small.as_ref().is_some_and(|small| small.size != size) {
            self.drop_small();
        }
        if size == full {
            return full;
        }
        if self.small.is_none() {
            self.small = self.create_small(size);
        }
        let Some(small) = &self.small else { return full };
        // SAFETY: el contexto es de este hilo.
        unsafe { self.api.bind_framebuffer(glow::FRAMEBUFFER, Some(small.buffer)) };
        size
    }

    fn create_small(&self, size: [u32; 2]) -> Option<Small> {
        let gl = &self.api;
        // SAFETY: el contexto es de este hilo, y todo lo que se crea se guarda o se borra.
        unsafe {
            let color = gl.create_renderbuffer().ok()?;
            let Ok(buffer) = gl.create_framebuffer() else {
                gl.delete_renderbuffer(color);
                return None;
            };
            gl.bind_renderbuffer(glow::RENDERBUFFER, Some(color));
            gl.renderbuffer_storage(glow::RENDERBUFFER, glow::RGBA8, size[0] as i32, size[1] as i32);
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(buffer));
            gl.framebuffer_renderbuffer(glow::FRAMEBUFFER, glow::COLOR_ATTACHMENT0, glow::RENDERBUFFER, Some(color));
            let complete = gl.check_framebuffer_status(glow::FRAMEBUFFER) == glow::FRAMEBUFFER_COMPLETE;
            gl.bind_framebuffer(glow::FRAMEBUFFER, None);
            if !complete {
                gl.delete_framebuffer(buffer);
                gl.delete_renderbuffer(color);
                return None;
            }
            Some(Small { size, buffer, color })
        }
    }

    fn drop_small(&mut self) {
        if let Some(small) = self.small.take() {
            // SAFETY: son de este contexto y nadie más los usa.
            unsafe {
                self.api.delete_framebuffer(small.buffer);
                self.api.delete_renderbuffer(small.color);
            }
        }
    }

    /// Enseña lo dibujado y espera a que salga, para no acumular imágenes ya viejas.
    pub fn present(&mut self, full: [u32; 2]) -> Result<(), Failure> {
        if let Some(small) = &self.small {
            let ([from_x, from_y], [to_x, to_y]) = (small.size.map(|s| s as i32), full.map(|s| s as i32));
            // SAFETY: el contexto es de este hilo.
            unsafe {
                let gl = &self.api;
                // El recorte que deja la interfaz también cortaría esta copia.
                gl.disable(glow::SCISSOR_TEST);
                gl.bind_framebuffer(glow::READ_FRAMEBUFFER, Some(small.buffer));
                gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, None);
                gl.blit_framebuffer(0, 0, from_x, from_y, 0, 0, to_x, to_y, glow::COLOR_BUFFER_BIT, glow::LINEAR);
                gl.bind_framebuffer(glow::FRAMEBUFFER, None);
            }
        }
        self.surface.swap_buffers(&self.context)?;
        // SAFETY: el contexto es de este hilo.
        unsafe { self.api.finish() };
        Ok(())
    }
}
