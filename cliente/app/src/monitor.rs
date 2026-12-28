//! El monitor de conexión: ping, paquetes perdidos y cortes del último minuto.

use egui::{Align2, Color32, FontId, Painter, Rect, Sense, Stroke, Ui, pos2, vec2 as size};
use idiomas::{t, tr};
use red::link::{Monitor, Probe, WINDOW};

use crate::theme;

pub const SIZE: egui::Vec2 = size(360.0, 128.0);
const PING: Color32 = Color32::from_rgb(0x7f, 0xbd, 0xf5);
const LOST: Color32 = theme::GOLD;
const CUT: Color32 = theme::BAD;
/// Hasta dónde llega la escala, para que no cambie a cada momento.
const SCALES: [f64; 5] = [100.0, 200.0, 500.0, 1000.0, 2000.0];

/// Lo dibuja con la esquina de abajo a la izquierda en `corner`.
pub fn show(ui: &mut Ui, corner: egui::Pos2, monitor: &Monitor, ping: f64, own: bool) {
    let rect = Rect::from_min_size(corner - size(0.0, SIZE.y), SIZE);
    let painter = ui.painter().clone();
    painter.rect_filled(rect, 5.0, theme::BACKGROUND.gamma_multiply(0.88));
    let inside = rect.shrink2(size(10.0, 7.0));
    if own {
        let text = t("Es tu sala: para ti no hay red de por medio");
        painter.text(inside.center(), Align2::CENTER_CENTER, text, FontId::proportional(13.0), theme::QUIET);
        return;
    }
    summary(&painter, inside, monitor, ping);
    let plot = Rect::from_min_max(inside.min + size(0.0, 24.0), inside.max - size(30.0, 15.0));
    let top = scale(monitor);
    draw(&painter, plot, monitor, top);

    let pointer = ui.interact(plot, ui.scope_id().with("monitor"), Sense::hover()).hover_pos();
    if let Some((at, text)) = pointer.and_then(|pointer| nearest(monitor, plot, pointer.x)) {
        painter.vline(at, plot.y_range(), Stroke::new(1.0, theme::QUIET));
        let font = FontId::proportional(12.0);
        let galley = painter.layout_no_wrap(text, font, theme::TEXT);
        let left = (at + 6.0).min(plot.right() - galley.size().x);
        let label = Rect::from_min_size(pos2(left, plot.top() + 2.0), galley.size());
        painter.rect_filled(label.expand(3.0), 3.0, theme::DARK);
        painter.galley(label.min, galley, theme::TEXT);
    }
}

/// Lo que ocupan las barras de debajo del ping.
pub const BARS: egui::Vec2 = size(40.0, 32.0);

/// Una barra por medida, la última a la derecha. En rojo y enteras, las que no volvieron.
pub fn bars(painter: &Painter, area: Rect, monitor: &Monitor) {
    for (i, (_, probe)) in monitor.probes.iter().rev().take(BARS.x as usize).enumerate() {
        let (height, color) = bar(*probe);
        let corner = area.right_bottom() - size(i as f32, 0.0);
        painter.rect_filled(Rect::from_min_max(corner - size(1.0, height), corner), 0.0, color);
    }
}

/// Con 200 ms ya llega arriba.
fn bar(probe: Probe) -> (f32, Color32) {
    match probe {
        Probe::Answered(delay) => {
            (((delay / 200.0) as f32 * BARS.y).round().clamp(1.0, BARS.y), Color32::from_rgb(0x3d, 0xe8, 0x3d))
        }
        Probe::Lost => (BARS.y, Color32::from_rgb(0xff, 0x3b, 0x30)),
    }
}

/// Las cifras hacen también de leyenda.
fn summary(painter: &Painter, area: Rect, monitor: &Monitor, ping: f64) {
    let worst = monitor.worst().unwrap_or(ping);
    let cuts = match monitor.cuts.len() {
        0 => t("Sin cortes").into(),
        _ => tr!("Cortes {}", seconds(monitor.cut_time())),
    };
    let lost = monitor.lost().map_or_else(|| "–".into(), percent);
    let parts = [
        (size(10.0, 2.0), PING, tr!("Ping {} (máx. {})", format_args!("{:.0}", ping), format_args!("{:.0}", worst))),
        (size(3.0, 9.0), LOST, tr!("Perdidos {}", lost)),
        (size(9.0, 9.0), CUT.gamma_multiply(0.45), cuts),
    ];
    let mut at = area.left_top() + size(0.0, 8.0);
    for (mark, color, text) in parts {
        painter.rect_filled(Rect::from_center_size(at + size(5.0, 0.0), mark), 0.0, color);
        let font = FontId::proportional(12.5);
        at.x = painter.text(at + size(13.0, 0.0), Align2::LEFT_CENTER, text, font, theme::TEXT).right() + 11.0;
    }
}

fn draw(painter: &Painter, plot: Rect, monitor: &Monitor, top: f64) {
    let small = FontId::proportional(11.0);
    let height = |delay: f64| plot.bottom() - (delay / top).min(1.0) as f32 * plot.height();
    for part in [0.0, 0.5, 1.0] {
        let y = height(top * part);
        painter.hline(plot.x_range(), y, Stroke::new(1.0, Color32::from_white_alpha(28)));
        if part > 0.0 {
            let at = pos2(plot.right() + 5.0, y);
            painter.text(at, Align2::LEFT_CENTER, format!("{:.0}", top * part), small.clone(), theme::QUIET);
        }
    }
    for &(start, end) in &monitor.cuts {
        let left = across(plot, start);
        // Uno corto también tiene que verse.
        let right = across(plot, end).max(left + 2.0);
        painter.rect_filled(Rect::from_x_y_ranges(left..=right, plot.y_range()), 0.0, CUT.gamma_multiply(0.45));
    }
    let mut before = None;
    for &(ago, probe) in &monitor.probes {
        let x = across(plot, ago);
        before = match probe {
            Probe::Answered(delay) => {
                let here = pos2(x, height(delay));
                match before {
                    Some(before) => painter.line_segment([before, here], Stroke::new(2.0, PING)),
                    None => painter.circle_filled(here, 1.5, PING),
                };
                Some(here)
            }
            Probe::Lost => {
                painter.vline(x, plot.bottom() - 9.0..=plot.bottom(), Stroke::new(3.0, LOST));
                None
            }
        };
    }
    let y = plot.bottom() + 3.0;
    painter.text(pos2(plot.left(), y), Align2::LEFT_TOP, t("hace 1 min"), small.clone(), theme::QUIET);
    painter.text(pos2(plot.right(), y), Align2::RIGHT_TOP, t("ahora"), small, theme::QUIET);
}

fn across(plot: Rect, ago: f64) -> f32 {
    plot.right() - (ago / WINDOW).clamp(0.0, 1.0) as f32 * plot.width()
}

/// La medida que hay bajo el ratón: dónde está y qué dice.
fn nearest(monitor: &Monitor, plot: Rect, x: f32) -> Option<(f32, String)> {
    let far = |ago: f64| (across(plot, ago) - x).abs();
    let (ago, probe) = monitor.probes.iter().min_by(|a, b| far(a.0).total_cmp(&far(b.0)))?;
    let value = match probe {
        Probe::Answered(delay) => format!("{delay:.0} ms"),
        Probe::Lost => t("perdido").into(),
    };
    Some((across(plot, *ago), tr!("Hace {} s: {}", format_args!("{:.0}", ago / 1000.0), value)))
}

/// Un pico suelto no debe aplastar todo lo demás: se corta arriba, y la cifra dice hasta dónde llegó.
fn scale(monitor: &Monitor) -> f64 {
    let delays = monitor.probes.iter().filter_map(|(_, probe)| match probe {
        Probe::Answered(delay) => Some(*delay),
        Probe::Lost => None,
    });
    let mut delays: Vec<_> = delays.collect();
    delays.sort_by(f64::total_cmp);
    let usual = delays.get(delays.len() * 9 / 10).copied().unwrap_or_default();
    SCALES.into_iter().find(|&top| usual <= top).unwrap_or(SCALES[SCALES.len() - 1])
}

fn percent(part: f64) -> String {
    tr!("{} %", format_args!("{:.0}", part * 100.0))
}

fn seconds(ms: f64) -> String {
    format!("{} s", idiomas::decimal(ms / 1000.0, 1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_pico_suelto_no_cambia_la_escala() {
        let with = |delays: &[f64]| {
            let probes = delays.iter().map(|delay| (0.0, Probe::Answered(*delay))).collect();
            scale(&Monitor { probes, cuts: Vec::new() })
        };
        let mut delays = vec![40.0; 30];
        assert_eq!((with(&[]), with(&delays)), (100.0, 100.0));
        delays.extend([900.0, 2500.0]);
        assert_eq!(with(&delays), 100.0);
        delays.extend([900.0; 10]);
        assert_eq!(with(&delays), 1000.0);
        assert_eq!(with(&[99_999.0]), 2000.0);
    }

    #[test]
    fn el_raton_cuenta_la_medida_mas_cercana() {
        let plot = Rect::from_min_size(pos2(100.0, 0.0), size(600.0, 50.0));
        let monitor =
            Monitor { probes: vec![(50_000.0, Probe::Lost), (10_000.0, Probe::Answered(34.4))], cuts: Vec::new() };
        assert_eq!(nearest(&monitor, plot, 230.0), Some((200.0, "Hace 50 s: perdido".into())));
        assert_eq!(nearest(&monitor, plot, 690.0), Some((600.0, "Hace 10 s: 34 ms".into())));
        assert_eq!(nearest(&Monitor::default(), plot, 1.0), None);
    }

    #[test]
    fn las_barras_crecen_con_el_ping_sin_salirse() {
        assert_eq!([0.0, 50.0, 200.0, 9000.0].map(|ms| bar(Probe::Answered(ms)).0), [1.0, 8.0, 32.0, 32.0]);
        assert_eq!(bar(Probe::Lost).0, 32.0);
        assert_ne!(bar(Probe::Lost).1, bar(Probe::Answered(9000.0)).1);
    }

    #[test]
    fn los_segundos_se_escriben_con_coma() {
        assert_eq!((seconds(1840.0), percent(0.034)), ("1,8 s".into(), "3 %".into()));
    }
}
