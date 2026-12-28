//! Las cámaras del estadio y cómo se pasa de una a otra.

use std::time::Instant;

use super::*;
use crate::motion::{ease, turn};

/// Lo que tarda la cámara en ir de un sitio a otro.
const CHANGE: f32 = 0.6;
const EIGHTH: f32 = TAU / 8.0;

/// Desde dónde se ve la partida.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum View {
    /// La de siempre: arriba, con la inclinación de los ajustes.
    #[default]
    Classic,
    Tv,
    Side,
    Behind,
    First,
}

/// Cada cámara, cómo se guarda y cómo se llama.
pub const VIEWS: [(View, &str, &str); 5] = [
    (View::Classic, "clasica", "Clásica"),
    (View::Tv, "television", "Televisión"),
    (View::Side, "banda", "A pie de campo"),
    (View::Behind, "detras", "Detrás de tu jugador"),
    (View::First, "primera", "Primera persona"),
];

impl View {
    fn row(self) -> &'static (Self, &'static str, &'static str) {
        &VIEWS[self as usize]
    }

    pub fn name(self) -> &'static str {
        t(self.row().2)
    }

    pub fn key(self) -> &'static str {
        self.row().1
    }

    pub fn read(key: &str) -> Self {
        VIEWS.iter().find(|(_, own, _)| *own == key).map_or(Self::Classic, |(view, ..)| *view)
    }

    pub fn next(self) -> Self {
        VIEWS[(self as usize + 1) % VIEWS.len()].0
    }

    /// Va con el jugador y gira con él.
    pub fn follows(self) -> bool {
        matches!(self, Self::Behind | Self::First)
    }
}

/// Una cámara suelta: dónde está, hacia dónde mira y lo que acerca. Con `yaw` a cero mira hacia el fondo.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Cam {
    at: P3,
    yaw: f32,
    pitch: f32,
    focal: f32,
}

fn smooth(share: f32) -> f32 {
    share * share * (3.0 - 2.0 * share)
}

impl Cam {
    fn of(eye: &Eye, clear: Rect) -> Self {
        let pitch = eye.cos.clamp(0.0, 1.0).asin();
        Self { at: eye.place(), yaw: eye.turn, pitch, focal: eye.scale * eye.distance / clear.height().max(1.0) }
    }

    fn eye(&self, clear: Rect) -> Eye {
        let (sin, cos) = self.pitch.sin_cos();
        let distance = self.at[2] / sin.max(0.02);
        let (yaw_sin, yaw_cos) = self.yaw.sin_cos();
        let out = size(-yaw_sin, yaw_cos);
        Eye {
            center: clear.center(),
            camera: size(self.at[0], self.at[1]) - out * distance * cos,
            scale: self.focal * clear.height() / distance,
            distance,
            sin: cos,
            cos: sin,
            turn: self.yaw,
        }
    }

    fn mix(&self, to: &Self, share: f32) -> Self {
        let k = smooth(share.clamp(0.0, 1.0));
        let part = |a: f32, b: f32| a + (b - a) * k;
        Self {
            at: std::array::from_fn(|i| part(self.at[i], to.at[i])),
            yaw: turn(self.yaw, to.yaw, k),
            pitch: part(self.pitch, to.pitch),
            focal: part(self.focal, to.focal),
        }
    }

    /// Detrás de un punto, mirando hacia `ahead`.
    fn behind(from: Size, ahead: Size, [back, high, pitch, focal]: [f32; 4]) -> Self {
        let at = from - ahead * back;
        Self { at: [at.x, at.y, high], yaw: ahead.x.atan2(-ahead.y), pitch, focal }
    }

    /// Mira a un punto del suelo desde la banda de abajo.
    fn aside(target: Size, far: f32, pitch: f32, focal: f32) -> Self {
        let (sin, cos) = pitch.sin_cos();
        Self { at: [target.x, target.y + far * cos, far * sin], yaw: 0.0, pitch, focal }
    }
}

/// Lo que mira la cámara en una imagen.
pub struct Shoot<'a> {
    pub view: View,
    pub clear: Rect,
    /// La cámara de siempre.
    pub plain: Eye,
    /// El jugador propio: dónde está, cuánto corre y hacia qué lado ataca.
    pub own: Option<(Size, f32, f32)>,
    pub ball: Size,
    /// Media cancha.
    pub field: Size,
    pub now: &'a Instant,
}

/// Lleva la cámara de una imagen a la siguiente.
#[derive(Default)]
pub struct Director {
    view: View,
    from: Option<(Cam, Instant)>,
    shown: Option<Cam>,
    focus: Option<Size>,
    /// Hacia dónde se mira desde detrás y en primera persona.
    gaze: Option<[f32; 2]>,
    last: Option<Instant>,
    eighth: u8,
}

impl Director {
    /// Desde dónde se dibuja esta imagen, y con qué cámara de las que hay.
    pub fn follow(&mut self, shoot: &Shoot) -> (Eye, View) {
        let Shoot { clear, plain, own, ball, field, now, .. } = *shoot;
        let seconds = self.last.map_or(0.0, |last| now.saturating_duration_since(last).as_secs_f32().min(0.1));
        self.last = Some(*now);
        // Sin jugador no hay detrás de quién ponerse.
        let view = if shoot.view.follows() && own.is_none() { View::Tv } else { shoot.view };
        if view != self.view {
            self.view = view;
            self.from = self.shown.map(|cam| (cam, *now));
        }
        let me = own.map_or(ball, |(at, ..)| at);
        // Lo que se acerca con la rueda vale también para las cámaras de la banda.
        let wide = (clear.width() / plain.scale.max(1e-3)).clamp(420.0, 1700.0);
        // Entre la pelota y uno mismo, pero sin perder nunca la pelota.
        let away = me - ball;
        let wanted = ball + away * (wide * 0.3 / away.length().max(1.0)).min(1.0) * 0.4;
        // Un salto así es un saque: la cámara va directa.
        let focus = self.focus.filter(|focus| (*focus - wanted).length() < 700.0).unwrap_or(wanted);
        let focus = focus + (wanted - focus) * ease(3.2, seconds);
        self.focus = Some(focus);

        let to = ball - me;
        let attack = own.map_or(1.0, |(.., attack)| attack);
        // Desde detrás se ve sobre todo la portería contraria; en primera persona, la pelota.
        let lazy = (size(attack * 190.0, 0.0) + to * size(0.75, 0.8)).angle();
        let gaze = self.gaze.get_or_insert([lazy, if to.length() > 1.0 { to.angle() } else { lazy }]);
        gaze[0] = turn(gaze[0], lazy, ease(2.6, seconds));
        if to.length() > 34.0 {
            let next = turn(gaze[1], to.angle(), ease(4.6, seconds));
            let most = 3.4 * seconds;
            gaze[1] += (next - gaze[1]).clamp(-most, most);
        }

        let edge = (field - size(190.0, 190.0)).max(field * 0.3);
        let target = size(focus.x.clamp(-edge.x, edge.x), focus.y.clamp(-edge.y, edge.y));
        let cam = match view {
            View::Classic => Cam::of(&plain, clear),
            View::Tv => Cam::aside(target * size(1.0, 0.9) + size(0.0, 12.0), wide * 0.76 + 50.0, 0.6, 1.75),
            View::Side => {
                // Con la jugada pegada a esta banda, la cámara se echa atrás y sube, por encima de las vallas.
                let near = (focus.y + 330.0).min(field.y + 230.0);
                let high = 112.0 + (near - field.y - 62.0).max(0.0) * 0.72;
                let pitch = (high / (near - focus.y).max(60.0)).atan().clamp(0.27, 0.9);
                let edge = (field.x - 110.0).max(field.x * 0.3);
                Cam { at: [focus.x.clamp(-edge, edge), near, high], yaw: 0.0, pitch, focal: 1.12 }
            }
            View::Behind => Cam::behind(me, Size::angled(gaze[0]), [150.0, 116.0, 0.33, 0.98]),
            View::First => {
                let run = own.map_or(0.0, |(_, run, _)| run);
                Cam::behind(me, Size::angled(gaze[1]), [-9.0 - 13.0 * run, 60.0, 0.2, 0.78])
            }
        };
        self.from.take_if(|(_, since)| now.saturating_duration_since(*since).as_secs_f32() >= CHANGE);
        let shown = match &self.from {
            Some((from, since)) => from.mix(&cam, now.saturating_duration_since(*since).as_secs_f32() / CHANGE),
            None => cam,
        };
        self.shown = Some(shown);
        self.eighth = if view.follows() { eighth(shown.yaw, self.eighth) } else { 0 };
        (if view == View::Classic && self.from.is_none() { plain } else { shown.eye(clear) }, view)
    }

    /// Los octavos de vuelta que ha girado la cámara, para que arriba sea hacia delante.
    pub fn eighth(&self) -> u8 {
        self.eighth
    }
}

/// El octavo de vuelta más cercano. No cambia hasta que se pasa de largo: con la cámara en medio de dos, bailaría.
fn eighth(yaw: f32, last: u8) -> u8 {
    let off = turn(0.0, yaw - f32::from(last) * EIGHTH, 1.0);
    if off.abs() < EIGHTH * 0.68 { last } else { (yaw / EIGHTH).round().rem_euclid(8.0) as u8 % 8 }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use egui::pos2;

    use super::*;

    const CLEAR: Rect = Rect { min: pos2(0.0, 40.0), max: pos2(1280.0, 640.0) };

    fn plain(tilt: f32) -> Eye {
        let (sin, cos) = tilt.sin_cos();
        Eye { center: CLEAR.center(), camera: size(80.0, 20.0), scale: 1.4, distance: 1190.0, sin, cos, turn: 0.0 }
    }

    fn shoot(view: View, now: &Instant) -> Shoot<'_> {
        Shoot {
            view,
            clear: CLEAR,
            plain: plain(0.5),
            own: Some((size(-120.0, 60.0), 0.5, 1.0)),
            ball: size(40.0, -30.0),
            field: size(600.0, 270.0),
            now,
        }
    }

    #[test]
    fn una_camara_suelta_y_la_de_siempre_se_entienden() {
        for tilt in [0.2, 0.5, 0.9] {
            let from = plain(tilt);
            let to = Cam::of(&from, CLEAR).eye(CLEAR);
            for (point, height) in [(size(0.0, 0.0), 0.0), (size(300.0, -170.0), 50.0), (size(-200.0, 90.0), 30.0)] {
                assert!((from.at(point, height) - to.at(point, height)).length() < 0.2, "{tilt} {point:?}");
            }
        }
    }

    #[test]
    fn todas_ensenan_la_pelota_y_el_cambio_no_da_saltos() {
        let start = Instant::now();
        let mut director = Director::default();
        let mut last: Option<P3> = None;
        let mut frame = 0;
        for (view, ..) in VIEWS {
            for _ in 0..240 {
                frame += 1;
                let now = start + Duration::from_secs_f64(f64::from(frame) / 60.0);
                let (eye, _) = director.follow(&shoot(view, &now));
                let place = eye.place();
                assert!(place.iter().all(|v| v.is_finite()) && place[2] > 20.0, "{view:?} {place:?}");
                if let Some(last) = last {
                    let step = sub(place, last);
                    assert!(dot(step, step).sqrt() < 75.0, "{view:?} {step:?}");
                }
                last = Some(place);
            }
            let now = start + Duration::from_secs_f64(f64::from(frame) / 60.0);
            let (eye, shown) = director.follow(&shoot(view, &now));
            assert_eq!(shown, view);
            assert!(CLEAR.contains(eye.at(size(40.0, -30.0), 8.0)), "{view:?} {:?}", eye.at(size(40.0, -30.0), 8.0));
        }
    }

    #[test]
    fn la_pelota_no_se_sale_ni_en_las_esquinas() {
        let start = Instant::now();
        for (view, ..) in &VIEWS[1..3] {
            for field in [size(420.0, 200.0), size(600.0, 270.0), size(1150.0, 600.0)] {
                for (x, y) in [(1.0, 1.0), (-1.0, 1.0), (1.0, -1.0), (0.0, 1.0), (0.0, -1.0), (0.0, 0.0), (0.6, 0.7)] {
                    let ball = size(field.x * x, field.y * y);
                    let mut director = Director::default();
                    let mut eye = plain(0.5);
                    for frame in 0..200 {
                        let now = start + Duration::from_secs_f64(f64::from(frame) / 60.0);
                        eye = director.follow(&Shoot { ball, field, ..shoot(*view, &now) }).0;
                    }
                    let seen = eye.at(ball, 8.0);
                    assert!(CLEAR.shrink(20.0).contains(seen), "{view:?} {field:?} {ball:?} {seen:?}");
                    assert!(eye.ahead(ball, 8.0) > 120.0, "{view:?} {field:?} {ball:?}");
                }
            }
        }
    }

    #[test]
    fn sin_jugar_no_hay_detras_de_quien_ponerse() {
        let now = Instant::now();
        let (_, view) = Director::default().follow(&Shoot { own: None, ..shoot(View::First, &now) });
        assert_eq!(view, View::Tv);
    }

    #[test]
    fn el_giro_de_las_teclas_no_baila() {
        assert_eq!(eighth(0.0, 0), 0);
        assert_eq!(eighth(EIGHTH * 0.6, 0), 0);
        assert_eq!(eighth(EIGHTH * 0.6, 1), 1);
        assert_eq!(eighth(EIGHTH * 2.0, 0), 2);
        assert_eq!(eighth(-EIGHTH, 0), 7);
        assert_eq!(eighth(TAU * 3.0 - 0.1, 0), 0);
    }

    #[test]
    fn cada_camara_se_guarda_con_su_nombre() {
        let mut view = View::Classic;
        for (own, ..) in VIEWS {
            assert_eq!((view, View::read(own.key())), (own, own));
            view = view.next();
        }
        assert_eq!((view, View::read("otra")), (View::Classic, View::Classic));
    }
}
