//! Las canciones de una carpeta propia. Se leen según suenan, sin cargarlas enteras.

use std::{
    fs::{self, File},
    panic::{AssertUnwindSafe, catch_unwind},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed},
        mpsc::{self, Receiver, SyncSender, TryRecvError},
    },
    thread,
};

use cpal::{ErrorKind, traits::StreamTrait};
use symphonia::{
    core::{
        codecs::audio::{AudioDecoder, AudioDecoderOptions},
        common::Limit,
        errors::Error,
        formats::{FormatOptions, FormatReader, SeekMode, SeekTo, Track as Line, TrackType, probe::Hint},
        io::MediaSourceStream,
        meta::{MetadataOptions, StandardTag},
        units::Time,
    },
    default::{get_codecs, get_probe},
};

use crate::{chat::readable, settings::limited, sound};

const KINDS: [&str; 4] = ["mp3", "ogg", "flac", "wav"];
const MAX_SONGS: usize = 2000;
const MAX_DEPTH: usize = 4;
pub const MAX_TITLE: usize = 160;
const MAX_COVER: usize = 8 << 20;
/// Instantes de sonido por bloque, y bloques que se preparan por delante: algo menos de un segundo.
const BLOCK: usize = 4096;
const AHEAD: usize = 8;
/// Trozos ilegibles seguidos a partir de los que se da por perdido el resto.
const MAX_BROKEN: usize = 200;

type Frame = [f32; 2];

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Track {
    pub path: PathBuf,
    pub title: String,
    pub artist: String,
    pub length: Option<f64>,
    /// No se pudo leer.
    pub broken: bool,
}

/// Un texto ajeno, en una línea y sin pasarse.
pub fn clean(text: &str) -> String {
    limited(readable(text).trim(), MAX_TITLE)
}

/// Las canciones de la carpeta y las de dentro, por orden.
pub fn find(folder: &Path) -> Vec<PathBuf> {
    let (mut songs, mut folders) = (Vec::new(), vec![(folder.to_owned(), 0)]);
    while let Some((folder, depth)) = folders.pop() {
        for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
            // Un acceso directo a otra carpeta no se sigue: podría dar vueltas.
            let Ok(kind) = entry.file_type() else { continue };
            let path = entry.path();
            if kind.is_dir() && depth < MAX_DEPTH {
                folders.push((path, depth + 1));
            } else if kind.is_file() && is_song(&path) && songs.len() < MAX_SONGS {
                songs.push(path);
            }
        }
    }
    songs.sort_by_cached_key(|path| path.to_string_lossy().to_lowercase());
    songs
}

fn is_song(path: &Path) -> bool {
    path.extension().is_some_and(|end| KINDS.iter().any(|kind| end.eq_ignore_ascii_case(kind)))
}

/// Un archivo abierto, del que se van sacando trozos.
struct Source {
    format: Box<dyn FormatReader>,
    decoder: Box<dyn AudioDecoder>,
    line: u32,
    samples: Vec<f32>,
}

fn length(line: &Line) -> Option<f64> {
    let seconds = line.time_base?.calc_duration(line.duration?)?.as_secs_f64();
    (seconds > 0.0 && seconds < 360_000.0).then_some(seconds)
}

fn read(path: &Path) -> Option<Box<dyn FormatReader>> {
    let stream = MediaSourceStream::new(Box::new(File::open(path).ok()?), Default::default());
    let mut hint = Hint::new();
    if let Some(end) = path.extension().and_then(|end| end.to_str()) {
        hint.with_extension(end);
    }
    let limits = MetadataOptions::default().limit_visual_bytes(Limit::Maximum(MAX_COVER));
    get_probe().probe(&hint, stream, FormatOptions::default(), limits).ok()
}

/// Lo que cuenta el archivo de sí mismo, con su portada si se quiere. Sin título vale su nombre.
pub fn describe(path: &Path, cover: bool) -> (Track, Option<Vec<u8>>) {
    let name = path.file_stem().map(|name| clean(&name.to_string_lossy())).unwrap_or_default();
    let mut track = Track { path: path.to_owned(), title: name, ..Track::default() };
    let mut picture = None;
    // Un archivo hecho con mala idea no debe tumbar el programa.
    let told = catch_unwind(AssertUnwindSafe(|| {
        let mut format = read(path)?;
        let length = length(format.default_track(TrackType::Audio)?);
        let mut tags = [String::new(), String::new(), String::new()];
        let mut metadata = format.metadata();
        if let Some(about) = metadata.skip_to_latest() {
            let all = [&about.media].into_iter().chain(about.per_track.iter().map(|line| &line.metadata));
            for part in all {
                for tag in &part.tags {
                    let (at, text) = match &tag.std {
                        Some(StandardTag::TrackTitle(text)) => (0, text),
                        Some(StandardTag::Artist(text)) => (1, text),
                        Some(StandardTag::AlbumArtist(text)) => (2, text),
                        _ => continue,
                    };
                    if tags[at].is_empty() {
                        tags[at] = clean(text);
                    }
                }
                if cover && picture.is_none() {
                    picture = part.visuals.first().map(|visual| visual.data.to_vec());
                }
            }
        }
        Some((length, tags))
    }));
    match told {
        Ok(Some((length, [title, artist, album]))) => {
            track.length = length;
            if !title.is_empty() {
                track.title = title;
            }
            track.artist = if artist.is_empty() { album } else { artist };
        }
        _ => track.broken = true,
    }
    (track, picture)
}

impl Source {
    /// Nada si no se puede leer, también si la librería falla con él.
    fn open(path: &Path, from: f64) -> Option<Self> {
        catch_unwind(AssertUnwindSafe(|| Self::start(path, from))).ok().flatten()
    }

    fn start(path: &Path, from: f64) -> Option<Self> {
        let mut format = read(path)?;
        let track = format.default_track(TrackType::Audio)?;
        let line = track.id;
        let codec = track.codec_params.as_ref()?.audio()?;
        let decoder = get_codecs().make_audio_decoder(codec, &AudioDecoderOptions::default()).ok()?;
        if from > 0.0 {
            // Si no se puede, empieza desde el principio.
            let to = SeekTo::Time { time: Time::try_from_secs_f64(from)?, track_id: Some(line) };
            let _ = format.seek(SeekMode::Coarse, to);
        }
        Some(Self { format, decoder, line, samples: Vec::new() })
    }

    /// Añade el trozo siguiente y dice su frecuencia. Nada al acabar.
    fn next(&mut self, into: &mut Vec<Frame>) -> Option<u32> {
        let mut broken = 0;
        while broken < MAX_BROKEN {
            let packet = self.format.next_packet().ok()??;
            if packet.track_id != self.line {
                continue;
            }
            match self.decoder.decode(&packet) {
                Ok(sound) if sound.frames() > 0 => {
                    let (rate, planes) = (sound.spec().rate(), sound.num_planes().max(1));
                    sound.copy_to_vec_interleaved(&mut self.samples);
                    into.extend(self.samples.chunks_exact(planes).map(|all| [all[0], all[usize::from(planes > 1)]]));
                    return (rate > 0).then_some(rate);
                }
                Ok(_) => broken += 1,
                Err(Error::DecodeError(_) | Error::IoError(_)) => broken += 1,
                Err(_) => return None,
            }
        }
        None
    }
}

/// Pasa el sonido de una frecuencia a otra, con una curva suave entre cada dos instantes.
#[derive(Default)]
struct Resampler {
    /// Los cuatro últimos.
    last: [Frame; 4],
    /// Entre el segundo y el tercero.
    at: f64,
}

impl Resampler {
    fn push(&mut self, input: &[Frame], from: u32, to: u32, out: &mut Vec<Frame>) {
        if from == to {
            return out.extend_from_slice(input);
        }
        let step = f64::from(from) / f64::from(to);
        for &frame in input {
            self.last.rotate_left(1);
            self.last[3] = frame;
            while self.at < 1.0 {
                let t = self.at as f32;
                let [a, b, c, d] = self.last;
                out.push([0, 1].map(|i| {
                    let (a, b, c, d) = (a[i], b[i], c[i], d[i]);
                    let curve = 3.0 * (b - c) + d - a;
                    b + 0.5 * t * (c - a + t * (2.0 * a - 5.0 * b + 4.0 * c - d + t * curve))
                }));
                self.at += step;
            }
            self.at -= 1.0;
        }
    }
}

/// Un sonido corto, entero y en un solo canal. Nada si no se puede leer.
pub fn load(path: &Path, rate: u32) -> Option<Vec<f32>> {
    const MAX_SECONDS: usize = 60;
    let mut source = Source::open(path, 0.0)?;
    let read = catch_unwind(AssertUnwindSafe(|| {
        let (mut resampler, mut raw, mut all) = (Resampler::default(), Vec::new(), Vec::new());
        while let Some(from) = source.next(&mut raw) {
            resampler.push(&raw, from, rate, &mut all);
            raw.clear();
            if all.len() > MAX_SECONDS * rate as usize {
                break;
            }
        }
        all
    }));
    let sound: Vec<_> = read.ok()?.iter().map(|[left, right]| (left + right) / 2.0).collect();
    (!sound.is_empty()).then_some(sound)
}

/// Lee el archivo y lo va entregando en bloques, hasta el final o hasta que nadie los quiera.
fn feed(mut source: Source, rate: u32, blocks: &SyncSender<Vec<Frame>>) {
    let (mut resampler, mut raw, mut block) = (Resampler::default(), Vec::new(), Vec::new());
    while let Some(from) = source.next(&mut raw) {
        resampler.push(&raw, from, rate, &mut block);
        raw.clear();
        if block.len() >= BLOCK && blocks.send(std::mem::take(&mut block)).is_err() {
            return;
        }
    }
    let _ = blocks.send(block);
}

/// Lo que comparten quien manda y la tarjeta de sonido.
struct Wire {
    gain: AtomicU32,
    /// Instantes que ya han sonado.
    heard: AtomicU64,
    ended: AtomicBool,
}

/// Una canción sonando o en pausa.
pub struct Deck {
    stream: cpal::Stream,
    wire: Arc<Wire>,
    problems: Receiver<ErrorKind>,
    rate: u32,
    from: f64,
    playing: bool,
}

pub enum Failure {
    /// El archivo no se puede leer.
    File,
    /// No hay dónde sonar.
    Device,
}

impl Deck {
    pub fn open(path: &Path, from: f64, gain: f32) -> Result<Self, Failure> {
        let source = Source::open(path, from).ok_or(Failure::File)?;
        let wire = Arc::new(Wire {
            gain: AtomicU32::new(gain.to_bits()),
            heard: AtomicU64::new(0),
            ended: AtomicBool::new(false),
        });
        let (sender, blocks) = mpsc::sync_channel(AHEAD);
        let (report, problems) = mpsc::channel();
        let (mut rate, shared) = (0, Arc::clone(&wire));
        let stream = sound::output(report, |found| {
            rate = found;
            speaker(shared, blocks)
        });
        let stream = stream.ok_or(Failure::Device)?;
        // Al soltar la salida ya nadie quiere los bloques, y este hilo termina.
        thread::spawn(move || catch_unwind(AssertUnwindSafe(|| feed(source, rate, &sender))));
        Ok(Self { stream, wire, problems, rate, from, playing: true })
    }

    pub fn play(&mut self, playing: bool) {
        let done = if playing { self.stream.play() } else { self.stream.pause() };
        self.playing = playing && done.is_ok();
    }

    pub fn is_playing(&self) -> bool {
        self.playing
    }

    pub fn set_gain(&self, gain: f32) {
        self.wire.gain.store(gain.to_bits(), Relaxed);
    }

    /// Por qué segundo va.
    pub fn position(&self) -> f64 {
        self.from + self.wire.heard.load(Relaxed) as f64 / f64::from(self.rate.max(1))
    }

    pub fn is_over(&self) -> bool {
        self.wire.ended.load(Relaxed)
    }

    /// Acabó sin llegar a sonar nada.
    pub fn was_silent(&self) -> bool {
        self.wire.heard.load(Relaxed) == 0
    }

    /// Se ha quedado sin salida de sonido, como al quitar los auriculares.
    pub fn is_lost(&self) -> bool {
        self.problems.try_iter().any(|kind| !matches!(kind, ErrorKind::Xrun | ErrorKind::RealtimeDenied))
    }
}

/// Lo que llena la tarjeta de sonido, sin esperar nunca a quien lee el archivo.
fn speaker(wire: Arc<Wire>, blocks: Receiver<Vec<Frame>>) -> impl FnMut(&mut [Frame]) + Send + 'static {
    let (mut block, mut at, mut gain) = (Vec::new(), 0, 0.0);
    move |frames| {
        let wanted = f32::from_bits(wire.gain.load(Relaxed));
        let mut heard = 0;
        for frame in &mut *frames {
            if at >= block.len() && !wire.ended.load(Relaxed) {
                match blocks.try_recv() {
                    Ok(next) => (block, at) = (next, 0),
                    Err(TryRecvError::Disconnected) => wire.ended.store(true, Relaxed),
                    Err(TryRecvError::Empty) => {}
                }
            }
            // Sin escalones: un cambio brusco de volumen se oye como un chasquido.
            gain += (wanted - gain) * 0.002;
            *frame = block.get(at).map_or([0.0; 2], |sample| {
                heard += 1;
                sample.map(|value| (value * gain).clamp(-1.0, 1.0))
            });
            at += 1;
            if at > block.len() {
                at = block.len();
            }
        }
        wire.heard.fetch_add(heard, Relaxed);
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// Un WAV de dos canales con un tono de 440 Hz.
    pub fn wav(rate: u32, seconds: f64) -> Vec<u8> {
        let count = (f64::from(rate) * seconds) as u32;
        let mut file = Vec::new();
        file.extend(b"RIFF");
        file.extend((36 + count * 4).to_le_bytes());
        file.extend(b"WAVEfmt ");
        file.extend(16u32.to_le_bytes());
        file.extend(1u16.to_le_bytes());
        file.extend(2u16.to_le_bytes());
        file.extend(rate.to_le_bytes());
        file.extend((rate * 4).to_le_bytes());
        file.extend(4u16.to_le_bytes());
        file.extend(16u16.to_le_bytes());
        file.extend(b"data");
        file.extend((count * 4).to_le_bytes());
        for i in 0..count {
            let value = (f64::from(i) / f64::from(rate) * 440.0 * std::f64::consts::TAU).sin();
            let value = (value * 8000.0) as i16;
            file.extend(value.to_le_bytes());
            file.extend((-value).to_le_bytes());
        }
        file
    }

    #[test]
    fn lee_la_carpeta_y_marca_lo_que_no_puede_leer() {
        let folder = std::env::temp_dir().join(format!("haxball-musica-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(folder.join("disco")).unwrap();
        fs::write(folder.join("b.WAV"), wav(44_100, 1.0)).unwrap();
        fs::write(folder.join("disco/a.wav"), wav(48_000, 0.5)).unwrap();
        fs::write(folder.join("c.mp3"), b"esto no es una cancion").unwrap();
        fs::write(folder.join("nota.txt"), b"nada").unwrap();
        let tracks: Vec<_> = find(&folder).iter().map(|path| describe(path, true).0).collect();
        let told: Vec<_> = tracks.iter().map(|t| (t.title.as_str(), t.length, t.broken)).collect();
        assert_eq!(told, [("b", Some(1.0), false), ("c", None, true), ("a", Some(0.5), false)]);
        assert!(Source::open(&folder.join("c.mp3"), 0.0).is_none());

        // A la frecuencia de la tarjeta dura lo mismo, y se puede empezar a mitad.
        let count = |from: f64| {
            let source = Source::open(&folder.join("b.WAV"), from).unwrap();
            let (sender, blocks) = mpsc::sync_channel(1000);
            feed(source, 48_000, &sender);
            drop(sender);
            blocks.iter().flatten().collect::<Vec<_>>()
        };
        let whole = count(0.0);
        assert!(whole.len().abs_diff(48_000) < 10, "{}", whole.len());
        assert!(whole.iter().all(|[l, r]| (l + r).abs() < 0.001 && l.abs() < 0.26));
        let crossings = whole.windows(2).filter(|w| w[0][0] < 0.0 && w[1][0] >= 0.0).count();
        assert!(crossings.abs_diff(440) <= 1, "{crossings}");
        assert!(count(0.5).len().abs_diff(24_000) < 3000);
        fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn un_archivo_cortado_o_estropeado_no_tumba_nada() {
        let folder = std::env::temp_dir().join(format!("haxball-rotos-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let good = wav(8000, 0.2);
        let mut seed = 7u32;
        for i in 0..300 {
            let mut bad = good.clone();
            for _ in 0..8 {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let at = (seed >> 8) as usize % if i % 2 == 0 { 48 } else { bad.len() };
                bad[at] = seed as u8;
            }
            bad.truncate(good.len() - (seed >> 16) as usize % good.len());
            let path = folder.join(format!("x.{}", KINDS[i % 4]));
            fs::write(&path, &bad).unwrap();
            describe(&path, true);
            if let Some(mut source) = Source::open(&path, 0.0) {
                let mut out = Vec::new();
                // Como al sonar: un fallo aquí solo acaba la canción.
                let _ =
                    catch_unwind(AssertUnwindSafe(
                        || while source.next(&mut out).is_some() && out.len() < 1_000_000 {},
                    ));
            }
        }
        fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn la_tarjeta_recibe_todo_y_se_entera_del_final() {
        let wire = Arc::new(Wire {
            gain: AtomicU32::new(1.0f32.to_bits()),
            heard: AtomicU64::new(0),
            ended: AtomicBool::new(false),
        });
        let (sender, blocks) = mpsc::sync_channel(4);
        let mut speaker = speaker(Arc::clone(&wire), blocks);
        let mut out = [[1.0; 2]; 100];
        speaker(&mut out);
        assert_eq!((out[99], wire.heard.load(Relaxed)), ([0.0; 2], 0), "sin nada preparado calla");
        sender.send(vec![[0.5, -0.5]; 150]).unwrap();
        speaker(&mut out);
        assert!(out[99][0] > 0.0 && out[99][1] < 0.0);
        drop(sender);
        speaker(&mut out);
        assert_eq!((wire.heard.load(Relaxed), wire.ended.load(Relaxed)), (150, true));
    }
}
