//! Piezas de dibujo que comparten la partida y el menú.

use egui::{Color32, ColorImage, Mesh, Pos2, Rect, Vec2};

/// Briznas de hierba, siempre las mismas.
pub fn blades() -> ColorImage {
    const SIDE: usize = 256;
    let mut seed = 7_u64;
    let mut random = |limit: usize| {
        seed = seed * 16807 % 2_147_483_647;
        seed as usize % limit
    };
    let mut pixels = vec![Color32::TRANSPARENT; SIDE * SIDE];
    for _ in 0..9000 {
        let (x, y, long) = (random(SIDE), random(SIDE), 2 + random(4));
        let blade = if random(2) == 0 {
            Color32::from_rgba_unmultiplied(225, 255, 190, random(40) as u8)
        } else {
            Color32::from_rgba_unmultiplied(8, 30, 8, random(56) as u8)
        };
        for step in 0..long {
            let pixel = &mut pixels[(y + step) % SIDE * SIDE + x];
            *pixel = pixel.blend(blade);
        }
    }
    ColorImage::new([SIDE, SIDE], pixels)
}

/// Un círculo que pasa de un color en el centro a otro en el borde.
pub fn glow(center: Pos2, radius: f32, inner: Color32, outer: Color32) -> Mesh {
    const SIDES: u32 = 32;
    let mut mesh = Mesh::default();
    mesh.colored_vertex(center, inner);
    for i in 0..SIDES {
        mesh.colored_vertex(center + Vec2::angled(i as f32 / SIDES as f32 * std::f32::consts::TAU) * radius, outer);
        mesh.add_triangle(0, 1 + i, 1 + (i + 1) % SIDES);
    }
    mesh
}

/// Un rectángulo con un color a cada lado: de izquierda a derecha, o de arriba abajo.
pub fn fade(rect: Rect, colors: [Color32; 2], down: bool) -> Mesh {
    let mut mesh = Mesh::default();
    let corners = [rect.left_top(), rect.right_top(), rect.right_bottom(), rect.left_bottom()];
    let second = if down { [false, false, true, true] } else { [false, true, true, false] };
    for (corner, second) in corners.into_iter().zip(second) {
        mesh.colored_vertex(corner, colors[usize::from(second)]);
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    mesh
}

pub fn white(alpha: f32) -> Color32 {
    Color32::from_white_alpha((alpha.clamp(0.0, 1.0) * 255.0) as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_hierba_se_repite_sin_opacar() {
        let image = blades();
        assert_eq!(image.resolution(), [256, 256]);
        assert!(image.pixels().iter().any(|p| p.a() > 0));
        assert_eq!(image, blades());
    }
}
