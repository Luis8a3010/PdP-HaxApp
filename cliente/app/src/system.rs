//! Llamadas sueltas a Windows.
#![allow(unsafe_code)]

use std::time::{SystemTime, UNIX_EPOCH};

use windows_sys::Win32::{
    Foundation::{FILETIME, SYSTEMTIME},
    Storage::FileSystem::FileTimeToLocalFileTime,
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
