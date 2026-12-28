//! DLSS 5: comparte las imágenes de la tarjeta con `dlss5/puente.cpp`, que se las pasa a NVIDIA.
//!
//! El puente y el archivo de NVIDIA no van con el programa. Se buscan en la carpeta `dlss5`, junto a él.
#![allow(unsafe_code)]

use std::{
    ffi::{CString, c_void},
    os::windows::ffi::OsStrExt,
    path::PathBuf,
    sync::{
        Mutex, OnceLock, PoisonError,
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

use glow::HasContext;
use windows::{
    Win32::{
        Foundation::HMODULE,
        System::LibraryLoader::{GetProcAddress, LOAD_WITH_ALTERED_SEARCH_PATH, LoadLibraryExW},
    },
    core::{HSTRING, PCSTR},
};

/// Lo que hay que esperar sin cambios antes de volver a prepararlo: moviendo un control, cambia a cada imagen.
const CALM: Duration = Duration::from_millis(400);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Off,
    Loading,
    On,
    /// No están los archivos en la carpeta.
    Missing,
    /// La tarjeta o el controlador no pueden. El número dice en qué paso.
    Failed(i32),
}

static STATE: Mutex<State> = Mutex::new(State::Off);

pub fn state() -> State {
    *STATE.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(super) fn tell(state: State) {
    *STATE.lock().unwrap_or_else(PoisonError::into_inner) = state;
}

macro_rules! functions {
    ($(#[$doc:meta])* $name:ident, $finder:ty, $($field:ident = $export:literal: fn($($kind:ty),*) $(-> $out:ty)?;)*) => {
        $(#[$doc])*
        #[derive(Clone, Copy)]
        struct $name { $($field: unsafe extern "system" fn($($kind),*) $(-> $out)?,)* }

        impl $name {
            fn find(find: $finder) -> Option<Self> {
                Some(Self { $($field: {
                    let found = find($export);
                    if found.is_null() {
                        return None;
                    }
                    // SAFETY: es la función con ese nombre, y su forma es la que documenta quien la publica.
                    unsafe { std::mem::transmute::<*const c_void, unsafe extern "system" fn($($kind),*) $(-> $out)?>(found) }
                },)* })
            }
        }
    };
}

functions! {
    /// `GL_EXT_memory_object_win32` y `GL_EXT_semaphore_win32`: imágenes y avisos compartidos con Direct3D.
    Sharing, &dyn Fn(&str) -> *const c_void,
    get_bytes = "glGetUnsignedBytevEXT": fn(u32, *mut u8);
    new_memory = "glCreateMemoryObjectsEXT": fn(i32, *mut u32);
    drop_memory = "glDeleteMemoryObjectsEXT": fn(i32, *const u32);
    set_memory = "glMemoryObjectParameterivEXT": fn(u32, u32, *const i32);
    import_memory = "glImportMemoryWin32HandleEXT": fn(u32, u64, u32, *mut c_void);
    store = "glTexStorageMem2DEXT": fn(u32, i32, u32, i32, i32, u32, u64);
    new_fence = "glGenSemaphoresEXT": fn(i32, *mut u32);
    drop_fence = "glDeleteSemaphoresEXT": fn(i32, *const u32);
    import_fence = "glImportSemaphoreWin32HandleEXT": fn(u32, u32, *mut c_void);
    set_fence = "glSemaphoreParameterui64vEXT": fn(u32, u32, *const u64);
    signal = "glSignalSemaphoreEXT": fn(u32, u32, *const u32, u32, *const u32, *const u32);
    wait = "glWaitSemaphoreEXT": fn(u32, u32, *const u32, u32, *const u32, *const u32);
}

functions! {
    /// Lo que ofrece `puente.dll`.
    Bridge, &dyn Fn(&str) -> *const c_void,
    start = "pdp_start": fn(*const u8, *const u16) -> i32;
    open = "pdp_open": fn(i32, i32, f32, u32, *mut Shared) -> i32;
    run = "pdp_run": fn(u64, u64, i32) -> i32;
    close = "pdp_close": fn();
}

const DEDICATED: u32 = 0x9581;
const LUID: u32 = 0x9599;
const RESOURCE: u32 = 0x958A;
const FENCE: u32 = 0x9594;
const FENCE_VALUE: u32 = 0x9595;
const GENERAL: u32 = 0x958D;

/// El último aviso. El que comparten las dos partes solo puede subir, aunque el estadio se cierre y se abra.
static COUNT: AtomicU64 = AtomicU64::new(0);

static SHARING: OnceLock<Option<Sharing>> = OnceLock::new();

/// Apunta las funciones de OpenGL que hacen falta. `find` solo sirve con el contexto abierto.
pub fn ready(find: &dyn Fn(&str) -> *const c_void) {
    SHARING.get_or_init(|| Sharing::find(find));
}

/// Igual que en `puente.cpp`.
#[repr(C)]
#[derive(Clone, Copy)]
struct Shared {
    images: [*mut c_void; 4],
    sizes: [u64; 4],
    fence: *mut c_void,
}

// SAFETY: son números que da Windows; solo los usa el hilo que los recibe.
unsafe impl Send for Shared {}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Wish {
    pub size: [i32; 2],
    pub style: u8,
    pub force: f32,
}

/// Color, profundidad, movimiento y resultado, tal como los ve OpenGL.
struct Images {
    wish: Wish,
    textures: [glow::Texture; 4],
    memory: [u32; 4],
}

type Answer = Result<(Bridge, Shared), State>;

#[derive(Default)]
pub struct Neural {
    bridge: Option<Bridge>,
    images: Option<Images>,
    fence: Option<u32>,
    job: Option<(Wish, mpsc::Receiver<Answer>)>,
    wanted: Option<(Wish, Instant)>,
    failed: bool,
    fresh: bool,
}

pub fn folder() -> Option<PathBuf> {
    Some(std::env::current_exe().ok()?.parent()?.join("dlss5"))
}

fn load() -> Result<(Bridge, Vec<u16>), State> {
    let folder = folder().ok_or(State::Missing)?;
    let file = folder.join("puente.dll");
    if !file.is_file() || !folder.join("nvngx_dlssnr.dll").is_file() {
        return Err(State::Missing);
    }
    // SAFETY: es el archivo de la carpeta del programa, con su ruta completa.
    let library: HMODULE =
        unsafe { LoadLibraryExW(&HSTRING::from(file.as_path()), None, LOAD_WITH_ALTERED_SEARCH_PATH) }
            .map_err(|_| State::Failed(30))?;
    let find = |name: &str| -> *const c_void {
        let Ok(name) = CString::new(name) else { return std::ptr::null() };
        // SAFETY: el nombre acaba en cero y la biblioteca sigue cargada.
        unsafe { GetProcAddress(library, PCSTR(name.as_ptr().cast())) }.map_or(std::ptr::null(), |f| f as *const c_void)
    };
    let bridge = Bridge::find(&find).ok_or(State::Failed(31))?;
    Ok((bridge, folder.as_os_str().encode_wide().chain([0]).collect()))
}

/// Carga lo que falte y prepara las imágenes. Tarda segundos: va en su propio hilo.
fn prepare(bridge: Option<Bridge>, card: [u8; 8], wish: Wish) -> Answer {
    let bridge = if let Some(bridge) = bridge {
        bridge
    } else {
        let (bridge, folder) = load()?;
        // NVIDIA se queda con la ruta mientras dure el programa.
        let folder: &'static [u16] = folder.leak();
        // SAFETY: la tarjeta son ocho bytes y la ruta acaba en cero.
        match unsafe { (bridge.start)(card.as_ptr(), folder.as_ptr()) } {
            0 => bridge,
            step => return Err(State::Failed(step)),
        }
    };
    let mut shared = Shared { images: [std::ptr::null_mut(); 4], sizes: [0; 4], fence: std::ptr::null_mut() };
    let [width, height] = wish.size;
    // SAFETY: `shared` tiene la forma que espera el puente, y nadie más lo usa a la vez.
    match unsafe { (bridge.open)(width, height, wish.force, wish.style.into(), &raw mut shared) } {
        0 => Ok((bridge, shared)),
        step => Err(State::Failed(step)),
    }
}

impl Neural {
    /// Las imágenes donde dejar el color, la profundidad y el movimiento, si ya está listo para ese tamaño.
    pub fn images(&mut self, gl: &glow::Context, wish: Wish) -> Option<[glow::Texture; 4]> {
        let sharing = (*SHARING.get()?).as_ref();
        if self.failed {
            return None;
        }
        let Some(sharing) = sharing else {
            self.failed = true;
            tell(State::Failed(32));
            return None;
        };
        if let Some((asked, answer)) = &self.job {
            match answer.try_recv() {
                Ok(Ok((bridge, shared))) => {
                    let asked = *asked;
                    self.job = None;
                    self.bridge = Some(bridge);
                    // SAFETY: el contexto es de este hilo.
                    self.images = unsafe { self.import(gl, sharing, &shared, asked) };
                    self.failed = self.images.is_none();
                    self.fresh = true;
                    tell(if self.failed { State::Failed(33) } else { State::On });
                }
                Ok(Err(state)) => {
                    (self.job, self.failed) = (None, true);
                    tell(state);
                }
                Err(mpsc::TryRecvError::Empty) => return None,
                Err(mpsc::TryRecvError::Disconnected) => {
                    (self.job, self.failed) = (None, true);
                    tell(State::Failed(34));
                }
            }
        }
        if self.wanted.is_none_or(|(before, _)| before != wish) {
            self.wanted = Some((wish, Instant::now()));
        }
        let (now, since) = (self.images.as_ref().map(|images| images.wish), self.wanted?.1);
        if now != Some(wish) && !self.failed && (now.is_none() || since.elapsed() > CALM) {
            self.release(gl);
            let mut card = [0; 8];
            // SAFETY: son los ocho bytes que devuelve esa consulta.
            unsafe { (sharing.get_bytes)(LUID, card.as_mut_ptr()) };
            let (send, receive) = mpsc::channel();
            let bridge = self.bridge;
            std::thread::spawn(move || send.send(prepare(bridge, card, wish)));
            self.job = Some((wish, receive));
            tell(State::Loading);
            return None;
        }
        // Mientras se mueve un control vale lo de antes, si el tamaño es el mismo.
        self.images.as_ref().filter(|images| images.wish.size == wish.size).map(|images| images.textures)
    }

    /// Por si se han puesto los archivos después.
    pub fn retry(&mut self) {
        self.failed = false;
    }

    unsafe fn import(&mut self, gl: &glow::Context, ext: &Sharing, shared: &Shared, wish: Wish) -> Option<Images> {
        const FORMATS: [u32; 4] = [glow::RGBA16F, glow::R32F, glow::RG16F, glow::RGBA16F];
        // SAFETY: quien llama responde del contexto; los números vienen del puente y siguen abiertos.
        unsafe {
            while gl.get_error() != glow::NO_ERROR {}
            if self.fence.is_none() {
                let mut fence = 0;
                (ext.new_fence)(1, &raw mut fence);
                (ext.import_fence)(fence, FENCE, shared.fence);
                self.fence = Some(fence);
            }
            let mut memory = [0; 4];
            (ext.new_memory)(4, memory.as_mut_ptr());
            let mut textures = [None; 4];
            for i in 0..4 {
                (ext.set_memory)(memory[i], DEDICATED, &1);
                (ext.import_memory)(memory[i], shared.sizes[i], RESOURCE, shared.images[i]);
                let texture = gl.create_texture().ok()?;
                gl.bind_texture(glow::TEXTURE_2D, Some(texture));
                (ext.store)(glow::TEXTURE_2D, 1, FORMATS[i], wish.size[0], wish.size[1], memory[i], 0);
                for (name, value) in [
                    (glow::TEXTURE_MIN_FILTER, glow::LINEAR),
                    (glow::TEXTURE_MAG_FILTER, glow::LINEAR),
                    (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE),
                    (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE),
                ] {
                    gl.tex_parameter_i32(glow::TEXTURE_2D, name, value as i32);
                }
                textures[i] = Some(texture);
            }
            let [Some(a), Some(b), Some(c), Some(d)] = textures else { return None };
            (gl.get_error() == glow::NO_ERROR).then_some(Images { wish, textures: [a, b, c, d], memory })
        }
    }

    /// Pasa la imagen por DLSS 5. Devuelve si el resultado vale.
    pub fn run(&mut self, gl: &glow::Context, fresh: bool) -> bool {
        let (Some(Some(ext)), Some(bridge), Some(images), Some(fence)) =
            (SHARING.get(), self.bridge, &self.images, self.fence)
        else {
            return false;
        };
        let names = images.textures.map(|texture| texture.0.get());
        let from = COUNT.fetch_add(2, Ordering::Relaxed) + 1;
        let to = from + 1;
        // SAFETY: el contexto es de este hilo, y las listas tienen cuatro elementos.
        let done = unsafe {
            (ext.set_fence)(fence, FENCE_VALUE, &raw const from);
            (ext.signal)(fence, 0, std::ptr::null(), 4, names.as_ptr(), [GENERAL; 4].as_ptr());
            gl.flush();
            let done = (bridge.run)(from, to, i32::from(fresh || self.fresh));
            // El puente no avisa si no llegó a empezar: esperar entonces sería para siempre.
            if done != 20 {
                (ext.set_fence)(fence, FENCE_VALUE, &raw const to);
                (ext.wait)(fence, 0, std::ptr::null(), 4, names.as_ptr(), [GENERAL; 4].as_ptr());
            }
            done
        };
        self.fresh = false;
        if done != 0 {
            self.failed = true;
            tell(State::Failed(done));
        }
        done == 0
    }

    fn release(&mut self, gl: &glow::Context) {
        let (Some(Some(ext)), Some(images)) = (SHARING.get(), self.images.take()) else { return };
        // SAFETY: son de este contexto y nadie más los usa.
        unsafe {
            gl.finish();
            images.textures.into_iter().for_each(|texture| gl.delete_texture(texture));
            (ext.drop_memory)(4, images.memory.as_ptr());
        }
    }

    /// Suelta todo. Si se estaba preparando, espera a que acabe.
    pub fn close(&mut self, gl: &glow::Context) {
        if let Some((_, answer)) = self.job.take()
            && let Ok(Ok((bridge, _))) = answer.recv()
        {
            self.bridge = Some(bridge);
        }
        self.release(gl);
        if let Some(bridge) = self.bridge {
            // SAFETY: ya no queda nada de OpenGL que use esas imágenes.
            unsafe { (bridge.close)() };
        }
        self.wanted = None;
        tell(State::Off);
    }
}

impl Drop for Neural {
    fn drop(&mut self) {
        if let (Some(Some(ext)), Some(fence)) = (SHARING.get(), self.fence.take()) {
            // SAFETY: el motor se suelta en el hilo del contexto.
            unsafe { (ext.drop_fence)(1, &raw const fence) };
        }
    }
}
