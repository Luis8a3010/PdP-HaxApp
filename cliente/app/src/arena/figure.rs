//! Los muñecos: un cuerpo hecho aquí mismo, sin archivos, que se dobla por sus articulaciones.
//!
//! El cuerpo se levanta una sola vez, de pie y con los brazos caídos. En cada imagen solo se calcula dónde está cada
//! hueso, y la tarjeta gráfica hace el resto. La derecha es X, delante es Y y arriba es Z.

use super::*;

/// Unidades del mapa por cada una de las del cuerpo.
const SIZE: f32 = 1.3;
/// Lo alto que queda un muñeco, con sitio para lo que se escribe encima.
pub const HEAD: f32 = 70.0;
/// De qué hueso se dobla cada cosa, de pie.
const HIP: P3 = [2.35, 0.0, 23.3];
const KNEE: f32 = 12.4;
const ANKLE: f32 = 1.9;
const WAIST: P3 = [0.0, 0.0, 25.0];
const NECK: P3 = [0.0, 0.2, 40.6];
const SHOULDER: P3 = [5.55, 0.0, 37.5];
const ELBOW: f32 = 30.2;

const HIPS: usize = 0;
const CHEST: usize = 1;
const SKULL: usize = 2;
/// Muslo, pierna y pie; brazo y antebrazo. Primero los de la derecha.
const LEGS: [[usize; 3]; 2] = [[3, 4, 5], [6, 7, 8]];
const ARMS: [[usize; 2]; 2] = [[9, 10], [11, 12]];
pub(super) const BONES: usize = 13;
/// Los peinados que hay. Cada uno es una parte de la malla, y los demás se esconden.
pub const HAIRS: u8 = 7;

/// Qué es cada parte. El número es el que entienden los programas de la tarjeta.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Part {
    Shirt = 0,
    Shorts = 1,
    Sock = 2,
    Skin = 3,
    Hair = 4,
    Boot = 5,
    Eye = 6,
    Pupil = 7,
    Sleeve = 8,
    Lips = 9,
}

/// Lo que se sabe de un punto de la piel: de qué dos huesos tira, cuánto del segundo, su penumbra y qué parte es.
#[derive(Clone, Copy)]
struct Tie(usize, usize, f32, f32, Part);

/// Una superficie cerrada en redondo: `at` da cada punto por su fila y su ángulo.
fn skin(into: &mut Solid, [rows, sides]: [usize; 2], at: impl Fn(usize, f32) -> P3, tie: impl Fn(usize) -> Tie) {
    let table: Vec<Vec<P3>> =
        (0..rows).map(|i| (0..sides).map(|j| at(i, j as f32 / sides as f32 * TAU)).collect()).collect();
    let middles: Vec<P3> =
        table.iter().map(|row| times(row.iter().copied().fold([0.0; 3], add), 1.0 / sides as f32)).collect();
    let mut normals = vec![vec![[0.0_f32; 3]; sides]; rows];
    let mut outward = 0.0;
    for i in 0..rows {
        let (low, high) = (i.saturating_sub(1), (i + 1).min(rows - 1));
        for j in 0..sides {
            let (along, around) =
                (sub(table[high][j], table[low][j]), sub(table[i][(j + 1) % sides], table[i][(j + sides - 1) % sides]));
            let normal = cross(along, around);
            normals[i][j] = if dot(normal, normal) > 1e-7 { unit(normal) } else { [0.0; 3] };
            outward += dot(normals[i][j], sub(table[i][j], middles[i]));
        }
    }
    for i in 0..rows {
        for normal in &mut normals[i] {
            *normal = if *normal == [0.0; 3] {
                // Una punta: mira hacia fuera, siguiendo lo que hay al lado.
                unit(sub(middles[i], middles[if i == 0 { 1 } else { i - 1 }]))
            } else {
                times(*normal, outward.signum())
            };
        }
    }
    for i in 0..rows - 1 {
        for j in 0..sides {
            let next = (j + 1) % sides;
            let part = tie(i).4;
            let corners = [(i, j), (i, next), (i + 1, next), (i + 1, j)].map(|(i, j)| {
                let Tie(a, b, share, shade, _) = tie(i);
                Point {
                    at: table[i][j],
                    normal: normals[i][j],
                    color: [a as f32, b as f32, share, shade],
                    extra: [0.0, 0.0, 17.0, part as u8 as f32],
                }
            });
            into.0.extend([0, 1, 2, 0, 2, 3].map(|k| corners[k]));
        }
    }
}

/// Un corte de un tubo: su centro, su medio ancho, su medio fondo y lo que es.
type Cut = (P3, f32, f32, Tie);

/// Un tubo de pie que pasa por esos cortes, de arriba abajo o al revés.
fn tube(into: &mut Solid, sides: usize, square: f32, cuts: &[Cut]) {
    let bend = |v: f32| v.signum() * v.abs().powf(square);
    let at = |i: usize, angle: f32| {
        let (center, wide, deep, _) = cuts[i];
        add(center, [bend(angle.cos()) * wide, bend(angle.sin()) * deep, 0.0])
    };
    skin(into, [cuts.len(), sides], at, |i| cuts[i].3);
}

/// Una bola achatada.
fn lump(into: &mut Solid, [rows, sides]: [usize; 2], middle: P3, half: P3, tie: Tie) {
    let at = |i: usize, angle: f32| {
        let (tall, k) = (i as f32 / (rows - 1) as f32 * PI).sin_cos();
        add(middle, [angle.cos() * tall * half[0], angle.sin() * tall * half[1], k * half[2]])
    };
    skin(into, [rows, sides], at, |_| tie);
}

const FACE: P3 = [0.0, 0.55, 45.2];

/// Un punto de la cabeza, por lo bajo que está y hacia dónde mira. Delante es un cuarto de vuelta.
fn head(tall: f32, angle: f32) -> P3 {
    let (side, front, up) = (tall.sin() * angle.cos(), tall.sin() * angle.sin(), tall.cos());
    let low = (-up).max(0.0);
    // La mandíbula se estrecha hacia la barbilla, y la nuca sale un poco.
    let wide = 3.05 * (1.0 - 0.3 * low * low);
    let deep = if front > 0.0 { 3.3 * (1.0 - 0.1 * low) } else { 3.55 * (1.0 - 0.32 * low) };
    let chin = low * low * 0.5 * front.max(0.0);
    add(FACE, [side * wide, front * deep + chin, up * if up > 0.0 { 3.55 } else { 4.05 }])
}

/// Cada peinado: cuánto baja por delante y por detrás, y lo que abulta en cada sitio.
fn hair(into: &mut Solid, [rows, sides]: [usize; 2], ends: &mut Vec<i32>) {
    let tie = Tie(SKULL, SKULL, 0.0, 1.0, Part::Hair);
    let wave = |a: f32, b: f32| (a * 9.0 + b * 4.0).sin() * (b * 11.0 - a * 3.0).sin();
    for style in 0..HAIRS {
        let at = |i: usize, angle: f32| {
            let front = angle.sin();
            let share = i as f32 / (rows - 1) as f32;
            // Hasta dónde llega el pelo: por delante deja ver la frente, y a los lados la oreja.
            let (ahead, back) = match style {
                1 => (0.98, 2.0),
                2 => (1.02, 2.12),
                4 => (1.0, 2.25),
                _ => (0.94, 2.0),
            };
            let edge = back + (ahead - back) * ((front + 0.55) / 1.1).clamp(0.0, 1.0).powf(0.7);
            let tall = share * edge;
            let from = head(tall, angle);
            let out = unit(sub(from, FACE));
            // El borde se pega a la piel.
            let rim = (1.0 - ((share - 0.82) / 0.18).max(0.0).powi(2)).max(0.0).sqrt();
            let top = tall.cos().max(0.0);
            let thick = match style {
                0 => 0.42 + 0.3 * top + 0.1 * wave(tall, angle),
                1 => 0.45 + (1.5 * top * (0.5 + 0.5 * front) + 0.5 * top) * (1.0 + 0.25 * wave(tall, angle)),
                2 => 1.45 + 0.35 * wave(tall * 1.4, angle * 1.5),
                3 => 0.16,
                4 => 0.6 + 0.35 * top + 0.12 * (angle * 14.0).sin() * tall.sin(),
                5 => 0.14 + 2.6 * (1.0 - (tall.sin() * angle.cos() * 3.2).abs()).max(0.0) * (0.35 + 0.65 * top),
                _ => 0.5 + 0.55 * top * (1.0 + 0.6 * (angle * 7.0).sin() * tall.sin()),
            };
            add(from, times(out, thick * rim - 0.06 * (1.0 - rim)))
        };
        skin(into, [rows, sides], at, |_| tie);
        if style == 4 {
            // La coleta.
            let at = |i: usize, angle: f32| {
                let share = i as f32 / (rows - 1) as f32;
                let round = (share * PI).sin().max(0.0).powf(0.6) * (1.25 - share * 0.45);
                let middle = [0.0, -2.9 - 2.4 * (share * 2.2).sin(), 47.0 - share * 7.5];
                add(middle, [angle.cos() * round, angle.sin() * round, 0.0])
            };
            skin(into, [rows, sides / 2], at, |_| tie);
        }
        ends.push(into.0.len() as i32);
    }
}

/// El cuerpo entero, de pie, y al final cada peinado. Con `fine` lleva más vueltas en cada curva. Devuelve también
/// dónde acaba el cuerpo y cada uno de los peinados.
pub fn mesh(fine: bool) -> (Solid, Vec<i32>) {
    let mut all = Solid::default();
    let sides = if fine { 20 } else { 10 };
    let small = if fine { [9, 12] } else { [6, 8] };
    let only = |bone: usize, shade: f32, part: Part| Tie(bone, bone, 0.0, shade, part);

    // La camiseta, del bajo al cuello. Por la cintura tira de la cadera y del pecho a la vez.
    let shirt = |z: f32, wide: f32, deep: f32, share: f32, shade: f32| -> Cut {
        ([0.0, 0.0, z], wide, deep, Tie(HIPS, CHEST, share, shade, Part::Shirt))
    };
    tube(
        &mut all,
        sides + 4,
        0.86,
        &[
            shirt(23.4, 4.3, 3.1, 0.0, 0.5),
            shirt(22.7, 5.0, 3.65, 0.0, 0.85),
            shirt(24.6, 4.8, 3.5, 0.15, 1.0),
            shirt(26.8, 4.4, 3.2, 0.5, 1.0),
            shirt(29.2, 4.3, 3.0, 0.85, 1.0),
            shirt(32.0, 4.8, 3.2, 1.0, 0.95),
            shirt(34.8, 5.3, 3.4, 1.0, 0.95),
            shirt(37.0, 5.35, 3.2, 1.0, 1.0),
            shirt(38.6, 4.7, 2.75, 1.0, 1.0),
            shirt(39.7, 3.1, 2.25, 1.0, 1.0),
            shirt(40.3, 2.15, 2.05, 1.0, 1.0),
            shirt(40.2, 1.75, 1.7, 1.0, 0.5),
        ],
    );
    // El cuello y la cabeza.
    let neck = |z: f32, y: f32, wide: f32, share: f32, shade: f32| -> Cut {
        ([0.0, y, z], wide, wide * 1.04, Tie(CHEST, SKULL, share, shade, Part::Skin))
    };
    tube(
        &mut all,
        sides,
        1.0,
        &[
            neck(38.6, 0.0, 2.1, 0.0, 0.6),
            neck(40.4, 0.05, 1.75, 0.2, 0.7),
            neck(41.8, 0.2, 1.62, 0.7, 0.62),
            neck(43.6, 0.35, 1.7, 1.0, 0.55),
        ],
    );
    let rows = if fine { 17 } else { 9 };
    skin(
        &mut all,
        [rows, sides + 4],
        |i, angle| head(i as f32 / (rows - 1) as f32 * PI, angle),
        |i| only(SKULL, 1.0 - 0.3 * (i as f32 / rows as f32 - 0.72).max(0.0) / 0.28, Part::Skin),
    );
    let face = |x: f32, y: f32, z: f32| add(FACE, [x, y, z]);
    lump(&mut all, small, face(0.0, 3.35, -0.35), [0.42, 0.62, 0.72], only(SKULL, 1.0, Part::Skin));
    lump(&mut all, small, face(0.0, 3.05, -1.9), [0.82, 0.3, 0.22], only(SKULL, 1.0, Part::Lips));
    for side in [1.0_f32, -1.0] {
        lump(&mut all, small, face(side * 3.0, -0.1, -0.1), [0.42, 0.75, 1.0], only(SKULL, 0.85, Part::Skin));
        lump(&mut all, small, face(side * 1.18, 2.78, 0.5), [0.66, 0.42, 0.48], only(SKULL, 1.0, Part::Eye));
        lump(&mut all, small, face(side * 1.14, 3.1, 0.48), [0.3, 0.16, 0.32], only(SKULL, 1.0, Part::Pupil));
        lump(&mut all, small, face(side * 1.22, 2.9, 1.3), [0.85, 0.32, 0.2], only(SKULL, 1.0, Part::Hair));
    }

    for (side, legs, arms) in [(1.0_f32, LEGS[0], ARMS[0]), (-1.0, LEGS[1], ARMS[1])] {
        let [thigh, shin, foot] = legs;
        let x = side * HIP[0];
        // El pantalón, suelto y abierto por abajo.
        let short = |z: f32, x: f32, wide: f32, deep: f32, share: f32, shade: f32| -> Cut {
            ([side * x, 0.0, z], wide, deep, Tie(HIPS, thigh, share, shade, Part::Shorts))
        };
        tube(
            &mut all,
            sides,
            0.92,
            &[
                short(25.6, 1.7, 2.3, 2.8, 0.0, 0.8),
                short(24.2, 1.95, 2.45, 3.1, 0.12, 0.9),
                short(22.4, 2.2, 2.65, 3.25, 0.45, 0.92),
                short(20.2, 2.4, 2.7, 3.2, 0.85, 1.0),
                short(17.6, 2.5, 2.75, 3.15, 1.0, 1.0),
                short(15.6, 2.55, 2.85, 3.2, 1.0, 1.0),
                short(15.7, 2.55, 2.55, 2.9, 1.0, 0.4),
                short(18.6, 2.5, 2.2, 2.5, 1.0, 0.25),
            ],
        );
        // La pierna y la media, de una pieza: la rodilla se dobla entre las dos.
        let leg = |z: f32, y: f32, wide: f32, deep: f32, share: f32, part: Part| -> Cut {
            ([x, y, z], wide, deep, Tie(thigh, shin, share, 1.0, part))
        };
        tube(
            &mut all,
            sides,
            1.0,
            &[
                leg(21.0, 0.0, 2.25, 2.5, 0.0, Part::Skin),
                leg(17.6, 0.1, 2.15, 2.4, 0.0, Part::Skin),
                leg(15.0, 0.12, 1.92, 2.1, 0.05, Part::Skin),
                leg(13.4, 0.14, 1.72, 1.92, 0.28, Part::Skin),
                leg(12.4, 0.16, 1.68, 1.9, 0.5, Part::Skin),
                leg(11.3, 0.05, 1.6, 1.78, 0.78, Part::Skin),
                leg(10.5, -0.08, 1.6, 1.8, 0.97, Part::Skin),
                leg(10.5, -0.08, 1.82, 2.02, 1.0, Part::Sock),
                leg(9.7, -0.18, 1.86, 2.12, 1.0, Part::Sock),
                leg(8.0, -0.3, 1.88, 2.2, 1.0, Part::Sock),
                leg(5.6, -0.18, 1.55, 1.75, 1.0, Part::Sock),
                leg(3.4, 0.0, 1.22, 1.36, 1.0, Part::Sock),
                leg(1.6, 0.0, 1.2, 1.4, 1.0, Part::Sock),
            ],
        );
        // La bota, de talón a punta.
        const BOOT: [(f32, f32, f32, f32); 9] = [
            (-2.05, 0.0, 1.0, 0.7),
            (-1.95, 0.85, 1.15, 1.05),
            (-1.2, 1.32, 1.4, 1.38),
            (0.0, 1.42, 1.45, 1.42),
            (1.4, 1.45, 1.2, 1.17),
            (2.8, 1.5, 0.98, 0.95),
            (4.0, 1.32, 0.82, 0.78),
            (4.9, 0.85, 0.68, 0.56),
            (5.2, 0.0, 0.6, 0.3),
        ];
        let at = |i: usize, angle: f32| {
            let (y, wide, z, high) = BOOT[i];
            let (sin, cos) = angle.sin_cos();
            // La suela es plana.
            [x + cos * wide, y, (z + sin * high).max(0.02)]
        };
        skin(&mut all, [BOOT.len(), sides], at, |_| only(foot, 1.0, Part::Boot));

        let [upper, fore] = arms;
        let shoulder = side * SHOULDER[0];
        let sleeve = |z: f32, x: f32, wide: f32, deep: f32, share: f32, shade: f32| -> Cut {
            ([side * x, 0.0, z], wide, deep, Tie(CHEST, upper, share, shade, Part::Sleeve))
        };
        tube(
            &mut all,
            sides,
            1.0,
            &[
                sleeve(39.3, 4.7, 0.3, 0.3, 0.2, 1.0),
                sleeve(39.0, 4.9, 1.35, 1.4, 0.3, 1.0),
                sleeve(38.0, 5.35, 1.95, 2.1, 0.55, 1.0),
                sleeve(36.4, 5.6, 2.0, 2.2, 0.85, 1.0),
                sleeve(34.4, 5.65, 1.9, 2.05, 1.0, 1.0),
                sleeve(32.6, 5.65, 1.95, 2.08, 1.0, 1.0),
                sleeve(32.7, 5.65, 1.65, 1.8, 1.0, 0.4),
                sleeve(34.6, 5.6, 1.4, 1.5, 1.0, 0.3),
            ],
        );
        let arm = |z: f32, wide: f32, deep: f32, share: f32| -> Cut {
            ([shoulder, 0.0, z], wide, deep, Tie(upper, fore, share, 1.0, Part::Skin))
        };
        tube(
            &mut all,
            sides,
            1.0,
            &[
                arm(35.5, 1.35, 1.45, 0.0),
                arm(33.0, 1.32, 1.45, 0.0),
                arm(31.2, 1.12, 1.2, 0.22),
                arm(30.2, 1.08, 1.16, 0.5),
                arm(29.0, 1.12, 1.25, 0.85),
                arm(27.6, 1.12, 1.25, 1.0),
                arm(25.4, 0.88, 0.95, 1.0),
                arm(23.9, 0.7, 0.78, 1.0),
                arm(23.0, 0.68, 1.02, 1.0),
                arm(22.0, 0.62, 1.12, 1.0),
                arm(20.9, 0.52, 0.95, 1.0),
                arm(20.2, 0.0, 0.0, 1.0),
            ],
        );
        lump(&mut all, small, [shoulder - side * 0.2, 1.05, 22.6], [0.4, 0.42, 0.95], only(fore, 1.0, Part::Skin));
    }
    let mut ends = vec![all.0.len() as i32];
    hair(&mut all, if fine { [14, 28] } else { [7, 14] }, &mut ends);
    (all, ends)
}

/// Cómo está puesto en este momento.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Pose {
    pub heading: f32,
    /// Por dónde va la zancada, en radianes, y cuánto corre de 0 a 1.
    pub phase: f32,
    pub run: f32,
    /// Lo que lleva de patada y de regate. Con 0, nada.
    pub kick: f32,
    pub trick: f32,
    /// Celebra un gol, o lo lamenta.
    pub joy: f32,
    pub grief: f32,
    /// Segundos, para respirar y saltar, y un número distinto para cada uno.
    pub time: f32,
    pub own: f32,
}

/// Un hueso: dónde cae cada punto del cuerpo de pie. Por filas, con lo que se desplaza al final.
pub type Bone = [[f32; 4]; 3];

/// De un punto a otro y con lo de delante mirando hacia `ahead`.
fn bone(rest: P3, now: P3, down: P3, ahead: P3) -> Bone {
    let z = times(unit(down), -1.0);
    let y = unit(sub(ahead, times(z, dot(ahead, z))));
    let x = cross(y, z);
    std::array::from_fn(|i| {
        let own = [x[i], y[i], z[i]];
        [own[0], own[1], own[2], now[i] - dot(own, rest)]
    })
}

fn through(bone: &Bone, point: P3) -> P3 {
    std::array::from_fn(|i| dot([bone[i][0], bone[i][1], bone[i][2]], point) + bone[i][3])
}

fn mix(a: f32, b: f32, share: f32) -> f32 {
    a + (b - a) * share.clamp(0.0, 1.0)
}

/// El tronco: inclinado hacia delante, girado sobre sí mismo y ladeado.
fn trunk(rest: P3, now: P3, lean: f32, twist: f32, side: f32) -> Bone {
    let (sin, cos) = lean.sin_cos();
    let ahead = [-twist.sin(), twist.cos() * cos, -sin];
    bone(rest, now, [-side, -sin * twist.cos(), -cos], ahead)
}

/// Dónde está cada hueso, con los pies en `at`.
pub fn bones(at: Size, pose: &Pose) -> [Bone; BONES] {
    let Pose { run, phase, time, joy, grief, .. } = *pose;
    let within = |value: f32| if value > 0.0 && value < 1.0 { value } else { 0.0 };
    let (kick, trick) = (within(pose.kick), within(pose.trick));
    let (kicking, tricking) = ((kick * PI).sin(), (trick * PI).sin());
    let calm = 1.0 - run;
    let breath = (time * 2.1 + pose.own).sin() * calm;
    // Un regate son dos pasadas por encima de la pelota, una con cada pie, y el cuerpo va detrás.
    let sway = if trick > 0.0 { (trick * TAU).sin() } else { 0.0 };
    let lean = 0.05 + 0.3 * run - 0.32 * kicking + 0.14 * tricking + 0.22 * grief - 0.1 * joy;
    let (thigh, shin) = (HIP[2] - KNEE, KNEE - ANKLE);

    // Con un pie en el aire no se dan zancadas.
    let stride = run * (1.0 - 0.75 * tricking);
    // Las piernas: cuánto se adelanta el muslo y cuánto se dobla la rodilla.
    let mut legs = [[0.0_f32; 2]; 2];
    for (i, leg) in legs.iter_mut().enumerate() {
        let step = phase + i as f32 * PI;
        let mut hip = stride * (0.14 + 0.92 * step.sin());
        let mut knee = 0.09 + 0.22 * stride + 1.6 * stride * step.cos().max(0.0).powf(0.8);
        if i == 0 && kick > 0.0 {
            // Atrás, golpe y vuelta.
            if kick < 0.35 {
                (hip, knee) = (mix(hip, -0.95, kick / 0.35), mix(knee, 1.55, kick / 0.35));
            } else if kick < 0.72 {
                (hip, knee) = (mix(-0.95, 1.25, (kick - 0.35) / 0.3), mix(1.55, 0.05, (kick - 0.35) / 0.25));
            } else {
                (hip, knee) = (mix(1.25, 0.1, (kick - 0.72) / 0.28), mix(0.05, 0.3, (kick - 0.72) / 0.28));
            }
        }
        *leg = [hip, knee];
    }
    let reach = legs.map(|[hip, knee]| hip.cos() * thigh + (hip - knee).cos() * shin);
    let hop = joy * (time * 7.0 + pose.own).sin().abs() * 6.5 * calm.max(0.35);
    let bounce = run * 1.0 * (phase * 2.0).cos().max(0.0);
    // En un regate, un pie va por el aire: se apoya en el otro.
    let stand = if trick <= 0.0 {
        reach[0].max(reach[1])
    } else if trick < 0.5 {
        reach[1]
    } else {
        reach[0]
    };
    let high = stand + ANKLE + bounce + hop - if trick > 0.0 { 1.6 * tricking } else { 0.0 };

    let swing = phase.sin() * run;
    let hips = trunk(HIP_MIDDLE, [sway * 1.4, 0.0, high], lean * 0.45, -0.16 * swing, 0.03 * swing);
    let waist = through(&hips, WAIST);
    let turn = 0.24 * swing - 0.45 * kicking;
    let chest = trunk(WAIST, add(waist, [0.0, 0.0, breath * 0.12]), lean, turn, sway * 0.16);
    let look = trunk(NECK, through(&chest, NECK), lean * 0.3 + 0.25 * grief - 0.15 * joy, turn * 0.2, 0.0);

    let mut all = [hips; BONES];
    (all[CHEST], all[SKULL]) = (chest, look);
    for (i, side) in [1.0_f32, -1.0].into_iter().enumerate() {
        let joint = through(&hips, [side * HIP[0], HIP[1], HIP[2]]);
        let rest = |z: f32| [side * HIP[0], 0.0, z];
        let [hip, knee] = legs[i];
        let mut up_dir = [side * 0.03, hip.sin(), -hip.cos()];
        let mut low_dir = [0.0, (hip - knee).sin(), -(hip - knee).cos()];
        let mut ahead = [0.0, hip.cos(), hip.sin()];
        let pass = if i == 0 { trick * 2.0 } else { trick * 2.0 - 1.0 };
        if trick > 0.0 && (0.0..1.0).contains(&pass) {
            // El pie da la vuelta por encima de la pelota, de dentro afuera.
            let round = (1.0 - (pass * TAU).cos()) * 0.5;
            let wide = 2.3 + 6.5 * round * if pass > 0.5 { 1.25 } else { -0.35 };
            let arch = (pass * PI).sin();
            let to = sub([side * wide, 4.0 + 13.0 * arch, ANKLE + 13.0 * arch], joint);
            let far = dot(to, to).sqrt().min(thigh + shin - 0.2);
            let way = unit(to);
            let bend =
                ((thigh * thigh + far * far - shin * shin) / (2.0 * thigh * far.max(1.0))).clamp(-1.0, 1.0).acos();
            let front = unit(sub([0.0, 1.0, 0.4], times(way, dot([0.0, 1.0, 0.4], way))));
            up_dir = add(times(way, bend.cos()), times(front, bend.sin()));
            low_dir = sub(times(way, far), times(up_dir, thigh));
            ahead = front;
        }
        let up_dir = unit(up_dir);
        let bend = add(joint, times(up_dir, thigh));
        let ankle = add(bend, times(unit(low_dir), shin));
        // La punta cuelga cuando el pie va por el aire.
        let hang = ((hip - knee).min(0.0) * 0.62).max(-1.1) + if i == 0 { -0.5 * kicking } else { 0.0 };
        all[LEGS[i][0]] = bone(rest(HIP[2]), joint, up_dir, ahead);
        all[LEGS[i][1]] = bone(rest(KNEE), bend, low_dir, ahead);
        let sole = [side * 0.12, hang.cos(), hang.sin()];
        all[LEGS[i][2]] = bone(rest(ANKLE), ankle, [0.0, hang.sin(), -hang.cos()], sole);

        // Los brazos van al revés que las piernas.
        let step = phase + if i == 0 { PI } else { 0.0 };
        let mut forward = step.sin() * 0.95 * run + 0.06 + 0.03 * breath;
        let mut out = 0.16 + 0.1 * run + 0.55 * tricking + 0.65 * kicking;
        let mut elbow = 0.3 + 1.2 * run;
        if kick > 0.0 {
            forward = mix(forward, -0.85 * side, kicking);
        }
        let wave = (time * 6.0 + pose.own + side).sin() * 0.18;
        (forward, out, elbow) = (mix(forward, 2.75 + wave, joy), mix(out, 0.4, joy), mix(elbow, 0.35, joy));
        // Las manos a la cabeza.
        (forward, out, elbow) = (mix(forward, 2.1, grief), mix(out, 0.75, grief), mix(elbow, 2.35, grief));
        let along = |angle: f32, out: f32| [side * out.sin(), angle.sin() * out.cos(), -angle.cos() * out.cos()];
        let shoulder = through(&chest, [side * SHOULDER[0], SHOULDER[1], SHOULDER[2]]);
        let upper = along(forward, out);
        let fore = along(forward + elbow, mix(out * 0.5, -0.55, grief));
        let joint = add(shoulder, times(upper, SHOULDER[2] - ELBOW));
        let rest = |z: f32| [side * SHOULDER[0], 0.0, z];
        let front = |angle: f32| [0.0, angle.cos(), angle.sin()];
        all[ARMS[i][0]] = bone(rest(SHOULDER[2]), shoulder, upper, front(forward));
        all[ARMS[i][1]] = bone(rest(ELBOW), joint, fore, front(forward + elbow));
    }
    // De lo suyo al campo: hacia donde mira, a su tamaño y en su sitio.
    let front = Size::angled(pose.heading);
    let right = size(-front.y, front.x);
    all.map(|own| {
        let row = |x: f32, y: f32, z: f32, move_: f32| -> [f32; 4] {
            std::array::from_fn(|k| {
                (own[0][k] * x + own[1][k] * y + own[2][k] * z) * SIZE + if k == 3 { move_ } else { 0.0 }
            })
        };
        [row(right.x, front.x, 0.0, at.x), row(right.y, front.y, 0.0, at.y), row(0.0, 0.0, 1.0, 0.6)]
    })
}

const HIP_MIDDLE: P3 = [0.0, 0.0, HIP[2]];

/// De qué va vestido cada uno.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Dress {
    /// La camiseta: sus colores, cuántas franjas y su giro, y el dibujo de una skin.
    pub shirt: [[f32; 4]; 3],
    pub stripes: u8,
    pub angle: f32,
    pub pattern: u8,
    pub shorts: [f32; 4],
    pub socks: [f32; 4],
    pub boots: [f32; 4],
    pub skin: [f32; 4],
    pub hair: [f32; 4],
    pub style: u8,
    /// El número de la espalda y su color.
    pub number: Option<u8>,
    pub ink: [f32; 4],
}

/// Un jugador, listo para dibujarlo.
#[derive(Debug, Clone, PartialEq)]
pub struct Figure {
    /// Cuál es: así se sabe dónde estaba en la imagen anterior.
    pub id: usize,
    pub at: Size,
    pub bones: [Bone; BONES],
    pub dress: Dress,
}

/// La cara y el pelo de cada uno: siempre los mismos para el mismo nombre.
pub fn person_of(name: &str) -> ([f32; 4], [f32; 4], u8) {
    // Los de la escala Fitzpatrick, a grandes rasgos.
    const SKINS: [[u8; 3]; 7] =
        [[241, 205, 180], [228, 184, 150], [208, 158, 120], [182, 128, 92], [146, 98, 68], [110, 72, 50], [84, 56, 42]];
    const HAIR: [[u8; 3]; 6] = [[26, 20, 18], [40, 28, 22], [78, 50, 30], [122, 82, 46], [186, 142, 82], [120, 56, 30]];
    let mut dice = Dice(name.bytes().fold(2_166_136_261, |sum, byte| (sum ^ u32::from(byte)).wrapping_mul(16_777_619)));
    dice.roll();
    let mut pick = |count: usize| ((dice.roll() * count as f32) as usize).min(count - 1);
    let (skin, style) = (pick(SKINS.len()), pick(usize::from(HAIRS)) as u8);
    // Con la piel oscura, el pelo casi siempre lo es también.
    let hair = pick(if skin > 3 { 2 } else { HAIR.len() });
    let color = |[r, g, b]: [u8; 3]| linear(Color32::from_rgb(r, g, b));
    (color(SKINS[skin]), color(HAIR[hair]), style)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn poses() -> impl Iterator<Item = Pose> {
        (0..400_u16).map(|i| {
            let share = |k: u16| f32::from(i * k % 97) / 96.0;
            Pose {
                heading: share(5) * TAU,
                phase: share(7) * TAU,
                run: share(11),
                kick: if i % 3 == 0 { share(13) } else { 0.0 },
                trick: if i % 3 == 1 { share(17) } else { 0.0 },
                joy: if i % 7 == 0 { share(19) } else { 0.0 },
                grief: if i % 11 == 0 { share(23) } else { 0.0 },
                time: f32::from(i) * 0.1,
                own: share(29),
            }
        })
    }

    #[test]
    fn el_cuerpo_es_una_malla_sana_y_ligera() {
        for (fine, most) in [(false, 15_000), (true, 45_000)] {
            let (Solid(mesh), ends) = mesh(fine);
            assert!(ends.len() == usize::from(HAIRS) + 1 && ends[usize::from(HAIRS)] as usize == mesh.len());
            assert!(mesh.len() % 3 == 0 && mesh.len() < most, "{}", mesh.len());
            for point in mesh {
                assert!((dot(point.normal, point.normal) - 1.0).abs() < 1e-3, "{point:?}");
                assert!((0.0..=52.0).contains(&point.at[2]), "{point:?}");
                assert!(point.color[..2].iter().all(|bone| (0.0..BONES as f32).contains(bone)));
                assert!((0.0..=1.0).contains(&point.color[2]) && (0.0..=1.0).contains(&point.color[3]));
            }
        }
    }

    #[test]
    fn los_huesos_no_deforman_el_cuerpo() {
        for pose in poses() {
            for bone in bones(size(120.0, -40.0), &pose) {
                for axis in 0..3 {
                    let own: P3 = bone.map(|row| row[axis]);
                    assert!((dot(own, own).sqrt() - SIZE).abs() < 1e-3, "{pose:?}");
                }
                assert!(bone.iter().flatten().all(|v| v.is_finite()));
            }
        }
    }

    #[test]
    fn se_pisa_donde_esta_el_disco() {
        for pose in poses() {
            let at = size(-300.0, 95.0);
            let all = bones(at, &pose);
            let feet =
                LEGS.map(|leg| through(&all[leg[2]], [HIP[0] * if leg == LEGS[0] { 1.0 } else { -1.0 }, 0.0, 0.0]));
            let low = feet[0][2].min(feet[1][2]);
            assert!((-3.0..14.0).contains(&low), "{low} {pose:?}");
            let head = through(&all[SKULL], [0.0, 0.0, 48.0]);
            assert!((size(head[0], head[1]) - at).length() < 24.0 && head[2] > 36.0, "{head:?} {pose:?}");
        }
    }

    #[test]
    fn cada_uno_tiene_siempre_la_misma_cara() {
        assert_eq!(person_of("Luih"), person_of("Luih"));
        let styles: std::collections::HashSet<_> = (0..200).map(|i| person_of(&format!("j{i}")).2).collect();
        assert_eq!(styles.len(), usize::from(HAIRS));
    }
}
