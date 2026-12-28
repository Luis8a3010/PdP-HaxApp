//! El piloto automático: si la partida va a tirones, quita efectos y baja la resolución por pasos, y
//! los devuelve despacio. Actúa por encima de lo elegido en Ajustes, sin cambiarlo.

use crate::look::{Depth, Look};
use idiomas::t;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Step {
    Shadows,
    Lights,
    Resolution(f32),
}

const STEPS: [Step; 5] =
    [Step::Shadows, Step::Lights, Step::Resolution(0.8), Step::Resolution(0.65), Step::Resolution(0.5)];

/// Qué han dado de sí las imágenes de un segundo.
#[derive(Default)]
struct Second {
    time: f32,
    frames: f32,
}

#[derive(Debug, PartialEq)]
pub enum News {
    Down(&'static str),
    Up,
    /// Bajar la resolución no ayudó: se devuelve solo eso.
    Pixels,
    /// Quitarlo todo no ayudó: el problema es otro.
    Useless,
}

#[derive(Default)]
pub struct Pilot {
    /// Cuántos de los pasos están quitados.
    level: usize,
    second: Second,
    /// Segundos malos y buenos seguidos.
    bad: u32,
    good: u32,
    /// Imágenes por segundo de la última medida, y de antes de tocar nada.
    pub fps: f32,
    before: f32,
    /// La suma de los segundos malos en curso, y la media que había al dar el último paso.
    sum: f32,
    last: f32,
    /// Bajar la resolución no sirve en este PC.
    pixels_useless: bool,
    /// Segundos buenos que hacen falta para devolver algo. Crece si al devolverlo vuelve a ir mal.
    patience: u32,
    /// Se acaba de devolver algo.
    trying: bool,
    /// Segundos desde que se entró. Los primeros engañan: se está cargando todo.
    seen: u32,
    /// Segundos que faltan para volver a intentarlo, cuando no sirve de nada.
    rest: u32,
}

impl Pilot {
    /// Por debajo de esta parte de lo que debería, va mal.
    const LOW: f32 = 0.85;
    /// Un tirón suelto no cuenta: tienen que ser segundos seguidos.
    const BAD: u32 = 2;
    const PATIENCE: u32 = 20;
    const MAX_PATIENCE: u32 = 320;
    const REST: u32 = 300;
    const WARM: u32 = 4;
    /// Lo que tiene que ganar al menos una bajada de resolución.
    const GAIN: f32 = 1.04;

    /// Una imagen más, `time` segundos después de la anterior. `target` son las que debería dar.
    pub fn frame(&mut self, time: f32, target: f32, active: bool, look: &Look, resolution: f32) -> Option<News> {
        // La ventana estuvo tapada o parada.
        if time > 1.0 {
            self.second = Second::default();
            return None;
        }
        self.second.time += time;
        self.second.frames += 1.0;
        if self.second.time < 1.0 {
            return None;
        }
        self.fps = self.second.frames / self.second.time;
        self.second = Second::default();
        if !active {
            *self = Self { fps: self.fps, seen: self.seen, ..Self::default() };
            return None;
        }
        if self.seen < Self::WARM {
            self.seen += 1;
            return None;
        }
        if self.rest > 0 {
            self.rest -= 1;
            return None;
        }
        if self.fps < target * Self::LOW { self.worse(look, resolution) } else { self.better(look, resolution) }
    }

    fn worse(&mut self, look: &Look, resolution: f32) -> Option<News> {
        (self.good, self.bad, self.sum) = (0, self.bad + 1, self.sum + self.fps);
        if self.bad < Self::BAD {
            return None;
        }
        self.bad = 0;
        let mean = std::mem::take(&mut self.sum) / Self::BAD as f32;
        if self.level == 0 {
            self.before = mean;
        }
        if std::mem::take(&mut self.trying) {
            self.patience = (self.patience * 2).min(Self::MAX_PATIENCE);
        }
        let pixels = |at: usize| matches!(STEPS[at], Step::Resolution(_));
        // La resolución se ve mucho: si bajarla no ha dado nada, vuelve.
        let undone = self.level > 0 && pixels(self.level - 1) && mean < self.last * Self::GAIN;
        if undone {
            (self.level, self.pixels_useless) = (self.level - 1, true);
        }
        let next = (self.level..STEPS.len())
            .find(|&at| STEPS[at].counts(look, resolution) && !(self.pixels_useless && pixels(at)));
        if let Some(at) = next {
            (self.level, self.last) = (at + 1, mean);
            return Some(News::Down(STEPS[at].name()));
        }
        // Nada más que quitar. Si no ha servido, se devuelve todo: se veía mejor antes.
        if (undone || self.level > 0) && mean < self.before * 1.1 {
            *self = Self { fps: self.fps, rest: Self::REST, seen: self.seen, ..Self::default() };
            return Some(News::Useless);
        }
        undone.then_some(News::Pixels)
    }

    fn better(&mut self, look: &Look, resolution: f32) -> Option<News> {
        (self.bad, self.good, self.sum) = (0, self.good + 1, 0.0);
        if self.level == 0 || self.good < self.patience.max(Self::PATIENCE) {
            return None;
        }
        self.patience = self.patience.max(Self::PATIENCE);
        (self.good, self.trying, self.pixels_useless) = (0, true, false);
        self.level = (0..self.level - 1).rev().find(|&at| STEPS[at].counts(look, resolution)).map_or(0, |at| at + 1);
        Some(News::Up)
    }

    /// El aspecto con el que se dibuja ahora.
    pub fn look(&self, look: &Look) -> Look {
        let mut look = look.clone();
        if let Some(depth) = &mut look.depth {
            for step in &STEPS[..self.level] {
                step.apply(depth);
            }
        }
        look
    }

    pub fn resolution(&self, chosen: f32) -> f32 {
        STEPS[..self.level]
            .iter()
            .fold(chosen, |now, step| if let Step::Resolution(most) = step { now.min(*most) } else { now })
    }

    /// Lo que tiene quitado, para contarlo.
    pub fn removed(&self) -> Option<&'static str> {
        self.level.checked_sub(1).map(|at| STEPS[at].name())
    }
}

impl Step {
    /// Si con lo elegido por el jugador se notaría.
    fn counts(self, look: &Look, resolution: f32) -> bool {
        match self {
            Self::Resolution(most) => most < resolution,
            _ => look.depth.is_some_and(|before| {
                let mut after = before;
                self.apply(&mut after);
                after != before
            }),
        }
    }

    fn apply(self, depth: &mut Depth) {
        match self {
            Self::Shadows => (depth.shadows, depth.trail) = (0.0, 0.0),
            Self::Lights => depth.light = 0.0,
            Self::Resolution(_) => {}
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Shadows => t("sin sombras ni estela"),
            Self::Lights => t("sin luces, sombras ni estela"),
            Self::Resolution(most) if most > 0.7 => t("con menos efectos y resolución al 80 %"),
            Self::Resolution(most) if most > 0.6 => t("con menos efectos y resolución al 65 %"),
            Self::Resolution(_) => t("con menos efectos y resolución al 50 %"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::look::Mode;

    /// Pasa segundos a tantas imágenes por segundo, con una pantalla de 60.
    fn run(pilot: &mut Pilot, seconds: u32, fps: impl Fn(&Pilot) -> f32, look: &Look) -> Vec<News> {
        let mut news = Vec::new();
        for _ in 0..seconds {
            let fps = fps(pilot);
            // Una imagen de más: la suma de tiempos puede quedarse a un pelo del segundo.
            for _ in 0..fps as u32 + 1 {
                news.extend(pilot.frame(1.0 / fps, 60.0, true, look, 1.0));
            }
        }
        news
    }

    #[test]
    fn baja_con_caidas_seguidas_y_no_por_un_tiron() {
        let look = Look::new(Mode::Experimental);
        let mut pilot = Pilot { seen: Pilot::WARM, ..Pilot::default() };
        run(&mut pilot, 5, |_| 60.0, &look);
        assert_eq!(pilot.frame(0.4, 60.0, true, &look, 1.0), None);
        assert_eq!(run(&mut pilot, 5, |_| 60.0, &look), []);
        assert_eq!((pilot.look(&look), pilot.resolution(1.0)), (look.clone(), 1.0));

        // Con sombras no puede; sin ellas, sí.
        let slow = |pilot: &Pilot| if pilot.level == 0 { 35.0 } else { 60.0 };
        assert_eq!(run(&mut pilot, 6, slow, &look), [News::Down("sin sombras ni estela")]);
        let depth = pilot.look(&look).depth.unwrap();
        assert_eq!((depth.shadows, depth.trail, depth.light), (0.0, 0.0, look.depth.unwrap().light));
        // Lo elegido sigue igual, y al apagarlo vuelve en el acto.
        assert_eq!(look, Look::new(Mode::Experimental));
        for _ in 0..62 {
            pilot.frame(1.0 / 60.0, 60.0, false, &look, 1.0);
        }
        assert_eq!(pilot.look(&look), look);
    }

    #[test]
    fn devuelve_despacio_y_cada_vez_con_mas_paciencia() {
        let look = Look::new(Mode::Experimental);
        let mut pilot = Pilot { seen: Pilot::WARM, ..Pilot::default() };
        let slow = |pilot: &Pilot| if pilot.level == 0 { 35.0 } else { 60.0 };
        let first = run(&mut pilot, 60, slow, &look).len();
        let later = run(&mut pilot, 600, slow, &look).len();
        // Sin la paciencia creciente serían unas 60 idas y venidas.
        assert!((3..=6).contains(&first) && later <= 14, "{first} {later}");
        // Cuando la carga se va, vuelve todo.
        run(&mut pilot, 700, |_| 60.0, &look);
        assert_eq!((pilot.level, pilot.removed()), (0, None));
    }

    #[test]
    fn si_no_sirve_lo_deja_como_estaba() {
        let look = Look::new(Mode::Classic);
        let mut pilot = Pilot { seen: Pilot::WARM, ..Pilot::default() };
        // En el clásico no hay efectos: va directo a la resolución.
        assert_eq!(run(&mut pilot, 3, |_| 30.0, &look), [News::Down("con menos efectos y resolución al 80 %")]);
        assert_eq!(pilot.resolution(1.0), 0.8);
        assert_eq!(pilot.resolution(0.5), 0.5);
        assert_eq!(run(&mut pilot, 3, |_| 30.0, &look), [News::Useless]);
        assert_eq!((pilot.level, pilot.resolution(1.0)), (0, 1.0));
        assert_eq!(run(&mut pilot, 100, |_| 30.0, &look), []);
    }

    #[test]
    fn la_resolucion_solo_se_queda_si_ayuda() {
        let look = Look::new(Mode::Experimental);
        let mut pilot = Pilot { seen: Pilot::WARM, ..Pilot::default() };
        // Quitar efectos ayuda, pero la resolución no.
        let effects = |pilot: &Pilot| [30.0, 36.0, 42.0][pilot.level.min(2)];
        assert_eq!(run(&mut pilot, 20, effects, &look).last(), Some(&News::Pixels));
        assert_eq!((pilot.level, pilot.resolution(1.0)), (2, 1.0));
        // Y si ayuda, sigue bajando hasta que va bien.
        let mut pilot = Pilot { seen: Pilot::WARM, ..Pilot::default() };
        let all = |pilot: &Pilot| [30.0, 32.0, 35.0, 42.0, 55.0][pilot.level.min(4)];
        run(&mut pilot, 15, all, &look);
        assert_eq!(pilot.resolution(1.0), 0.65);
    }

    #[test]
    fn no_baja_de_lo_que_ya_eligio_el_jugador() {
        let look = Look::new(Mode::Light);
        let mut pilot = Pilot { seen: Pilot::WARM, ..Pilot::default() };
        for _ in 0..200 {
            assert_eq!(pilot.frame(1.0 / 20.0, 60.0, true, &look, 0.5), None);
        }
    }
}
