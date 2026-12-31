//! El chat: lo que se lee, lo que se escribe y los comandos que no salen de este PC.

use std::ops::Range;

use egui::{
    Align, Align2, Color32, CursorIcon, FontId, FontSelection, Id, Key, Label, LayerId, Layout, Margin, Modifiers,
    Order, Pos2, Rect, Response, RichText, ScrollArea, Stroke, TextEdit, Ui,
    text::{CCursor, LayoutJob},
    text_selection::LabelSelectionState,
    vec2 as size,
};
use idiomas::{t, tr};
use nucleo::{event::Action, room::TeamColors, stadium::Team};
use red::sync::EXTRAPOLATION;

use crate::{lettering::Face, system, theme};

const LINES: usize = 200;
const REMEMBERED: usize = 50;
const MAX_CHAT: usize = nucleo::event::MAX_CHAT;

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Style {
    pub bold: bool,
    pub italic: bool,
    pub small: bool,
    /// Lo anuncia la sala: lleva una raya al lado.
    pub announcement: bool,
}

impl Style {
    /// Estilos de los anuncios, con los números del protocolo.
    pub fn from_protocol(style: u8) -> Self {
        Self {
            bold: matches!(style, 1 | 4),
            italic: matches!(style, 2 | 5),
            small: matches!(style, 3..=5),
            announcement: true,
        }
    }
}

struct Line {
    /// Cuántos hubo antes: lo que se ha seleccionado no salta a otro cuando se borran los primeros.
    number: u64,
    text: String,
    links: Vec<Link>,
    color: Color32,
    style: Style,
}

impl Line {
    fn job(&self, ui: &Ui, (face, points): (Face, f32), classic: bool) -> LayoutJob {
        let points = if self.style.small { points * 12.0 / 14.0 } else { points };
        let font = match (self.style.bold, classic) {
            (false, false) => FontId::proportional(points),
            (true, false) => theme::bold(points),
            (false, true) => theme::plain(points),
            (true, true) => theme::plain_bold(points),
        };
        let font = if classic && face == Face::Usual { font } else { face.font(ui.ctx(), points, font) };
        let mut job = LayoutJob::default();
        let mut add = |piece: Range<usize>, link: bool| {
            let mut text = RichText::new(&self.text[piece]).font(font.clone()).color(self.color);
            if self.style.italic {
                text = text.italics();
            }
            if classic {
                text = text.line_height(Some((points * 1.3).round()));
            }
            if link {
                text = text.color(ui.visuals().hyperlink_color).underline();
            }
            text.append_to(&mut job, ui.style(), FontSelection::Default, Align::Center);
        };
        let mut from = 0;
        for link in &self.links {
            add(from..link.place.start, false);
            add(link.place.clone(), true);
            from = link.place.end;
        }
        add(from..self.text.len(), false);
        job
    }

    /// Se puede seleccionar con el ratón, y con el botón derecho se copia. Devuelve el enlace que se pulse.
    fn show(&self, ui: &mut Ui, font: (Face, f32), classic: bool) -> Option<String> {
        let (corner, galley, response) = Label::new(self.job(ui, font, classic)).wrap().layout_in_ui(ui);
        let over = |response: &Response| {
            let at = response.hover_pos()? - corner;
            let letter = galley.cursor_from_pos(at).index;
            let byte = self.text.char_indices().nth(letter.0).map_or(self.text.len(), |(byte, _)| byte);
            self.links.iter().find(|link| link.place.contains(&byte))
        };
        let link = if self.links.is_empty() { None } else { over(&response) };
        if ui.is_rect_visible(response.rect) {
            LabelSelectionState::label_text_selection(ui, &response, corner, galley.clone(), self.color, Stroke::NONE);
        }
        response.context_menu(|ui| {
            if ui.button(t("Copiar mensaje")).clicked() {
                ui.ctx().copy_text(self.text.clone());
            }
            for link in &self.links {
                if ui.button(tr!("Copiar {}", short(&link.address))).clicked() {
                    ui.ctx().copy_text(link.address.clone());
                }
            }
        });
        if link.is_some() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        link.filter(|_| response.clicked()).map(|link| link.address.clone())
    }
}

/// Una dirección larga, recortada para un botón.
fn short(address: &str) -> String {
    const MAX: usize = 40;
    if address.chars().count() <= MAX { address.into() } else { address.chars().take(MAX).chain(['…']).collect() }
}

/// Una dirección dentro de un mensaje, que escribe cualquiera: se enseña entera antes de abrirla.
#[derive(Debug, Clone, PartialEq)]
struct Link {
    /// Qué bytes del texto ocupa.
    place: Range<usize>,
    address: String,
}

/// Solo páginas web, y con letras corrientes: ni programas ni archivos.
fn links(text: &str) -> Vec<Link> {
    const MAX: usize = 1000;
    let plain = |c: char| c.is_ascii_graphic() && !matches!(c, '"' | '<' | '>' | '\\' | '^' | '`' | '{' | '|' | '}');
    let starts = |rest: &str, prefix: &str| rest.get(..prefix.len()).is_some_and(|s| s.eq_ignore_ascii_case(prefix));
    let (mut found, mut at) = (Vec::new(), 0);
    while let Some(next) = text[at..].chars().next() {
        let rest = &text[at..];
        let begins = !text[..at].ends_with(|c: char| c.is_alphanumeric());
        let whole = ["https://", "http://"].iter().any(|prefix| starts(rest, prefix));
        if !begins || !whole && !["www.", "discord.gg/", "discord.com/"].iter().any(|prefix| starts(rest, prefix)) {
            at += next.len_utf8();
            continue;
        }
        let end = rest.find(|c| !plain(c)).unwrap_or(rest.len());
        // El punto o el paréntesis del final son de la frase.
        let link = rest[..end].trim_end_matches(['.', ',', ';', ':', '!', '?', ')', ']', '\'', '*', '_', '~']);
        let address = if whole { link.to_owned() } else { format!("https://{link}") };
        if host(&address).contains('.') && address.len() <= MAX {
            found.push(Link { place: at..at + link.len(), address });
        }
        at += end;
    }
    found
}

/// La web a la que lleva de verdad. En `https://conocida.com@otra.com` es la segunda.
fn host(address: &str) -> &str {
    let rest = address.split_once("://").map_or(address, |(_, rest)| rest);
    let all = &rest[..rest.find(['/', '?', '#']).unwrap_or(rest.len())];
    all.rsplit('@').next().unwrap_or(all)
}

/// Lo que quiere hacer quien pulsa Enter.
#[derive(Debug, Clone)]
pub enum Entry {
    Say(String),
    Avatar(Option<String>),
    Extrapolation(i32),
    /// Solo para administradores.
    Admin(Action),
    /// Solo para quien creó la sala.
    Password(Option<String>),
    Captcha(bool),
    ClearBans,
    SaveMap,
    /// No se manda nada: se explica por qué.
    Explain(String),
}

pub fn parse(text: &str) -> Option<Entry> {
    let text = text.trim();
    let Some(command) = text.strip_prefix('/') else {
        return (!text.is_empty()).then(|| Entry::Say(text.into()));
    };
    let mut words = command.split_whitespace();
    let name = words.next().unwrap_or_default().to_lowercase();
    let argument = words.next();
    let explain = |text: &str| Entry::Explain(text.into());
    Some(match (name.as_str(), argument) {
        ("avatar", Some(avatar)) => Entry::Avatar(Some(avatar.chars().take(2).collect())),
        ("avatar" | "clear_avatar", None) => Entry::Avatar(None),
        ("extrapolation", Some(ms)) if ms.parse().is_ok_and(|ms: i32| EXTRAPOLATION.contains(&ms)) => {
            Entry::Extrapolation(ms.parse().unwrap_or(0))
        }
        ("extrapolation", _) => Entry::Explain(tr!(
            "Escribe /extrapolation y un número entre {} y {}",
            EXTRAPOLATION.start(),
            EXTRAPOLATION.end()
        )),
        ("set_password", Some(_)) => {
            let password = command.trim_start()[name.len()..].trim();
            Entry::Password(Some(password.chars().take(30).collect()))
        }
        ("clear_password", _) => Entry::Password(None),
        ("clear_bans", _) => Entry::ClearBans,
        ("recaptcha", Some("on")) => Entry::Captcha(true),
        ("recaptcha", Some("off")) => Entry::Captcha(false),
        ("recaptcha", _) => explain(t("Escribe /recaptcha on o /recaptcha off")),
        ("store", _) => Entry::SaveMap,
        ("kick_ratelimit", first) => {
            let numbers: Vec<i32> = first.into_iter().chain(words).filter_map(|n| n.parse().ok()).collect();
            match numbers[..] {
                [min, rate, burst] => Entry::Admin(Action::SetKickRate { min, rate, burst }),
                _ => explain(t("Escribe /kick_ratelimit y tres números: mínimo, ritmo y ráfaga. Por ejemplo, 2 0 1")),
            }
        }
        ("colors", team) => colors(team, &words.collect::<Vec<_>>()).map_or_else(
            || explain(t("Escribe /colors red 60 FFFFFF E56E56 AA3322, o /colors red clear")),
            Entry::Admin,
        ),
        // Como en la web, lo que empieza por / no llega a la sala: un error no se cuela en el chat.
        _ => explain(t(
            "Comandos: /avatar 10 · /clear_avatar · /extrapolation 20 · /store · /colors · /kick_ratelimit · /set_password · /clear_password · /clear_bans · /recaptcha",
        )),
    })
}

/// `/colors equipo ángulo color-del-avatar franja…`, o `/colors equipo clear`.
fn colors(team: Option<&str>, words: &[&str]) -> Option<Action> {
    let (team, own) = match team? {
        "red" => (Team::Red, 0xe56e56),
        "blue" => (Team::Blue, 0x5689e5),
        _ => return None,
    };
    let mut colors = TeamColors { angle: 0, text: 0xffffff, stripes: vec![own] };
    if words != ["clear"] {
        let hex = |text: &&str| i32::from_str_radix(text, 16).ok().filter(|c| (0..=0xffffff).contains(c));
        let (angle, rest) = words.split_first()?;
        let (text, stripes) = rest.split_first()?;
        colors.angle = (angle.parse::<i32>().ok()?.rem_euclid(360) * 256 / 360) as u8;
        colors.text = hex(text)?;
        if !stripes.is_empty() {
            colors.stripes = stripes.iter().map(hex).collect::<Option<_>>().filter(|s: &Vec<_>| s.len() <= 3)?;
        }
    }
    Some(Action::SetColors { team, colors })
}

/// Cómo se nombra a alguien en el chat.
fn handle(name: &str) -> String {
    format!("@{}", name.replace(' ', "_"))
}

pub fn mentions(text: &str, name: &str) -> bool {
    !name.is_empty() && text.contains(&handle(name))
}

/// Para enseñar nicks, salas y mensajes: los huecos invisibles que mucha gente usa, y que ninguna letra de Windows
/// dibuja, pasan a ser espacios. Las marcas que dan la vuelta al texto se quitan,
/// y también los signos que ya llegan rotos de la sala.
pub fn readable(text: &str) -> String {
    let blank = |c| if matches!(c, '\u{115F}' | '\u{1160}' | '\u{2800}' | '\u{3164}' | '\u{FFA0}') { ' ' } else { c };
    text.chars()
        .filter(|c| !matches!(c, '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' | '\u{FFFD}'))
        .map(blank)
        .collect()
}

/// Minúsculas y sin tildes, para buscar sin fijarse en ellas.
pub fn plain(text: &str) -> String {
    let simple = |c| match c {
        'á' | 'à' | 'ä' | 'â' | 'ã' => 'a',
        'é' | 'è' | 'ë' | 'ê' => 'e',
        'í' | 'ì' | 'ï' | 'î' => 'i',
        'ó' | 'ò' | 'ö' | 'ô' | 'õ' => 'o',
        'ú' | 'ù' | 'ü' | 'û' => 'u',
        'ñ' => 'n',
        'ç' => 'c',
        c => c,
    };
    text.chars().flat_map(char::to_lowercase).map(simple).collect()
}

/// Nombres que encajan con la mención a medio escribir, y dónde empieza esta.
fn suggestions(text: &str, names: &[String]) -> Option<(usize, Vec<String>)> {
    let start = text.rfind('@')?;
    let typed = &text[start + 1..];
    if typed.contains(char::is_whitespace) {
        return None;
    }
    let typed = plain(typed);
    let mut found: Vec<_> =
        names.iter().filter_map(|name| Some((plain(&handle(name)).find(&typed)?, handle(name)))).collect();
    found.sort_by_key(|(at, _)| *at);
    found.truncate(6);
    (!found.is_empty()).then(|| (start, found.into_iter().map(|(_, handle)| handle).collect()))
}

#[derive(Default)]
pub struct Chat {
    lines: Vec<Line>,
    /// Los que ha habido.
    count: u64,
    /// El enlace que se ha pulsado, hasta que se decide si abrirlo.
    link: Option<String>,
    message: String,
    sent: Vec<String>,
    /// Qué mensaje anterior se está mirando.
    recalled: Option<usize>,
    chosen: usize,
    /// La letra y su tamaño, si se han elegido.
    pub font: Option<(Face, f32)>,
    /// Con las letras y los huecos de HaxBall.
    pub classic: bool,
}

impl Chat {
    pub fn add(&mut self, text: String, color: Color32, style: Style) {
        let text = readable(&text);
        self.lines.push(Line { number: self.count, links: links(&text), text, color, style });
        self.count += 1;
        let extra = self.lines.len().saturating_sub(LINES);
        self.lines.drain(..extra);
    }

    pub fn say(&mut self, text: impl Into<String>) {
        self.add(text.into(), theme::NOTICE, Style::default());
    }

    fn recall(&mut self, older: bool) {
        let last = self.sent.len().checked_sub(1);
        self.recalled = match (self.recalled, older) {
            (None, true) => last,
            (Some(at), true) => Some(at.saturating_sub(1)),
            (Some(at), false) if Some(at) != last => Some(at + 1),
            (_, false) => None,
        };
        self.message = self.recalled.and_then(|at| self.sent.get(at)).cloned().unwrap_or_default();
    }

    fn remember(&mut self, text: &str) {
        self.recalled = None;
        if self.sent.last().is_none_or(|last| last != text) {
            self.sent.push(text.into());
            let extra = self.sent.len().saturating_sub(REMEMBERED);
            self.sent.drain(..extra);
        }
    }

    /// Dibuja el chat. `typing` dice si se está escribiendo, y se actualiza al empezar o terminar.
    pub fn show(&mut self, ui: &mut Ui, typing: &mut bool, names: &[String]) -> Option<Entry> {
        let mut entry = None;
        let id = Id::unique("escribir");
        ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
            if *typing {
                self.special_keys(ui, id, names);
            }
            let edit = TextEdit::singleline(&mut self.message)
                .id(id)
                .char_limit(MAX_CHAT)
                .margin(Margin::symmetric(8, i8::from(!self.classic)))
                .font(if self.classic { theme::plain(14.0) } else { FontId::proportional(14.5) })
                .align(egui::Align2::LEFT_CENTER)
                // El tabulador completa nombres en vez de saltar a otro sitio.
                .lock_focus(true)
                .desired_width(f32::INFINITY);
            let response = ui.add(edit);
            if response.changed() {
                (self.chosen, self.recalled) = (0, None);
            }
            if response.gained_focus() {
                *typing = true;
            }
            if response.lost_focus() {
                if ui.input(|i| i.key_pressed(Key::Enter)) {
                    let text = std::mem::take(&mut self.message);
                    entry = parse(&text);
                    if entry.is_some() {
                        self.remember(text.trim());
                    }
                }
                *typing = false;
            } else if *typing && !response.has_focus() {
                response.request_focus();
            }
            ui.add_space(2.0);
            let pressed = ui.with_layout(Layout::top_down(Align::Min), |ui| self.log(ui)).inner;
            self.link = pressed.or(self.link.take());
            if *typing && let Some((_, found)) = suggestions(&self.message, names) {
                self.show_names(ui, response.rect.left_top(), &found);
            }
        });
        entry
    }

    /// Los nombres que encajan con lo escrito, encima de la caja.
    fn show_names(&self, ui: &Ui, corner: Pos2, found: &[String]) {
        let painter = ui.ctx().layer_painter(LayerId::new(Order::Foreground, Id::unique("nombres")));
        let row = size(220.0, 22.0);
        let top = corner - size(0.0, row.y * found.len() as f32 + 3.0);
        for (i, name) in found.iter().enumerate() {
            let rect = Rect::from_min_size(top + size(0.0, row.y * i as f32), row);
            let chosen = i == self.chosen % found.len();
            painter.rect_filled(rect, 0.0, if chosen { theme::HOVER } else { theme::DARK });
            let painter = painter.with_clip_rect(rect);
            let at = rect.left_center() + size(8.0, 0.0);
            painter.text(at, Align2::LEFT_CENTER, name, FontId::proportional(14.0), theme::TEXT);
        }
    }

    /// Los mensajes. Devuelve el enlace que se pulse.
    fn log(&self, ui: &mut Ui) -> Option<String> {
        let font = self.font.unwrap_or((Face::Usual, 14.0));
        let mut pressed = None;
        ScrollArea::vertical().stick_to_bottom(true).auto_shrink(false).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 3.0;
            for line in &self.lines {
                ui.push_id(line.number, |ui| {
                    if !line.style.announcement {
                        pressed = line.show(ui, font, self.classic).or(pressed.take());
                        return;
                    }
                    let (left, width) = (ui.cursor().left(), ui.available_width() - 8.0);
                    let label = ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        ui.add_space(8.0);
                        ui.vertical(|ui| {
                            ui.set_width(width);
                            pressed = line.show(ui, font, self.classic).or(pressed.take());
                        });
                    });
                    let bar = Rect::from_x_y_ranges(left..=left + 3.0, label.response.rect.y_range());
                    ui.painter().rect_filled(bar, 0.0, theme::LINE);
                });
            }
        });
        pressed
    }

    /// Hay una pregunta sobre un enlace.
    pub fn is_asking(&self) -> bool {
        self.link.is_some()
    }

    pub fn cancel(&mut self) {
        self.link = None;
    }

    /// Antes de abrir un enlace se ve a qué web lleva.
    pub fn ask(&mut self, ui: &Ui) {
        let Some(address) = &self.link else { return };
        let mut done = false;
        theme::dialog(ui, t("Abrir enlace"), 420.0, |ui| {
            ui.label(tr!("Se abrirá en tu navegador la web {}", host(address)));
            ui.add(Label::new(RichText::new(address).weak()).wrap_mode(egui::TextWrapMode::Wrap));
            ui.horizontal(|ui| {
                if ui.button(t("Abrir enlace")).clicked() {
                    system::open_web(address);
                    done = true;
                }
                if ui.button(t("Copiar enlace")).clicked() {
                    ui.ctx().copy_text(address.clone());
                    done = true;
                }
                done |= ui.button(t("Cancelar")).clicked();
            });
        });
        if done {
            self.link = None;
        }
    }

    /// Flechas y tabulador, antes de que los vea la caja de texto.
    fn special_keys(&mut self, ui: &mut Ui, id: Id, names: &[String]) {
        let pressed = |key| ui.input_mut(|i| i.consume_key(Modifiers::NONE, key));
        let (up, down, tab) = (pressed(Key::ArrowUp), pressed(Key::ArrowDown), pressed(Key::Tab));
        if !(up || down || tab) {
            return;
        }
        if let Some((start, found)) = suggestions(&self.message, names) {
            let count = found.len();
            if tab {
                let name = &found[self.chosen % count];
                self.message.truncate(start);
                self.message.push_str(name);
                self.message.push(' ');
                self.chosen = 0;
            } else {
                self.chosen = (self.chosen % count + if down { 1 } else { count - 1 }) % count;
            }
        } else if up || down {
            self.recall(up);
        }
        // El cursor va al final de lo que se acaba de poner.
        if let Some(mut state) = TextEdit::load_state(ui.ctx(), id) {
            let end = CCursor::new(self.message.chars().count());
            state.cursor.set_char_range(Some(egui::text::CCursorRange::one(end)));
            state.store(ui.ctx(), id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn same(read: Option<Entry>, expected: Option<Entry>) {
        assert_eq!(format!("{read:?}"), format!("{expected:?}"));
    }

    #[test]
    fn los_huecos_invisibles_se_ensenan_como_espacios() {
        assert_eq!(readable("\u{3164}Luih\u{3164}10 ñ 🥇"), " Luih 10 ñ 🥇");
        assert_eq!(readable("a\u{202E}b"), "ab");
        assert_eq!(readable("\u{FFFD}\u{FFFD} Sala"), " Sala");
    }

    #[test]
    fn ordenes_de_administrador() {
        same(parse("/set_password  una clave "), Some(Entry::Password(Some("una clave".into()))));
        same(parse("/clear_password"), Some(Entry::Password(None)));
        same(parse("/recaptcha on"), Some(Entry::Captcha(true)));
        let kick = Action::SetKickRate { min: 2, rate: 15, burst: 3 };
        same(parse("/kick_ratelimit 2 15 3"), Some(Entry::Admin(kick)));
        let colors = |angle, text, stripes: &[i32]| {
            let colors = TeamColors { angle, text, stripes: stripes.into() };
            Some(Entry::Admin(Action::SetColors { team: Team::Red, colors }))
        };
        same(parse("/colors red 60 FFffFF E56E56 aa3322"), colors(42, 0xffffff, &[0xe56e56, 0xaa3322]));
        same(parse("/colors red 0 1"), colors(0, 1, &[0xe56e56]));
        same(parse("/colors red clear"), colors(0, 0xffffff, &[0xe56e56]));
        for bad in [
            "/colors",
            "/colors green clear",
            "/colors red",
            "/colors red x 1",
            "/colors red 0 1 1 2 3 4",
            "/colors red 0 1000000",
            "/colors red 0 -1",
            "/kick_ratelimit 1 2",
            "/recaptcha",
            "/set_password",
        ] {
            assert!(matches!(parse(bad), Some(Entry::Explain(_))), "{bad}");
        }
    }

    #[test]
    fn los_comandos_no_llegan_a_la_sala() {
        same(parse("  hola /avatar "), Some(Entry::Say("hola /avatar".into())));
        same(parse("!login 123"), Some(Entry::Say("!login 123".into())));
        same(parse("   "), None);
        same(parse("/avatar 107"), Some(Entry::Avatar(Some("10".into()))));
        same(parse("/clear_avatar"), Some(Entry::Avatar(None)));
        for ms in [30, 1000, -200] {
            same(parse(&format!("/extrapolation {ms}")), Some(Entry::Extrapolation(ms)));
        }
        for text in ["/extrapolation", "/extrapolation x", "/extrapolation 1001", "/login clave", "/"] {
            assert!(matches!(parse(text), Some(Entry::Explain(_))), "{text}");
        }
    }

    #[test]
    fn menciones() {
        let names = ["Luih".to_owned(), "El Ñandú 7".into(), "luisa".into()];
        assert!(mentions("oye @El_Ñandú_7 pasa", "El Ñandú 7"));
        assert!(!mentions("Luih pasa", "Luih") && !mentions("@", ""));
        assert_eq!(suggestions("pasa @lui", &names), Some((5, vec!["@Luih".into(), "@luisa".into()])));
        assert_eq!(suggestions("@nandu", &names), Some((0, vec!["@El_Ñandú_7".into()])));
        assert_eq!(suggestions("@Luih ya", &names), None);
        assert_eq!(suggestions("hola", &names), None);
    }

    #[test]
    fn las_flechas_recorren_lo_enviado() {
        let mut chat = Chat::default();
        for text in ["uno", "dos", "dos", "tres"] {
            chat.remember(text);
        }
        let mut seen = Vec::new();
        for older in [true, true, true, true, false, false, false] {
            chat.recall(older);
            seen.push(chat.message.clone());
        }
        assert_eq!(seen, ["tres", "dos", "uno", "uno", "dos", "tres", ""]);
    }

    #[test]
    fn encuentra_los_enlaces_y_no_se_deja_enganar() {
        let of = |text: &str| links(text).into_iter().map(|link| link.address).collect::<Vec<_>>();
        assert_eq!(of("ñ entra a https://a.com/x?y=1, o (www.b.net)."), ["https://a.com/x?y=1", "https://www.b.net"]);
        assert_eq!(of("DISCORD.GG/abc y HTTP://c.org"), ["https://DISCORD.GG/abc", "HTTP://c.org"]);
        for nothing in ["", "hola", "https://", "http://x", "file://a.b/c", "ms-settings:x.y", "xwww.a.com", "www."] {
            assert_eq!(of(nothing), Vec::<String>::new(), "{nothing}");
        }
        // Se corta donde deja de ser una dirección corriente.
        assert_eq!(of("https://a.com/\"x"), ["https://a.com/"]);
        let text = "ñ https://a.com ñ";
        assert_eq!(&text[links(text)[0].place.clone()], "https://a.com");
        assert_eq!(host("https://banco.com@otra.net/banco.com"), "otra.net");
    }

    #[test]
    fn un_mensaje_se_selecciona_y_se_copia() {
        let context = egui::Context::default();
        theme::apply(&context);
        let mut chat = Chat::default();
        chat.say("Tu codigo: AB12-CD34");
        let mut step = |events| {
            let input = egui::RawInput { events, ..Default::default() };
            let mut output = context.run_ui(input, |ui| _ = chat.show(ui, &mut false, &[]));
            output.textures_delta.clear();
            output.platform_output.commands
        };
        step(vec![]);
        let row = egui::pos2(4.0, 9.0);
        let button = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        let end = row + size(600.0, 0.0);
        step(vec![egui::Event::PointerMoved(row)]);
        step(vec![button(row - size(4.0, 0.0), true)]);
        step(vec![egui::Event::PointerMoved(end)]);
        step(vec![button(end, false)]);
        let copied = step(vec![egui::Event::Copy]);
        let copied = copied.iter().find_map(|command| match command {
            egui::OutputCommand::CopyText(text) => Some(text.as_str()),
            _ => None,
        });
        assert_eq!(copied, Some("Tu codigo: AB12-CD34"));
    }

    /// Dibuja el chat una vez con esas pulsaciones, como lo haría la ventana.
    fn frame(context: &egui::Context, chat: &mut Chat, typing: &mut bool, events: Vec<egui::Event>) -> Option<Entry> {
        let mut entry = None;
        let input = egui::RawInput { events, ..Default::default() };
        let names = ["bot 100".to_owned(), "bot 101".into(), "Ana".into()];
        let mut output = context.run_ui(input, |ui| entry = chat.show(ui, typing, &names));
        output.textures_delta.clear();
        entry
    }

    #[test]
    fn se_escribe_se_completa_y_se_manda() {
        let context = egui::Context::default();
        theme::apply(&context);
        let (mut chat, mut typing) = (Chat::default(), true);
        let text = |text: &str| egui::Event::Text(text.into());
        let key = |key| {
            let event = |pressed| egui::Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers: Modifiers::NONE,
            };
            vec![event(true), event(false)]
        };
        let mut step = |typing: &mut bool, events| frame(&context, &mut chat, typing, events);
        for _ in 0..2 {
            same(step(&mut typing, vec![]), None);
        }
        step(&mut typing, vec![text("pasa @bo")]);
        step(&mut typing, key(Key::ArrowDown));
        step(&mut typing, key(Key::Tab));
        assert!(typing, "el tabulador no saca del chat");
        step(&mut typing, vec![text("ya")]);
        same(step(&mut typing, key(Key::Enter)), Some(Entry::Say("pasa @bot_101 ya".into())));
        assert!(!typing);
        // Cerrado, escribir no hace nada; con las flechas vuelve lo anterior.
        step(&mut typing, vec![text("x")]);
        typing = true;
        for _ in 0..2 {
            step(&mut typing, vec![]);
        }
        step(&mut typing, key(Key::ArrowUp));
        same(step(&mut typing, key(Key::Enter)), Some(Entry::Say("pasa @bot_101 ya".into())));
        typing = true;
        for _ in 0..2 {
            step(&mut typing, vec![]);
        }
        same(step(&mut typing, key(Key::Escape)), None);
        assert!(!typing, "Esc cierra el chat");
    }
}
