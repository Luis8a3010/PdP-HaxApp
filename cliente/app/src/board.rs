//! Los marcadores. Cada uno es una lista de celdas: aquí no hay imágenes ni logotipos de nadie.

use idiomas::{t, tr};
use std::sync::Arc;

use egui::{
    Align2, Color32, CornerRadius, FontId, Galley, Painter, Pos2, Rect, Shape, Stroke, Vec2 as Size, pos2, vec2 as size,
};
use serde_json::{Value, json};

use crate::{
    clean::{self, INK},
    lettering::Face,
    look::Rgb,
    settings::{flag, limited, number},
};

pub const MAX_NAME: usize = 8;
pub const SIZE: std::ops::RangeInclusive<f32> = 0.6..=1.5;
pub const NAMES: [&str; 2] = ["ROJ", "AZU"];
/// Lo que se separa de los bordes.
const MARGIN: f32 = 16.0;
const TOP: f32 = 14.0;
/// Lo que ocupa el botón Menú, arriba a la derecha.
const MENU: f32 = 78.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Style {
    /// El de cada modo gráfico.
    Original,
    Central,
    Champions,
    Europa,
    Conference,
    Premier,
    PremierTv,
    EnglishCup,
    English,
    Scotland,
    LaLiga,
    SerieA,
    Bundesliga,
    Ligue1,
    Portugal,
    Eredivisie,
    LigaMx,
    Mls,
}

pub const STYLES: [(Style, &str, &str); 18] = [
    (Style::Original, "original", "Por defecto"),
    (Style::Central, "central", "Central"),
    (Style::Champions, "champions", "Estilo Champions"),
    (Style::Premier, "premier", "Estilo Premier"),
    (Style::LaLiga, "laliga", "Estilo LaLiga"),
    (Style::SerieA, "serie_a", "Estilo Serie A"),
    (Style::Bundesliga, "bundesliga", "Estilo Bundesliga"),
    (Style::Ligue1, "ligue_1", "Estilo Ligue 1"),
    (Style::LigaMx, "liga_mx", "Estilo Liga MX"),
    (Style::Mls, "mls", "Estilo MLS"),
    (Style::Europa, "europa", "Estilo Europa League"),
    (Style::Conference, "conference", "Estilo Conference"),
    (Style::PremierTv, "premier_tv", "Estilo Premier TV"),
    (Style::EnglishCup, "copa_inglesa", "Estilo Copa inglesa"),
    (Style::English, "ascenso", "Estilo Ascenso inglés"),
    (Style::Scotland, "escocia", "Estilo Escocia"),
    (Style::Portugal, "portugal", "Estilo Portugal"),
    (Style::Eredivisie, "eredivisie", "Estilo Eredivisie"),
];

impl Style {
    pub fn name(self) -> &'static str {
        STYLES.iter().find(|(style, ..)| *style == self).map_or("", |(.., name)| t(name))
    }

    pub fn is_league(self) -> bool {
        !matches!(self, Self::Original | Self::Central)
    }

    /// El fondo del aviso de gol.
    fn dark(self) -> Color32 {
        hex(match self {
            Self::Original | Self::Central => 0x14181a,
            Self::Champions => 0x1a0c7e,
            Self::Europa => 0x26262a,
            Self::Conference => 0x1c1c1f,
            Self::Premier => 0x37003c,
            Self::PremierTv => 0x111111,
            Self::EnglishCup => 0x8c0f18,
            Self::English => 0x12206b,
            Self::Scotland => 0x221c22,
            Self::LaLiga => 0x0b1424,
            Self::SerieA => 0x12275f,
            Self::Bundesliga => 0x4a4a4d,
            Self::Ligue1 => 0x28282b,
            Self::Portugal => 0x0e2a5c,
            Self::Eredivisie => 0x3c3c3c,
            Self::LigaMx => 0x17191d,
            Self::Mls => 0x3a3d42,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    Left,
    Center,
    Right,
}

pub const PLACES: [(Place, &str, &str); 3] = [
    (Place::Left, "izquierda", "Izquierda"),
    (Place::Center, "centro", "Centro"),
    (Place::Right, "derecha", "Derecha"),
];

/// Lo que se elige del marcador.
#[derive(Debug, Clone, PartialEq)]
pub struct Board {
    pub style: Style,
    /// Vacíos son los de siempre.
    pub names: [String; 2],
    /// Sin color propio, el del equipo.
    pub colors: [Option<Rgb>; 2],
    pub place: Place,
    pub size: f32,
    /// Avisar de los goles.
    pub announce: bool,
    /// El reloj cuenta hacia atrás.
    pub time_left: bool,
    /// La letra, menos en el de siempre.
    pub face: Face,
}

impl Default for Board {
    fn default() -> Self {
        Self {
            style: Style::Original,
            names: Default::default(),
            colors: [None; 2],
            place: Place::Center,
            size: 1.0,
            announce: true,
            time_left: false,
            face: Face::Usual,
        }
    }
}

impl Board {
    pub fn read(value: &Value) -> Self {
        let mut board = Self::default();
        if let Some((style, ..)) = STYLES.iter().find(|(_, key, _)| value["estilo"] == *key) {
            board.style = *style;
        }
        if let Some((place, ..)) = PLACES.iter().find(|(_, key, _)| value["sitio"] == *key) {
            board.place = *place;
        }
        for i in 0..2 {
            board.names[i] = limited(value["nombres"][i].as_str().unwrap_or_default(), MAX_NAME);
            board.colors[i] = serde_json::from_value(value["colores"][i].clone()).ok();
        }
        number(&value["tamano"], &mut board.size, &SIZE);
        flag(&value["anunciar_goles"], &mut board.announce);
        flag(&value["tiempo_que_queda"], &mut board.time_left);
        board.face = Face::read(&value["letra"]);
        board
    }

    pub fn write(&self) -> Value {
        json!({
            "estilo": STYLES.iter().find(|(style, ..)| *style == self.style).map(|(_, key, _)| *key),
            "sitio": PLACES.iter().find(|(place, ..)| *place == self.place).map(|(_, key, _)| *key),
            "nombres": self.names,
            "colores": self.colors,
            "tamano": self.size,
            "anunciar_goles": self.announce,
            "tiempo_que_queda": self.time_left,
            "letra": self.face.key(),
        })
    }

    pub fn name(&self, team: usize) -> &str {
        let name = self.names[team].trim();
        if name.is_empty() { t(NAMES[team]) } else { name }
    }

    /// Los colores, con los del equipo donde no se ha elegido otro.
    pub fn paints(&self, teams: [Color32; 2]) -> [Color32; 2] {
        [0, 1].map(|i| self.colors[i].map_or(teams[i], |[r, g, b]| Color32::from_rgb(r, g, b)))
    }
}

fn hex(color: u32) -> Color32 {
    let [_, r, g, b] = color.to_be_bytes();
    Color32::from_rgb(r, g, b)
}

fn luminance(color: Color32) -> f32 {
    let [r, g, b, _] = egui::Rgba::from(color).to_array();
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

/// Cuánto se distinguen dos colores, de 1 a 21.
fn contrast(a: Color32, b: Color32) -> f32 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// Blanco mientras se lea bien sobre ese color.
pub fn over(back: Color32) -> Color32 {
    if contrast(back, Color32::WHITE) >= 3.0 { Color32::WHITE } else { INK }
}

/// Lo que se escribe en una celda.
#[derive(Debug, Clone, Copy, PartialEq)]
enum What {
    Name(usize),
    Goals(usize),
    /// Los dos juntos, con un guion.
    Both,
    Clock,
    Title,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Kind {
    Fill { color: Color32, round: CornerRadius, slant: bool },
    Text { what: What, points: f32, color: Color32, own: bool },
    Ball(Color32),
    Cup,
}

#[derive(Debug, Clone)]
struct Part {
    rect: Rect,
    kind: Kind,
}

/// Un trozo de marcador, en puntos a tamaño normal.
#[derive(Debug, Clone)]
struct Piece {
    size: Size,
    parts: Vec<Part>,
}

const HIGH: f32 = 46.0;
const WHITE: Color32 = Color32::WHITE;

fn space(width: f32, height: f32) -> Piece {
    Piece { size: size(width, height), parts: Vec::new() }
}

fn cell(width: f32, height: f32, color: Color32) -> Piece {
    space(width, height).with(Kind::Fill { color, round: CornerRadius::ZERO, slant: false })
}

/// Una celda de alto normal con su texto.
fn label(what: What, width: f32, back: Color32, color: Color32, points: f32) -> Piece {
    cell(width, HIGH, back).text(what, points, color)
}

fn ball(back: Color32, width: f32, height: f32) -> Piece {
    cell(width, height, back).with(Kind::Ball(WHITE))
}

impl Piece {
    fn with(mut self, kind: Kind) -> Self {
        self.parts.push(Part { rect: Rect::from_min_size(Pos2::ZERO, self.size), kind });
        self
    }

    fn text(self, what: What, points: f32, color: Color32) -> Self {
        self.with(Kind::Text { what, points, color, own: false })
    }

    /// Con las letras del programa en vez de las estrechas.
    fn own(mut self) -> Self {
        for part in &mut self.parts {
            if let Kind::Text { own, .. } = &mut part.kind {
                *own = true;
            }
        }
        self
    }

    fn slanted(mut self) -> Self {
        for part in &mut self.parts {
            if let Kind::Fill { slant, .. } = &mut part.kind {
                *slant = true;
            }
        }
        self
    }

    fn rounded(mut self, corners: CornerRadius) -> Self {
        for part in &mut self.parts {
            if let Kind::Fill { round, .. } = &mut part.kind {
                *round = corners;
            }
        }
        self
    }

    fn put(&mut self, piece: Piece, at: Size) {
        self.size = self.size.max(at + piece.size);
        self.parts.extend(piece.parts.into_iter().map(|part| Part { rect: part.rect.translate(at), ..part }));
    }
}

fn row(pieces: impl IntoIterator<Item = Piece>) -> Piece {
    let mut all = space(0.0, 0.0);
    for piece in pieces {
        all.put(piece, size(all.size.x, 0.0));
    }
    all
}

fn col(pieces: impl IntoIterator<Item = Piece>) -> Piece {
    let mut all = space(0.0, 0.0);
    for piece in pieces {
        all.put(piece, size(0.0, all.size.y));
    }
    all
}

fn build(style: Style, [red, blue]: [Color32; 2]) -> Piece {
    use What::{Both, Clock, Goals, Name, Title};
    let team = |i: usize, width, points| {
        let color = [red, blue][i];
        label(Name(i), width, color, over(color), points)
    };
    let bar = |color, height, width| cell(width, height, color);
    let black = Color32::BLACK;
    match style {
        Style::Original | Style::Central => {
            let (dark, line) = (hex(0x14181a), hex(0xb9bfbc));
            let left = CornerRadius { nw: 10, sw: 10, ..CornerRadius::ZERO };
            let right = CornerRadius { ne: 10, se: 10, ..CornerRadius::ZERO };
            row([
                bar(red, HIGH, 7.0).rounded(left),
                label(Name(0), 82.0, dark, WHITE, 22.0),
                label(Goals(0), 46.0, WHITE, dark, 26.0),
                bar(line, HIGH, 1.0),
                label(Goals(1), 46.0, WHITE, dark, 26.0),
                label(Name(1), 82.0, dark, WHITE, 22.0),
                bar(blue, HIGH, 7.0),
                label(Clock, 84.0, hex(0x2b3134), WHITE, 19.0).rounded(right),
            ])
            .own()
        }
        Style::Champions => {
            let (name, goals) = (hex(0x23129c), hex(0x1a0c7e));
            row([
                ball(hex(0x1557ff), HIGH, HIGH),
                label(Clock, 92.0, WHITE, hex(0x0d1240), 24.0),
                bar(red, HIGH, 7.0),
                label(Name(0), 80.0, name, WHITE, 26.0),
                label(Goals(0), 44.0, goals, WHITE, 26.0),
                label(Goals(1), 44.0, goals, WHITE, 26.0),
                label(Name(1), 80.0, name, WHITE, 26.0),
                bar(blue, HIGH, 7.0),
            ])
        }
        Style::Europa => {
            let dark = hex(0x26262a);
            row([
                ball(hex(0xff7a1a), HIGH, HIGH),
                label(Clock, 92.0, black, WHITE, 22.0),
                label(Name(0), 80.0, dark, WHITE, 26.0),
                bar(red, HIGH, 7.0),
                label(Goals(0), 44.0, WHITE, black, 26.0),
                bar(hex(0x999999), HIGH, 2.0),
                label(Goals(1), 44.0, WHITE, black, 26.0),
                bar(blue, HIGH, 7.0),
                label(Name(1), 80.0, dark, WHITE, 26.0),
            ])
        }
        Style::Conference => {
            let (dark, name) = (hex(0x1c1c1f), hex(0x3a3a3e));
            row([
                ball(dark, HIGH, HIGH),
                col([cell(92.0, 42.0, dark).text(Clock, 22.0, WHITE), cell(92.0, 4.0, hex(0x20d060))]),
                label(Name(0), 80.0, name, WHITE, 26.0),
                bar(red, HIGH, 7.0),
                label(Goals(0), 44.0, WHITE, black, 26.0),
                bar(hex(0x999999), HIGH, 2.0),
                label(Goals(1), 44.0, WHITE, black, 26.0),
                bar(blue, HIGH, 7.0),
                label(Name(1), 80.0, name, WHITE, 26.0),
            ])
        }
        Style::Premier => {
            let (dark, light) = (hex(0x37003c), hex(0xebe6ef));
            let mut all = row([
                team(0, 96.0, 26.0),
                label(Goals(0), 56.0, light, dark, 34.0),
                ball(dark, 50.0, HIGH),
                label(Goals(1), 56.0, light, dark, 34.0),
                team(1, 96.0, 26.0),
            ]);
            all.put(cell(100.0, 30.0, dark).text(Clock, 19.0, WHITE), size(127.0, HIGH));
            all
        }
        Style::PremierTv => {
            let mut all = space(0.0, 0.0);
            all.put(cell(226.0, 24.0, black).text(Title, 15.0, WHITE), Size::ZERO);
            let goals = |i: usize| label(Goals(i), 48.0, [red, blue][i], over([red, blue][i]), 32.0);
            let below = row([
                ball(red, HIGH, HIGH),
                team(0, 80.0, 26.0),
                goals(0),
                bar(WHITE, HIGH, 2.0),
                goals(1),
                team(1, 80.0, 26.0),
                ball(blue, HIGH, HIGH),
                label(Clock, 88.0, hex(0xf1f1f1), hex(0x111111), 22.0),
            ]);
            all.put(below, size(0.0, 24.0));
            all
        }
        Style::EnglishCup => {
            let (light, dark, goals) = (hex(0xefeaea), hex(0x5c0d12), hex(0xb3121d));
            let mut all = space(0.0, 0.0);
            let below = row([
                label(Name(0), 80.0, light, dark, 26.0),
                label(Goals(0), 48.0, goals, WHITE, 26.0),
                space(84.0, HIGH),
                label(Goals(1), 48.0, goals, WHITE, 26.0),
                label(Name(1), 80.0, light, dark, 26.0),
            ]);
            all.put(below, size(0.0, 28.0));
            all.put(space(84.0, 52.0).with(Kind::Cup), size(128.0, 0.0));
            all.put(cell(84.0, 30.0, goals).text(Clock, 18.0, WHITE), size(128.0, 52.0));
            all
        }
        Style::English => {
            let line = hex(0xd8d8d8);
            let middle = row([
                team(0, 80.0, 26.0),
                label(Both, 84.0, WHITE, hex(0x12206b), 26.0),
                team(1, 80.0, 26.0),
                label(Clock, 92.0, hex(0xf4f4f4), hex(0x111111), 24.0),
            ]);
            col([cell(336.0, 3.0, line), middle, cell(336.0, 3.0, line)])
        }
        Style::Scotland => {
            let dark = hex(0x221c22);
            row([
                ball(hex(0x9aa3aa), HIGH, HIGH),
                team(0, 80.0, 26.0),
                label(Goals(0), 42.0, dark, WHITE, 26.0),
                label(Goals(1), 42.0, dark, WHITE, 26.0),
                team(1, 80.0, 26.0),
                label(Clock, 88.0, dark, WHITE, 22.0),
            ])
        }
        Style::LaLiga => {
            let (dark, light) = (hex(0x0b1424), hex(0xe8ebee));
            let goals = |i| cell(58.0, 47.0, light).text(Goals(i), 36.0, dark);
            row([
                col([ball(hex(0xff4b44), 86.0, 50.0), label(Clock, 86.0, WHITE, dark, 24.0)]),
                col([0, 1].map(|i| cell(78.0, 48.0, dark).text(Name(i), 26.0, WHITE))),
                col([bar(red, 48.0, 7.0), bar(blue, 48.0, 7.0)]),
                col([goals(0), cell(58.0, 2.0, dark), goals(1)]),
            ])
        }
        Style::SerieA => {
            let (name, dark) = (hex(0x12275f), hex(0x0c1b45));
            row([
                ball(hex(0x0a63ff), 58.0, HIGH).slanted(),
                label(Clock, 94.0, WHITE, dark, 24.0).slanted(),
                bar(red, HIGH, 7.0).slanted(),
                label(Name(0), 86.0, name, WHITE, 26.0).slanted(),
                label(Both, 78.0, WHITE, dark, 28.0).slanted(),
                label(Name(1), 86.0, name, WHITE, 26.0).slanted(),
                bar(blue, HIGH, 7.0).slanted(),
            ])
        }
        Style::Bundesliga => {
            let ink = over(red);
            row([
                col([
                    cell(88.0, 34.0, hex(0x4a4a4d)).text(Clock, 22.0, WHITE),
                    cell(88.0, 72.0, hex(0xd8d8d8)).with(Kind::Ball(WHITE)),
                ]),
                col([cell(78.0, 34.0, red).text(Name(0), 22.0, ink), cell(78.0, 72.0, red).text(Goals(0), 54.0, ink)]),
                col([
                    cell(78.0, 34.0, WHITE).text(Name(1), 22.0, hex(0x111111)),
                    cell(78.0, 66.0, WHITE).text(Goals(1), 54.0, hex(0x111111)),
                    cell(78.0, 6.0, blue),
                ]),
            ])
        }
        Style::Ligue1 => {
            let line = |i: usize, dark: Color32, color| {
                row([
                    cell(94.0, 51.0, dark).text(Name(i), 26.0, WHITE),
                    cell(46.0, 51.0, dark).text(Goals(i), 26.0, WHITE),
                    bar(color, 51.0, 7.0),
                ])
            };
            row([
                col([ball(hex(0x1469ff), 84.0, 70.0), cell(84.0, 32.0, WHITE).text(Clock, 22.0, hex(0x111111))]),
                col([line(0, hex(0x28282b), red), line(1, hex(0x1d1d20), blue)]),
            ])
        }
        Style::Portugal => {
            let (dark, corner) = (hex(0x0e2a5c), CornerRadius { ne: 12, ..CornerRadius::ZERO });
            let mut all = row([
                ball(WHITE, 84.0, 98.0),
                col([bar(red, 48.0, 7.0), cell(7.0, 2.0, dark), bar(blue, 48.0, 7.0)]),
                col([
                    cell(92.0, 48.0, dark).text(Name(0), 26.0, WHITE),
                    cell(92.0, 2.0, WHITE),
                    cell(92.0, 48.0, dark).text(Name(1), 26.0, WHITE),
                ]),
                col([
                    cell(50.0, 48.0, WHITE).text(Goals(0), 30.0, dark).rounded(corner),
                    cell(50.0, 50.0, hex(0xe9eef7)).text(Goals(1), 30.0, dark),
                ]),
            ]);
            all.put(cell(74.0, 34.0, hex(0xa52c1b)).text(Clock, 20.0, WHITE), size(233.0, 64.0));
            all
        }
        Style::Eredivisie => {
            let ink = hex(0x111111);
            let mut clock = space(0.0, 0.0);
            clock.put(cell(88.0, HIGH, hex(0x3c3c3c)), Size::ZERO);
            clock.put(cell(78.0, 36.0, WHITE).text(Clock, 22.0, ink), size(5.0, 5.0));
            row([
                team(0, 80.0, 26.0),
                label(Goals(0), 46.0, hex(0xe9e9e9), ink, 26.0),
                label(Goals(1), 46.0, hex(0xcfcfcf), ink, 26.0),
                team(1, 80.0, 26.0),
                space(8.0, HIGH),
                clock,
            ])
        }
        Style::LigaMx => {
            let dark = hex(0x17191d);
            let goals = |i: usize| label(Goals(i), 42.0, [red, blue][i], over([red, blue][i]), 26.0);
            let below = row([
                ball(dark, 42.0, HIGH),
                team(0, 86.0, 26.0),
                goals(0),
                bar(dark, HIGH, 4.0),
                team(1, 86.0, 26.0),
                goals(1),
                label(Clock, 86.0, dark, WHITE, 22.0),
            ]);
            col([cell(below.size.x, 27.0, dark).text(Title, 16.0, WHITE), below])
        }
        Style::Mls => {
            let (light, ink) = (hex(0xdfe1e4), hex(0x15171a));
            row([
                label(Clock, 88.0, hex(0x3a3d42), WHITE, 21.0),
                bar(red, HIGH, 12.0),
                label(Name(0), 84.0, light, ink, 24.0),
                label(Goals(0), 42.0, light, ink, 26.0),
                bar(hex(0x8d9196), HIGH, 2.0),
                label(Goals(1), 42.0, light, ink, 26.0),
                label(Name(1), 84.0, light, ink, 24.0),
                bar(blue, HIGH, 12.0),
            ])
        }
    }
}

/// Cómo se ve el reloj.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Tick {
    Normal,
    Alarm,
    Extra,
}

/// Lo que cuenta el marcador en este momento.
pub struct Facts<'a> {
    pub goals: [i32; 2],
    pub clock: String,
    pub tick: Tick,
    /// El nombre de la sala.
    pub title: &'a str,
}

pub fn natural(style: Style) -> Size {
    build(style, [Color32::RED, Color32::BLUE]).size
}

/// Dónde va un marcador de ese tamaño y cuánto se agranda, sin salirse ni tapar el botón Menú.
fn place(area: Rect, natural: Size, board: &Board) -> (Pos2, f32) {
    let free = match board.place {
        Place::Center => area.width() - 2.0 * (MENU + MARGIN),
        Place::Left | Place::Right => area.width() - MENU - 3.0 * MARGIN,
    };
    let scale = board.size.min(free.max(40.0) / natural.x);
    let width = natural.x * scale;
    let left = match board.place {
        Place::Left => area.left() + MARGIN,
        Place::Center => area.center().x - width / 2.0,
        Place::Right => area.right() - MENU - MARGIN - width,
    };
    (pos2(left, area.top() + TOP), scale)
}

/// Dibuja el marcador en su sitio. Devuelve lo que ocupa y a qué escala.
pub fn show(painter: &Painter, area: Rect, board: &Board, teams: [Color32; 2], facts: &Facts) -> (Rect, f32) {
    let (at, scale) = place(area, natural(board.style), board);
    (draw(painter, at, scale, board.style, board, teams, facts), scale)
}

pub fn draw(
    painter: &Painter,
    at: Pos2,
    scale: f32,
    style: Style,
    board: &Board,
    teams: [Color32; 2],
    facts: &Facts,
) -> Rect {
    let piece = build(style, board.paints(teams));
    let place = |rect: Rect| Rect::from_min_size(at + rect.min.to_vec2() * scale, rect.size() * scale);
    let fills = || {
        piece.parts.iter().filter_map(|part| match part.kind {
            Kind::Fill { color, round, slant } => Some((place(part.rect), color, round * scale, slant)),
            _ => None,
        })
    };
    for (rect, _, round, _) in fills() {
        let shadow = egui::Shadow { offset: [0, 3], blur: 9, spread: 0, color: Color32::from_black_alpha(48) };
        painter.add(shadow.as_shape(rect, round));
    }
    for (rect, color, round, slant) in fills() {
        if slant {
            let lean = rect.height() * 0.125;
            // Un punto de más: entre dos celdas inclinadas no asoma la cancha.
            let points = [
                rect.left_top() + size(lean, 0.0),
                rect.right_top() + size(lean + 1.0, 0.0),
                rect.right_bottom() + size(1.0 - lean, 0.0),
                rect.left_bottom() - size(lean, 0.0),
            ];
            painter.add(Shape::convex_polygon(points.to_vec(), color, Stroke::NONE));
        } else {
            painter.rect_filled(rect, round, color);
        }
    }
    for part in &piece.parts {
        let rect = place(part.rect);
        match part.kind {
            Kind::Fill { .. } => {}
            Kind::Ball(color) => draw_ball(painter, rect.center(), rect.size().min_elem() * 0.29, color),
            Kind::Cup => draw_cup(painter, rect.min, scale),
            Kind::Text { what, points, color, own } => {
                let text = match what {
                    What::Name(team) => board.name(team).to_owned(),
                    What::Goals(team) => facts.goals[team].to_string(),
                    What::Both => format!("{}-{}", facts.goals[0], facts.goals[1]),
                    What::Clock => facts.clock.clone(),
                    What::Title => facts.title.to_owned(),
                };
                let color = if what == What::Clock { ticking(color, facts.tick) } else { color };
                let usual = |points| if own { clean::strong(points) } else { clean::narrow(points) };
                let font = |points| board.face.font(painter.ctx(), points, usual(points));
                let galley = fitted(painter, text, font, points * scale, color, rect.width() - 6.0 * scale);
                painter.galley(rect.center() - galley.size() / 2.0, galley, color);
            }
        }
    }
    Rect::from_min_size(at, piece.size * scale)
}

fn ticking(usual: Color32, tick: Tick) -> Color32 {
    let light = luminance(usual) > 0.5;
    match (tick, light) {
        (Tick::Normal, _) => usual,
        (Tick::Alarm, true) => hex(0xff9682),
        (Tick::Alarm, false) => hex(0xc0201a),
        (Tick::Extra, true) => hex(0xffdb72),
        (Tick::Extra, false) => hex(0x8a5a00),
    }
}

/// Un texto en una línea. Si no cabe, con la letra más pequeña, y si ni así, cortado.
fn fitted(
    painter: &Painter,
    text: String,
    font: impl Fn(f32) -> FontId,
    points: f32,
    color: Color32,
    width: f32,
) -> Arc<Galley> {
    let galley = painter.layout_no_wrap(text.clone(), font(points), color);
    if galley.size().x <= width {
        return galley;
    }
    let smaller = (points * width / galley.size().x).max(points * 0.55);
    let mut job = egui::text::LayoutJob::simple_singleline(text, font(smaller), color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(width.max(1.0));
    painter.layout_job(job)
}

fn draw_ball(painter: &Painter, center: Pos2, radius: f32, color: Color32) {
    let dark = hex(0x1c1f22);
    painter.circle(center, radius, color, Stroke::new((radius * 0.1).max(1.0), dark));
    painter.circle_filled(center, radius * 0.24, dark);
    for i in 0..5 {
        let angle = i as f32 * std::f32::consts::TAU / 5.0;
        painter.circle_filled(center + Size::angled(angle) * radius * 0.62, radius * 0.17, dark);
    }
}

/// Una copa cualquiera, de frente.
fn draw_cup(painter: &Painter, at: Pos2, scale: f32) {
    let p = |x: f32, y: f32| at + size(x, y) * scale;
    let (metal, edge) = (hex(0xc8d0d8), hex(0xe8edf2));
    for x in [28.0, 56.0] {
        painter.circle_stroke(p(x, 17.0), 7.0 * scale, Stroke::new(3.5 * scale, edge));
    }
    let curve = (0..=10).map(|i| {
        let angle = i as f32 / 10.0 * std::f32::consts::PI;
        p(42.0 + 13.0 * angle.cos(), 20.0 + 17.0 * angle.sin())
    });
    let points = [p(29.0, 6.0), p(55.0, 6.0)].into_iter().chain(curve).collect();
    painter.add(Shape::convex_polygon(points, metal, Stroke::new(2.0 * scale, edge)));
    painter.rect_filled(Rect::from_min_max(p(40.0, 36.0), p(44.0, 47.0)), 0.0, edge);
    painter.rect_filled(Rect::from_min_max(p(31.0, 46.0), p(53.0, 51.0)), 1.0, edge);
}

/// Un gol, tal como se anuncia.
pub struct Goal<'a> {
    pub team: usize,
    /// Quién lo marca y quién da el pase, si está claro.
    pub author: Option<(&'a str, Option<&'a str>)>,
}

/// El aviso de gol, debajo del marcador. `disc` pinta la ficha de quien marca. `seen` va de 0 a 1.
pub fn announce(
    painter: &Painter,
    (above, scale): (Rect, f32),
    board: &Board,
    teams: [Color32; 2],
    goal: &Goal,
    seen: f32,
    disc: impl FnOnce(&Painter, Pos2, f32),
) {
    let league = board.style.is_league();
    let color = board.paints(teams)[goal.team];
    let back = if league { board.style.dark() } else { color };
    let ink = over(back);
    let (height, gap) = if league { (54.0, 4.0) } else { (64.0, 6.0) };
    let width = above.width().max(354.0 * scale);
    let area = painter.clip_rect();
    // Al lado del marcador al que pertenece, y sin salirse.
    let left = match board.place {
        Place::Left => above.left(),
        Place::Center => above.center().x - width / 2.0,
        Place::Right => above.right() - width,
    };
    let left = left.min(area.right() - width).max(area.left());
    let shift = (1.0 - seen) * -14.0 * scale;
    let rect = Rect::from_min_size(pos2(left, above.bottom() + gap * scale + shift), size(width, height * scale));
    let mut painter = painter.clone();
    painter.multiply_opacity(seen);
    painter.rect_filled(rect, if league { 0.0 } else { 10.0 * scale }, back);
    if league {
        painter.rect_filled(rect.with_max_x(rect.left() + 7.0 * scale), 0.0, color);
    }
    let start = if goal.author.is_some() {
        let radius = if league { 20.0 } else { 24.0 } * scale;
        let center =
            pos2(rect.left() + 13.0 * scale + radius + if league { 4.0 * scale } else { 0.0 }, rect.center().y);
        disc(&painter, center, radius);
        center.x + radius + 12.0 * scale
    } else {
        rect.left() + 20.0 * scale
    };
    let (main, help) = words(board, goal, league);
    let middle = rect.center().y;
    let end = rect.right() - 14.0 * scale;
    if league {
        let help = fitted(&painter, help, clean::narrow, 20.0 * scale, ink, (end - start) * 0.42);
        painter.galley(pos2(end - help.size().x, middle - help.size().y / 2.0), help.clone(), ink);
        let room = end - start - help.size().x - 10.0 * scale;
        let main = fitted(&painter, main, clean::narrow, 27.0 * scale, ink, room);
        painter.galley(pos2(start, middle - main.size().y / 2.0), main, ink);
        return;
    }
    let main = fitted(&painter, main, clean::wide, 21.0 * scale, ink, end - start);
    let help = fitted(&painter, help, clean::text, 15.5 * scale, ink, end - start);
    let tall = main.size().y + if help.is_empty() { 0.0 } else { help.size().y };
    let top = middle - tall / 2.0;
    let under = top + main.size().y;
    painter.galley(pos2(start, top), main, ink);
    painter.galley(pos2(start, under), help, ink);
}

fn words(board: &Board, goal: &Goal, short: bool) -> (String, String) {
    let Some((name, assist)) = goal.author else {
        let own = !board.names[goal.team].trim().is_empty();
        let team = if own {
            tr!("Gol de {}", board.name(goal.team))
        } else {
            t(["Gol del rojo", "Gol del azul"][goal.team]).into()
        };
        return (team.to_uppercase(), String::new());
    };
    let help = assist.map(|name| format!("{} {name}", if short { t("Asist.") } else { t("Asistencia de") }));
    (tr!("Gol de {}", name).to_uppercase(), help.unwrap_or_default())
}

/// El rótulo de tiempo extra, debajo del marcador. Devuelve hasta dónde llega.
pub fn extra(painter: &Painter, above: Rect, scale: f32) -> Rect {
    let rect = Rect::from_center_size(above.center_bottom() + size(0.0, 13.0 * scale), size(112.0, 20.0) * scale);
    painter.rect_filled(rect, 4.0 * scale, INK);
    painter.text(rect.center(), Align2::CENTER_CENTER, t("TIEMPO EXTRA"), clean::narrow(14.0 * scale), hex(0xffdb72));
    above.with_max_y(rect.bottom())
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEAMS: [Color32; 2] = [Color32::from_rgb(0xe5, 0x6e, 0x56), Color32::from_rgb(0x56, 0x89, 0xe5)];

    #[test]
    fn todos_los_marcadores_dicen_lo_mismo_y_nada_se_pisa() {
        for (style, _, name) in STYLES {
            let piece = build(style, TEAMS);
            let whole = Rect::from_min_size(Pos2::ZERO, piece.size);
            let texts: Vec<_> = piece.parts.iter().filter(|p| matches!(p.kind, Kind::Text { .. })).collect();
            for part in &piece.parts {
                assert!(whole.contains_rect(part.rect) && part.rect.is_positive(), "{name}: {part:?}");
            }
            let shows =
                |wanted| texts.iter().filter(|p| matches!(p.kind, Kind::Text { what, .. } if what == wanted)).count();
            assert_eq!([What::Name(0), What::Name(1), What::Clock].map(shows), [1; 3], "{name}");
            let goals = [What::Goals(0), What::Goals(1), What::Both].map(shows);
            assert!(goals == [1, 1, 0] || goals == [0, 0, 1], "{name}");
            for (i, a) in texts.iter().enumerate() {
                assert!(texts[..i].iter().all(|b| !a.rect.shrink(0.1).intersects(b.rect)), "{name}: {a:?}");
            }
        }
    }

    #[test]
    fn todo_se_lee_con_cualquier_color_de_equipo() {
        let colors = [[0xffffff, 0x000000], [0xffe14a, 0xeceeec], [0xe56e56, 0x5689e5], [0x1c3568, 0x7fd0ff]];
        for (style, _, name) in STYLES {
            for pair in colors {
                let piece = build(style, pair.map(hex));
                for (i, part) in piece.parts.iter().enumerate() {
                    let Kind::Text { color, what, .. } = part.kind else { continue };
                    let back = piece.parts[..i].iter().rev().find_map(|under| match under.kind {
                        Kind::Fill { color, .. } if under.rect.contains(part.rect.center()) => Some(color),
                        _ => None,
                    });
                    let back = back.unwrap();
                    assert!(contrast(color, back) >= 3.0, "{name}: {what:?} {color:?} sobre {back:?}");
                    for tick in [Tick::Alarm, Tick::Extra] {
                        let color = ticking(color, tick);
                        assert!(what != What::Clock || contrast(color, back) >= 3.0, "{name}: {tick:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn cabe_en_cualquier_ventana_sin_tapar_el_boton_del_menu() {
        for width in [640.0, 1280.0, 2560.0] {
            let area = Rect::from_min_size(pos2(5.0, 0.0), size(width, 400.0));
            let menu = Rect::from_min_max(pos2(area.right() - MENU, 0.0), pos2(area.right(), 35.0));
            for (style, _, name) in STYLES {
                for (place_, ..) in PLACES {
                    let board = Board { style, place: place_, size: 1.5, ..Board::default() };
                    let (at, scale) = place(area, natural(style), &board);
                    let rect = Rect::from_min_size(at, natural(style) * scale);
                    assert!(area.contains_rect(rect) && !rect.intersects(menu), "{width} {name} {place_:?}: {rect:?}");
                }
            }
        }
    }

    #[test]
    fn el_aviso_nombra_a_quien_marca_o_solo_al_equipo() {
        let mut board = Board::default();
        let goal = |author| Goal { team: 0, author };
        assert_eq!(words(&board, &goal(None), true).0, "GOL DEL ROJO");
        assert_eq!(
            words(&board, &goal(Some(("ñandú", Some("Rulo")))), true),
            ("GOL DE ÑANDÚ".into(), "Asist. Rulo".into())
        );
        assert_eq!(words(&board, &goal(Some(("Luih", None))), false), ("GOL DE LUIH".into(), String::new()));
        board.names[0] = "Ldu".into();
        assert_eq!(words(&board, &goal(None), false).0, "GOL DE LDU");
    }

    #[test]
    fn se_guarda_y_un_archivo_danado_no_lo_estropea() {
        let board = Board {
            style: Style::Bundesliga,
            names: ["LDU".into(), String::new()],
            colors: [Some([1, 2, 3]), None],
            place: Place::Left,
            size: 0.75,
            announce: false,
            time_left: true,
            face: Face::Tall,
        };
        assert_eq!(Board::read(&board.write()), board);
        let odd =
            json!({ "estilo": "otro", "nombres": ["demasiado largo", 3], "colores": [[300, 0, 0]], "tamano": 99 });
        let expected = Board { names: ["demasiad".into(), String::new()], size: 1.5, ..Board::default() };
        assert_eq!(Board::read(&odd), expected);
        assert_eq!(Board::read(&Value::Null), Board::default());
    }
}
