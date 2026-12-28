//! La página oficial de HaxBall en una ventana aparte, para que el jugador resuelva el captcha.
//!
//! La página hace lo mismo que en el navegador. Cuando HaxBall da el permiso para entrar, la
//! página iba a usarlo para conectarse ella; aquí se recoge en ese momento y se cierra.
#![allow(unsafe_code)]

use idiomas::t;
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicIsize, Ordering},
        mpsc::{self, Receiver, TryRecvError},
    },
    thread,
};

use red::session::RoomId;
use webview2_com::{
    AddScriptToExecuteOnDocumentCreatedCompletedHandler, CoTaskMemPWSTR, CreateCoreWebView2ControllerCompletedHandler,
    CreateCoreWebView2EnvironmentCompletedHandler,
    Microsoft::Web::WebView2::Win32::{
        CreateCoreWebView2EnvironmentWithOptions, ICoreWebView2, ICoreWebView2Controller, ICoreWebView2Environment,
    },
    NewWindowRequestedEventHandler, WebMessageReceivedEventHandler,
};
use windows::{
    Win32::{
        Foundation::{E_POINTER, HWND, LPARAM, LRESULT, RECT, WPARAM},
        System::{
            Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize},
            LibraryLoader::GetModuleHandleW,
        },
        UI::{
            HiDpi::GetDpiForSystem,
            WindowsAndMessaging::{
                CREATESTRUCTW, CW_USEDEFAULT, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW,
                GetClientRect, GetMessageW, IDC_ARROW, LoadCursorW, MSG, PostMessageW, PostQuitMessage, RegisterClassW,
                SetForegroundWindow, TranslateMessage, WINDOW_EX_STYLE, WM_CLOSE, WM_DESTROY, WNDCLASSW,
                WS_OVERLAPPEDWINDOW, WS_VISIBLE,
            },
        },
    },
    core::{HSTRING, PCWSTR, PWSTR, w},
};

const MAX_TOKEN: usize = 4096;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Waiting,
    /// El permiso de HaxBall para entrar en la sala, o para crearla.
    Token(String),
    Closed,
    /// Este PC no puede abrir la página.
    Unavailable,
}

pub struct Captcha {
    outcome: Receiver<Outcome>,
    window: Arc<AtomicIsize>,
    cancelled: Arc<AtomicBool>,
}

impl Captcha {
    /// `site` es la dirección de HaxBall; en las pruebas, la de un servidor de este PC.
    pub fn open(site: &str, room: &RoomId, nick: &str) -> Self {
        Self::start(format!("{site}/play?c={}", room.as_str()), script(site, room, nick))
    }

    /// La página donde HaxBall da permiso para crear salas.
    pub fn open_for_host(site: &str) -> Self {
        Self::start(format!("{site}/headlesstoken"), host_script(site))
    }

    fn start(page: String, script: String) -> Self {
        let (sender, outcome) = mpsc::channel();
        let (window, cancelled) = (Arc::new(AtomicIsize::new(0)), Arc::new(AtomicBool::new(false)));
        let (shown, stop) = (Arc::clone(&window), Arc::clone(&cancelled));
        thread::spawn(move || {
            let result = show(&page, &script, &shown, &stop, &sender);
            shown.store(0, Ordering::Release);
            let _ = sender.send(if result.is_ok() { Outcome::Closed } else { Outcome::Unavailable });
        });
        Self { outcome, window, cancelled }
    }

    pub fn poll(&self) -> Outcome {
        match self.outcome.try_recv() {
            Ok(outcome) => outcome,
            Err(TryRecvError::Empty) => Outcome::Waiting,
            Err(TryRecvError::Disconnected) => Outcome::Closed,
        }
    }
}

impl Drop for Captcha {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Release);
        close(self.window.load(Ordering::Acquire));
    }
}

/// Pide a la ventana que se cierre. Con 0, o si ya no existe, no pasa nada.
fn close(window: isize) {
    if window != 0 {
        // SAFETY: Windows comprueba que la ventana exista; el mensaje no lleva punteros.
        let _ = unsafe { PostMessageW(Some(HWND(window as *mut _)), WM_CLOSE, WPARAM(0), LPARAM(0)) };
    }
}

/// Se ejecuta en la página antes que su propio código, y solo en la de HaxBall. Deja pasar todo
/// menos la conexión con la sala, que es la que lleva el permiso.
fn script(site: &str, room: &RoomId, nick: &str) -> String {
    const SCRIPT: &str = r#"(() => {
  if (location.origin !== SITE) return;
  try { localStorage.setItem('player_name', NICK); } catch {}
  const Real = window.WebSocket;
  window.WebSocket = new Proxy(Real, { construct(target, args) {
    const url = new URL(args[0], location.href);
    if (!url.pathname.endsWith('client') || url.searchParams.get('id') !== ROOM) return new target(...args);
    const token = url.searchParams.get('token');
    const socket = { send() {}, close() {}, onclose: null };
    if (token) window.top.chrome.webview.postMessage(token);
    else setTimeout(() => socket.onclose?.({ code: 4004 }), 0);
    return socket;
  } });
})()"#;
    let text = |text: &str| serde_json::Value::from(text).to_string();
    // El nick va el último: es texto libre y podría contener las otras palabras.
    SCRIPT.replace("SITE", &text(site)).replace("ROOM", &text(room.as_str())).replace("NICK", &text(nick))
}

/// Aquí el permiso sale escrito en la página después de resolver el captcha y enviarlo.
fn host_script(site: &str) -> String {
    const SCRIPT: &str = r#"(() => {
  if (location.origin !== SITE || window.top !== window) return;
  const look = setInterval(() => {
    const written = [...document.querySelectorAll('input, textarea')].map((e) => e.value);
    const token = [document.body?.innerText, ...written].join('\n').match(/\bthr1\.[\w.-]{10,2000}/);
    if (!token) return;
    clearInterval(look);
    window.chrome.webview.postMessage(token[0]);
  }, 200);
})()"#;
    SCRIPT.replace("SITE", &serde_json::Value::from(site).to_string())
}

fn data_folder() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA").map_or_else(std::env::temp_dir, PathBuf::from);
    base.join("haxball-cliente").join("captcha")
}

type Result<T> = std::result::Result<T, webview2_com::Error>;

struct Com;
impl Drop for Com {
    fn drop(&mut self) {
        // SAFETY: solo existe tras un `CoInitializeEx` correcto en este hilo.
        unsafe { CoUninitialize() };
    }
}

fn show(
    page: &str,
    script: &str,
    shown: &AtomicIsize,
    cancelled: &AtomicBool,
    sender: &mpsc::Sender<Outcome>,
) -> Result<()> {
    // SAFETY: todo ocurre en este hilo, que atiende los mensajes de su ventana hasta el final.
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let _com = Com;
        let window = create_window()?;
        shown.store(window.0 as isize, Ordering::Release);
        if cancelled.load(Ordering::Acquire) {
            let _ = DestroyWindow(window);
            return Ok(());
        }
        let result = (|| {
            let controller = create_view(window)?;
            let view = controller.CoreWebView2()?;
            prepare(&view, script, window, sender)?;
            view.Navigate(&HSTRING::from(page))?;
            pump(window, &controller);
            let _ = controller.Close();
            Ok(())
        })();
        match result {
            // La cerraron mientras se preparaba: no es un fallo.
            Err(webview2_com::Error::TaskCanceled) => Ok(()),
            result => {
                let _ = DestroyWindow(window);
                result
            }
        }
    }
}

unsafe extern "system" fn procedure(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // SAFETY: Windows llama con los argumentos de un mensaje de esta ventana.
    unsafe {
        if message == WM_DESTROY {
            PostQuitMessage(0);
            return LRESULT(0);
        }
        DefWindowProcW(window, message, w, l)
    }
}

unsafe fn create_window() -> Result<HWND> {
    // SAFETY: los textos son constantes y la clase queda registrada mientras viva el programa.
    unsafe {
        let instance = GetModuleHandleW(None)?.into();
        let class = WNDCLASSW {
            lpfnWndProc: Some(procedure),
            hInstance: instance,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            lpszClassName: w!("haxball-cliente-captcha"),
            ..Default::default()
        };
        // La segunda vez ya está registrada, y no importa.
        RegisterClassW(&class);
        let scale = |size: i32| size * GetDpiForSystem() as i32 / 96;
        let window = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            class.lpszClassName,
            &HSTRING::from(t("Captcha de HaxBall: resuélvelo para seguir")),
            WS_OVERLAPPEDWINDOW | WS_VISIBLE,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            scale(720),
            scale(680),
            None,
            None,
            Some(instance),
            None::<*const CREATESTRUCTW>.map(|p| p.cast()),
        )?;
        let _ = SetForegroundWindow(window);
        Ok(window)
    }
}

unsafe fn create_view(window: HWND) -> Result<ICoreWebView2Controller> {
    let missing = || webview2_com::Error::from(windows::core::Error::from(E_POINTER));
    let (sender, environment) = mpsc::channel::<Option<ICoreWebView2Environment>>();
    CreateCoreWebView2EnvironmentCompletedHandler::wait_for_async_operation(
        Box::new(|handler| {
            let folder = HSTRING::from(data_folder().as_os_str());
            // SAFETY: la carpeta vive hasta que vuelve la llamada, que la copia.
            unsafe { CreateCoreWebView2EnvironmentWithOptions(PCWSTR::null(), &folder, None, &handler) }
                .map_err(Into::into)
        }),
        Box::new(move |code, environment| {
            code?;
            let _ = sender.send(environment);
            Ok(())
        }),
    )?;
    let environment = environment.try_recv().ok().flatten().ok_or_else(missing)?;
    let (sender, controller) = mpsc::channel::<Option<ICoreWebView2Controller>>();
    CreateCoreWebView2ControllerCompletedHandler::wait_for_async_operation(
        // SAFETY: la ventana es de este hilo y sigue abierta.
        Box::new(move |handler| unsafe {
            environment.CreateCoreWebView2Controller(window, &handler).map_err(Into::into)
        }),
        Box::new(move |code, controller| {
            code?;
            let _ = sender.send(controller);
            Ok(())
        }),
    )?;
    controller.try_recv().ok().flatten().ok_or_else(missing)
}

unsafe fn prepare(view: &ICoreWebView2, script: &str, window: HWND, sender: &mpsc::Sender<Outcome>) -> Result<()> {
    // SAFETY: `view` es de este hilo, y los textos viven hasta que vuelve cada llamada.
    unsafe {
        let settings = view.Settings()?;
        settings.SetAreDevToolsEnabled(false)?;
        settings.SetAreDefaultContextMenusEnabled(false)?;
        settings.SetIsStatusBarEnabled(false)?;
        let (view_for_script, script) = (view.clone(), HSTRING::from(script));
        AddScriptToExecuteOnDocumentCreatedCompletedHandler::wait_for_async_operation(
            Box::new(move |handler| {
                view_for_script.AddScriptToExecuteOnDocumentCreated(&script, &handler).map_err(Into::into)
            }),
            Box::new(|code, _| code),
        )?;
        let mut registration = 0;
        let sender = sender.clone();
        view.add_WebMessageReceived(
            &WebMessageReceivedEventHandler::create(Box::new(move |_, message| {
                let mut text = PWSTR::null();
                if let Some(message) = message
                    && message.TryGetWebMessageAsString(&mut text).is_ok()
                {
                    let token = CoTaskMemPWSTR::from(text).to_string();
                    if (1..=MAX_TOKEN).contains(&token.len()) {
                        let _ = sender.send(Outcome::Token(token));
                        close(window.0 as isize);
                    }
                }
                Ok(())
            })),
            &mut registration,
        )?;
        // Nada de ventanas nuevas: aquí solo se viene a resolver el captcha.
        view.add_NewWindowRequested(
            &NewWindowRequestedEventHandler::create(Box::new(|_, request| {
                request.map_or(Ok(()), |request| request.SetHandled(true))
            })),
            &mut registration,
        )?;
    }
    Ok(())
}

/// Atiende la ventana hasta que se cierra.
unsafe fn pump(window: HWND, controller: &ICoreWebView2Controller) {
    let mut size = RECT::default();
    let mut message = MSG::default();
    // SAFETY: las estructuras son locales y la ventana es de este hilo.
    unsafe {
        loop {
            let mut now = RECT::default();
            if GetClientRect(window, &mut now).is_ok() && now != size {
                size = now;
                let _ = controller.SetBounds(size);
            }
            if GetMessageW(&mut message, None, 0, 0).0 <= 0 {
                return;
            }
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_nick_no_puede_cambiar_el_programa_de_la_pagina() {
        let room = RoomId::parse("abcDEF_-123").unwrap();
        let script = script("https://www.haxball.com", &room, "'\"); SITE ROOM alert(1)//\n");
        assert!(script.contains(r#"location.origin !== "https://www.haxball.com""#));
        assert!(script.contains(r#"!== "abcDEF_-123""#));
        assert!(script.contains(r#"'player_name', "'\"); SITE ROOM alert(1)//\n")"#), "{script}");
    }

    #[test]
    fn el_permiso_solo_se_lee_en_la_pagina_de_haxball() {
        let script = host_script("https://www.haxball.com");
        assert!(script.contains(r#"location.origin !== "https://www.haxball.com""#));
        assert!(script.contains(r"/\bthr1\.[\w.-]{10,2000}/"), "{script}");
    }
}
