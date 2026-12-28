//! Los sonidos de la partida. Los propios se calculan al abrir, sin archivos. Los de HaxBall los trae `originals`.

use std::{
    f32::consts::TAU,
    sync::{Arc, Mutex, MutexGuard, PoisonError, mpsc},
    thread,
    time::Duration,
};

use cpal::{
    ErrorKind, FromSample, SampleFormat, SizedSample, StreamConfig,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};

use red::originals::NAMES;

use crate::{music::deck, originals};

/// Qué sonidos se oyen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kit {
    Modern,
    /// Los de HaxBall.
    Original,
}

pub const KITS: [(Kit, &str, &str); 2] =
    [(Kit::Modern, "modernos", "Modernos"), (Kit::Original, "originales", "Originales")];

/// En el orden de `red::originals::NAMES`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sound {
    Kick,
    Goal,
    Chat,
    Mention,
    Join,
    Leave,
}

const ALL: [Sound; 6] = [Sound::Kick, Sound::Goal, Sound::Chat, Sound::Mention, Sound::Join, Sound::Leave];
/// Muchos toques seguidos no deben convertirse en ruido.
const MAX_VOICES: usize = 12;

/// Ruido repetible, sin depender de nada.
struct Noise(u32);

impl Noise {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 as f32 / u32::MAX as f32 * 2.0 - 1.0
    }
}

/// Una nota que nace deprisa y se apaga sola.
fn note(t: f32, start: f32, frequency: f32, decay: f32) -> f32 {
    let t = t - start;
    if t < 0.0 {
        return 0.0;
    }
    let tone = (TAU * frequency * t).sin() + 0.25 * (TAU * 2.0 * frequency * t).sin();
    tone * (t / 0.004).min(1.0) * (-t / decay).exp()
}

fn synthesize(sound: Sound, rate: f32) -> Vec<f32> {
    let seconds = match sound {
        Sound::Kick => 0.22,
        Sound::Goal => 2.6,
        Sound::Chat => 0.12,
        Sound::Mention => 0.45,
        Sound::Join | Sound::Leave => 0.3,
    };
    let mut noise = Noise(0x9e37_79b9);
    let mut smooth = 0.0;
    let mut phase = 0.0;
    let count = (seconds * rate) as usize;
    let sample = |i: usize| {
        let t = i as f32 / rate;
        let value = match sound {
            Sound::Kick => {
                // Un golpe seco y con cuerpo: el tono cae deprisa, con un chasquido al empezar.
                phase += TAU * (68.0 + 210.0 * (-t / 0.016).exp()) / rate;
                smooth += (noise.next() - smooth) * 0.45;
                let body = (2.2 * phase.sin() * (-t / 0.055).exp()).tanh();
                0.68 * body + 0.32 * smooth * (-t / 0.007).exp()
            }
            Sound::Goal => {
                // Un golpe grave, el clamor que sube y tres notas que rematan.
                phase += TAU * (48.0 + 90.0 * (-t / 0.05).exp()) / rate;
                let boom = 0.6 * phase.sin() * (-t / 0.22).exp();
                smooth += (noise.next() - smooth) * 0.14;
                let cheer = smooth * (t / 0.18).min(1.0) * (-t / 0.95).exp();
                let chord = note(t, 0.0, 523.25, 0.3) + note(t, 0.1, 659.25, 0.35) + note(t, 0.2, 1046.5, 0.7);
                boom + 1.2 * cheer + 0.2 * chord
            }
            Sound::Chat => 0.16 * note(t, 0.0, 740.0, 0.03),
            Sound::Mention => 0.3 * (note(t, 0.0, 988.0, 0.09) + note(t, 0.09, 1318.5, 0.12)),
            Sound::Join => 0.16 * (note(t, 0.0, 440.0, 0.05) + note(t, 0.07, 587.3, 0.07)),
            Sound::Leave => 0.16 * (note(t, 0.0, 587.3, 0.05) + note(t, 0.07, 440.0, 0.07)),
        };
        // El final baja a cero, para que no se oiga un corte.
        value * ((seconds - t) / 0.02).clamp(0.0, 1.0)
    };
    (0..count).map(sample).collect()
}

/// Los sonidos preparados para la frecuencia de la tarjeta.
#[derive(Default)]
struct Bank {
    sounds: Vec<Vec<f32>>,
    /// El público, para repetirlo sin fin. Sin él se calcula.
    crowd: Vec<f32>,
}

impl Bank {
    fn new(kit: Kit, rate: u32) -> Self {
        let folder = if kit == Kit::Original { originals::folder() } else { None };
        // Están grabados bajitos: así no hay que tocar el volumen al cambiar de unos a otros.
        let read = |name: &str| {
            let sound = deck::load(&folder.as_ref()?.join(name), rate)?;
            Some(sound.into_iter().map(|sample| 2.0 * sample).collect::<Vec<_>>())
        };
        // Si falta alguno, suena el propio.
        let sounds =
            ALL.iter().zip(NAMES).map(|(sound, name)| read(name).unwrap_or_else(|| synthesize(*sound, rate as f32)));
        Self { sounds: sounds.collect(), crowd: read(NAMES[ALL.len()]).unwrap_or_default() }
    }
}

/// Deja pasar solo lo que hay alrededor de un tono.
#[derive(Default, Clone, Copy)]
struct Band {
    low: f32,
    band: f32,
}

impl Band {
    fn pass(&mut self, input: f32, tune: f32) -> f32 {
        self.low += tune * self.band;
        self.band += tune * (input - self.low - 0.9 * self.band);
        self.band
    }
}

/// Un estadio entero, sin grabar a nadie: ruido con el tono de muchas voces, que va y viene.
struct Stands {
    noise: Noise,
    bands: [Band; 3],
    sway: f32,
}

impl Stands {
    fn next(&mut self, rate: f32) -> f32 {
        let noise = self.noise.next();
        self.sway += (self.noise.next() - self.sway) * 1.5 / rate;
        let voices = [(280.0, 0.5), (620.0, 1.0), (1250.0, 0.55)];
        let sum: f32 = voices
            .iter()
            .zip(&mut self.bands)
            .map(|((tone, share), band)| share * band.pass(noise, TAU * tone / rate))
            .sum();
        sum * (1.0 + 60.0 * self.sway).clamp(0.6, 1.4)
    }
}

struct Mixer {
    volume: f32,
    /// Cuánto se oye al público, y cuánto debería oírse.
    crowd: f32,
    crowd_target: f32,
    /// Por dónde va el que se repite.
    crowd_at: usize,
    stands: Stands,
    kit: Kit,
    /// La frecuencia de la tarjeta. 0 mientras no hay ninguna.
    rate: u32,
    bank: Bank,
    /// Sonidos en marcha: cuál y por dónde va. En negativo, lo que le falta para empezar.
    voices: Vec<(usize, i64)>,
    /// Lo que se quiere escuchar en cuanto se pueda.
    sample: bool,
}

impl Mixer {
    fn new() -> Self {
        Self {
            volume: 0.0,
            crowd: 0.0,
            crowd_target: 0.0,
            crowd_at: 0,
            stands: Stands { noise: Noise(0x1234_5678), bands: [Band::default(); 3], sway: 0.0 },
            kit: Kit::Modern,
            rate: 0,
            bank: Bank::default(),
            voices: Vec::new(),
            sample: false,
        }
    }

    fn tune(&mut self, bank: Bank, rate: u32) {
        (self.bank, self.rate, self.crowd_at) = (bank, rate, 0);
        self.voices.clear();
        if std::mem::take(&mut self.sample) {
            self.play_sample();
        }
    }

    fn play(&mut self, sound: Sound, wait: f32) {
        if self.voices.len() >= MAX_VOICES {
            self.voices.remove(0);
        }
        self.voices.push((sound as usize, -(wait * self.rate as f32) as i64));
    }

    /// Dos toques y un gol.
    fn play_sample(&mut self) {
        self.voices.clear();
        for (sound, wait) in [(Sound::Kick, 0.0), (Sound::Kick, 0.4), (Sound::Goal, 0.8)] {
            self.play(sound, wait);
        }
    }

    fn next(&mut self) -> f32 {
        let mut sum = 0.0;
        let sounds = &self.bank.sounds;
        for (sound, at) in &mut self.voices {
            sum += usize::try_from(*at).ok().and_then(|at| sounds[*sound].get(at)).copied().unwrap_or(0.0);
            *at += 1;
        }
        self.voices.retain(|&(sound, at)| at < sounds[sound].len() as i64);
        // Se enciende enseguida y se apaga más despacio.
        let rate = self.rate.max(1) as f32;
        let time = if self.crowd_target > self.crowd { 0.15 } else { 0.6 };
        self.crowd += (self.crowd_target - self.crowd) / (time * rate);
        if self.crowd > 0.0005 {
            let voice = if self.bank.crowd.is_empty() {
                0.55 * self.stands.next(rate)
            } else {
                self.crowd_at = (self.crowd_at + 1) % self.bank.crowd.len();
                self.bank.crowd[self.crowd_at]
            };
            sum += voice * self.crowd;
        }
        // `tanh` dobla los picos en vez de cortarlos.
        (sum * self.volume).tanh()
    }
}

/// La salida de sonido. Vive en su hilo: abrir la tarjeta puede tardar.
pub struct Audio {
    mixer: Arc<Mutex<Mixer>>,
}

fn lock(mixer: &Mutex<Mixer>) -> MutexGuard<'_, Mixer> {
    mixer.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Audio {
    pub fn open() -> Self {
        let mixer = Arc::new(Mutex::new(Mixer::new()));
        let (sender, problems) = mpsc::channel();
        // El hilo no lo mantiene vivo: cuando nadie más usa el sonido, termina.
        let shared = Arc::downgrade(&mixer);
        thread::spawn(move || {
            while let Some(mixer) = shared.upgrade() {
                let stream = start(&mixer, sender.clone());
                drop(mixer);
                // Al cambiar de auriculares la tarjeta avisa, y se vuelve a abrir con la nueva.
                while shared.strong_count() > 0 {
                    match problems.recv_timeout(Duration::from_millis(500)) {
                        Ok(ErrorKind::Xrun | ErrorKind::RealtimeDenied) => {}
                        Ok(_) => break,
                        Err(_) if stream.is_none() => break,
                        Err(_) => {}
                    }
                }
                drop(stream);
                thread::sleep(Duration::from_millis(500));
            }
        });
        Self { mixer }
    }

    pub fn play(&self, sound: Sound) {
        let mut mixer = lock(&self.mixer);
        // Sin tarjeta nadie los consumiría.
        if mixer.rate > 0 && mixer.volume > 0.0 {
            mixer.play(sound, 0.0);
        }
    }

    /// Hace oír los sonidos elegidos, en cuanto estén preparados.
    pub fn sample(&self) {
        let mut mixer = lock(&self.mixer);
        if mixer.rate > 0 { mixer.play_sample() } else { mixer.sample = true }
    }

    pub fn set(&self, volume: f32, crowd: f32, kit: Kit) {
        let mut mixer = lock(&self.mixer);
        (mixer.volume, mixer.crowd_target) = (volume, crowd);
        if mixer.kit == kit {
            return;
        }
        mixer.kit = kit;
        let rate = mixer.rate;
        // Sin tarjeta todavía, ya los preparará quien la abra.
        if rate > 0 {
            let mixer = Arc::downgrade(&self.mixer);
            thread::spawn(move || {
                let bank = Bank::new(kit, rate);
                if let Some(mixer) = mixer.upgrade() {
                    let mut mixer = lock(&mixer);
                    if (mixer.kit, mixer.rate) == (kit, rate) {
                        mixer.tune(bank, rate);
                    }
                }
            });
        }
    }
}

pub type Problems = mpsc::Sender<ErrorKind>;

/// La del juego. Sin ella se juega en silencio.
fn start(mixer: &Arc<Mutex<Mixer>>, problems: Problems) -> Option<cpal::Stream> {
    output(problems, |rate| {
        loop {
            let kit = lock(mixer).kit;
            let bank = Bank::new(kit, rate);
            let mut mixer = lock(mixer);
            // Pudo cambiarse mientras se preparaban.
            if mixer.kit == kit {
                mixer.tune(bank, rate);
                break;
            }
        }
        // Débil: la tarjeta no debe mantener vivo el sonido cuando ya nadie lo usa.
        let mixer = Arc::downgrade(mixer);
        move |frames: &mut [[f32; 2]]| {
            let Some(mixer) = mixer.upgrade() else { return frames.fill([0.0; 2]) };
            let mut mixer = lock(&mixer);
            frames.fill_with(|| [mixer.next(); 2]);
        }
    })
}

/// Abre la salida que Windows tenga elegida. `make` recibe su frecuencia y da quien la llena, izquierda y derecha.
pub fn output<R: FnMut(&mut [[f32; 2]]) + Send + 'static>(
    problems: Problems,
    make: impl FnOnce(u32) -> R,
) -> Option<cpal::Stream> {
    let device = cpal::default_host().default_output_device()?;
    let config = device.default_output_config().ok()?;
    let format = config.sample_format();
    let config: StreamConfig = config.into();
    let render = make(config.sample_rate);
    let stream = match format {
        SampleFormat::F32 => build::<f32>(&device, config, render, problems),
        SampleFormat::I16 => build::<i16>(&device, config, render, problems),
        SampleFormat::I32 => build::<i32>(&device, config, render, problems),
        SampleFormat::U8 => build::<u8>(&device, config, render, problems),
        _ => None,
    }?;
    stream.play().ok()?;
    Some(stream)
}

fn build<T: SizedSample + FromSample<f32>>(
    device: &cpal::Device,
    config: StreamConfig,
    mut render: impl FnMut(&mut [[f32; 2]]) + Send + 'static,
    problems: Problems,
) -> Option<cpal::Stream> {
    let channels = usize::from(config.channels).max(1);
    let mut frames = Vec::new();
    let fill = move |data: &mut [T], _: &cpal::OutputCallbackInfo| {
        frames.resize(data.len() / channels, [0.0; 2]);
        render(&mut frames);
        for (to, [left, right]) in data.chunks_mut(channels).zip(&frames) {
            if let [only] = to {
                *only = T::from_sample((left + right) / 2.0);
                continue;
            }
            // Con más de dos altavoces se reparten por parejas.
            for pair in to.chunks_mut(2) {
                pair.iter_mut().zip([left, right]).for_each(|(to, from)| *to = T::from_sample(*from));
            }
        }
    };
    let report = move |error: cpal::Error| {
        let _ = problems.send(error.kind());
    };
    device.build_output_stream(config, fill, report, None).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn los_sonidos_se_oyen_y_no_chasquean() {
        for sound in ALL {
            let samples = synthesize(sound, 48_000.0);
            let peak = samples.iter().fold(0.0f32, |peak, s| peak.max(s.abs()));
            assert!((0.05..=1.1).contains(&peak), "{sound:?}: {peak}");
            assert!(samples.iter().all(|s| s.is_finite()));
            assert!(samples[0].abs() < 0.3 && samples.last().unwrap().abs() < 0.01, "{sound:?}");
        }
    }

    #[test]
    fn muchos_sonidos_a_la_vez_no_saturan() {
        let mut mixer = Mixer::new();
        mixer.tune(Bank::new(Kit::Modern, 48_000), 48_000);
        (mixer.volume, mixer.crowd_target) = (1.0, 1.0);
        for _ in 0..200 {
            mixer.play(Sound::Goal, 0.0);
        }
        assert_eq!(mixer.voices.len(), MAX_VOICES);
        assert!((0..200_000).all(|_| mixer.next().abs() <= 1.0));
        assert!(mixer.voices.is_empty());
    }

    #[test]
    fn la_muestra_espera_a_que_haya_sonidos() {
        let mut mixer = Mixer::new();
        (mixer.volume, mixer.sample) = (1.0, true);
        mixer.tune(Bank::new(Kit::Modern, 8000), 8000);
        let heard: Vec<_> = (0..8000).map(|_| mixer.next().abs()).collect();
        let loud = |from: usize| heard[from..from + 200].iter().any(|s| *s > 0.1);
        // El primer toque, el silencio, el segundo y el gol.
        assert_eq!([0, 2600, 3200, 6400].map(loud), [true, false, true, true]);
        assert!(!mixer.sample);
    }

    #[test]
    fn el_publico_sube_y_baja() {
        let mut mixer = Mixer::new();
        mixer.tune(Bank::new(Kit::Modern, 48_000), 48_000);
        mixer.volume = 1.0;
        let mut power = |level| {
            mixer.crowd_target = level;
            (0..48_000).for_each(|_| _ = mixer.next());
            ((0..48_000).map(|_| mixer.next().powi(2)).sum::<f32>() / 48_000.0).sqrt()
        };
        let (murmur, goal) = (power(0.06), power(1.0));
        assert!(murmur < 0.03 && (0.08..0.5).contains(&goal), "{murmur} {goal}");
        assert!((0..4).map(|_| power(0.0)).last().unwrap() < 0.001);
    }

    #[test]
    #[ignore = "descarga los sonidos de HaxBall en la carpeta de datos"]
    fn los_de_haxball_se_leen() {
        let originals = originals::Originals::default();
        for _ in 0..200 {
            if originals.kit(Kit::Original) == Kit::Original {
                break;
            }
            thread::sleep(Duration::from_millis(100));
        }
        assert_eq!(originals.state(), originals::State::Ready);
        let (own, theirs) = (Bank::new(Kit::Modern, 48_000), Bank::new(Kit::Original, 48_000));
        assert!(!theirs.crowd.is_empty());
        let about = |sound: &[f32]| {
            let peak = sound.iter().fold(0.0f32, |peak, s| peak.max(s.abs()));
            let power = (sound.iter().map(|s| s * s).sum::<f32>() / sound.len() as f32).sqrt();
            format!("{:.2} s, pico {peak:.2}, media {power:.3}", sound.len() as f32 / 48_000.0)
        };
        for (i, name) in NAMES.iter().enumerate().take(ALL.len()) {
            println!("{name}: {} / propio: {}", about(&theirs.sounds[i]), about(&own.sounds[i]));
            assert_ne!(theirs.sounds[i], own.sounds[i]);
        }
        println!("público: {}", about(&theirs.crowd));
    }

    #[test]
    fn en_silencio_no_suena_nada() {
        let mut mixer = Mixer::new();
        mixer.tune(Bank::new(Kit::Modern, 44_100), 44_100);
        mixer.play(Sound::Kick, 0.0);
        assert!((0..1000).all(|_| mixer.next() == 0.0));
    }
}
