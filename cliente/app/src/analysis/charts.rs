//! La gráfica de una medida y el mapa de calor.

use analisis::stats::Heatmap;
use egui::{
    Align2, Color32, ColorImage, CursorIcon, Painter, Pos2, Rect, Role, Sense, Shape, Stroke, StrokeKind,
    TextureHandle, TextureOptions, Ui, WidgetInfo, pos2, vec2 as size,
};
use idiomas::{t, tr};
use nucleo::stadium::{Stadium, Team};

use crate::clean::{DIM, GOLD, QUIET, strong, text};

pub struct Point {
    pub value: f64,
    /// El valor escrito, y de qué partida es.
    pub shown: String,
    pub label: String,
}

/// Un tope redondo para el eje, un poco por encima de lo que hay.
fn ceiling(most: f64) -> f64 {
    let base = 10f64.powf(most.max(0.1).log10().floor());
    [1.0, 2.0, 5.0, 10.0].into_iter().map(|step| step * base).find(|top| *top >= most).unwrap_or(10.0 * base)
}

/// Un punto por partida, en orden. `top` es el tope del eje si se sabe. Devuelve el que se pulsa.
pub fn line(ui: &mut Ui, area: Rect, points: &[&Point], mean: Option<f64>, top: Option<f64>) -> Option<usize> {
    let response = ui.interact(area, ui.scope_id().with("grafica"), Sense::click());
    response.widget_info(|| {
        let all: Vec<_> = points.iter().map(|p| format!("{}: {}", p.label, p.shown)).collect();
        WidgetInfo::labeled(Role::Image, true, all.join(". "))
    });
    let painter = ui.painter();
    let most = points.iter().map(|p| p.value).chain(mean).fold(0.0, f64::max);
    let top = top.unwrap_or_else(|| ceiling(most));
    let plot = Rect::from_min_max(area.min + size(46.0, 12.0), area.max - size(14.0, 14.0));
    if points.is_empty() || !plot.is_positive() {
        return None;
    }
    let y = |value: f64| plot.bottom() - (value / top) as f32 * plot.height();
    let x = |i: usize| match points.len() {
        1 => plot.center().x,
        count => plot.left() + plot.width() * i as f32 / (count - 1) as f32,
    };
    for i in 0..=2 {
        let value = top * f64::from(i) / 2.0;
        painter.hline(
            plot.x_range(),
            y(value),
            Stroke::new(1.0, Color32::from_white_alpha(if i == 0 { 90 } else { 34 })),
        );
        let label = if top == 1.0 && mean.is_some_and(|m| m <= 1.0) && points[0].shown.ends_with('%') {
            tr!("{} %", format_args!("{:.0}", value * 100.0))
        } else if top < 10.0 {
            idiomas::decimal(value, 1)
        } else {
            format!("{value:.0}")
        };
        painter.text(pos2(plot.left() - 10.0, y(value)), Align2::RIGHT_CENTER, label, text(13.5), DIM);
    }
    if let (Some(mean), true) = (mean, points.len() > 1) {
        let dash = [pos2(plot.left(), y(mean)), pos2(plot.right(), y(mean))];
        painter.extend(Shape::dashed_line(&dash, Stroke::new(1.5, GOLD.gamma_multiply(0.8)), 6.0, 6.0));
    }
    let places: Vec<_> = points.iter().enumerate().map(|(i, point)| pos2(x(i), y(point.value))).collect();
    painter.line(places.clone(), Stroke::new(2.0, Color32::WHITE));
    // Con muchas partidas los puntos se tocarían.
    let gap = plot.width() / points.len() as f32;
    if gap > 9.0 {
        for place in &places {
            painter.circle_filled(*place, 4.0, Color32::WHITE);
        }
    }
    if let (Some(mean), true) = (mean, points.len() > 1) {
        let above = places.last().is_some_and(|last| last.y > y(mean));
        let (up, align) = if above { (-3.0, Align2::RIGHT_BOTTOM) } else { (3.0, Align2::RIGHT_TOP) };
        painter.text(pos2(plot.right(), y(mean) + up), align, t("media"), text(13.5), GOLD);
    }
    let pointer = response.hover_pos()?;
    let near = (0..points.len()).min_by(|a, b| (x(*a) - pointer.x).abs().total_cmp(&(x(*b) - pointer.x).abs()))?;
    painter.vline(x(near), plot.y_range(), Stroke::new(1.0, Color32::from_white_alpha(90)));
    painter.circle(places[near], 6.0, Color32::WHITE, Stroke::new(2.0, Color32::from_rgb(12, 18, 16)));
    note(painter, area, places[near], &points[near].shown, &points[near].label);
    response.on_hover_cursor(CursorIcon::PointingHand).clicked().then_some(near)
}

/// El valor de un punto, al lado y sin salirse.
fn note(painter: &Painter, area: Rect, at: Pos2, value: &str, label: &str) {
    let value = painter.layout_no_wrap(value.into(), strong(17.0), Color32::WHITE);
    let label = painter.layout_no_wrap(label.into(), text(14.5), QUIET);
    let body = size(value.size().x.max(label.size().x) + 24.0, value.size().y + label.size().y + 14.0);
    let left = if at.x + 14.0 + body.x > area.right() { at.x - 14.0 - body.x } else { at.x + 14.0 };
    let top = (at.y - body.y / 2.0).clamp(area.top(), (area.bottom() - body.y).max(area.top()));
    let rect = Rect::from_min_size(pos2(left.max(area.left()), top), body);
    painter.rect_filled(rect, 14.0, Color32::from_rgb(0x24, 0x2d, 0x2a));
    let under = value.size().y;
    painter.galley(rect.min + size(12.0, 7.0), value, Color32::WHITE);
    painter.galley(rect.min + size(12.0, 7.0 + under), label, QUIET);
}

/// Reparte cada casilla con sus vecinas: importa la zona, no el punto exacto.
fn soften(map: &Heatmap) -> Vec<f64> {
    let near = |at: usize, count: usize| at.saturating_sub(2)..(at + 3).min(count);
    let weight = |a: usize, b: usize| [6.0, 4.0, 1.0][a.abs_diff(b)];
    let cell = |i: usize| {
        let (x, y) = (i % map.columns, i / map.columns);
        let around = near(y, map.rows).flat_map(|b| near(x, map.columns).map(move |a| (a, b)));
        let (sum, all) = around.fold((0.0, 0.0), |(sum, all), (a, b)| {
            let weight = weight(x, a) * weight(y, b);
            (sum + map.cells[b * map.columns + a] * weight, all + weight)
        });
        sum / all
    };
    (0..map.cells.len()).map(cell).collect()
}

/// La imagen de un mapa de calor: un solo color, más fuerte donde más tiempo pasó.
pub fn heat_texture(ui: &Ui, map: &Heatmap) -> TextureHandle {
    let cells = soften(map);
    let most = cells.iter().copied().fold(0.0, f64::max).max(f64::MIN_POSITIVE);
    // Se realzan un poco las zonas de paso, para que no se vea solo donde esperó quieto.
    let color = |share: &f64| GOLD.gamma_multiply((share / most).powf(0.8) as f32 * 0.95);
    let image = ColorImage::new([map.columns, map.rows], cells.iter().map(color).collect());
    ui.ctx().load_texture("mapa-de-calor", image, TextureOptions::LINEAR)
}

/// El sitio de la cancha dentro de `area`, sin deformarla.
pub fn pitch(area: Rect, map: &Heatmap) -> Rect {
    let shape = (map.width / map.height) as f32;
    let shape = if shape.is_nan() { 2.0 } else { shape.clamp(0.4, 5.0) };
    let wide = area.width().min(area.height() * shape);
    Rect::from_center_size(area.center(), size(wide, wide / shape))
}

pub fn heat(painter: &Painter, field: Rect, map: &Heatmap, texture: &TextureHandle, stadium: &Stadium) {
    painter.rect_filled(field, 14.0, Color32::from_rgb(0x1f, 0x33, 0x25));
    let whole = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    painter.image(texture.id(), field, whole, Color32::WHITE);
    let line = Stroke::new(1.6, Color32::from_white_alpha(120));
    painter.rect_stroke(field, 14.0, line, StrokeKind::Middle);
    painter.vline(field.center().x, field.y_range(), line);
    let unit = field.width() / (2.0 * map.width) as f32;
    let radius = stadium.background.kickoff_radius as f32 * unit;
    if radius > 0.0 && radius < field.height() / 2.0 {
        painter.circle_stroke(field.center(), radius, line);
    }
    let inside = painter.with_clip_rect(field.expand(6.0).intersect(painter.clip_rect()));
    for goal in &stadium.goals {
        let ends = [goal.p0, goal.p1].map(|p| field.center() + size(p.x as f32, p.y as f32) * unit);
        if ends.iter().all(|end| end.is_finite()) {
            inside.line_segment(ends, Stroke::new(4.0, Color32::WHITE));
        }
    }
}

/// Parte del tiempo en el tercio propio, el medio y el del rival. `None` si no se sabe dónde ataca.
pub fn thirds(map: &Heatmap, stadium: &Stadium, team: Team) -> Option<[f64; 3]> {
    let own = stadium.goals.iter().find(|goal| goal.team == team)?;
    let middle = own.p0.x + own.p1.x;
    let mut parts = [0.0; 3];
    for (i, share) in map.cells.iter().enumerate() {
        parts[i % map.columns * 3 / map.columns] += share;
    }
    if middle > 0.0 {
        parts.reverse();
    }
    (middle != 0.0 && !middle.is_nan()).then_some(parts)
}

#[cfg(test)]
mod tests {
    use nucleo::stadium::{Goal, vec2};

    use super::*;

    #[test]
    fn el_eje_acaba_en_un_numero_redondo() {
        assert_eq!([0.0, 0.7, 1.0, 3.2, 12.0, 100.0].map(ceiling), [0.1, 1.0, 1.0, 5.0, 20.0, 100.0]);
    }

    #[test]
    fn los_tercios_dependen_de_donde_defiende() {
        let mut cells = vec![0.0; 24 * 2];
        (cells[0], cells[24 + 12], cells[23]) = (0.5, 0.3, 0.2);
        let map = Heatmap { columns: 24, rows: 2, cells, width: 400.0, height: 200.0 };
        let goal = |team, x| Goal { p0: vec2(x, -50.0), p1: vec2(x, 50.0), team };
        let mut stadium =
            Stadium { goals: vec![goal(Team::Red, -400.0), goal(Team::Blue, 400.0)], ..Stadium::default() };
        assert_eq!(thirds(&map, &stadium, Team::Red), Some([0.5, 0.3, 0.2]));
        assert_eq!(thirds(&map, &stadium, Team::Blue), Some([0.2, 0.3, 0.5]));
        stadium.goals.clear();
        assert_eq!(thirds(&map, &stadium, Team::Red), None);
    }

    #[test]
    fn la_cancha_cabe_aunque_el_mapa_sea_absurdo() {
        let area = Rect::from_min_size(pos2(0.0, 0.0), size(500.0, 300.0));
        for (width, height) in [(400.0, 200.0), (0.0, 0.0), (1e300, 1.0), (1.0, f64::INFINITY)] {
            let map = Heatmap { columns: 1, rows: 1, cells: vec![1.0], width, height };
            let field = pitch(area, &map);
            assert!(area.expand(0.1).contains_rect(field) && field.is_positive(), "{field:?}");
        }
    }
}
