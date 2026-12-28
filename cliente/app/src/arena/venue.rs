//! Los estadios que se pueden elegir. Cada uno es una lista de medidas y colores: lo que hace reconocible al de
//! verdad, levantado alrededor de cualquier mapa. No hay fotos, escudos ni marcas de nadie.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use egui::{Color32, Vec2 as Size, vec2 as size};
use idiomas::t;

use super::{Dice, Fan, Matter, P3, Set, add, linear, times, unit, up};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Venue {
    #[default]
    Original,
    CampNou,
    Bernabeu,
    Wembley,
    OldTrafford,
    Munich,
    Dortmund,
    SanSiro,
    Maracana,
    Bombonera,
    Azteca,
}

/// Cuál es, cómo se guarda, su nombre y de dónde viene.
pub const VENUES: [(Venue, &str, &str, &str); 11] = [
    (Venue::Original, "original", "Por defecto", "El estadio de PdP HaxApp"),
    (Venue::CampNou, "camp_nou", "Estilo Camp Nou", "Barcelona. Tres anillos azules y granas"),
    (Venue::Bernabeu, "bernabeu", "Estilo Bernabéu", "Madrid. Acero, torres y gradas empinadas"),
    (Venue::Wembley, "wembley", "Estilo Wembley", "Londres. El gran arco y las gradas rojas"),
    (Venue::OldTrafford, "old_trafford", "Estilo Old Trafford", "Mánchester. Cuatro gradas bajo vigas blancas"),
    (Venue::Munich, "munich", "Estilo Múnich", "Múnich. La fachada de rombos que se ilumina"),
    (Venue::Dortmund, "dortmund", "Estilo Dortmund", "Dortmund. El muro amarillo y sus pilares"),
    (Venue::SanSiro, "san_siro", "Estilo San Siro", "Milán. Torres redondas y vigas rojas"),
    (Venue::Maracana, "maracana", "Estilo Maracaná", "Río de Janeiro. Un óvalo de techo blanco"),
    (Venue::Bombonera, "bombonera", "Estilo Bombonera", "Buenos Aires. Tres gradas y una pared de palcos"),
    (Venue::Azteca, "azteca", "Estilo Azteca", "Ciudad de México. Un gigante rojo y muy hondo"),
];

impl Venue {
    pub fn read(name: &str) -> Self {
        VENUES.iter().find(|(_, key, ..)| *key == name).map_or(Self::default(), |(venue, ..)| *venue)
    }

    pub fn key(self) -> &'static str {
        VENUES.iter().find(|(venue, ..)| *venue == self).map_or("", |(_, key, ..)| key)
    }

    pub fn name(self) -> &'static str {
        VENUES.iter().find(|(venue, ..)| *venue == self).map_or("", |(_, _, name, _)| t(name))
    }

    pub fn is_american(self) -> bool {
        matches!(self, Self::Maracana | Self::Bombonera | Self::Azteca)
    }

    pub fn about(self) -> &'static str {
        VENUES.iter().find(|(venue, ..)| *venue == self).map_or("", |(.., about)| t(about))
    }
}

/// Lo que hay en el frente de un anillo.
#[derive(Clone, Copy, PartialEq)]
enum Band {
    Plain,
    /// Una cinta de pantallas.
    Screen,
    /// Palcos con la luz encendida.
    Boxes,
}

/// Un anillo de gradas: filas, lo que sube y lo que ocupa cada una, lo alto de su frente y lo que se retrasa.
#[derive(Clone, Copy)]
struct Tier {
    rows: u16,
    rise: f32,
    deep: f32,
    wall: f32,
    back: f32,
    band: Band,
}

const fn tier(rows: u16, rise: f32, deep: f32, wall: f32, band: Band) -> Tier {
    // El de arriba vuela un poco sobre el de abajo.
    Tier { rows, rise, deep, wall, back: -8.0, band }
}

type Rgb = [f32; 3];

/// De qué color son los asientos.
#[derive(Clone, Copy)]
enum Seats {
    /// Uno por anillo.
    Tiers(&'static [Rgb]),
    /// Uno por lado: fondo, izquierda, derecha y delante.
    Sides([Rgb; 4]),
    /// Mezclados.
    Mixed(&'static [Rgb]),
}

struct Roof {
    /// Hasta dónde llega hacia el campo, contando desde la primera fila, y lo que vuela por detrás.
    from: f32,
    beyond: f32,
    lift: f32,
    color: Rgb,
    /// Cada cuánto lleva una viga por encima, y de qué color.
    ribs: Option<(f32, Rgb)>,
}

struct Blueprint {
    /// Lo redondas que son las esquinas; con 0 hay cuatro gradas sueltas.
    round: f32,
    /// Al fondo, a los lados y delante.
    sides: [&'static [Tier]; 4],
    seats: Seats,
    /// De qué va vestida la afición de casa.
    cloth: &'static [Rgb],
    roof: Option<Roof>,
    shell: Rgb,
    skin: Skin,
}

/// Cómo es la fachada. Los números son los de `scene.frag`.
#[derive(Clone, Copy)]
enum Skin {
    Pillars = 0,
    /// Rombos que se iluminan.
    Cushions = 1,
    /// Láminas de acero.
    Blades = 2,
}

/// Lo que se deja entre las vallas y la primera fila: banquillos, cámaras y fotógrafos.
const GAP: f32 = 42.0;
/// Lo alta que empieza la primera fila.
const FIRST: f32 = 12.0;
/// A partir de aquí, un trozo de grada está entre la cámara y el campo.
const FRONT: f32 = 0.35;
/// En la grada caben más aficionados, pero no se notan.
const MOST: usize = 6500;

const WHITE: Rgb = [0.72, 0.73, 0.75];
const STEEL: Rgb = [0.42, 0.45, 0.5];
const RED: Rgb = [0.62, 0.02, 0.025];
const YELLOW: Rgb = [0.95, 0.62, 0.01];
const NAVY: Rgb = [0.012, 0.045, 0.22];

use Band::{Boxes, Plain, Screen};

fn blueprint(venue: Venue) -> Option<Blueprint> {
    const BOWL: [Tier; 3] =
        [tier(6, 7.0, 15.0, 0.0, Plain), tier(6, 9.5, 14.0, 20.0, Screen), tier(7, 11.5, 13.0, 18.0, Boxes)];
    Some(match venue {
        Venue::Original => return None,
        Venue::CampNou => {
            const GRANA: Rgb = [0.3, 0.006, 0.03];
            const BLUE: Rgb = [0.008, 0.07, 0.42];
            const ALL: &[Tier] =
                &[tier(5, 6.0, 16.0, 0.0, Plain), tier(7, 8.0, 15.0, 17.0, Screen), tier(9, 10.0, 14.0, 17.0, Plain)];
            Blueprint {
                round: 140.0,
                sides: [ALL; 4],
                seats: Seats::Tiers(&[GRANA, BLUE, GRANA]),
                cloth: &[GRANA, BLUE, BLUE, [0.75, 0.5, 0.02]],
                roof: None,
                shell: [0.5, 0.47, 0.42],
                skin: Skin::Pillars,
            }
        }
        Venue::Bernabeu => {
            const ALL: &[Tier] = &[
                tier(4, 7.0, 15.0, 0.0, Plain),
                tier(4, 9.5, 13.0, 18.0, Screen),
                tier(4, 11.5, 12.0, 17.0, Boxes),
                tier(5, 13.5, 11.0, 18.0, Screen),
            ];
            Blueprint {
                round: 60.0,
                sides: [ALL; 4],
                seats: Seats::Tiers(&[[0.02, 0.08, 0.34]]),
                cloth: &[WHITE, WHITE, WHITE, [0.2, 0.12, 0.34]],
                roof: Some(Roof { from: 70.0, beyond: 34.0, lift: 40.0, color: STEEL, ribs: None }),
                shell: STEEL,
                skin: Skin::Blades,
            }
        }
        Venue::Wembley => Blueprint {
            round: 120.0,
            sides: [&BOWL; 4],
            seats: Seats::Tiers(&[RED]),
            cloth: &[RED, WHITE, WHITE, NAVY],
            roof: Some(Roof {
                from: 95.0,
                beyond: 22.0,
                lift: 46.0,
                color: [0.5, 0.52, 0.55],
                ribs: Some((150.0, WHITE)),
            }),
            shell: [0.5, 0.52, 0.55],
            skin: Skin::Pillars,
        },
        Venue::OldTrafford => {
            const LOW: &[Tier] = &[tier(7, 7.0, 15.0, 0.0, Plain), tier(4, 9.0, 14.0, 17.0, Boxes)];
            const TALL: &[Tier] =
                &[tier(5, 7.0, 15.0, 0.0, Plain), tier(5, 9.0, 14.0, 17.0, Boxes), tier(6, 11.5, 13.0, 17.0, Screen)];
            Blueprint {
                round: 0.0,
                sides: [TALL, LOW, LOW, LOW],
                seats: Seats::Tiers(&[RED]),
                cloth: &[RED, RED, WHITE, [0.02, 0.02, 0.025]],
                roof: Some(Roof {
                    from: 50.0,
                    beyond: 14.0,
                    lift: 38.0,
                    color: [0.6, 0.61, 0.63],
                    ribs: Some((105.0, WHITE)),
                }),
                shell: [0.33, 0.1, 0.075],
                skin: Skin::Pillars,
            }
        }
        Venue::Munich => {
            const ALL: &[Tier] =
                &[tier(5, 7.0, 15.0, 0.0, Plain), tier(6, 10.0, 13.0, 18.0, Screen), tier(6, 12.0, 12.0, 17.0, Plain)];
            Blueprint {
                round: 130.0,
                sides: [ALL; 4],
                seats: Seats::Tiers(&[RED, [0.4, 0.4, 0.42], RED]),
                cloth: &[RED, RED, RED, WHITE],
                roof: Some(Roof { from: 60.0, beyond: 40.0, lift: 36.0, color: WHITE, ribs: None }),
                shell: [0.9, 0.02, 0.015],
                skin: Skin::Cushions,
            }
        }
        Venue::Dortmund => {
            const SIDE: &[Tier] = &[tier(6, 7.0, 15.0, 0.0, Plain), tier(7, 11.0, 13.0, 18.0, Boxes)];
            // De pie y de un solo anillo.
            const WALL: &[Tier] = &[tier(17, 9.0, 13.0, 0.0, Plain)];
            Blueprint {
                round: 0.0,
                sides: [SIDE, WALL, SIDE, SIDE],
                seats: Seats::Tiers(&[YELLOW]),
                cloth: &[YELLOW, YELLOW, YELLOW, [0.015, 0.015, 0.018]],
                roof: Some(Roof { from: 45.0, beyond: 16.0, lift: 42.0, color: [0.3, 0.31, 0.33], ribs: None }),
                shell: [0.36, 0.37, 0.4],
                skin: Skin::Pillars,
            }
        }
        Venue::SanSiro => {
            const TALL: &[Tier] =
                &[tier(5, 7.0, 15.0, 0.0, Plain), tier(6, 9.0, 14.0, 19.0, Plain), tier(6, 12.0, 12.0, 22.0, Screen)];
            const LOW: &[Tier] = &[tier(5, 7.0, 15.0, 0.0, Plain), tier(6, 9.0, 14.0, 19.0, Plain)];
            const GREEN: Rgb = [0.01, 0.24, 0.07];
            const BLUE: Rgb = [0.01, 0.1, 0.5];
            const ORANGE: Rgb = [0.8, 0.2, 0.01];
            Blueprint {
                round: 45.0,
                sides: [TALL, TALL, TALL, LOW],
                seats: Seats::Sides([RED, GREEN, BLUE, ORANGE]),
                cloth: &[RED, [0.02, 0.02, 0.025], [0.01, 0.09, 0.45], WHITE],
                roof: Some(Roof {
                    from: 55.0,
                    beyond: 24.0,
                    lift: 48.0,
                    color: [0.62, 0.63, 0.64],
                    ribs: Some((70.0, [0.45, 0.46, 0.47])),
                }),
                shell: [0.46, 0.44, 0.41],
                skin: Skin::Pillars,
            }
        }
        Venue::Maracana => {
            const ALL: &[Tier] = &[tier(8, 6.5, 16.0, 0.0, Plain), tier(9, 9.0, 15.0, 18.0, Boxes)];
            Blueprint {
                round: 142.0,
                sides: [ALL; 4],
                seats: Seats::Mixed(&[YELLOW, [0.01, 0.2, 0.6], WHITE, YELLOW]),
                cloth: &[[0.85, 0.65, 0.02], [0.01, 0.3, 0.1], WHITE, [0.01, 0.16, 0.5]],
                roof: Some(Roof {
                    from: 40.0,
                    beyond: 18.0,
                    lift: 44.0,
                    color: [0.85, 0.86, 0.88],
                    ribs: Some((110.0, STEEL)),
                }),
                shell: [0.6, 0.6, 0.58],
                skin: Skin::Pillars,
            }
        }
        Venue::Bombonera => {
            const TALL: &[Tier] =
                &[tier(5, 10.0, 12.0, 0.0, Plain), tier(6, 13.0, 11.0, 20.0, Plain), tier(6, 15.0, 10.0, 20.0, Plain)];
            const FLAT: &[Tier] = &[
                tier(3, 7.0, 13.0, 0.0, Plain),
                tier(1, 2.0, 14.0, 26.0, Boxes),
                tier(1, 2.0, 14.0, 26.0, Boxes),
                tier(1, 2.0, 14.0, 26.0, Boxes),
                tier(1, 2.0, 14.0, 26.0, Boxes),
            ];
            const LOW: &[Tier] = &[tier(5, 10.0, 12.0, 0.0, Plain), tier(6, 13.0, 11.0, 20.0, Plain)];
            Blueprint {
                round: 0.0,
                sides: [FLAT, TALL, TALL, LOW],
                seats: Seats::Mixed(&[YELLOW, YELLOW, [0.008, 0.05, 0.3]]),
                cloth: &[YELLOW, [0.008, 0.05, 0.3], [0.008, 0.05, 0.3], YELLOW],
                roof: None,
                shell: YELLOW,
                skin: Skin::Pillars,
            }
        }
        Venue::Azteca => {
            const ALL: &[Tier] =
                &[tier(6, 7.0, 15.0, 0.0, Plain), tier(7, 10.0, 14.0, 18.0, Boxes), tier(10, 13.0, 13.0, 19.0, Screen)];
            Blueprint {
                round: 135.0,
                sides: [ALL; 4],
                seats: Seats::Tiers(&[RED, [0.5, 0.03, 0.02], RED]),
                cloth: &[[0.01, 0.28, 0.1], [0.01, 0.28, 0.1], WHITE, RED],
                roof: Some(Roof {
                    from: 130.0,
                    beyond: 20.0,
                    lift: 44.0,
                    color: [0.42, 0.03, 0.025],
                    ribs: Some((90.0, [0.55, 0.55, 0.54])),
                }),
                shell: [0.5, 0.49, 0.47],
                skin: Skin::Pillars,
            }
        }
    })
}

/// Un trozo de grada: por dónde pasa su primera fila y hacia dónde crece.
struct Piece {
    /// Sitio, hacia fuera y lo recorrido.
    ribs: Vec<(Size, Size, f32)>,
    /// Fondo, izquierda, derecha o delante.
    side: usize,
}

/// La vuelta entera, por trozos. `bounds` es lo que tapan las vallas.
fn pieces(bounds: Size, round: f32) -> Vec<Piece> {
    let first = bounds + size(GAP, GAP);
    // Con esquinas redondas, la curva no puede comerse la de las vallas.
    let round = round.min(first.min_elem() * 0.9);
    let straight = if round > 0.0 { first - size(round, round) } else { bounds * 0.985 };
    let mut all = Vec::new();
    for (side, out) in [(0, size(0.0, -1.0)), (2, size(1.0, 0.0)), (3, size(0.0, 1.0)), (1, size(-1.0, 0.0))] {
        let along = out.rot90();
        let (half, away) = if out.x == 0.0 { (straight.x, first.y) } else { (straight.y, first.x) };
        let steps = (half * 2.0 / 90.0).ceil().clamp(1.0, 60.0) as u16;
        let ribs = (0..=steps)
            .map(|i| {
                let place = half * (2.0 * f32::from(i) / f32::from(steps) - 1.0);
                (out * away + along * place, out, place)
            })
            .collect();
        all.push(Piece { ribs, side });
        if round > 0.0 {
            // La esquina que sigue, dividida entre los dos lados.
            let center = out * (away - round) + along * half;
            let begin = out.angle();
            let next = [1, 3, 0, 2][side];
            for (part, side) in [(0.0, side), (0.5, next)] {
                let ribs = (0..=5_u8)
                    .map(|i| {
                        let share = part + f32::from(i) / 10.0;
                        let normal = Size::angled(begin - share * FRAC_PI_2);
                        (center + normal * round, normal, half + share * FRAC_PI_2 * round)
                    })
                    .collect();
                all.push(Piece { ribs, side });
            }
        }
    }
    all
}

/// Una fila ya colocada: dónde empieza y acaba hacia fuera, y a qué altura.
#[derive(Clone, Copy)]
struct Row {
    from: f32,
    to: f32,
    low: f32,
    high: f32,
    tier: usize,
    band: Option<Band>,
}

fn rows(tiers: &[Tier]) -> Vec<Row> {
    let (mut far, mut high, mut all) = (0.0_f32, FIRST, Vec::new());
    for (number, tier) in tiers.iter().enumerate() {
        if number > 0 {
            far += tier.back;
        }
        for row in 0..tier.rows {
            let first = row == 0;
            let low = if first && number > 0 { high } else { (high - tier.rise).max(0.0) };
            let low = if first && number == 0 { 0.0 } else { low };
            if first {
                high += tier.wall;
            }
            all.push(Row {
                from: far,
                to: far + tier.deep,
                low,
                high,
                tier: number,
                band: (first && number > 0).then_some(tier.band),
            });
            far += tier.deep;
            high += tier.rise;
        }
    }
    all
}

/// Dónde acaba una grada: hacia fuera y hacia arriba.
fn edge(tiers: &[Tier]) -> (f32, f32) {
    rows(tiers).last().map_or((0.0, 0.0), |row| (row.to, row.high))
}

fn shade(color: Rgb, k: f32) -> [f32; 4] {
    [color[0] * k, color[1] * k, color[2] * k, 1.0]
}

/// La altura de la que cuelgan los focos.
pub fn height(venue: Venue) -> f32 {
    blueprint(venue).map_or(0.0, |plan| {
        let top = plan.sides.iter().map(|side| edge(side).1).fold(0.0, f32::max);
        top + plan.roof.map_or(60.0, |roof| roof.lift)
    })
}

/// Levanta las gradas, el techo y lo propio de cada estadio.
pub(super) fn raise(set: &mut Set, venue: Venue, bounds: Size, teams: [Color32; 2], dice: &mut Dice) -> bool {
    let Some(plan) = blueprint(venue) else { return false };
    let pieces = pieces(bounds, plan.round);
    let teams = teams.map(linear);
    // Se cuentan antes los sitios, para que el público llegue a todas las gradas.
    let long = |piece: &Piece, away: f32| {
        piece.ribs.windows(2).map(|p| (p[1].0 + p[1].1 * away - p[0].0 - p[0].1 * away).length()).sum::<f32>()
    };
    let seats: f32 = pieces.iter().map(|p| rows(plan.sides[p.side]).iter().map(|r| long(p, r.from)).sum::<f32>()).sum();
    let spacing = (seats * 0.8 / MOST as f32).max(9.5);
    let mut fans: [Vec<Fan>; 2] = Default::default();
    for piece in &pieces {
        let tiers = plan.sides[piece.side];
        let all = rows(tiers);
        for row in &all {
            let seat = match plan.seats {
                Seats::Tiers(colors) => colors[row.tier % colors.len()],
                Seats::Sides(colors) => colors[piece.side],
                Seats::Mixed(colors) => colors[(dice.roll() * colors.len() as f32 * 0.999) as usize],
            };
            for pair in piece.ribs.windows(2) {
                let ((a, na, sa), (b, nb, sb)) = (pair[0], pair[1]);
                let front = (na + nb).y / 2.0 > FRONT;
                let into = match (front, row.tier) {
                    // Lo de abajo hace sombra; lo de arriba, no, para que el campo se vea siempre igual.
                    (_, 0) => &mut set.solid,
                    (true, _) => &mut set.front,
                    (false, _) => &mut set.high,
                };
                let at = |p: Size, n: Size, away: f32, z: f32| up(p + n * away, z);
                let face = unit([-(na + nb).x, -(na + nb).y, 0.0]);
                let wall = [
                    at(a, na, row.from, row.low),
                    at(b, nb, row.from, row.low),
                    at(b, nb, row.from, row.high),
                    at(a, na, row.from, row.high),
                ];
                let high = row.high - row.low;
                // Se lee desde el campo, de izquierda a derecha.
                let uv = [[-sa, 0.0], [-sb, 0.0], [-sb, high], [-sa, high]];
                match row.band {
                    Some(Band::Screen) => into.quad(wall, face, [1.0; 4], uv, Matter::Board, 4.0),
                    Some(Band::Boxes) => into.quad(wall, face, shade(plan.shell, 0.5), uv, Matter::Boxes, 0.0),
                    Some(Band::Plain) => into.quad(wall, face, shade(WHITE, 0.45), uv, Matter::Concrete, 0.0),
                    None => into.quad(wall, face, shade(seat, 0.8), uv, Matter::Seat, 0.0),
                }
                let floor = [
                    at(a, na, row.from, row.high),
                    at(b, nb, row.from, row.high),
                    at(b, nb, row.to, row.high),
                    at(a, na, row.to, row.high),
                ];
                let deep = row.to - row.from;
                let uv = [[sa, 0.0], [sb, 0.0], [sb, deep], [sa, deep]];
                into.quad(floor, [0.0, 0.0, 1.0], shade(seat, 1.0), uv, Matter::Seat, 1.0);
            }
            sit(&mut fans, piece, *row, spacing, &plan, teams, dice);
        }
        shut(set, piece, &all, &plan);
    }
    if let Some(roof) = &plan.roof {
        cover(set, &pieces, &plan, roof);
    }
    match venue {
        Venue::CampNou => masts(set, bounds, 330.0),
        Venue::Bernabeu => {
            for corner in corners(bounds, 78.0) {
                drum(set, corner, 48.0, 262.0, STEEL, [0.62, 0.65, 0.7]);
            }
        }
        Venue::Wembley => arch(set, bounds),
        Venue::Dortmund => pylons(set, bounds),
        Venue::SanSiro => giant(set, bounds),
        Venue::Bombonera => masts(set, bounds, 300.0),
        _ => {}
    }
    let [mut near, front] = fans;
    // Barajados: si hay que quitar gente para ir más rápido, se quita por igual en todas partes.
    for i in (1..near.len()).rev() {
        near.swap(i, ((dice.roll() * (i + 1) as f32) as usize).min(i));
    }
    set.crowd.extend(near);
    set.crowd_front = front;
    true
}

/// La gente de una fila.
fn sit(
    fans: &mut [Vec<Fan>; 2],
    piece: &Piece,
    row: Row,
    spacing: f32,
    plan: &Blueprint,
    teams: [[f32; 4]; 2],
    dice: &mut Dice,
) {
    let away = (row.from + row.to) / 2.0;
    let mut left = spacing * dice.roll();
    for pair in piece.ribs.windows(2) {
        let ((a, na, sa), (b, nb, sb)) = (pair[0], pair[1]);
        let (from, to) = (a + na * away, b + nb * away);
        let long = (to - from).length();
        while left < long {
            let share = left / long.max(1e-3);
            left += spacing;
            let walked = sa + (sb - sa) * share;
            if stairs(walked) || dice.roll() < 0.2 {
                continue;
            }
            let inside = -(na + (nb - na) * share).normalized();
            let at = from + (to - from) * share + inside * (dice.roll() * 3.0 - 1.5);
            let side = usize::from(at.x > (dice.roll() - 0.5) * 160.0);
            let kind = dice.roll();
            let color: Rgb = if kind < 0.62 {
                plan.cloth[(dice.roll() * plan.cloth.len() as f32 * 0.999) as usize]
            } else if kind < 0.84 {
                [teams[side][0], teams[side][1], teams[side][2]]
            } else {
                [[0.4, 0.4, 0.38], [0.05, 0.06, 0.08], [0.16, 0.2, 0.3]][(dice.roll() * 2.99) as usize]
            };
            let color = shade(color, 0.6 + dice.roll() * 0.5);
            let phase = side as f32 + dice.roll() * 0.999;
            let front = (na + nb).y / 2.0 > FRONT && row.tier > 0;
            fans[usize::from(front)]
                .push(Fan { at: [at.x, at.y, row.high, inside.angle()], dress: [color[0], color[1], color[2], phase] });
        }
        left -= long;
    }
}

/// Los pasillos de escaleras. En `scene.frag` está la misma cuenta.
fn stairs(walked: f32) -> bool {
    (walked / 118.0).rem_euclid(1.0) < 0.11
}

/// Los costados, la parte de atrás y la fachada.
fn shut(set: &mut Set, piece: &Piece, all: &[Row], plan: &Blueprint) {
    let shell = plan.shell;
    let Some(last) = all.last() else { return };
    let (far, top) = (last.to, last.high + 14.0);
    for pair in piece.ribs.windows(2) {
        let ((a, na, sa), (b, nb, sb)) = (pair[0], pair[1]);
        let into = if (na + nb).y / 2.0 > FRONT { &mut set.front } else { &mut set.high };
        let (a, b) = (a + na * far, b + nb * far);
        let out = unit([(na + nb).x, (na + nb).y, 0.0]);
        for (deep, out) in [(0.0, times(out, -1.0)), (6.0, out)] {
            let corners =
                [up(a + na * deep, 0.0), up(b + nb * deep, 0.0), up(b + nb * deep, top), up(a + na * deep, top)];
            let uv = [[sa, 0.0], [sb, 0.0], [sb, top], [sa, top]];
            let kind = if deep > 0.0 { Matter::Shell } else { Matter::Concrete };
            into.quad(corners, out, shade(shell, if deep > 0.0 { 1.0 } else { 0.4 }), uv, kind, plan.skin as u8 as f32);
        }
    }
    // Un trozo que acaba junto a otro más bajo enseña el costado.
    for (end, turn) in [(piece.ribs.first(), 1.0), (piece.ribs.last(), -1.0)] {
        let Some((p, n, _)) = end else { continue };
        let normal = n.rot90() * -turn;
        for row in all {
            let into = match (n.y > FRONT, row.tier) {
                (_, 0) => &mut set.solid,
                (true, _) => &mut set.front,
                (false, _) => &mut set.high,
            };
            let corners = [(row.from, 0.0), (row.to, 0.0), (row.to, row.high), (row.from, row.high)];
            let corners = corners.map(|(away, z)| up(*p + *n * away, z));
            into.quad(corners, up(normal, 0.0), shade(shell, 0.45), [[0.0; 2]; 4], Matter::Concrete, 0.0);
        }
    }
}

/// El techo: por arriba, por debajo, el canto y las luces que cuelgan de él.
fn cover(set: &mut Set, pieces: &[Piece], plan: &Blueprint, roof: &Roof) {
    const THICK: f32 = 9.0;
    let level = plan.sides.iter().map(|side| edge(side).1).fold(0.0, f32::max) + roof.lift;
    for piece in pieces {
        let (far, _) = edge(plan.sides[piece.side]);
        let (from, to) = (roof.from.min(far - 40.0), far + roof.beyond);
        // Con gradas sueltas, cada una lleva su techo a su altura.
        let level = if plan.round > 0.0 { level } else { edge(plan.sides[piece.side]).1 + roof.lift };
        let slope = |away: f32| level + (from - away) / (to - from) * 10.0;
        for pair in piece.ribs.windows(2) {
            let ((a, na, sa), (b, nb, sb)) = (pair[0], pair[1]);
            let into = if (na + nb).y / 2.0 > FRONT { &mut set.front } else { &mut set.high };
            let at = |p: Size, n: Size, away: f32, z: f32| up(p + n * away, slope(away) + z);
            for (z, normal) in [(THICK, [0.0, 0.0, 1.0]), (0.0, [0.0, 0.0, -1.0])] {
                let corners = [at(a, na, from, z), at(b, nb, from, z), at(b, nb, to, z), at(a, na, to, z)];
                let deep = to - from;
                let uv = [[sa, 0.0], [sb, 0.0], [sb, deep], [sa, deep]];
                into.quad(corners, normal, shade(roof.color, 1.0), uv, Matter::Roof, 0.0);
            }
            for (away, sign) in [(from, -1.0), (to, 1.0)] {
                let corners =
                    [at(a, na, away, 0.0), at(b, nb, away, 0.0), at(b, nb, away, THICK), at(a, na, away, THICK)];
                let normal = unit(up((na + nb) * sign, 0.0));
                into.quad(corners, normal, shade(WHITE, 1.0), [[0.0; 2]; 4], Matter::Plastic, 0.0);
            }
            // La fila de focos, en el canto de dentro.
            let (p, q) = (a + (b - a) * 0.12, a + (b - a) * 0.88);
            let lamp = [
                at(p, na, from - 1.0, -7.0),
                at(q, nb, from - 1.0, -7.0),
                at(q, nb, from + 3.0, -1.0),
                at(p, na, from + 3.0, -1.0),
            ];
            into.quad(lamp, unit(up(-(na + nb), -1.0)), [1.0; 4], [[0.0; 2]; 4], Matter::Lamp, 0.0);
        }
        let Some((every, color)) = roof.ribs else { continue };
        let mut left = every / 2.0;
        for pair in piece.ribs.windows(2) {
            let ((a, na, _), (b, nb, _)) = (pair[0], pair[1]);
            let long = (b + nb * from - a - na * from).length();
            while left < long {
                let share = left / long;
                left += every;
                let (p, n) = (a + (b - a) * share, (na + (nb - na) * share).normalized());
                let into = if n.y > FRONT { &mut set.front } else { &mut set.high };
                let ends = [up(p + n * from, slope(from) + 16.0), up(p + n * to, slope(to) + 24.0)];
                into.tube(ends, 3.0, 6, shade(color, 1.0), Matter::Metal);
                into.tube([ends[1], up(p + n * to, 0.0)], 4.0, 6, shade(color, 1.0), Matter::Metal);
            }
            left -= long;
        }
    }
}

fn corners(bounds: Size, out: f32) -> [Size; 4] {
    let k = bounds + size(GAP + out, GAP + out);
    [size(-k.x, -k.y), size(k.x, -k.y), size(-k.x, k.y), size(k.x, k.y)]
}

/// Una torre redonda con anillos: las del Bernabéu y las de San Siro.
fn drum(set: &mut Set, at: Size, radius: f32, high: f32, color: Rgb, ring: Rgb) {
    let into = if at.y > 0.0 { &mut set.front } else { &mut set.high };
    into.tube([up(at, 0.0), up(at, high)], radius, 24, shade(color, 1.0), Matter::Plastic);
    for i in 1..=(high / 18.0) as u16 {
        let z = f32::from(i) * 18.0;
        into.tube([up(at, z - 4.0), up(at, z)], radius + 3.0, 24, shade(ring, 1.0), Matter::Plastic);
    }
    for i in 0..24_u8 {
        let [a, b] = [i, i + 1].map(|i| at + Size::angled(f32::from(i) / 24.0 * TAU) * (radius + 3.0));
        into.flat([up(at, high), up(a, high), up(b, high), up(at, high)], shade(ring, 0.8), Matter::Concrete);
    }
}

/// El arco que sostiene el techo.
fn arch(set: &mut Set, bounds: Size) {
    let (half, back, high) = (bounds.x * 0.82 + 60.0, -(bounds.y + 235.0), 330.0 + bounds.x * 0.36);
    let at = |i: u8| {
        let angle = PI * f32::from(i) / 40.0;
        // Se echa hacia el campo, como el de verdad.
        up(size(-angle.cos() * half, back + angle.sin() * 90.0), angle.sin().max(0.0) * high)
    };
    let mut before: Option<[P3; 3]> = None;
    for i in 0..=40_u8 {
        let middle = at(i);
        let ring = [[0.0, -9.0, 8.0], [0.0, 9.0, 8.0], [0.0, 0.0, -9.0]].map(|shift| add(middle, shift));
        if let Some(past) = before {
            for k in 0..3 {
                set.high.tube([past[k], ring[k]], 3.6, 7, [2.6, 2.6, 2.5, 1.0], Matter::Shine);
                set.high.tube([past[k], ring[(k + 1) % 3]], 1.5, 5, [1.3, 1.3, 1.25, 1.0], Matter::Shine);
            }
        }
        before = Some(ring);
        if (10..=30).contains(&i) && i % 4 == 2 {
            let foot = up(size(middle[0] * 0.9, -(bounds.y + GAP + 95.0)), height(Venue::Wembley) + 16.0);
            set.high.tube([middle, foot], 0.9, 5, shade(WHITE, 1.0), Matter::Metal);
        }
    }
}

/// Los pilares amarillos que atraviesan el techo, con sus tirantes.
fn pylons(set: &mut Set, bounds: Size) {
    let top = height(Venue::Dortmund);
    for (sx, sy) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
        for (foot, reach) in [
            (size(sx * bounds.x * 0.86, sy * (bounds.y + 175.0)), size(0.0, -sy * 125.0)),
            (size(sx * (bounds.x + 190.0), sy * bounds.y * 0.86), size(-sx * 125.0, 0.0)),
        ] {
            let into = if sy > 0.0 { &mut set.front } else { &mut set.high };
            let paint = shade(YELLOW, 1.0);
            let peak = up(foot, top + 95.0);
            into.tube([up(foot, 0.0), peak], 8.0, 12, paint, Matter::Plastic);
            for side in [-1.0, 0.0, 1.0] {
                let end = foot + reach + reach.rot90() * side * 0.6;
                into.tube([peak, up(end, top + 8.0)], 1.8, 6, paint, Matter::Plastic);
                into.tube([up(foot, top + 22.0), up(end, top + 10.0)], 2.6, 6, paint, Matter::Plastic);
            }
        }
    }
}

/// Las torres de rampas y las vigas rojas.
fn giant(set: &mut Set, bounds: Size) {
    let top = height(Venue::SanSiro);
    let (pale, dark) = ([0.52, 0.5, 0.47], [0.3, 0.29, 0.28]);
    let ends = corners(bounds, 175.0);
    for at in ends {
        drum(set, at, 44.0, top + 52.0, pale, dark);
    }
    for x in [-0.36, 0.36] {
        for y in [-1.0, 1.0] {
            drum(set, size(bounds.x * x, y * (bounds.y + GAP + 262.0)), 30.0, top - 30.0, pale, dark);
        }
    }
    for x in [-1.0, 1.0] {
        drum(set, size(x * (bounds.x + GAP + 262.0), 0.0), 30.0, top - 30.0, pale, dark);
    }
    let red = shade([0.75, 0.02, 0.015], 1.0);
    for (a, b, front) in [(0, 1, false), (2, 3, true), (0, 2, false), (1, 3, false)] {
        // Las que van hacia la cámara se quedan a medias en la partida: no deben tapar el campo.
        let into = if front { &mut set.front } else { &mut set.high };
        let (a, b) = (up(ends[a], top + 26.0), up(ends[b], top + 26.0));
        let rise = [0.0, 0.0, 30.0];
        into.tube([a, b], 6.5, 8, red, Matter::Plastic);
        into.tube([add(a, rise), add(b, rise)], 6.5, 8, red, Matter::Plastic);
        for i in 0..16_u8 {
            let at = |i: u8| add(times(a, 1.0 - f32::from(i) / 16.0), times(b, f32::from(i) / 16.0));
            let (low, high) = (at(i), at(i + 1));
            let bar = if i % 2 == 0 { [low, add(high, rise)] } else { [add(low, rise), high] };
            into.tube(bar, 2.6, 6, red, Matter::Plastic);
        }
    }
}

/// Cuatro torres de focos por fuera, para los que no llevan techo.
fn masts(set: &mut Set, bounds: Size, high: f32) {
    for at in corners(bounds, 215.0) {
        let into = if at.y > 0.0 { &mut set.front } else { &mut set.high };
        super::tower(into, up(at, high));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cada_uno_se_guarda_y_se_lee() {
        for (venue, key, ..) in VENUES {
            assert_eq!((Venue::read(key), venue.key()), (venue, key));
            assert!(!venue.name().is_empty() && !venue.about().is_empty());
        }
        assert_eq!(Venue::read("otro"), Venue::Original);
    }

    #[test]
    fn las_filas_suben_y_se_alejan() {
        for (venue, ..) in VENUES {
            let Some(plan) = blueprint(venue) else { continue };
            for side in plan.sides {
                let all = rows(side);
                assert!(all.windows(2).all(|p| p[1].high > p[0].high && p[1].to > p[0].to), "{venue:?}");
                assert!(all.iter().all(|row| row.high > row.low && row.from >= 0.0), "{venue:?}");
            }
        }
    }
}
