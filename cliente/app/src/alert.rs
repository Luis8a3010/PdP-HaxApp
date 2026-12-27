//! Un aviso de Windows, para los fallos que impiden abrir la ventana.
#![allow(unsafe_code)]

use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};

pub fn error(text: &str) {
    let wide = |text: &str| text.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (text, title) = (wide(text), wide("HaxBall"));
    // SAFETY: los dos textos acaban en cero y viven hasta que se cierra el aviso.
    unsafe { MessageBoxW(std::ptr::null_mut(), text.as_ptr(), title.as_ptr(), MB_OK | MB_ICONERROR) };
}
