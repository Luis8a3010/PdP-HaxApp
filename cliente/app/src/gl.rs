//! Abre OpenGL en el hilo de dibujo..
#![allow(unsafe_code)]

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
            _ => Err("solo funciona en Windows".into()),
        }
    }
}

pub struct Gl {
    pub api: Arc<glow::Context>,
    surface: Surface<WindowSurface>,
    context: PossiblyCurrentContext,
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
                .ok_or("sin OpenGL")?;
            let context = display.create_context(&config, &ContextAttributesBuilder::new().build(Some(window)))?;
            let attributes = SurfaceAttributesBuilder::<WindowSurface>::new().build(window, width, height);
            let surface = display.create_window_surface(&config, &attributes)?;
            let context = context.make_current(&surface)?;
            // Sin sincronía vertical se vería cortada, pero se puede jugar.
            let _ = surface.set_swap_interval(&context, SwapInterval::Wait(NonZeroU32::MIN));
            let api = glow::Context::from_loader_function(|name| {
                CString::new(name).map_or(std::ptr::null(), |name| display.get_proc_address(&name))
            });
            Ok(Self { api: Arc::new(api), surface, context })
        }
    }

    /// Enseña lo dibujado y espera a que salga, para no acumular imágenes ya viejas.
    pub fn present(&self) -> Result<(), Failure> {
        self.surface.swap_buffers(&self.context)?;
        // SAFETY: el contexto es de este hilo.
        unsafe { self.api.finish() };
        Ok(())
    }
}
