//! Lo que suena en otros programas, contado por Windows: título, portada, órdenes y volumen.
#![allow(unsafe_code)]

use windows::{
    Media::Control::{
        GlobalSystemMediaTransportControlsSession as Session,
        GlobalSystemMediaTransportControlsSessionManager as Manager,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
    },
    Storage::Streams::DataReader,
    Win32::{
        Foundation::{CloseHandle, ERROR_SUCCESS},
        Media::Audio::{
            AudioSessionStateExpired, DEVICE_STATE_ACTIVE, IAudioSessionControl2, IAudioSessionManager2,
            IMMDeviceEnumerator, ISimpleAudioVolume, MMDeviceEnumerator, eRender,
        },
        Storage::Packaging::Appx::GetApplicationUserModelId,
        System::{
            Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree},
            Threading::{
                OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
            },
        },
    },
    core::{Interface, PWSTR},
};

use super::{Press, duck::Volumes};

/// Lo que cuenta el programa que suena. Son textos ajenos: pueden traer cualquier cosa.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Heard {
    /// Cómo llama Windows al programa.
    pub source: String,
    pub title: String,
    pub artist: String,
    pub playing: bool,
    /// En segundos.
    pub position: f64,
    pub length: Option<f64>,
    pub previous: bool,
    pub next: bool,
}

/// El volumen de un programa en una salida de sonido.
struct Voice {
    id: String,
    /// El nombre de su archivo, en minúsculas y sin extensión.
    file: String,
    /// Cómo lo llama Windows, si es de la tienda.
    app: String,
    volume: ISimpleAudioVolume,
}

pub struct Windows {
    manager: Option<Manager>,
    session: Option<Session>,
    devices: Option<IMMDeviceEnumerator>,
    voices: Vec<Voice>,
}

const MAX_COVER: u64 = 8 << 20;
/// Windows cuenta el tiempo en décimas de microsegundo, desde 1601.
const SECOND: f64 = 1e7;
const EPOCH: f64 = 11_644_473_600.0;

/// Programas con otro nombre para Windows: un trozo de él, su archivo y cómo se llama de verdad.
const KNOWN: [(&str, &str, &str); 17] = [
    ("stremio", "stremio-shell-ng", "Stremio"),
    ("spotify", "spotify", "Spotify"),
    ("msedge", "msedge", "Edge"),
    ("chrome", "chrome", "Chrome"),
    ("308046b0af4a39cb", "firefox", "Firefox"),
    ("firefox", "firefox", "Firefox"),
    ("operagx", "opera", "Opera GX"),
    ("opera", "opera", "Opera"),
    ("brave", "brave", "Brave"),
    ("vivaldi", "vivaldi", "Vivaldi"),
    ("zunemusic", "microsoft.media.player", "Reproductor multimedia"),
    ("applemusic", "applemusic", "Apple Music"),
    ("itunes", "itunes", "iTunes"),
    ("amazonmusic", "amazon music", "Amazon Music"),
    ("deezer", "deezer", "Deezer"),
    ("tidal", "tidal", "TIDAL"),
    ("vlc", "vlc", "VLC"),
];

fn known(source: &str) -> Option<&'static (&'static str, &'static str, &'static str)> {
    let source = source.to_lowercase();
    KNOWN.iter().find(|(part, ..)| source.contains(part))
}

/// El nombre del programa, si se conoce.
pub fn name(source: &str) -> Option<&'static str> {
    known(source).map(|(.., name)| idiomas::t(name))
}

/// Si el sonido de ese archivo es el del programa que Windows llama `source`.
fn belongs(source: &str, file: &str, app: &str) -> bool {
    if !app.is_empty() && app.eq_ignore_ascii_case(source) {
        return true;
    }
    let source = source.to_lowercase();
    let plain = source.rsplit('\\').next().unwrap_or_default();
    let plain = plain.strip_suffix(".exe").unwrap_or(plain);
    !file.is_empty() && (plain == file || known(&source).is_some_and(|(_, known, _)| *known == file))
}

/// El archivo de un proceso y cómo lo llama Windows si es de la tienda.
fn process(id: u32) -> Option<(String, String)> {
    // SAFETY: el proceso se cierra al acabar, y cada función recibe el tamaño de lo que puede escribir.
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, id).ok()?;
        let mut path = [0u16; 1024];
        let mut length = path.len() as u32;
        let named = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(path.as_mut_ptr()), &mut length);
        let mut app = [0u16; 256];
        let mut size = app.len() as u32;
        let packaged = GetApplicationUserModelId(process, &mut size, Some(PWSTR(app.as_mut_ptr())));
        let _ = CloseHandle(process);
        named.ok()?;
        let path = String::from_utf16_lossy(&path[..(length as usize).min(path.len())]);
        let file = path.rsplit('\\').next().unwrap_or_default().to_lowercase();
        let file = file.strip_suffix(".exe").unwrap_or(&file).to_owned();
        let end = app.iter().position(|c| *c == 0).unwrap_or(app.len());
        let app = if packaged == ERROR_SUCCESS { String::from_utf16_lossy(&app[..end]) } else { String::new() };
        Some((file, app))
    }
}

/// Segundos desde 1601.
fn now() -> f64 {
    let unix = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    unix.map_or(0.0, |unix| unix.as_secs_f64()) + EPOCH
}

fn is_playing(session: &Session) -> bool {
    session.GetPlaybackInfo().and_then(|info| info.PlaybackStatus()).is_ok_and(|status| status == Status::Playing)
}

fn source(session: &Session) -> String {
    session.SourceAppUserModelId().map(|id| id.to_string()).unwrap_or_default()
}

fn describe(session: &Session) -> windows::core::Result<Heard> {
    let about = session.TryGetMediaPropertiesAsync()?.join()?;
    let info = session.GetPlaybackInfo()?;
    let controls = info.Controls()?;
    let playing = info.PlaybackStatus()? == Status::Playing;
    let (mut position, mut length) = (0.0, None);
    if let Ok(line) = session.GetTimelineProperties() {
        let seconds = |time: windows::Foundation::TimeSpan| time.Duration as f64 / SECOND;
        let start = seconds(line.StartTime()?);
        let whole = seconds(line.EndTime()?) - start;
        length = (whole > 0.0 && whole < 86_400.0).then_some(whole);
        position = seconds(line.Position()?) - start;
        // Solo dice dónde iba la última vez que avisó.
        let told = line.LastUpdatedTime()?.UniversalTime as f64 / SECOND;
        let since = now() - told;
        if playing && told > 0.0 && (0.0..86_400.0).contains(&since) {
            position += since;
        }
        position = position.clamp(0.0, length.unwrap_or(f64::MAX));
    }
    Ok(Heard {
        source: source(session),
        title: about.Title()?.to_string(),
        artist: about.Artist()?.to_string(),
        playing,
        position,
        length,
        previous: controls.IsPreviousEnabled()?,
        next: controls.IsNextEnabled()?,
    })
}

impl Windows {
    /// Se usa siempre desde el hilo que lo crea.
    pub fn new() -> Self {
        // SAFETY: prepara este hilo. Si ya lo estaba, no cambia nada.
        let devices = unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()
        };
        let manager = Manager::RequestAsync().and_then(|wait| wait.join()).ok();
        Self { manager, session: None, devices, voices: Vec::new() }
    }

    /// Lo que suena. Si suenan varios, se queda con el de antes; si no suena ninguno, con el último.
    pub fn heard(&mut self) -> Option<Heard> {
        let manager = self.manager.as_ref()?;
        let all: Vec<Session> = manager.GetSessions().ok()?.into_iter().take(20).collect();
        let before = self.session.as_ref().map(source);
        let same = all.iter().find(|session| Some(source(session)) == before);
        let current = manager.GetCurrentSession().ok();
        let first = [same, current.as_ref()].into_iter().flatten().chain(&all);
        let chosen =
            first.clone().find(|session| is_playing(session)).or(same).or(current.as_ref()).or(all.first()).cloned();
        self.session = chosen;
        let heard = describe(self.session.as_ref()?).ok()?;
        (!heard.title.trim().is_empty()).then_some(heard)
    }

    /// La portada, tal como la da el programa.
    pub fn cover(&self) -> Option<Vec<u8>> {
        let about = self.session.as_ref()?.TryGetMediaPropertiesAsync().ok()?.join().ok()?;
        let stream = about.Thumbnail().ok()?.OpenReadAsync().ok()?.join().ok()?;
        let length = stream.Size().ok().filter(|length| (1..=MAX_COVER).contains(length))?;
        let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0).ok()?).ok()?;
        let loaded = reader.LoadAsync(length as u32).ok()?.join().ok()?;
        let mut bytes = vec![0; loaded as usize];
        reader.ReadBytes(&mut bytes).ok()?;
        Some(bytes)
    }

    /// Si el programa no hace caso, no hay nada más que hacer.
    pub fn press(&self, press: Press) {
        let Some(session) = &self.session else { return };
        let _ = match press {
            Press::Pause => session.TryTogglePlayPauseAsync(),
            Press::Next => session.TrySkipNextAsync(),
            Press::Previous => session.TrySkipPreviousAsync(),
        }
        .and_then(|wait| wait.join());
    }

    pub fn pause(&self) {
        if let Some(session) = &self.session {
            let _ = session.TryPauseAsync().and_then(|wait| wait.join());
        }
    }

    /// Vuelve a mirar qué programas tienen sonido, en todas las salidas.
    pub fn refresh(&mut self) {
        self.voices = self.list().unwrap_or_default();
    }

    fn list(&self) -> windows::core::Result<Vec<Voice>> {
        let mut voices = Vec::new();
        let Some(devices) = &self.devices else { return Ok(voices) };
        // SAFETY: son llamadas a objetos de Windows con los índices que él mismo da. Los textos que
        // entrega se copian y se sueltan.
        unsafe {
            let devices = devices.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
            for i in 0..devices.GetCount()? {
                let Ok(sessions) = devices.Item(i).and_then(|device| {
                    device.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None)?.GetSessionEnumerator()
                }) else {
                    continue;
                };
                for i in 0..sessions.GetCount()? {
                    let Ok(control) = sessions.GetSession(i) else { continue };
                    if control.GetState().is_ok_and(|state| state == AudioSessionStateExpired) {
                        continue;
                    }
                    let Ok(more) = control.cast::<IAudioSessionControl2>() else { continue };
                    let Ok(volume) = control.cast::<ISimpleAudioVolume>() else { continue };
                    let owner = more.GetProcessId().ok().filter(|id| *id != 0 && *id != std::process::id());
                    let Some((file, app)) = owner.and_then(process) else { continue };
                    let Ok(text) = more.GetSessionIdentifier() else { continue };
                    let id = text.to_string().unwrap_or_default();
                    CoTaskMemFree(Some(text.0.cast()));
                    voices.push(Voice { id, file, app, volume });
                }
            }
        }
        Ok(voices)
    }

    /// Los volúmenes del programa que suena.
    pub fn voices(&self, source: &str) -> Vec<String> {
        let ours = self.voices.iter().filter(|voice| belongs(source, &voice.file, &voice.app));
        let mut ids: Vec<_> = ours.map(|voice| voice.id.clone()).collect();
        ids.sort();
        ids.dedup();
        ids
    }
}

impl Volumes for Windows {
    fn get(&mut self, id: &str) -> Option<f32> {
        let voice = self.voices.iter().find(|voice| voice.id == id)?;
        // SAFETY: el objeto sigue vivo; si su programa se cerró, da un error.
        unsafe { voice.volume.GetMasterVolume().ok() }
    }

    fn set(&mut self, id: &str, volume: f32) -> bool {
        let mut done = false;
        for voice in self.voices.iter().filter(|voice| voice.id == id) {
            // SAFETY: como arriba. Sin contexto, Windows avisa a todos del cambio.
            done |= unsafe { voice.volume.SetMasterVolume(volume.clamp(0.0, 1.0), std::ptr::null()).is_ok() };
        }
        done
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn solo_es_suyo_el_sonido_del_programa_que_suena() {
        assert!(belongs("Spotify.exe", "spotify", ""));
        let store = "SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify";
        assert!(belongs(store, "spotify", store) && belongs(store, "spotify", ""));
        assert!(belongs("308046B0AF4A39CB", "firefox", "") && belongs("Chrome", "chrome", ""));
        assert!(belongs(r"C:\Musica\raro.exe", "raro", ""));
        for other in ["discord", "chrome", "haxball-cliente", ""] {
            assert!(!belongs("Spotify.exe", other, ""), "{other}");
        }
        assert_eq!((name(store), name("MSEdge"), name("otra.exe")), (Some("Spotify"), Some("Edge"), None));
    }
}
