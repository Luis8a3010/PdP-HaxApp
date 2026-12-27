//! Un paso de física, 60 por segundo.
//!
//! El orden importa: cada disco se resuelve contra los siguientes y después contra planos,
//! segmentos y vértices, usando siempre las posiciones ya corregidas. Las comparaciones
//! están escritas como en el original para que un `NaN` siga el mismo camino.

// `!(a > b)` no es `a <= b` cuando hay un `NaN`.
#![allow(clippy::neg_cmp_op_on_partial_ord)]

use crate::stadium::{Disc, Joint, Segment, Shape, Stadium, Vec2, vec2};

/// Aviso de un choque entre dos discos: su posición en la lista y su jugador.
pub type Touch = (usize, Option<i32>);

/// `fraction` es 1 salvo para dibujar un instante entre dos fotogramas.
pub fn step(discs: &mut [Disc], stadium: &Stadium, fraction: f64, mut on_collision: impl FnMut(Touch, Touch)) {
    for d in discs.iter_mut() {
        d.pos = d.pos + d.speed * fraction;
        d.speed = vec2(d.damping * (d.speed.x + d.gravity.x), d.damping * (d.speed.y + d.gravity.y));
    }
    for i in 0..discs.len() {
        let (first, others) = discs[i..].split_first_mut().expect("i es menor que la longitud");
        for (offset, other) in others.iter_mut().enumerate() {
            if collide(first, other) {
                on_collision((i, first.player), (i + 1 + offset, other.player));
            }
        }
        if first.inv_mass != 0.0 {
            collide_with_stadium(first, stadium);
        }
    }
    for _ in 0..2 {
        for joint in &stadium.joints {
            pull(discs, joint);
        }
    }
}

fn touches(disc: &Disc, mask: i32, group: i32) -> bool {
    mask & disc.group != 0 && group & disc.mask != 0
}

/// Separa dos discos que se solapan. Devuelve si además chocaron, es decir, si se acercaban.
fn collide(a: &mut Disc, b: &mut Disc) -> bool {
    if !touches(a, b.mask, b.group) {
        return false;
    }
    let delta = a.pos - b.pos;
    let reach = b.radius + a.radius;
    let squared = delta.dot(delta);
    if !(0.0 < squared && squared <= reach * reach) {
        return false;
    }
    let distance = squared.sqrt();
    let normal = vec2(delta.x / distance, delta.y / distance);
    let share = a.inv_mass / (a.inv_mass + b.inv_mass);
    let overlap = reach - distance;
    let own = overlap * share;
    a.pos = a.pos + normal * own;
    b.pos = b.pos - normal * (overlap - own);
    let approach = normal.dot(a.speed - b.speed);
    if !(0.0 > approach) {
        return false;
    }
    let impulse = approach * (a.b_coef * b.b_coef + 1.0);
    let own = share * impulse;
    a.speed = a.speed - normal * own;
    b.speed = b.speed + normal * (impulse - own);
    true
}

/// Saca el disco de una superficie y, si iba hacia ella, lo hace rebotar.
fn push_out(d: &mut Disc, normal: Vec2, depth: f64, b_coef: f64) {
    d.pos = d.pos + normal * depth;
    let speed = normal.dot(d.speed);
    if 0.0 > speed {
        d.speed = d.speed - normal * (speed * (d.b_coef * b_coef + 1.0));
    }
}

fn collide_with_stadium(d: &mut Disc, stadium: &Stadium) {
    for p in &stadium.planes {
        if touches(d, p.mask, p.group) {
            let depth = p.dist - p.normal.dot(d.pos) + d.radius;
            if 0.0 < depth {
                push_out(d, p.normal, depth, p.b_coef);
            }
        }
    }
    for s in &stadium.segments {
        if touches(d, s.mask, s.group)
            && let Some((normal, distance)) = distance_to_segment(d.pos, s)
            && !(distance >= d.radius)
        {
            push_out(d, normal, d.radius - distance, s.b_coef);
        }
    }
    for v in &stadium.vertices {
        if touches(d, v.mask, v.group) {
            let delta = d.pos - v.pos;
            let squared = delta.dot(delta);
            if 0.0 < squared && squared <= d.radius * d.radius {
                let distance = squared.sqrt();
                let normal = vec2(delta.x / distance, delta.y / distance);
                push_out(d, normal, d.radius - distance, v.b_coef);
            }
        }
    }
}

/// Normal y distancia al segmento, o `None` si el punto no queda frente a él.
fn distance_to_segment(pos: Vec2, s: &Segment) -> Option<(Vec2, f64)> {
    let (normal, distance) = match s.shape {
        Shape::Arc { center, radius, start_normal, end_normal } => {
            let delta = pos - center;
            let within = 0.0 < start_normal.dot(delta) && 0.0 < end_normal.dot(delta);
            if within == (0.0 >= s.curve) {
                return None;
            }
            let length = delta.dot(delta).sqrt();
            if length == 0.0 {
                return None;
            }
            (vec2(delta.x / length, delta.y / length), length - radius)
        }
        Shape::Straight { normal } => {
            let along = s.end - s.start;
            if 0.0 >= (pos - s.start).dot(along) || 0.0 <= (pos - s.end).dot(along) {
                return None;
            }
            (normal, normal.dot(pos - s.end))
        }
    };
    // Sin sesgo para por los dos lados; con sesgo, solo por uno y hasta cierta profundidad.
    let bias = s.bias;
    if bias == 0.0 {
        return Some(if 0.0 > distance { (-normal, -distance) } else { (normal, distance) });
    }
    let (bias, normal, distance) = if 0.0 > bias { (-bias, -normal, -distance) } else { (bias, normal, distance) };
    if distance < -bias { None } else { Some((normal, distance)) }
}

/// Mantiene dos discos unidos a la distancia que marca la unión.
fn pull(discs: &mut [Disc], joint: &Joint) {
    let [ia, ib] = joint.discs.map(usize::from);
    let (Some(a), Some(b)) = (discs.get(ia).cloned(), discs.get(ib).cloned()) else {
        return;
    };
    let delta = a.pos - b.pos;
    let distance = delta.dot(delta).sqrt();
    if 0.0 >= distance {
        return;
    }
    let normal = vec2(delta.x / distance, delta.y / distance);
    let share = a.inv_mass / (a.inv_mass + b.inv_mass);
    let share = if share.is_nan() { 0.5 } else { share };
    // `side`: 1 si están demasiado cerca, -1 si demasiado lejos, 0 si la longitud es fija.
    let (target, side) = if joint.min >= joint.max {
        (joint.min, 0.0)
    } else if distance <= joint.min {
        (joint.min, 1.0)
    } else if distance >= joint.max {
        (joint.max, -1.0)
    } else {
        return;
    };
    let error = target - distance;
    if joint.strength.is_finite() {
        let force = normal * (joint.strength * error * 0.5);
        discs[ia].speed = discs[ia].speed + force * a.inv_mass;
        discs[ib].speed = discs[ib].speed - force * b.inv_mass;
        return;
    }
    let own = error * share;
    discs[ia].pos = discs[ia].pos + normal * own * 0.5;
    discs[ib].pos = discs[ib].pos - normal * (error - own) * 0.5;
    let approach = normal.dot(a.speed - b.speed);
    if 0.0 >= side * approach {
        let own = share * approach;
        discs[ia].speed = discs[ia].speed - normal * own;
        discs[ib].speed = discs[ib].speed + normal * (approach - own);
    }
}
