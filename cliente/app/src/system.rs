//! Llamadas sueltas a Windows.
#![allow(unsafe_code)]

use windows_sys::Win32::{
    Foundation::SYSTEMTIME,
    System::SystemInformation::GetLocalTime,
    UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW},
};

/// Un aviso, para los fallos que impiden abrir la ventana.
pub fn error(text: &str) {
    let wide = |text: &str| text.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (text, title) = (wide(text), wide("HaxBall"));
    // SAFETY: los dos textos acaban en cero y viven hasta que se cierra el aviso.
    unsafe { MessageBoxW(std::ptr::null_mut(), text.as_ptr(), title.as_ptr(), MB_OK | MB_ICONERROR) };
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
