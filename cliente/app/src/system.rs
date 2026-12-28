//! Llamadas sueltas a Windows.
#![allow(unsafe_code)]

use std::{
    ffi::c_void,
    path::Path,
    ptr::{null, null_mut},
    time::{SystemTime, UNIX_EPOCH},
};

use idiomas::Language;
use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1};
use windows_sys::{
    Win32::{
        Foundation::{FILETIME, LocalFree, SYSTEMTIME},
        Globalization::GetUserDefaultUILanguage,
        NetworkManagement::IpHelper::{
            GetBestInterface, GetIfEntry2, IF_TYPE_ETHERNET_CSMACD, IF_TYPE_IEEE80211, MIB_IF_ROW2,
        },
        Storage::FileSystem::FileTimeToLocalFileTime,
        System::{
            Power::{PowerGetActiveScheme, PowerReadFriendlyName, PowerSetActiveScheme},
            Registry::{HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegGetValueW, RegSetKeyValueW},
            SystemInformation::GetLocalTime,
        },
        UI::{
            Input::KeyboardAndMouse::VK_PACKET,
            Shell::ShellExecuteW,
            WindowsAndMessaging::{
                MB_ICONERROR, MB_OK, MSG, MessageBoxW, SW_SHOWNORMAL, TranslateMessage, WM_CHAR, WM_KEYDOWN, WM_KEYUP,
            },
        },
    },
    core::GUID,
};

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// Abre una página en el navegador. Lo que no sea una página no se abre.
pub fn open_web(address: &str) {
    let start = address.get(..8).unwrap_or_default().to_ascii_lowercase();
    if !(start.starts_with("https://") || start.starts_with("http://")) || address.contains('\0') {
        return;
    }
    let (verb, address) = (wide("open"), wide(address));
    // SAFETY: los dos textos acaban en cero y viven hasta que vuelve la llamada; lo demás puede faltar.
    unsafe { ShellExecuteW(null_mut(), verb.as_ptr(), address.as_ptr(), null(), null(), SW_SHOWNORMAL) };
}

/// Apunta la versión nueva en la lista de programas de Windows, si el de esta carpeta es el instalado.
pub fn set_installed_version(folder: &Path, version: &str) {
    let key = wide(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\PdP HaxApp");
    let (place, name, version) = (wide("InstallLocation"), wide("DisplayVersion"), wide(version));
    let mut text = [0u16; 1024];
    let mut bytes = size_of_val(&text) as u32;
    // SAFETY: los nombres acaban en cero, y `bytes` es lo que cabe en `text`.
    let read = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            place.as_ptr(),
            RRF_RT_REG_SZ,
            null_mut(),
            text.as_mut_ptr().cast(),
            &mut bytes,
        )
    };
    let len = text.iter().position(|&unit| unit == 0).unwrap_or_default();
    if read != 0 || Path::new(&String::from_utf16_lossy(&text[..len])) != folder {
        return;
    }
    let bytes = size_of_val(version.as_slice()) as u32;
    // SAFETY: los nombres acaban en cero, y `version` ocupa `bytes`. Si falla, solo queda el número antiguo.
    unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr(), REG_SZ, version.as_ptr().cast(), bytes) };
}

/// Un aviso, para los fallos que impiden abrir la ventana.
pub fn error(text: &str) {
    let (text, title) = (wide(text), wide(crate::NAME));
    // SAFETY: los dos textos acaban en cero y viven hasta que se cierra el aviso.
    unsafe { MessageBoxW(std::ptr::null_mut(), text.as_ptr(), title.as_ptr(), MB_OK | MB_ICONERROR) };
}

/// El idioma en que está Windows.
pub fn language() -> Language {
    // SAFETY: no recibe nada y siempre devuelve un número.
    let id = unsafe { GetUserDefaultUILanguage() };
    // Los diez primeros bits dicen el idioma, y el resto el país.
    match id & 0x3ff {
        0x0a => Language::Spanish,
        0x16 => Language::Portuguese,
        _ => Language::English,
    }
}

/// Ahora, en la hora de aquí.
pub fn now() -> i64 {
    local(SystemTime::now())
}

/// Milisegundos desde 1970 en la hora de aquí.
pub fn local(time: SystemTime) -> i64 {
    /// De 1601, donde empieza a contar Windows, a 1970, en pasos de 100 ns.
    const START: u64 = 116_444_736_000_000_000;
    let since = time.duration_since(UNIX_EPOCH).map_or(0, |since| (since.as_nanos() / 100) as u64);
    let ticks = since.saturating_add(START);
    let file = FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 };
    let mut here = file;
    // SAFETY: las dos fechas viven aquí y la función solo escribe en la segunda.
    unsafe { FileTimeToLocalFileTime(&file, &mut here) };
    let ticks = u64::from(here.dwHighDateTime) << 32 | u64::from(here.dwLowDateTime);
    (ticks as i64 - START as i64) / 10_000
}

/// Fecha y hora de aquí, para nombrar archivos: `2026-12-27 08h34m05`.
pub fn timestamp() -> String {
    // SAFETY: `SYSTEMTIME` son solo números, y Windows la rellena entera.
    let t = unsafe {
        let mut time: SYSTEMTIME = std::mem::zeroed();
        GetLocalTime(&mut time);
        time
    };
    format!("{:04}-{:02}-{:02} {:02}h{:02}m{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond)
}

/// Junta las letras que otros programas escriben por el teclado, como el panel de emoticonos. Windows
/// manda en dos mitades casi todos los emoticonos, y `winit` descarta cada una por separado.
#[derive(Default)]
pub struct Typed {
    /// La última tecla la mandó otro programa: las letras que lleguen son suyas.
    foreign: bool,
    half: Option<u16>,
}

impl Typed {
    /// Mira un mensaje de Windows antes que `winit`. Si es de una de estas letras, devuelve lo que ya
    /// esté completo; con `None`, el mensaje no es para esto y sigue su camino.
    fn read(&mut self, message: &MSG) -> Option<String> {
        let packet = message.wParam == usize::from(VK_PACKET);
        match message.message {
            WM_KEYDOWN => {
                self.foreign = packet;
                if packet {
                    // SAFETY: el mensaje está entero. Windows deja la letra en la cola, y llega después.
                    unsafe { TranslateMessage(message) };
                }
                packet.then(String::new)
            }
            WM_KEYUP if packet => Some(String::new()),
            // Una letra vacía no separa las dos mitades.
            WM_CHAR if self.foreign && message.wParam == 0 => Some(String::new()),
            WM_CHAR if self.foreign => Some(self.join(message.wParam as u16)),
            _ => None,
        }
    }

    fn join(&mut self, unit: u16) -> String {
        let pair = self.half.take().into_iter().chain([unit]);
        if (0xd800..=0xdbff).contains(&unit) {
            self.half = Some(unit);
            return String::new();
        }
        char::decode_utf16(pair).filter_map(Result::ok).filter(|c| !c.is_control()).collect()
    }
}

/// Para `with_msg_hook` de `winit`, que solo da mensajes recién sacados de la cola.
pub fn typed(typed: &mut Typed, message: *const c_void) -> Option<String> {
    // SAFETY: es justo lo que `winit` promete en ese aviso, y no se llama desde ningún otro sitio.
    typed.read(unsafe { &*message.cast::<MSG>() })
}

/// Donde Windows deja elegir la tarjeta gráfica de cada programa.
pub fn graphics_settings() {
    let _ = std::process::Command::new("explorer").arg("ms-settings:display-advancedgraphics").spawn();
}

/// Un plan de energía de Windows.
#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    pub id: u128,
    pub name: String,
}

/// El de alto rendimiento, que es el mismo en todos los Windows. Algunos portátiles no lo tienen.
pub const HIGH: u128 = 0x8c5e7fda_e8bf_4a96_9a85_a6e23a8c635c;

pub fn plan() -> Option<Plan> {
    let mut found: *mut GUID = null_mut();
    // SAFETY: si va bien, Windows deja en `found` un identificador que hay que soltar después de leerlo.
    let id = unsafe {
        if PowerGetActiveScheme(null_mut(), &mut found) != 0 || found.is_null() {
            return None;
        }
        let id = *found;
        LocalFree(found.cast());
        number(&id)
    };
    Some(Plan { id, name: plan_name(id).unwrap_or_default() })
}

/// El nombre de un plan, en el idioma de Windows. `None` si no está en este PC.
pub fn plan_name(id: u128) -> Option<String> {
    let mut text = [0u16; 128];
    let mut bytes = size_of_val(&text) as u32;
    // SAFETY: se dice cuánto mide el sitio donde Windows escribe el nombre.
    let result = unsafe {
        PowerReadFriendlyName(null_mut(), &GUID::from_u128(id), null(), null(), text.as_mut_ptr().cast(), &mut bytes)
    };
    (result == 0).then(|| until_zero(&text))
}

/// Cambia el plan de energía. No pide permisos de administrador.
pub fn set_plan(id: u128) -> bool {
    // SAFETY: el identificador vive durante la llamada, y Windows rechaza los que no existen.
    unsafe { PowerSetActiveScheme(null_mut(), &GUID::from_u128(id)) == 0 }
}

fn number(id: &GUID) -> u128 {
    u128::from(id.data1) << 96
        | u128::from(id.data2) << 80
        | u128::from(id.data3) << 64
        | u128::from(u64::from_be_bytes(id.data4))
}

fn until_zero(text: &[u16]) -> String {
    let end = text.iter().position(|c| *c == 0).unwrap_or(text.len());
    String::from_utf16_lossy(&text[..end])
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Link {
    Cable,
    Wifi,
    Other,
}

/// Por dónde sale este PC a internet, y los bytes que han pasado por ahí.
#[derive(Debug, Clone, Copy)]
pub struct Network {
    pub link: Link,
    pub received: u64,
    pub sent: u64,
}

pub fn network() -> Option<Network> {
    // No se manda nada: solo se pregunta qué camino usaría.
    const ANYWHERE: u32 = u32::from_ne_bytes([1, 1, 1, 1]);
    let mut row = MIB_IF_ROW2::default();
    // SAFETY: Windows rellena las dos cosas, y la segunda solo necesita el número que da la primera.
    unsafe {
        if GetBestInterface(ANYWHERE, &mut row.InterfaceIndex) != 0 || GetIfEntry2(&mut row) != 0 {
            return None;
        }
    }
    let link = match row.Type {
        IF_TYPE_ETHERNET_CSMACD => Link::Cable,
        IF_TYPE_IEEE80211 => Link::Wifi,
        _ => Link::Other,
    };
    Some(Network { link, received: row.InOctets, sent: row.OutOctets })
}

/// Las tarjetas gráficas del PC y su memoria propia.
pub fn cards() -> Vec<(String, usize)> {
    let mut cards = Vec::new();
    // SAFETY: llamadas normales a DXGI. La lista acaba cuando una falla.
    unsafe {
        let Ok(factory) = CreateDXGIFactory1::<IDXGIFactory1>() else { return cards };
        while let Ok(card) = factory.EnumAdapters1(cards.len() as u32) {
            let Ok(about) = card.GetDesc1() else { break };
            cards.push((until_zero(&about.Description), about.DedicatedVideoMemory));
        }
    }
    cards
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_emoticono_en_dos_mitades_es_uno_solo() {
        let mut typed = Typed::default();
        let mut send = |kind, wide| typed.read(&MSG { message: kind, wParam: wide, ..MSG::default() });
        // Lo que se teclea en el teclado de verdad sigue su camino.
        assert_eq!((send(WM_KEYDOWN, 0x41), send(WM_CHAR, 0x61)), (None, None));
        assert_eq!(send(WM_KEYDOWN, VK_PACKET.into()), Some(String::new()));
        let mut letters = |units: &[usize]| units.iter().filter_map(|unit| send(WM_CHAR, *unit)).collect::<String>();
        assert_eq!(letters(&[0xD83D, 0, 0xDE02, 0x26BD]), "😂⚽");
        // Una mitad suelta o un Intro no escriben nada.
        assert_eq!(letters(&[0xDE02, 13, 0xD83D, 0x61]), "a");
        assert_eq!((send(WM_KEYDOWN, 0x41), send(WM_CHAR, 0x62)), (None, None));
    }

    #[test]
    fn se_lee_el_plan_la_red_y_las_tarjetas_sin_cambiar_nada() {
        let before = plan().unwrap();
        assert_eq!(number(&GUID::from_u128(HIGH)), HIGH);
        assert!(plan_name(12345).is_none() && !set_plan(12345));
        assert_eq!(plan().unwrap(), before);
        println!("{before:?} {:?} {:?}", network(), cards());
    }
}
