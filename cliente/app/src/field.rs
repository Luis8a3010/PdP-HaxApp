//! Dibuja la cancha, los discos y los nombres.

use std::f32::consts::{FRAC_PI_2, TAU};

use egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2 as Size, pos2, vec2 as size};
use nucleo::{
    room::{Player, Room, TeamColors},
    stadium::{Background, Disc, Shape as Curve, Team, Vec2, vec2},
};

use crate::{
    chat::readable,
    classic,
    lettering::{write_name, write_number},
    look::{BLUE, Look, Mode, RED, Rgb},
    motion::{Rib, ribbons},
    skin::{self, Wardrobe, Worn},
};

pub mod depth;

/// Sin color, en el protocolo.
const TRANSPARENT: i32 = -1;
/// Lo que se separa del borde una flecha, en unidades del mapa.
const ARROW_MARGIN: f32 = 25.0;

pub fn rgb(color: i32) -> Color32 {
    let [_, r, g, b] = color.to_be_bytes();
    Color32::from_rgb(r, g, b)
}

pub fn opaque([r, g, b]: Rgb) -> Color32 {
    Color32::from_rgb(r, g, b)
}

pub fn team_color(look: &Look, team: Team) -> Color32 {
    match team {
        Team::Red => opaque(look.red),
        Team::Blue => opaque(look.blue),
        Team::Spectators => Color32::from_gray(190),
    }
}

/// Qué se ve y desde dónde.
pub struct Shot {
    pub camera: Vec2,
    /// Puntos de pantalla por unidad del mapa.
    pub scale: f32,
    /// Lo que no tapan el marcador ni el chat. Su centro es el de la cámara.
    pub clear: Rect,
}

/// Hay salas que no enseñan una partida, sino un menú: cada palabra es un jugador sin tamaño, puesto en su sitio.
/// Eso solo se lee visto desde arriba.
pub fn is_panel(room: &Room) -> bool {
    let Some(game) = &room.game else { return false };
    let sizes = room.players.iter().filter_map(|p| game.discs.get(p.disc?)).map(|disc| disc.radius);
    let (words, all) = sizes.fold((0, 0), |(words, all), radius| (words + usize::from(radius <= 0.0), all + 1));
    words >= 4 && words * 2 > all
}

/// Pasa de unidades del mapa a puntos de la pantalla.
struct View<'a> {
    painter: &'a Painter,
    shot: &'a Shot,
    /// En pausa casi no hay color.
    gray: bool,
    /// Con las medidas de HaxBall.
    classic: bool,
}

impl View<'_> {
    fn at(&self, pos: Vec2) -> Pos2 {
        let from_camera = pos - self.shot.camera;
        self.shot.clear.center() + size(from_camera.x as f32, from_camera.y as f32) * self.shot.scale
    }

    fn len(&self, value: f64) -> f32 {
        value as f32 * self.shot.scale
    }

    fn tone(&self, color: Color32) -> Color32 {
        if self.gray { classic::dull(color) } else { color }
    }

    fn stroke(&self, width: f32, color: Color32) -> Stroke {
        Stroke::new((width * self.shot.scale).max(1.0), self.tone(color))
    }

    /// El borde de un disco, mitad dentro y mitad fuera, como en HaxBall. `circle_stroke` lo pinta por fuera.
    fn rim(&self, center: Pos2, radius: f32, color: Color32) {
        let stroke = self.stroke(2.0, color);
        self.painter.circle_stroke(center, (radius - stroke.width / 2.0).max(0.0), stroke);
    }

    fn disc(&self, center: Pos2, radius: f32, color: Color32) {
        self.painter.circle_filled(center, radius, self.tone(color));
    }
}

/// `me` es tu jugador: lleva un aro. `wakes` son las estelas de las fakes.
#[allow(clippy::too_many_arguments)]
pub fn draw(
    painter: &Painter,
    room: &Room,
    me: i32,
    shot: &Shot,
    mode: Mode,
    look: &Look,
    wardrobe: &Wardrobe,
    wakes: &[Vec<Rib>],
) {
    let rect = painter.clip_rect();
    let gray = room.game.as_ref().is_some_and(|g| g.pause > 0);
    let view = View { painter, shot, gray, classic: mode == Mode::Classic };
    ground(&view, rect, &room.stadium.background, mode, look);
    for segment in room.stadium.segments.iter().filter(|s| s.visible) {
        let stroke = view.stroke(3.0, rgb(segment.color));
        match segment.shape {
            Curve::Straight { .. } => {
                painter.line_segment([view.at(segment.start), view.at(segment.end)], stroke);
            }
            Curve::Arc { center, radius, .. } => {
                let angle = |p: Vec2| ((p.y - center.y) as f32).atan2((p.x - center.x) as f32);
                let start = angle(segment.start);
                arc(&view, center, radius, start, (angle(segment.end) - start).rem_euclid(TAU), stroke);
            }
        }
    }
    let Some(game) = &room.game else { return };
    for joint in room.stadium.joints.iter().filter(|j| j.color != TRANSPARENT) {
        let [Some(a), Some(b)] = joint.discs.map(|i| game.discs.get(usize::from(i))) else { continue };
        painter.line_segment([view.at(a.pos), view.at(b.pos)], view.stroke(3.0, rgb(joint.color)));
    }
    let players = || game.discs.iter().filter_map(|d| Some((d, room.player(d.player?)?)));
    if look.arrows {
        let ball = game.discs.first().map(|d| (d.pos, rgb(d.color as i32)));
        for (pos, color) in ball.into_iter().chain(players().map(|(d, p)| (d.pos, team_color(look, p.team)))) {
            if let Some((at, angle)) = arrow(shot, view.at(pos)) {
                draw_arrow(&view, at, angle, color);
            }
        }
    }
    for (disc, player) in players().filter(|(d, _)| visible(&view, rect, d)) {
        if player.typing && look.typing && view.classic && !classic::bubble(painter, view.at(disc.pos), shot.scale) {
            bubble(&view, view.at(disc.pos) - size(0.0, view.len(28.0)));
        }
        draw_name(&view, disc, player, player.id == me, look);
    }
    if view.classic && let Some((disc, _)) = players().find(|(_, player)| player.id == me) {
        // Siempre del mismo tamaño, mida lo que mida la ficha.
        ring(&view, view.at(disc.pos), 23.5, look);
    }
    if !wakes.is_empty() {
        let flat = |at: Size| vec2(f64::from(at.x), f64::from(at.y));
        painter.add(Shape::mesh(ribbons(wakes, |at| view.at(flat(at)))));
    }
    for (disc, player) in players().filter(|(d, _)| visible(&view, rect, d)) {
        draw_player(&view, disc, player, &room.colors, player.id == me, look, wardrobe);
    }
    for disc in game.discs.iter().filter(|d| d.player.is_none() && visible(&view, rect, d)) {
        let (center, radius) = (view.at(disc.pos), view.len(disc.radius));
        if disc.color as i32 != TRANSPARENT {
            view.disc(center, radius, rgb(disc.color as i32));
        }
        // Sin relleno también se ve el borde: así señalan las salas un córner o un saque.
        if radius > 0.0 {
            view.rim(center, radius, Color32::BLACK);
        }
    }
}

fn visible(view: &View, rect: Rect, disc: &Disc) -> bool {
    let center = view.at(disc.pos);
    center.is_finite() && rect.expand(view.len(disc.radius) + 40.0).contains(center)
}

struct Colors {
    around: Color32,
    ground: Color32,
    lines: Color32,
}

fn colors(background: &Background, mode: Mode, look: &Look) -> Colors {
    let map = rgb(background.color);
    let (mut around, mut ground, lines) = match (background.kind, mode) {
        (1, Mode::Classic) => (map, rgb(0x718c5a), rgb(0xc7e6bd)),
        (1, Mode::Light) => (rgb(0x5d7a50), rgb(0x688a59), rgb(0xc3dcb8)),
        (1, Mode::Experimental) => (rgb(0x2f5a30), rgb(0x3c6f38), rgb(0xf3f8ee)),
        (2, _) => (rgb(0x434b59), rgb(0x535d6e), rgb(0xe9cc6e)),
        _ => (map, map, map),
    };
    if let (Some(grass), true) = (look.grass, background.kind != 2) {
        ground = opaque(grass);
        around = if background.kind == 1 { ground.lerp_to_gamma(Color32::BLACK, 0.12) } else { ground };
    }
    Colors { around, ground, lines }
}

fn ground(view: &View, rect: Rect, background: &Background, mode: Mode, look: &Look) {
    let Colors { around, ground, lines } = colors(background, mode, look);
    let painter = view.painter;
    let paint = if view.classic && look.grass.is_none() { classic::paint(painter.ctx()) } else { None };
    let origin = view.at(Vec2::default());
    let pave = |area: Rect, corner: f32, pair| {
        classic::pave(painter, area, corner, origin, view.shot.scale, pair, view.gray);
    };
    painter.rect_filled(rect, 0.0, view.tone(around));
    if let (Some(paint), 2) = (&paint, background.kind) {
        pave(rect, 0.0, &paint.yard);
    }
    if !matches!(background.kind, 1 | 2) || background.width <= 0.0 || background.height <= 0.0 {
        return;
    }
    let half = size(view.len(background.width), view.len(background.height));
    let center = view.at(Vec2::default());
    let field = Rect::from_center_size(center, half * 2.0);
    let corner = view.len(background.corner_radius).clamp(0.0, 255.0);
    let line = view.stroke(3.0, lines);
    let tiles = paint.as_ref().filter(|_| background.kind == 2 || look.stripes > 0.0);
    match tiles {
        Some(paint) => pave(field, corner, if background.kind == 1 { &paint.grass } else { &paint.rink }),
        None => _ = painter.rect_filled(field, corner, view.tone(ground)),
    }
    if background.kind == 1 && look.stripes > 0.0 && tiles.is_none() {
        let color = view.tone(Color32::from_white_alpha((look.stripes * 28.0) as u8));
        let step = look.stripe_width * view.shot.scale;
        for stripe in stripes(&outline(field, corner, rect), center, step, size(1.0, 1.0)) {
            painter.add(Shape::convex_polygon(stripe, color, Stroke::NONE));
        }
    }
    painter.rect_stroke(field, corner, line, StrokeKind::Middle);
    let radius = background.kickoff_radius;
    if background.kind == 1 {
        painter.vline(center.x, field.y_range(), line);
        if radius > 0.0 {
            painter.circle_stroke(center, view.len(radius), line);
        }
        return;
    }
    // Hockey: el centro a trazos y, en el color de cada equipo, su medio círculo y su línea de gol.
    let (dash, middle) = (15.0 * view.shot.scale, [pos2(center.x, field.top()), pos2(center.x, field.bottom())]);
    if dash > 1.0 && field.height() < 1e5 {
        painter.extend(Shape::dashed_line(&middle, line, dash, dash));
    }
    let behind = if background.goal_line < background.corner_radius { 0.0 } else { background.goal_line };
    for (side, color) in [(-1.0, 0xe18977), (1.0, 0x85acf3)] {
        let line = view.stroke(3.0, rgb(color));
        if radius > 0.0 {
            arc(view, Vec2::default(), radius, -FRAC_PI_2 * side, FRAC_PI_2 * 2.0, line);
        }
        if behind > 0.0 {
            painter.vline(center.x + side * (half.x - view.len(behind)), field.y_range(), line);
        }
    }
}

/// El trozo de cancha que se ve, como polígono y con sus esquinas redondas.
fn outline(field: Rect, corner: f32, seen: Rect) -> Vec<Pos2> {
    let corner = corner.min(field.width() / 2.0).min(field.height() / 2.0);
    let inner = field.shrink(corner);
    let corners = [inner.right_bottom(), inner.left_bottom(), inner.left_top(), inner.right_top()];
    let steps = if corner > 0.0 { 6 } else { 0 };
    let points = corners.into_iter().zip(0..4).flat_map(|(center, quarter)| {
        (0..=steps).map(move |i| {
            let part = if steps == 0 { 0.0 } else { i as f32 / steps as f32 };
            around(center, corner, (quarter as f32 + part) * FRAC_PI_2)
        })
    });
    let mut points: Vec<_> = points.collect();
    if !points.iter().all(|p| p.is_finite()) {
        return Vec::new();
    }
    for (side, limit) in [
        (size(1.0, 0.0), seen.right()),
        (size(-1.0, 0.0), -seen.left()),
        (size(0.0, 1.0), seen.bottom()),
        (size(0.0, -1.0), -seen.top()),
    ] {
        points = cut(&points, side, limit);
    }
    points
}

/// Se queda con la parte de un polígono convexo donde `p · side <= limit`.
fn cut(points: &[Pos2], side: Size, limit: f32) -> Vec<Pos2> {
    let over = |p: Pos2| p.to_vec2().dot(side) - limit;
    let mut kept = Vec::with_capacity(points.len() + 2);
    for (i, &a) in points.iter().enumerate() {
        let b = points[(i + 1) % points.len()];
        let (from, to) = (over(a), over(b));
        if from <= 0.0 {
            kept.push(a);
        }
        if (from < 0.0) != (to < 0.0) && from != to && from != 0.0 && to != 0.0 {
            kept.push(a + (b - a) * (from / (from - to)));
        }
    }
    kept
}

/// Una franja de cada dos, recortadas a la cancha. `step` es su ancho en la dirección `across`.
fn stripes(field: &[Pos2], origin: Pos2, step: f32, across: Size) -> Vec<Vec<Pos2>> {
    // Más finas que esto no se distinguen, y serían miles.
    if step < 3.0 || field.len() < 3 {
        return Vec::new();
    }
    let along = |p: &Pos2| p.to_vec2().dot(across);
    let origin = along(&origin);
    let first = field.iter().map(along).fold(f32::INFINITY, f32::min);
    let last = field.iter().map(along).fold(f32::NEG_INFINITY, f32::max);
    let first = ((first - origin) / (2.0 * step)).floor();
    let mut all = Vec::new();
    let mut from = origin + first * 2.0 * step;
    while from < last && all.len() < 2000 {
        let stripe = cut(&cut(field, across, from + step), -across, -from);
        if stripe.len() >= 3 {
            all.push(stripe);
        }
        from += 2.0 * step;
    }
    all
}

/// Dónde va la flecha de algo que está en `target`, y hacia dónde apunta. Nada si ya se ve.
fn arrow(shot: &Shot, target: Pos2) -> Option<(Pos2, f32)> {
    let inside = shot.clear.shrink(ARROW_MARGIN * shot.scale);
    if !target.is_finite() || inside.is_negative() {
        return None;
    }
    let at = inside.clamp(target);
    let away = target - at;
    (away.length() > 30.0 * shot.scale).then(|| (at, away.angle()))
}

fn draw_arrow(view: &View, at: Pos2, angle: f32, color: Color32) {
    let corners = [size(15.0, 0.0), size(0.0, 7.0), size(0.0, -7.0)];
    for (shift, color) in [(2.0, Color32::from_black_alpha(128)), (-2.0, view.tone(color))] {
        let points = corners.map(|c| {
            at + (size(shift, shift)
                + size(c.x * angle.cos() - c.y * angle.sin(), c.x * angle.sin() + c.y * angle.cos()))
                * view.shot.scale
        });
        view.painter.add(Shape::convex_polygon(points.to_vec(), color, Stroke::NONE));
    }
}

fn arc(view: &View, center: Vec2, radius: f64, start: f32, sweep: f32, stroke: Stroke) {
    let (center, radius) = (view.at(center), view.len(radius));
    // Un tramo por cada pocos puntos de pantalla: suficiente para que se vea redondo.
    let steps = (radius * sweep / 6.0).clamp(4.0, 128.0) as usize;
    let points = (0..=steps).map(|i| around(center, radius, start + sweep * i as f32 / steps as f32)).collect();
    view.painter.line(points, stroke);
}

fn around(center: Pos2, radius: f32, angle: f32) -> Pos2 {
    center + size(angle.cos(), angle.sin()) * radius
}

fn draw_name(view: &View, disc: &Disc, player: &Player, own: bool, look: &Look) {
    let center = view.at(disc.pos);
    if let Some(name) = &player.name
        && look.names
        && (look.own_name || !own)
    {
        if view.classic {
            let color = look.letters.name_color(team_color(look, player.team));
            return classic::name(view.painter, center, view.shot.scale, &readable(&name.to_string()), look, color);
        }
        let points = (look.name_size * view.shot.scale).clamp(9.0, 40.0);
        let below = center + size(0.0, view.len(disc.radius) + view.len(4.0));
        let color = look.letters.name_color(team_color(look, player.team));
        write_name(view.painter, below, points, &readable(&name.to_string()), &look.letters.name, color, false);
    }
}

impl Outfit<'_> {
    /// El número o el avatar, encima de la ficha.
    fn write(&self, painter: &Painter, at: Pos2, radius: f32, look: &Look, gray: bool) {
        let number = &look.letters.number;
        if let Some(worn) = &self.worn {
            write_number(painter, at, radius, &worn.letters, &worn.wear.ink(number), Color32::WHITE, gray);
        } else {
            write_number(painter, at, radius, &self.avatar, number, self.text, gray);
        }
    }
}

/// Lo que lleva puesto un jugador.
struct Outfit<'a> {
    /// El color de su equipo, que es el del borde y el del fondo.
    base: Color32,
    text: Color32,
    /// La camiseta de la sala, si la ha puesto y no se ve una skin encima.
    kit: Option<&'a TeamColors>,
    worn: Option<Worn<'a>>,
    avatar: String,
}

fn outfit<'a>(
    player: &Player,
    colors: &'a [TeamColors; 2],
    own: bool,
    look: &Look,
    wardrobe: &'a Wardrobe,
) -> Outfit<'a> {
    let team = &colors[usize::from(player.team == Team::Blue)];
    let (plain, avatar) = (plain(team, player.team, look), avatar(player, look));
    let worn = wardrobe.worn(player, own, !plain, &avatar);
    let (base, text) =
        if plain { (team_color(look, player.team), Color32::WHITE) } else { (rgb(team.stripes[0]), rgb(team.text)) };
    Outfit { base, text, kit: (!plain && worn.is_none()).then_some(team), worn, avatar }
}

/// La ficha de un jugador fuera de la cancha.
#[allow(clippy::too_many_arguments)]
pub fn badge(
    painter: &Painter,
    center: Pos2,
    radius: f32,
    player: &Player,
    colors: &[TeamColors; 2],
    own: bool,
    look: &Look,
    wardrobe: &Wardrobe,
) {
    let outfit = outfit(player, colors, own, look, wardrobe);
    if let Some(worn) = &outfit.worn {
        return skin::disc(painter, center, radius, outfit.base, worn, &look.letters.number);
    }
    painter.circle_filled(center, radius, outfit.base);
    for (points, color) in outfit.kit.into_iter().flat_map(|kit| slices(kit, |angle| around(center, radius, angle))) {
        painter.add(Shape::convex_polygon(points, color, Stroke::NONE));
    }
    painter.circle_stroke(center, radius, Stroke::new((radius * 0.1).max(1.5), Color32::BLACK));
    write_number(painter, center, radius * 0.94, &outfit.avatar, &look.letters.number, outfit.text, false);
}

fn draw_player(
    view: &View,
    disc: &Disc,
    player: &Player,
    colors: &[TeamColors; 2],
    own: bool,
    look: &Look,
    wardrobe: &Wardrobe,
) {
    let (center, radius) = (view.at(disc.pos), view.len(disc.radius));
    let painter = view.painter;
    if own && !view.classic {
        ring(view, center, disc.radius as f32 + 10.0, look);
    }
    let mut outfit = outfit(player, colors, own, look, wardrobe);
    if view.classic {
        outfit.text = view.tone(outfit.text);
    }
    match (&outfit.worn, outfit.kit) {
        (None, Some(team)) => kit(view, center, radius, team),
        _ => view.disc(center, radius, outfit.base),
    }
    if let Some(worn) = &outfit.worn {
        skin::face(painter, worn.wear, view.gray, |at| center + at * radius * skin::INNER);
    }
    // Blanco mientras puede dar; tras patear, la sala le hace esperar un momento.
    let ready = player.kick_cooldown <= 0 && player.kick_allowance >= 0;
    let edge = if player.kicking && ready && (view.classic || !view.gray) { Color32::WHITE } else { Color32::BLACK };
    // En el Clásico las letras pierden color como lo demás: las blancas se quedan blancas.
    outfit.write(painter, center, radius, look, view.gray && !view.classic);
    view.rim(center, radius, edge);
    if player.typing && look.typing && !view.classic {
        bubble(view, center - size(0.0, radius + view.len(16.0)));
    }
}

/// El aro que marca a tu jugador, de ese radio por dentro.
fn ring(view: &View, center: Pos2, radius: f32, look: &Look) {
    if look.ring > 0.0 {
        let color = Color32::from_white_alpha((look.ring * 255.0) as u8);
        view.painter.circle_stroke(center, radius * view.shot.scale, view.stroke(3.0, color));
    }
}

/// La sala no ha puesto camiseta: valen los colores de los ajustes.
fn plain(kit: &TeamColors, team: Team, look: &Look) -> bool {
    let usual = opaque(if team == Team::Blue { BLUE } else { RED });
    !look.room_colors || kit.stripes.is_empty() || matches!(kit.stripes[..], [one] if rgb(one) == usual)
}

/// Lo que lleva escrito el disco. Sin avatar, el orden en su equipo, como en HaxBall. Si aún no lo tiene, su
/// número: en una sala que lleva días abierta tiene cuatro cifras, y en el disco solo caben dos.
fn avatar(player: &Player, look: &Look) -> String {
    let avatar = player.room_avatar.as_ref().or(player.avatar.as_ref()).map(ToString::to_string);
    avatar.filter(|a| look.avatars && !a.trim().is_empty()).unwrap_or_else(|| {
        if player.spawn > 0 { player.spawn.to_string() } else { (player.id % 100).to_string() }
    })
}

/// El globo de quien está escribiendo.
fn bubble(view: &View, center: Pos2) {
    let unit = view.shot.scale.max(0.6);
    let body = Rect::from_center_size(center, size(26.0, 14.0) * unit);
    view.painter.rect_filled(body, 6.0 * unit, Color32::from_white_alpha(230));
    let tip = [size(-4.0, 6.5), size(4.0, 6.5), size(0.0, 11.0)].map(|p| center + p * unit);
    view.painter.add(Shape::convex_polygon(tip.to_vec(), Color32::from_white_alpha(230), Stroke::NONE));
    for x in [-7.0, 0.0, 7.0] {
        view.painter.circle_filled(center + size(x, 0.0) * unit, 1.9 * unit, Color32::from_gray(50));
    }
}

/// Reparte el disco en franjas iguales, giradas según el equipo.
fn kit(view: &View, center: Pos2, radius: f32, team: &TeamColors) {
    let count = team.stripes.len();
    if count == 1 {
        view.disc(center, radius, rgb(team.stripes[0]));
        return;
    }
    for (points, color) in slices(team, |angle| around(center, radius, angle)) {
        view.painter.add(Shape::convex_polygon(points, view.tone(color), Stroke::NONE));
    }
}

/// Las franjas de la camiseta. `edge` dice dónde queda cada ángulo del borde del disco.
fn slices(team: &TeamColors, edge: impl Fn(f32) -> Pos2) -> Vec<(Vec<Pos2>, Color32)> {
    let (count, turn) = (team.stripes.len(), f32::from(team.angle) * TAU / 256.0);
    let slice = |(i, &color): (usize, &i32)| {
        // Ángulos donde el borde del disco corta los dos lados de la franja.
        let cut = |i: usize| (1.0 - 2.0 * i as f32 / count as f32).clamp(-1.0, 1.0).acos();
        let (from, to) = (cut(i), cut(i + 1));
        let side = |sign: f32| (0..=8).map(move |k| sign * (from + (to - from) * k as f32 / 8.0));
        // El ángulo 0 mira a la derecha: la primera franja es la de la izquierda.
        let points = side(1.0).chain(side(-1.0).rev()).map(|a| edge(turn + TAU / 2.0 - a));
        (points.collect(), rgb(color))
    };
    team.stripes.iter().enumerate().map(slice).collect()
}

/// Una sala en juego con un disco transparente de radio 420, como la señal de un córner.
#[cfg(test)]
fn signal() -> Room {
    let mut room = Room::new("".into());
    room.apply(nucleo::event::Event { by: 0, action: nucleo::event::Action::StartGame }, &mut ());
    let game = room.game.as_mut().unwrap();
    let mut disc = game.discs[0].clone();
    (disc.pos, disc.radius, disc.color) = (Vec2::default(), 420.0, TRANSPARENT as _);
    game.discs.push(disc);
    room
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_numero_de_quien_no_tiene_avatar_cabe_en_el_disco() {
        let mut look = Look::new(Mode::Classic);
        look.avatars = true;
        let mut player = Player::default();
        player.id = 3756;
        assert_eq!(avatar(&player, &look), "56");
        player.id = 7;
        assert_eq!(avatar(&player, &look), "7");
        player.spawn = 3;
        assert_eq!(avatar(&player, &look), "3");
        player.avatar = Some("GK".into());
        assert_eq!(avatar(&player, &look), "GK");
    }

    #[test]
    fn un_menu_hecho_con_jugadores_se_mira_desde_arriba() {
        assert!(!is_panel(&Room::new("".into())));
        let mut room = signal();
        let mut game = room.game.take().unwrap();
        for (id, radius) in [(1, 15.0), (2, -1.0), (3, 0.0), (4, -1.0), (5, -1.0)] {
            let mut player = Player::default();
            (player.id, player.disc) = (id, Some(game.discs.len()));
            game.discs.push(Disc { radius, ..game.discs[0].clone() });
            room.players.push(player);
        }
        room.game = Some(game);
        assert!(is_panel(&room));
        // En una partida, aunque haya alguno escondido, no.
        room.game.as_mut().unwrap().discs.iter_mut().rev().take(3).for_each(|disc| disc.radius = 15.0);
        assert!(!is_panel(&room));
    }

    #[test]
    fn el_borde_ajustado_ocupa_mitad_dentro_y_mitad_fuera() {
        let clear = Rect::from_min_size(pos2(0.0, 0.0), size(1000.0, 1000.0));
        let shot = Shot { camera: Vec2::default(), scale: 1.0, clear };
        let input = egui::RawInput { screen_rect: Some(clear), ..Default::default() };
        let mut output = egui::Context::default().run_ui(input, |ui| {
            let look = Look::new(Mode::Classic);
            draw(ui.painter(), &signal(), 0, &shot, Mode::Classic, &look, &Wardrobe::default(), &[]);
        });
        output.textures_delta.clear();
        assert!(output.shapes.iter().any(|shape| {
            matches!(&shape.shape, Shape::Circle(c) if c.radius == 419.0 && c.stroke == Stroke::new(2.0, Color32::BLACK))
        }));
    }

    #[test]
    fn un_disco_sin_color_enseña_su_borde() {
        let room = signal();
        let clear = Rect::from_min_size(pos2(0.0, 0.0), size(1000.0, 1000.0));
        let shot = Shot { camera: Vec2::default(), scale: 1.0, clear };
        for mode in [Mode::Classic, Mode::Light] {
            let input = egui::RawInput { screen_rect: Some(clear), ..Default::default() };
            let mut output = egui::Context::default().run_ui(input, |ui| {
                draw(ui.painter(), &room, 0, &shot, mode, &Look::new(mode), &Wardrobe::default(), &[]);
            });
            output.textures_delta.clear();
            let signal = output.shapes.iter().find_map(|shape| match &shape.shape {
                Shape::Circle(circle) if circle.radius == 419.0 => Some(circle),
                _ => None,
            });
            let signal = signal.expect("no se dibuja");
            assert_eq!((signal.fill, signal.stroke.color), (Color32::TRANSPARENT, Color32::BLACK));
        }
    }

    const DIAGONAL: Size = size(1.0, 1.0);

    fn area(points: &[Pos2]) -> f32 {
        let next = points.iter().cycle().skip(1);
        points.iter().zip(next).map(|(a, b)| a.x * b.y - b.x * a.y).sum::<f32>().abs() / 2.0
    }

    #[test]
    fn los_colores_de_los_ajustes_valen_hasta_que_la_sala_pone_los_suyos() {
        let mut room = Room::new("".into());
        let look = Look::new(Mode::Classic);
        assert!(plain(&room.colors[0], Team::Red, &look) && plain(&room.colors[1], Team::Blue, &look));
        room.colors[0].stripes = vec![0x112233];
        assert!(!plain(&room.colors[0], Team::Red, &look));
        assert!(plain(&room.colors[0], Team::Red, &Look { room_colors: false, ..look.clone() }));
        room.colors[1].stripes = vec![0x5689e5, 0xffffff];
        assert!(!plain(&room.colors[1], Team::Blue, &look));
    }

    #[test]
    fn colores_del_protocolo() {
        assert_eq!(rgb(0x123456), Color32::from_rgb(0x12, 0x34, 0x56));
        assert_eq!(rgb(-1), Color32::WHITE);
    }

    #[test]
    fn las_franjas_llenan_media_cancha_y_no_se_salen() {
        let field = Rect::from_min_size(pos2(-300.0, -100.0), size(600.0, 200.0));
        let seen = Rect::from_min_size(pos2(-200.0, -500.0), size(1000.0, 1000.0));
        for corner in [0.0, 60.0] {
            let outline = outline(field, corner, seen);
            let stripes = stripes(&outline, pos2(0.0, 0.0), 20.0, DIAGONAL);
            let limit = field.intersect(seen).expand(0.01);
            assert!(stripes.iter().flatten().all(|p| limit.contains(*p)));
            let share = stripes.iter().map(|s| area(s)).sum::<f32>() / area(&outline);
            assert!((share - 0.5).abs() < 0.03, "{corner}: {share}");
        }
        assert!(area(&outline(field, 60.0, seen)) < area(&outline(field, 0.0, seen)));
    }

    #[test]
    fn un_cesped_imposible_no_dibuja_franjas_sin_fin() {
        let seen = Rect::from_min_size(pos2(0.0, 0.0), size(2000.0, 1000.0));
        let huge = Rect::from_center_size(seen.center(), size(1e9, 1e9));
        let outline_ = outline(huge, 0.0, seen);
        assert!(stripes(&outline_, seen.center(), 40.0, DIAGONAL).len() < 100);
        assert!(stripes(&outline_, seen.center(), 0.01, DIAGONAL).is_empty());
        let odd = Rect::from_center_size(seen.center(), size(f32::INFINITY, f32::NAN));
        assert!(stripes(&outline(odd, 0.0, seen), seen.center(), 40.0, DIAGONAL).is_empty());
        let away = Rect::from_min_size(pos2(5000.0, 0.0), size(100.0, 100.0));
        assert!(stripes(&outline(away, 0.0, seen), seen.center(), 40.0, DIAGONAL).is_empty());
    }

    #[test]
    fn las_flechas_apuntan_a_lo_que_no_se_ve() {
        let clear = Rect::from_min_size(pos2(0.0, 0.0), size(400.0, 200.0));
        let shot = Shot { camera: Vec2::default(), scale: 1.0, clear };
        assert_eq!(arrow(&shot, pos2(200.0, 100.0)), None);
        assert_eq!(arrow(&shot, pos2(395.0, 100.0)), None);
        assert_eq!(arrow(&shot, pos2(900.0, 100.0)), Some((pos2(375.0, 100.0), 0.0)));
        assert_eq!(arrow(&shot, pos2(f32::NAN, 100.0)), None);
        let tiny = Shot { clear: Rect::from_min_size(pos2(0.0, 0.0), size(10.0, 10.0)), ..shot };
        assert_eq!(arrow(&tiny, pos2(900.0, 100.0)), None);
    }
}
