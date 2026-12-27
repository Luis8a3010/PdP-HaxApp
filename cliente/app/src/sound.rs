//! Los sonidos de la partida. Se calculan al abrir, sin archivos: no son los de HaxBall.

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
        Sound::Kick => 0.16,
        Sound::Goal => 1.8,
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
                // Un golpe: el tono cae deprisa, con un chasquido al empezar.
                phase += TAU * (75.0 + 130.0 * (-t / 0.02).exp()) / rate;
                0.75 * phase.sin() * (-t / 0.045).exp() + 0.25 * noise.next() * (-t / 0.004).exp()
            }
            Sound::Goal => {
                smooth += (noise.next() - smooth) * 0.12;
                let cheer = smooth * (t / 0.25).min(1.0) * (-t / 0.7).exp();
                let chord = note(t, 0.0, 523.25, 0.3) + note(t, 0.11, 659.25, 0.3) + note(t, 0.22, 783.99, 0.55);
                0.9 * cheer + 0.2 * chord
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

struct Mixer {
    volume: f32,
    /// Cuánto se oye al público, y cuánto debería oírse.
    crowd: f32,
    crowd_target: f32,
    noise: Noise,
    rumble: [f32; 2],
    bank: Vec<Vec<f32>>,
    /// Sonidos en marcha: cuál y por dónde va.
    voices: Vec<(usize, usize)>,
}

impl Mixer {
    fn new() -> Self {
        Self {
            volume: 0.0,
            crowd: 0.0,
            crowd_target: 0.0,
            noise: Noise(0x1234_5678),
            rumble: [0.0; 2],
            bank: Vec::new(),
            voices: Vec::new(),
        }
    }

    /// Prepara los sonidos para la frecuencia de la tarjeta.
    fn tune(&mut self, rate: f32) {
        self.bank = ALL.iter().map(|&sound| synthesize(sound, rate)).collect();
        self.voices.clear();
    }

    fn play(&mut self, sound: Sound) {
        if self.voices.len() >= MAX_VOICES {
            self.voices.remove(0);
        }
        self.voices.push((sound as usize, 0));
    }

    fn next(&mut self) -> f32 {
        let mut sum = 0.0;
        for (sound, at) in &mut self.voices {
            sum += self.bank[*sound].get(*at).copied().unwrap_or(0.0);
            *at += 1;
        }
        let bank = &self.bank;
        self.voices.retain(|&(sound, at)| at < bank[sound].len());
        self.crowd += (self.crowd_target - self.crowd) * 0.00004;
        if self.crowd > 0.0005 {
            self.rumble[0] += (self.noise.next() - self.rumble[0]) * 0.09;
            self.rumble[1] += (self.rumble[0] - self.rumble[1]) * 0.25;
            sum += self.rumble[1] * self.crowd;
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
        if !mixer.bank.is_empty() && mixer.volume > 0.0 {
            mixer.play(sound);
        }
    }

    pub fn set(&self, volume: f32, crowd: f32) {
        let mut mixer = lock(&self.mixer);
        mixer.volume = volume;
        mixer.crowd_target = crowd;
    }
}

pub type Problems = mpsc::Sender<ErrorKind>;

/// La del juego. Sin ella se juega en silencio.
fn start(mixer: &Arc<Mutex<Mixer>>, problems: Problems) -> Option<cpal::Stream> {
    output(problems, |rate| {
        lock(mixer).tune(rate as f32);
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
        mixer.tune(48_000.0);
        (mixer.volume, mixer.crowd_target) = (1.0, 1.0);
        for _ in 0..200 {
            mixer.play(Sound::Goal);
        }
        assert_eq!(mixer.voices.len(), MAX_VOICES);
        assert!((0..200_000).all(|_| mixer.next().abs() <= 1.0));
        assert!(mixer.voices.is_empty());
    }

    #[test]
    fn en_silencio_no_suena_nada() {
        let mut mixer = Mixer::new();
        mixer.tune(44_100.0);
        mixer.play(Sound::Kick);
        assert!((0..1000).all(|_| mixer.next() == 0.0));
    }
}
