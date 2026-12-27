//! Ajustes y perfiles.

use std::sync::atomic::Ordering;

use egui::{
    Align, Button, ComboBox, DragValue, Grid, Layout, RichText, ScrollArea, Sense, Slider, TextEdit, Ui, vec2 as size,
};
use nucleo::{
    event::{Action, Event},
    room::Room,
    stadium::{Team, vec2},
};
use red::{identity::Identity, sync::EXTRAPOLATION};
use winit::keyboard::KeyCode;

use crate::{
    Shared,
    field::{self, Shot, depth::Effects},
    keys::{ACTIONS, Controls, label},
    lock,
    look::{Depth, Look, MODES, Mode, NAME_SIZE, STRIPE, STYLES},
    recordings,
    settings::{self, CHAT_HEIGHT, CHAT_OPACITY, FPS, FrameRate, MAX_NICK, MENUS, Profile, RESOLUTION, Settings},
    theme,
};

/// Para qué se espera una tecla.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Wanted {
    Game(i32),
    /// Un atajo de chat nuevo.
    Message,
}

#[derive(Default, Clone, Copy, PartialEq)]
enum Tab {
    #[default]
    Graphics,
    Screen,
    Chat,
    Sound,
    Keys,
    Game,
    Profile,
}

const TABS: [(Tab, &str); 7] = [
    (Tab::Graphics, "Gráficos"),
    (Tab::Screen, "Pantalla"),
    (Tab::Chat, "Chat"),
    (Tab::Sound, "Sonido"),
    (Tab::Keys, "Teclas"),
    (Tab::Game, "Partida"),
    (Tab::Profile, "Perfil"),
];

#[derive(Default)]
pub struct Options {
    tab: Tab,
    preview: Option<Preview>,
    wanted: Option<Wanted>,
    key_problem: bool,
    new_message: String,
    new_nick: String,
    pasted_key: String,
    adding: bool,
    deleting: bool,
    /// Lo último que pasó con los perfiles, y si fue mal.
    news: Option<(String, bool)>,
}

impl Options {
    /// `playing` esconde lo que no se puede cambiar dentro de una sala.
    pub fn show(&mut self, ui: &mut Ui, settings: &mut Settings, shared: &Shared, playing: bool) {
        self.take_key(settings, shared);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            for (tab, name) in TABS {
                if (tab != Tab::Profile || !playing) && ui.add(Button::selectable(self.tab == tab, name)).clicked() {
                    self.tab = tab;
                }
            }
        });
        ui.add_space(6.0);
        ScrollArea::vertical().id_salt(self.tab as u8).auto_shrink(false).show(ui, |ui| match self.tab {
            Tab::Graphics => {
                let preview = self.preview.get_or_insert_with(Preview::new);
                graphics(ui, settings, preview);
            }
            Tab::Screen => screen(ui, settings),
            Tab::Chat => {
                chat(ui, settings);
                ui.add_space(8.0);
                ui.label(RichText::new("Atajos").font(theme::bold(15.0)));
                self.messages(ui, settings, shared);
            }
            Tab::Sound => sound(ui, settings),
            Tab::Keys => self.keys(ui, settings, shared),
            Tab::Game => game(ui, settings),
            Tab::Profile => self.profile(ui, settings, shared),
        });
        *lock(&shared.controls) = settings.controls.clone();
    }

    /// Al salir de los ajustes ya no se espera ninguna tecla.
    pub fn close(&mut self, shared: &Shared) {
        shared.capturing.store(false, Ordering::Relaxed);
        *self = Self::default();
    }

    fn want(&mut self, wanted: Wanted, shared: &Shared) {
        self.wanted = Some(wanted);
        self.key_problem = false;
        lock(&shared.captured).take();
        shared.capturing.store(true, Ordering::Relaxed);
    }

    fn take_key(&mut self, settings: &mut Settings, shared: &Shared) {
        let (Some(wanted), Some(key)) = (self.wanted, lock(&shared.captured).take()) else { return };
        self.wanted = None;
        if key == KeyCode::Escape {
            return;
        }
        let assigned = match wanted {
            Wanted::Game(action) => settings.controls.assign(key, action),
            Wanted::Message => {
                let text = self.new_message.trim().to_owned();
                let assigned = settings.controls.assign_message(key, text);
                if assigned {
                    self.new_message.clear();
                }
                assigned
            }
        };
        self.key_problem = !assigned;
    }

    fn keys(&mut self, ui: &mut Ui, settings: &mut Settings, shared: &Shared) {
        Grid::new("teclas").num_columns(2).spacing([24.0, 8.0]).show(ui, |ui| {
            for (action, name) in ACTIONS {
                ui.label(name);
                let row = Layout::left_to_right(Align::Min).with_main_wrap(true);
                ui.with_layout(row, |ui| {
                    let keys: Vec<_> =
                        settings.controls.game.iter().filter(|(_, a)| *a == action).map(|(k, _)| *k).collect();
                    if keys.is_empty() {
                        ui.colored_label(theme::BAD, "Sin tecla");
                    }
                    for key in keys {
                        if ui.button(format!("{}  ×", label(key))).on_hover_text("Quitar").clicked() {
                            settings.controls.game.retain(|(k, _)| *k != key);
                        }
                    }
                    let waiting = self.wanted == Some(Wanted::Game(action));
                    let text = if waiting { "Pulsa una tecla…" } else { "Añadir" };
                    if ui.add(Button::new(RichText::new(text).color(theme::QUIET))).clicked() {
                        self.want(Wanted::Game(action), shared);
                    }
                });
                ui.end_row();
            }
        });
        if self.key_problem {
            ui.colored_label(theme::BAD, "Esa tecla está reservada: Enter, Esc, F9 y F11 tienen siempre el mismo uso");
        }
        if ui.button("Volver a las teclas iniciales").clicked() {
            settings.controls.game = Controls::default().game;
            let used = settings.controls.game.clone();
            settings.controls.messages.retain(|(key, _)| used.iter().all(|(k, _)| k != key));
        }
        ui.weak("Enter: chat · Esc: equipos y salir · F9: grabar · F11: pantalla completa · Rueda: zoom");
    }

    fn messages(&mut self, ui: &mut Ui, settings: &mut Settings, shared: &Shared) {
        ui.weak("Escribe un mensaje y elige la tecla que lo manda.");
        let mut removed = None;
        for (key, text) in &mut settings.controls.messages {
            ui.horizontal(|ui| {
                ui.add_sized([90.0, 24.0], egui::Label::new(RichText::new(label(*key)).strong()));
                ui.add(TextEdit::singleline(text).char_limit(nucleo::event::MAX_CHAT).desired_width(360.0));
                if ui.button("Quitar").clicked() {
                    removed = Some(*key);
                }
            });
        }
        settings.controls.messages.retain(|(key, _)| Some(*key) != removed);
        ui.horizontal(|ui| {
            let edit = TextEdit::singleline(&mut self.new_message).hint_text("Buena esa");
            ui.add(edit.char_limit(nucleo::event::MAX_CHAT).desired_width(300.0));
            let waiting = self.wanted == Some(Wanted::Message);
            let text = if waiting { "Pulsa una tecla…" } else { "Elegir tecla" };
            if ui.add_enabled(!self.new_message.trim().is_empty(), Button::new(text)).clicked() {
                self.want(Wanted::Message, shared);
            }
        });
    }

    fn profile(&mut self, ui: &mut Ui, settings: &mut Settings, shared: &Shared) {
        ui.weak("Cada perfil tiene su nick, su avatar y su clave. La clave es lo que las salas usan para reconocerte.");
        let before = settings.current;
        ComboBox::from_id_salt("perfil").width(220.0).selected_text(title(settings.profile())).show_ui(ui, |ui| {
            for (i, profile) in settings.profiles.iter().enumerate() {
                ui.selectable_value(&mut settings.current, i, title(profile));
            }
        });
        if settings.current != before {
            (self.deleting, self.news) = (false, None);
        }
        Grid::new("perfil-datos").num_columns(2).spacing([24.0, 8.0]).show(ui, |ui| {
            let profile = settings.profile_mut();
            ui.label("Nick");
            ui.add(TextEdit::singleline(&mut profile.nick).char_limit(MAX_NICK).desired_width(220.0));
            ui.end_row();
            ui.label("Avatar");
            ui.add(TextEdit::singleline(&mut profile.avatar).char_limit(2).hint_text("2 letras").desired_width(80.0));
            ui.end_row();
        });
        ui.horizontal(|ui| {
            // En las pruebas no se toca el Administrador de credenciales.
            let real = shared.trial.is_none();
            if ui.add_enabled(real, Button::new("Copiar clave")).clicked() {
                self.news = Some(match settings::identity(settings.profile().id) {
                    Ok(identity) => {
                        ui.ctx().copy_text(identity.secret());
                        ("Clave copiada. Quien la tenga puede hacerse pasar por ti: no la compartas".into(), false)
                    }
                    Err(_) => ("Windows no dejó leer la clave".into(), true),
                });
            }
            if ui.add_enabled(real, Button::new("Perfil nuevo…")).clicked() {
                (self.adding, self.news) = (!self.adding, None);
            }
            if settings.profiles.len() > 1 && real {
                if !self.deleting {
                    self.deleting = ui.button("Borrar perfil…").clicked();
                } else {
                    ui.colored_label(theme::BAD, "Su clave se borra para siempre.");
                    if ui.button("Borrar").clicked() {
                        self.delete(settings);
                    }
                    if ui.button("Cancelar").clicked() {
                        self.deleting = false;
                    }
                }
            }
        });
        if self.adding {
            ui.group(|ui| self.new_profile(ui, settings));
        }
        if let Some((news, bad)) = &self.news {
            ui.colored_label(if *bad { theme::BAD } else { theme::GOOD }, news);
        }
    }

    fn new_profile(&mut self, ui: &mut Ui, settings: &mut Settings) {
        ui.label("Nick");
        ui.add(TextEdit::singleline(&mut self.new_nick).char_limit(MAX_NICK).desired_width(220.0));
        ui.label("Clave que ya tengas (opcional)");
        let edit = TextEdit::singleline(&mut self.pasted_key).password(true).hint_text("idkey.…");
        ui.add(edit.char_limit(400).desired_width(360.0));
        ui.horizontal_wrapped(|ui| {
            ui.weak("La de la web se copia en www.haxball.com/playerauth. Si lo dejas vacío, se crea una nueva.");
        });
        let ready = !self.new_nick.trim().is_empty();
        if ui.add_enabled(ready, Button::new("Crear perfil")).clicked() {
            self.create(settings);
        }
    }

    fn create(&mut self, settings: &mut Settings) {
        let pasted = self.pasted_key.trim();
        let identity = if pasted.is_empty() { Some(Identity::generate()) } else { Identity::parse(pasted) };
        let Some(identity) = identity else {
            self.news = Some(("Esa clave no es válida. Tiene que empezar por idkey".into(), true));
            return;
        };
        match settings::store_new(&settings.profiles, &identity) {
            Ok(id) => {
                let nick = self.new_nick.trim().to_owned();
                settings.profiles.push(Profile { id, nick, avatar: String::new() });
                settings.current = settings.profiles.len() - 1;
                settings.save();
                *self = Self { news: Some(("Perfil creado".into(), false)), tab: Tab::Profile, ..Self::default() };
            }
            Err(_) => self.news = Some(("Windows no dejó guardar la clave. No se ha creado el perfil".into(), true)),
        }
    }

    fn delete(&mut self, settings: &mut Settings) {
        self.deleting = false;
        self.news = Some(match settings::forget(settings.profile().id) {
            Ok(()) => {
                settings.profiles.remove(settings.current);
                settings.current = settings.current.min(settings.profiles.len() - 1);
                settings.save();
                ("Perfil borrado".into(), false)
            }
            Err(_) => ("Windows no dejó borrar la clave. El perfil sigue ahí".into(), true),
        });
    }
}

pub fn title(profile: &Profile) -> String {
    if profile.nick.trim().is_empty() { "Sin nick".into() } else { profile.nick.clone() }
}

fn percent(ui: &mut Ui, value: &mut f32, range: std::ops::RangeInclusive<f32>, name: &str) {
    let slider = Slider::new(value, range).custom_formatter(|v, _| format!("{:.0} %", v * 100.0));
    let parse = |text: &str| text.trim().trim_end_matches('%').trim().parse::<f64>().ok().map(|v| v / 100.0);
    ui.add(slider.custom_parser(parse).text(name));
}

fn sound(ui: &mut Ui, settings: &mut Settings) {
    percent(ui, &mut settings.volume, 0.0..=1.0, "Volumen");
    ui.checkbox(&mut settings.chat_sound, "Mensajes del chat");
    ui.checkbox(&mut settings.mention_sound, "Cuando te nombran con @");
    ui.checkbox(&mut settings.crowd_sound, "Público, según lo cerca que esté la pelota de una portería");
}

fn screen(ui: &mut Ui, settings: &mut Settings) {
    ui.horizontal(|ui| {
        ui.label("Menú");
        for (menu, _, name) in MENUS {
            ui.selectable_value(&mut settings.menu, menu, name);
        }
    });
    ui.checkbox(&mut settings.fullscreen, "Pantalla completa (F11)");
    ui.horizontal(|ui| {
        ui.label("Imágenes por segundo");
        let rate = &mut settings.frame_rate;
        ui.selectable_value(rate, FrameRate::Screen, "Las del monitor");
        let limit = if let FrameRate::Limit(limit) = rate { *limit } else { 144 };
        ui.selectable_value(rate, FrameRate::Limit(limit), "Límite");
        if let FrameRate::Limit(limit) = rate {
            ui.add(DragValue::new(limit).range(FPS));
        }
        ui.selectable_value(rate, FrameRate::Unlimited, "Sin límite");
    });
    ui.weak("Las del monitor es lo más suave. Sin límite responde antes, pero gasta más.");
    percent(ui, &mut settings.resolution, RESOLUTION, "Resolución de la partida");
    ui.weak("Bájala solo si la partida va a tirones en un PC lento.");
}

fn game(ui: &mut Ui, settings: &mut Settings) {
    // Los valores raros se quedan para el comando: en la barra solo estorban.
    let range = settings.extrapolation.min(0)..=settings.extrapolation.max(100).min(*EXTRAPOLATION.end());
    ui.add(Slider::new(&mut settings.extrapolation, range).suffix(" ms").text("Extrapolación"));
    ui.weak("Adelanta lo que ves para compensar el ping. Con 0 se ve lo más fiel.");
    ui.checkbox(&mut settings.record_matches, "Grabar todas las partidas");
    ui.horizontal(|ui| {
        ui.weak(format!("Se guardan en {}. Las de menos de 30 segundos, no.", recordings::folder().display()));
        if ui.button("Abrir carpeta").clicked() {
            recordings::open_folder();
        }
    });
    ui.checkbox(&mut settings.monitor, "Monitor de conexión");
    ui.weak("Ping, paquetes perdidos y cortes del último minuto. También se abre pulsando sobre el ping.");
    ui.horizontal(|ui| {
        ui.weak("Si algo falla, queda apuntado en tu PC.");
        if ui.button("Ver registros").clicked()
            && let Some(folder) = settings::folder()
        {
            recordings::show_folder(&folder);
        }
    });
}

fn chat(ui: &mut Ui, settings: &mut Settings) {
    percent(ui, &mut settings.chat_opacity, CHAT_OPACITY, "Opacidad del fondo");
    ui.add(Slider::new(&mut settings.chat_height, CHAT_HEIGHT).fixed_decimals(0).text("Alto"));
    ui.add(Slider::new(&mut settings.chat_focus_height, CHAT_HEIGHT).fixed_decimals(0).text("Alto al escribir"));
    ui.checkbox(&mut settings.chat_wide, "Fondo de lado a lado");
}

/// El modo y todo lo que se puede cambiar en él.
fn graphics(ui: &mut Ui, settings: &mut Settings, preview: &mut Preview) {
    ui.horizontal(|ui| {
        for (mode, _, name) in MODES {
            ui.selectable_value(&mut settings.mode, mode, name);
        }
        ui.weak(match settings.mode {
            Mode::Classic => "Como HaxBall",
            Mode::Light => "Colores lisos: lo que menos cuesta dibujar",
            Mode::Experimental => "Volumen, luz y sombras",
        });
    });
    preview.draw(ui, settings);
    let mode = settings.mode;
    let look = settings.look_mut();
    if let Some(depth) = &mut look.depth {
        volume(ui, depth);
    }
    ui.columns(2, |columns| {
        let ui = &mut columns[0];
        let mut own = look.grass.is_some();
        ui.horizontal(|ui| {
            if ui.checkbox(&mut own, "Césped de otro color").clicked() {
                look.grass = own.then_some([0x4f, 0x8a, 0x58]);
            }
            if let Some(grass) = &mut look.grass {
                ui.color_edit_button_srgb(grass);
            }
        });
        for (color, name) in [(&mut look.red, "Equipo rojo"), (&mut look.blue, "Equipo azul")] {
            ui.horizontal(|ui| {
                ui.color_edit_button_srgb(color);
                ui.label(name);
            });
        }
        ui.checkbox(&mut look.room_colors, "Usar los colores que ponga la sala");
        percent(ui, &mut look.stripes, 0.0..=1.0, "Franjas");
        if look.stripes > 0.0 {
            ui.add(Slider::new(&mut look.stripe_width, STRIPE).fixed_decimals(0).text("Ancho de franja"));
        }
        let ui = &mut columns[1];
        percent(ui, &mut look.ring, 0.0..=1.0, "Tu aro");
        ui.checkbox(&mut look.names, "Nombres");
        ui.add_enabled_ui(look.names, |ui| {
            ui.checkbox(&mut look.own_name, "También el tuyo");
            ui.add(Slider::new(&mut look.name_size, NAME_SIZE).fixed_decimals(0).text("Tamaño del nombre"));
        });
        ui.checkbox(&mut look.avatars, "Avatares");
        ui.checkbox(&mut look.typing, "Globo de quien escribe");
        ui.checkbox(&mut look.arrows, "Flechas hacia lo que no se ve");
    });
    let original = Look::new(mode);
    if ui.add_enabled(*look != original, Button::new("Dejarlo como venía")).clicked() {
        *look = original;
    }
    ui.weak("Cada modo recuerda lo suyo. Los cambios solo los ves tú.");
}

/// Lo que solo tiene el modo experimental.
fn volume(ui: &mut Ui, depth: &mut Depth) {
    ui.horizontal(|ui| {
        ui.label("Estilos");
        for (name, style) in STYLES {
            if ui.selectable_label(*depth == style, name).clicked() {
                *depth = style;
            }
        }
    });
    let mut values = depth.values();
    let half = values.len().div_ceil(2);
    ui.columns(2, |columns| {
        for (i, (_, name, value)) in values.iter_mut().enumerate() {
            percent(&mut columns[usize::from(i >= half)], value, 0.0..=1.0, name);
        }
        columns[1].weak("Inclinada, las distancias engañan");
    });
    ui.add_space(6.0);
}

/// Una jugada quieta donde se ve cada cambio.
struct Preview(Room, Effects);

impl Preview {
    fn new() -> Self {
        let mut room = Room::new("".into());
        let mut apply = |action| room.apply(Event { by: 0, action }, &mut ());
        let players =
            [(7, "Tato", Team::Red), (10, "Luih", Team::Red), (5, "Kaiser", Team::Blue), (1, "Gato", Team::Blue)];
        for (id, name, team) in players {
            apply(Action::Join {
                id,
                name: Some(name.into()),
                flag: None,
                avatar: Some(id.to_string().as_str().into()),
            });
            apply(Action::SetTeam { player: id, team });
        }
        apply(Action::StartGame);
        let places = [(7, (150.0, -45.0)), (10, (235.0, 15.0)), (5, (290.0, -26.0)), (1, (350.0, 20.0))];
        for player in &mut room.players {
            player.typing = player.id == 5;
        }
        let discs = room.players.iter().map(|p| (p.id, p.disc)).collect::<Vec<_>>();
        if let Some(game) = &mut room.game {
            for (id, (x, y)) in places {
                let disc = discs.iter().find(|(player, _)| *player == id).and_then(|(_, disc)| *disc);
                if let Some(disc) = disc.and_then(|disc| game.discs.get_mut(disc)) {
                    disc.pos = vec2(x, y);
                }
            }
            if let Some(ball) = game.discs.first_mut() {
                ball.pos = vec2(268.0, 22.0);
            }
        }
        Self(room, Effects::default())
    }

    fn draw(&mut self, ui: &mut Ui, settings: &Settings) {
        let (rect, _) = ui.allocate_exact_size(size(ui.available_width(), 150.0), Sense::hover());
        let shot = Shot { camera: vec2(260.0, 0.0), scale: 1.1, clear: rect };
        let painter = ui.painter_at(rect);
        if settings.mode == Mode::Experimental {
            self.1.draw(&painter, &self.0, 10, &shot, settings.look());
        } else {
            field::draw(&painter, &self.0, 10, &shot, settings.mode, settings.look());
        }
    }
}
