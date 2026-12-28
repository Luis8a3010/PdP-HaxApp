//! Ajustes y perfiles. Son los mismos en el menú y dentro de la partida.

use idiomas::{LANGUAGES, t, tr};
use std::{sync::atomic::Ordering, time::Duration};

use egui::{
    Button, CollapsingHeader, Color32, ComboBox, Rect, RichText, Role, ScrollArea, Sense, Slider, Stroke, TextEdit, Ui,
    UiBuilder, WidgetInfo, pos2, vec2 as size,
};
use nucleo::{
    event::{Action, Event},
    room::Room,
    stadium::{Team, vec2},
};
use red::{identity::Identity, sync::EXTRAPOLATION};
use winit::keyboard::KeyCode;

use crate::{
    Shared, arena,
    backdrop::Mask,
    checkup::{self, Checkup, Report},
    clean::{self, BAD, GOLD, GOOD, QUIET, choice, percent, row, slider, strong, text, toggle, word},
    encore::{KEEPS, PLACES},
    field::{
        Shot,
        depth::{Effects, Style},
    },
    keys::{ACTIONS, Controls, SIGHTS, Sight, label},
    lettering::{self, CHAT_SIZE, Lettering},
    lock,
    look::{Depth, Look, MODES, Mode, NAME_SIZE, STRIPE, STYLES},
    originals::State,
    recordings,
    settings::{
        self, CHAT_HEIGHT, CHAT_OPACITY, FPS, FrameRate, GAMEPLAYS, Gameplay, MAX_NICK, MENUS, Profile, RESOLUTION,
        Settings,
    },
    sound::{Audio, KITS, Kit},
    system::{self, Link},
    update,
};

/// Para qué se espera una tecla.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Wanted {
    Game(i32),
    /// Un atajo de chat nuevo.
    Message,
    Sight(Sight),
}

#[derive(Default, Clone, Copy, PartialEq)]
enum Tab {
    #[default]
    Speed,
    Link,
    Graphics,
    Letters,
    Screen,
    Chat,
    Sound,
    Keys,
    Game,
    Profile,
}

/// El perfil va al final porque dentro de una sala no se puede cambiar.
const TABS: [(Tab, &str); 10] = [
    (Tab::Speed, "Rendimiento"),
    (Tab::Link, "Conexión"),
    (Tab::Graphics, "Gráficos"),
    (Tab::Letters, "Letras"),
    (Tab::Screen, "Pantalla"),
    (Tab::Chat, "Chat"),
    (Tab::Sound, "Sonido"),
    (Tab::Keys, "Teclas"),
    (Tab::Game, "Partida"),
    (Tab::Profile, "Perfil"),
];
pub const NAMES: [&str; TABS.len()] = {
    let mut names = [""; TABS.len()];
    let mut i = 0;
    while i < TABS.len() {
        names[i] = TABS[i].1;
        i += 1;
    }
    names
};

#[derive(Default)]
pub struct Options {
    tab: Tab,
    preview: Option<Preview>,
    checkup: Option<Checkup>,
    power_problem: bool,
    wanted: Option<Wanted>,
    key_problem: bool,
    new_message: String,
    new_nick: String,
    pasted_key: String,
    adding: bool,
    deleting: bool,
    /// Lo último que pasó con los perfiles, y si fue mal.
    news: Option<(String, bool)>,
    /// Para escuchar los sonidos fuera de una sala.
    audio: Option<Audio>,
}

impl Options {
    pub fn chosen(&self) -> usize {
        self.tab as usize
    }

    pub fn choose(&mut self, at: usize) {
        self.tab = TABS[at.min(TABS.len() - 1)].0;
    }

    /// Dentro de una sala: las opciones van en fila, y no sale el perfil.
    pub fn show_in_room(&mut self, ui: &mut Ui, settings: &mut Settings, shared: &Shared, mask: Mask) {
        if let Some(at) = clean::nav_row(ui, &NAMES.map(t)[..NAMES.len() - 1], self.chosen()) {
            self.choose(at);
        }
        ui.add_space(6.0);
        self.show(ui, settings, shared, None, mask);
    }

    /// Lo del apartado elegido. `side` es el sitio que queda a la derecha para el detalle.
    pub fn show(&mut self, ui: &mut Ui, settings: &mut Settings, shared: &Shared, side: Option<Rect>, mask: Mask) {
        self.take_key(settings, shared);
        if self.tab != Tab::Speed {
            self.checkup = None;
        }
        if let Some(side) = side {
            // Va aparte, para que no empuje lo demás hacia abajo.
            self.side(&mut ui.new_child(UiBuilder::new().max_rect(side)), settings, mask);
        }
        ScrollArea::vertical().id_salt(self.tab as u8).auto_shrink(false).show(ui, |ui| {
            // Sitio para la barra de bajar y para el aro del teclado.
            ui.set_max_width(ui.available_width() - 14.0);
            ui.spacing_mut().item_spacing.y = 6.0;
            match self.tab {
                Tab::Speed => self.speed(ui, settings, shared),
                Tab::Link => link(ui, settings),
                Tab::Letters => {
                    if side.is_none() {
                        let (rect, _) = ui.allocate_exact_size(size(ui.available_width(), 140.0), Sense::hover());
                        self.preview.get_or_insert_with(Preview::new).draw(ui, rect, 24.0, settings, mask);
                    }
                    letters(ui, settings);
                }
                Tab::Graphics => {
                    if side.is_none() {
                        let (rect, _) = ui.allocate_exact_size(size(ui.available_width(), 140.0), Sense::hover());
                        self.preview.get_or_insert_with(Preview::new).draw(ui, rect, 24.0, settings, mask);
                    }
                    graphics(ui, settings, side.is_none());
                }
                Tab::Screen => screen(ui, settings),
                Tab::Chat => {
                    chat(ui, settings);
                    heading(ui, t("Atajos"));
                    self.messages(ui, settings, shared);
                }
                Tab::Sound => self.sound(ui, settings, shared),
                Tab::Keys => self.keys(ui, settings, shared),
                Tab::Game => game(ui, settings, shared),
                Tab::Profile => self.profile(ui, settings, shared),
            }
        });
        *lock(&shared.controls) = settings.controls.clone();
    }

    fn side(&mut self, ui: &mut Ui, settings: &mut Settings, mask: Mask) {
        let across = ui.available_width();
        match self.tab {
            Tab::Graphics => {
                let (rect, _) = ui.allocate_exact_size(size(across, across), Sense::hover());
                self.preview.get_or_insert_with(Preview::new).draw(ui, rect, across / 2.0, settings, mask);
                ui.add_space(8.0);
                clean::headline(ui, t(MODES[settings.mode as usize].2), 23.0);
                ui.weak(t("Así se verá tu próxima partida. Los cambios solo los ves tú."));
                restore(ui, settings);
            }
            Tab::Letters => {
                let (rect, _) = ui.allocate_exact_size(size(across, across), Sense::hover());
                self.preview.get_or_insert_with(Preview::new).draw(ui, rect, across / 2.0, settings, mask);
                ui.add_space(8.0);
                clean::headline(ui, t("Letras"), 23.0);
                ui.weak(t("Valen para los tres modos gráficos. Las de cada skin y las del marcador se cambian en su pantalla."));
            }
            Tab::Profile => {
                let profile = settings.profile();
                let (rect, _) = ui.allocate_exact_size(size(across, 190.0), Sense::hover());
                let avatar = clean::avatar(&profile.nick, &profile.avatar);
                clean::disc(ui.painter(), rect.center(), 84.0, clean::RED, avatar);
                clean::headline(ui, &title(profile), 23.0);
                ui.weak(t("Así te ven los demás, con el color de tu equipo."));
            }
            _ => {}
        }
    }

    fn sound(&mut self, ui: &mut Ui, settings: &mut Settings, shared: &Shared) {
        percent(ui, &mut settings.volume, 0.0..=1.0, t("Volumen"), "");
        let kits = KITS.map(|(kit, _, name)| (kit, t(name)));
        let help = t("Los originales son los de HaxBall, y se descargan de su web la primera vez");
        choice(ui, &mut settings.kit, &kits, t("Sonidos del juego"), help);
        let kit = shared.originals.kit(settings.kit);
        match shared.originals.state() {
            _ if settings.kit == Kit::Modern => {}
            State::Failed(problem) => {
                let why = problem.map_or(t("No se pudieron guardar en tu PC").into(), |problem| problem.to_string());
                if action(ui, t("No se han podido descargar"), &why, t("Reintentar")) {
                    shared.originals.fetch();
                }
            }
            State::Unknown | State::Fetching => {
                ui.weak(t("Descargando los sonidos…"));
                ui.ctx().request_repaint_after_secs(0.2);
            }
            State::Ready => {}
        }
        if let Some(audio) = &self.audio {
            audio.set(settings.volume, 0.0, kit);
        }
        if action(ui, t("Prueba de sonido"), t("Dos toques y un gol"), t("Escuchar")) {
            let audio = self.audio.get_or_insert_with(Audio::open);
            audio.set(settings.volume, 0.0, kit);
            audio.sample();
        }
        toggle(ui, &mut settings.chat_sound, t("Mensajes del chat"), "");
        toggle(ui, &mut settings.mention_sound, t("Cuando te nombran con @"), "");
        let help = t("Murmura, sube cuando hay peligro y estalla con los goles");
        toggle(ui, &mut settings.crowd_sound, t("Público"), help);
        crate::music::view::choices(ui, &mut settings.music);
    }

    fn speed(&mut self, ui: &mut Ui, settings: &mut Settings, shared: &Shared) {
        let rate = &mut settings.frame_rate;
        let limit = if let FrameRate::Limit(limit) = rate { *limit } else { 144 };
        let all = [
            (FrameRate::Screen, t("Por defecto")),
            (FrameRate::Limit(limit), t("Límite")),
            (FrameRate::Unlimited, t("Sin límite")),
        ];
        let help =
            t("Por defecto van al ritmo de tu monitor, que es lo más suave. Sin límite responde antes, pero gasta más");
        choice(ui, rate, &all, t("Imágenes por segundo"), help);
        if let FrameRate::Limit(limit) = rate {
            slider(ui, Slider::new(limit, FPS).logarithmic(true), t("Límite de imágenes"), "");
        }
        let help = t("Bájala solo si la partida va a tirones en un PC lento");
        percent(ui, &mut settings.resolution, RESOLUTION, t("Resolución de la partida"), help);
        let help = t("Si la partida va a tirones quita efectos y baja la resolución, y los devuelve cuando va bien");
        toggle(ui, &mut settings.pilot, t("Piloto automático"), help);
        ui.add_space(4.0);
        ui.weak(t("El modo Ligero, en Gráficos, es el que menos pide a tu PC."));
        heading(ui, t("Revisión del PC"));
        self.review(ui, shared);
    }

    /// Lo que puede estar frenando la partida, y qué hacer.
    fn review(&mut self, ui: &mut Ui, shared: &Shared) {
        let report = self.checkup.get_or_insert_with(Checkup::start).report();
        ui.ctx().request_repaint_after(Duration::from_millis(500));
        let drawing = lock(&shared.drawing).clone();
        if let Some(better) = checkup::better_card(drawing.card(), &report.cards) {
            let help = tr!("Usa {}, y tienes {}. Añade PdP HaxApp en esa lista", drawing.card(), better);
            if action(ui, t("Tarjeta gráfica"), &help, t("Cambiar en Windows")) {
                system::graphics_settings();
            }
        } else {
            fact(ui, t("Tarjeta gráfica"), drawing.card(), t("Bien"), GOOD);
        }
        if drawing.fps > 0.0 {
            let mut help = tr!(
                "{} de {} en la partida",
                format_args!("{:.0}", drawing.fps),
                format_args!("{:.0}", drawing.target)
            );
            if let Some(removed) = drawing.removed {
                help += &tr!(". El piloto automático la tiene {}", removed);
            }
            let good = drawing.fps >= drawing.target * 0.95;
            fact(
                ui,
                t("Imágenes por segundo"),
                &help,
                if good { t("Bien") } else { t("Va justo") },
                if good { GOOD } else { GOLD },
            );
        } else {
            fact(ui, t("Imágenes por segundo"), t("Se miden al jugar"), t("Sin medir"), QUIET);
        }
        self.power(ui, shared, &report);
        let (help, value) = match report.link {
            Some(Link::Cable) => (t("Es lo más estable para jugar"), t("Cable")),
            Some(Link::Wifi) => (t("Puede dar cortes. Con cable va más estable"), t("Wi-Fi")),
            Some(Link::Other) => (t("Pasa por una VPN u otro adaptador, que puede sumar ping"), t("Otra")),
            None => (t("No se encuentra una salida a internet"), t("Sin conexión")),
        };
        fact(ui, t("Conexión"), help, value, if report.link == Some(Link::Cable) { GOOD } else { GOLD });
        if let Some([down, up]) = report.traffic {
            // La partida gasta mucho menos de medio megabit.
            let calm = down < 5.0 && up < 2.0;
            let mut help = tr!("Todo el PC baja {} Mb/s y sube {}", idiomas::decimal(down, 1), idiomas::decimal(up, 1));
            if !calm {
                help += t(". Una descarga o un vídeo puede subirte el ping");
            }
            fact(
                ui,
                t("Uso de la red"),
                &help,
                if calm { t("Bien") } else { t("Ocupada") },
                if calm { GOOD } else { GOLD },
            );
        }
    }

    fn power(&mut self, ui: &mut Ui, shared: &Shared, report: &Report) {
        let name = t("Plan de energía de Windows");
        let mut boost = lock(&shared.boost);
        let now = report.plan.as_ref().map_or(t("desconocido"), |plan| &plan.name);
        if boost.is_on() {
            let help = t("Has puesto el de alto rendimiento. Al cerrar el programa vuelve el que tenías");
            if action(ui, name, help, t("Volver al mío")) {
                boost.stop();
            }
        } else if report.can_boost && report.plan.as_ref().is_some_and(|plan| plan.id != system::HIGH) {
            let help = tr!(
                "Tienes «{}». El de alto rendimiento evita que el procesador se frene, y gasta más. Al cerrar el programa vuelve el tuyo",
                now
            );
            if action(ui, name, &help, t("Alto rendimiento"))
                && let Some(folder) = settings::folder()
                && !boost.start(&folder)
            {
                self.power_problem = true;
            }
            if self.power_problem {
                ui.colored_label(BAD, t("Windows no dejó cambiarlo. Sigue el que tenías"));
            }
        } else {
            fact(ui, name, &tr!("Tienes «{}»", now), t("Bien"), GOOD);
        }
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
            Wanted::Sight(sight) => settings.controls.assign_sight(key, sight),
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
        for (action, name) in ACTIONS.map(|(action, name)| (action, t(name))) {
            ui.label(RichText::new(name).font(strong(17.0)));
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = size(8.0, 6.0);
                ui.spacing_mut().button_padding = size(14.0, 5.0);
                let keys: Vec<_> =
                    settings.controls.game.iter().filter(|(_, a)| *a == action).map(|(k, _)| *k).collect();
                if keys.is_empty() {
                    ui.colored_label(BAD, t("Sin tecla"));
                }
                for key in keys {
                    if ui.button(format!("{}  ×", label(key))).on_hover_text(t("Quitar")).clicked() {
                        settings.controls.game.retain(|(k, _)| *k != key);
                    }
                }
                let waiting = self.wanted == Some(Wanted::Game(action));
                let text = if waiting { t("Pulsa una tecla…") } else { t("Añadir") };
                if word(ui, text, waiting, strong(15.5)).clicked() {
                    self.want(Wanted::Game(action), shared);
                }
            });
            ui.add_space(6.0);
        }
        ui.label(RichText::new(t("Estadio 3D")).font(strong(17.0)));
        for (sight, _, name) in SIGHTS {
            row(ui, t(name), "", 200.0, |ui| {
                let own = settings.controls.sights.iter().find(|(_, own)| *own == sight).map(|(key, _)| label(*key));
                let waiting = self.wanted == Some(Wanted::Sight(sight));
                let text = if waiting { t("Pulsa una tecla…").into() } else { own.unwrap_or(t("Sin tecla").into()) };
                if word(ui, &text, waiting, strong(15.5)).clicked() {
                    self.want(Wanted::Sight(sight), shared);
                }
            });
        }
        ui.add_space(6.0);
        if self.key_problem {
            ui.colored_label(BAD, t("Esa tecla está reservada: Enter, Esc, F9 y F11 tienen siempre el mismo uso"));
        }
        if ui.button(t("Volver a las teclas iniciales")).clicked() {
            settings.controls.game = Controls::default().game;
            let used = settings.controls.game.clone();
            settings.controls.messages.retain(|(key, _)| used.iter().all(|(k, _)| k != key));
            settings.controls.sights.retain(|(key, _)| used.iter().all(|(k, _)| k != key));
        }
        ui.weak(t(
            "Enter abre el chat, Esc los equipos y salir, F9 graba, F11 pone la pantalla completa, y los números del 0 al 7 o la rueda acercan la cámara.",
        ));
    }

    fn messages(&mut self, ui: &mut Ui, settings: &mut Settings, shared: &Shared) {
        ui.weak(t("Escribe un mensaje y elige la tecla que lo manda."));
        let mut removed = None;
        for (key, message) in &mut settings.controls.messages {
            row(ui, &label(*key), "", (ui.available_width() * 0.6).max(200.0), |ui| {
                if word(ui, t("Quitar"), false, strong(15.5)).clicked() {
                    removed = Some(*key);
                }
                let edit = TextEdit::singleline(message).char_limit(nucleo::event::MAX_CHAT);
                ui.add(edit.margin(EDIT).desired_width(f32::INFINITY));
            });
        }
        settings.controls.messages.retain(|(key, _)| Some(*key) != removed);
        ui.horizontal(|ui| {
            let edit = TextEdit::singleline(&mut self.new_message).hint_text(t("Buena esa")).margin(EDIT);
            let width = (ui.available_width() - 180.0).max(100.0);
            ui.add(edit.char_limit(nucleo::event::MAX_CHAT).desired_width(width));
            let waiting = self.wanted == Some(Wanted::Message);
            let text = if waiting { t("Pulsa una tecla…") } else { t("Elegir tecla") };
            if ui.add_enabled(!self.new_message.trim().is_empty(), Button::new(text)).clicked() {
                self.want(Wanted::Message, shared);
            }
        });
    }

    fn profile(&mut self, ui: &mut Ui, settings: &mut Settings, shared: &Shared) {
        let before = settings.current;
        if settings.profiles.len() > 1 {
            choose_profile(ui, settings);
        }
        if settings.current != before {
            (self.deleting, self.news) = (false, None);
        }
        let profile = settings.profile_mut();
        for (value, name, help, most, width) in [
            (&mut profile.nick, t("Nick"), "", MAX_NICK, 220.0),
            (&mut profile.avatar, t("Avatar"), t("Dos letras sobre tu ficha"), 2, 90.0),
        ] {
            row(ui, name, help, width, |ui| {
                let edit = TextEdit::singleline(value).char_limit(most).margin(EDIT);
                ui.add(edit.desired_width(width)).widget_info(|| WidgetInfo::labeled(Role::TextInput, true, name));
            });
        }
        ui.weak(t("Cada perfil tiene su clave, que es lo que las salas usan para reconocerte."));
        ui.horizontal_wrapped(|ui| {
            // En las pruebas no se toca el Administrador de credenciales.
            let real = shared.trial.is_none();
            if ui.add_enabled(real, Button::new(t("Copiar clave"))).clicked() {
                self.news = Some(match settings::identity(settings.profile().id) {
                    Ok(identity) => {
                        ui.ctx().copy_text(identity.secret());
                        (t("Clave copiada. Quien la tenga puede hacerse pasar por ti: no la compartas").into(), false)
                    }
                    Err(_) => (t("Windows no dejó leer la clave").into(), true),
                });
            }
            if ui.add_enabled(real, Button::new(t("Perfil nuevo…"))).clicked() {
                (self.adding, self.news) = (!self.adding, None);
            }
            if settings.profiles.len() > 1 && real {
                if !self.deleting {
                    self.deleting = ui.button(t("Borrar perfil…")).clicked();
                } else {
                    ui.colored_label(BAD, t("Su clave se borra para siempre."));
                    if ui.button(t("Borrar")).clicked() {
                        self.delete(settings);
                    }
                    if ui.button(t("Cancelar")).clicked() {
                        self.deleting = false;
                    }
                }
            }
        });
        if self.adding {
            self.new_profile(ui, settings);
        }
        if let Some((news, bad)) = &self.news {
            ui.colored_label(if *bad { BAD } else { GOOD }, news);
        }
    }

    fn new_profile(&mut self, ui: &mut Ui, settings: &mut Settings) {
        heading(ui, t("Perfil nuevo"));
        row(ui, t("Nick"), "", 240.0, |ui| {
            ui.add(TextEdit::singleline(&mut self.new_nick).char_limit(MAX_NICK).margin(EDIT).desired_width(240.0));
        });
        let help = t("La de la web se copia en www.haxball.com/playerauth. Vacía, se crea una nueva");
        row(ui, t("Clave que ya tengas"), help, 240.0, |ui| {
            let edit = TextEdit::singleline(&mut self.pasted_key).password(true).hint_text("idkey.…");
            ui.add(edit.char_limit(400).margin(EDIT).desired_width(240.0));
        });
        let ready = !self.new_nick.trim().is_empty();
        if ui.add_enabled(ready, Button::new(t("Crear perfil"))).clicked() {
            self.create(settings);
        }
    }

    fn create(&mut self, settings: &mut Settings) {
        let pasted = self.pasted_key.trim();
        let identity = if pasted.is_empty() { Some(Identity::generate()) } else { Identity::parse(pasted) };
        let Some(identity) = identity else {
            self.news = Some((t("Esa clave no es válida. Tiene que empezar por idkey").into(), true));
            return;
        };
        match settings::store_new(&settings.profiles, &identity) {
            Ok(id) => {
                let nick = self.new_nick.trim().to_owned();
                settings.profiles.push(Profile { id, nick, avatar: String::new() });
                settings.current = settings.profiles.len() - 1;
                settings.save();
                *self = Self { news: Some((t("Perfil creado").into(), false)), tab: Tab::Profile, ..Self::default() };
            }
            Err(_) => self.news = Some((t("Windows no dejó guardar la clave. No se ha creado el perfil").into(), true)),
        }
    }

    fn delete(&mut self, settings: &mut Settings) {
        self.deleting = false;
        self.news = Some(match settings::forget(settings.profile().id) {
            Ok(()) => {
                settings.profiles.remove(settings.current);
                settings.current = settings.current.min(settings.profiles.len() - 1);
                settings.save();
                (t("Perfil borrado").into(), false)
            }
            Err(_) => (t("Windows no dejó borrar la clave. El perfil sigue ahí").into(), true),
        });
    }
}

pub fn title(profile: &Profile) -> String {
    if profile.nick.trim().is_empty() { t("Sin nick").into() } else { profile.nick.clone() }
}

/// El margen de las cajas donde se escribe.
const EDIT: egui::Margin = egui::Margin::symmetric(14, 8);

/// Elegir entre los perfiles que hay.
pub fn choose_profile(ui: &mut Ui, settings: &mut Settings) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = size(18.0, 4.0);
        for (i, profile) in settings.profiles.iter().enumerate() {
            if word(ui, &title(profile), settings.current == i, strong(17.0)).clicked() {
                settings.current = i;
            }
        }
    });
}

fn heading(ui: &mut Ui, text: &str) {
    ui.add_space(12.0);
    clean::headline(ui, text, 18.0);
}

/// Un botón a la derecha de su explicación.
pub fn action(ui: &mut Ui, name: &str, help: &str, button: &str) -> bool {
    let mut clicked = false;
    row(ui, name, help, 168.0, |ui| clicked = ui.button(button).clicked());
    clicked
}

/// Un dato de la revisión.
fn fact(ui: &mut Ui, name: &str, help: &str, value: &str, color: Color32) {
    row(ui, name, help, 130.0, |ui| {
        ui.label(RichText::new(value).font(strong(16.0)).color(color));
    });
}

fn link(ui: &mut Ui, settings: &mut Settings) {
    let help = t("Clásica responde en el acto, como HaxBall. PdP suaviza los saltos y alarga un poco los pases");
    let gameplays = GAMEPLAYS.map(|(gameplay, _, name)| (gameplay, t(name)));
    choice(ui, &mut settings.gameplay, &gameplays, t("Jugabilidad"), help);
    // Los negativos se quedan para el comando: en la barra solo estorban.
    let range = settings.extrapolation.min(0)..=*EXTRAPOLATION.end();
    let automatic = settings.is_automatic();
    let bar = Slider::new(&mut settings.extrapolation, range).step_by(5.0).suffix(" ms");
    let help = t("Adelanta lo que ves. Cuanto más alta, más se adivina. En el chat: /extrapolation");
    ui.add_enabled_ui(!automatic, |ui| slider(ui, bar, t("Extrapolación"), help));
    let help = t("Actúa cuando el ping sube de golpe, hasta 200 ms. Sustituye a la de arriba");
    let own = settings.gameplay == Gameplay::Own;
    ui.add_enabled_ui(own, |ui| toggle(ui, &mut settings.automatic, t("Extrapolación automática"), help));
    let help = t("Ping, paquetes perdidos y cortes del último minuto. También se abre pulsando sobre el ping");
    toggle(ui, &mut settings.monitor, t("Monitor de conexión"), help);
    if action(ui, t("Registros"), t("Si algo falla, queda apuntado en tu PC"), t("Ver registros"))
        && let Some(folder) = settings::folder()
    {
        recordings::show_folder(&folder);
    }
}

pub fn choose_language(ui: &mut Ui, settings: &mut Settings) {
    let languages = LANGUAGES.map(|(language, _, name)| (language, name));
    choice(ui, &mut settings.language, &languages, t("Idioma"), "");
    idiomas::set(settings.language);
}

fn screen(ui: &mut Ui, settings: &mut Settings) {
    choose_language(ui, settings);
    toggle(ui, &mut settings.fullscreen, t("Pantalla completa"), t("También con F11"));
    let cameras: Vec<_> = std::iter::once((None, t("Automática")))
        .chain((1..).zip(["1", "2", "3", "4", "5", "6", "7"]).map(|(key, name)| (settings::zoom(key), name)))
        .collect();
    choice(ui, &mut settings.zoom, &cameras, t("Cámara"), t("Jugando, con las teclas del 0 al 7 o con la rueda"));
    let menus = MENUS.map(|(menu, _, name)| (menu, t(name)));
    choice(ui, &mut settings.menu, &menus, t("Menú"), t("El clásico enseña la tabla de salas de HaxBall"));
}

fn game(ui: &mut Ui, settings: &mut Settings, shared: &Shared) {
    let help = t("Sin pulsar F9. Las de menos de 30 segundos no se guardan");
    toggle(ui, &mut settings.record_matches, t("Grabar todas las partidas"), help);
    encore(ui, settings);
    let help = t("La cámara tiembla un poco y los bordes se iluminan con el color del equipo");
    toggle(ui, &mut settings.goal_effect, t("Efecto al marcar"), help);
    let help = t("Tus amigos ven la sala, el mapa y el marcador. De una sala privada no se dice cuál es");
    toggle(ui, &mut settings.discord, t("Mostrar en Discord"), help);
    if action(ui, t("Grabaciones"), &recordings::folder().display().to_string(), t("Abrir carpeta")) {
        recordings::open_folder();
    }
    let help = t("Al abrir el programa pregunta a GitHub si hay otra. No se instala nada sin que lo elijas");
    toggle(ui, &mut settings.updates, t("Avisar de versiones nuevas"), help);
    if action(ui, &tr!("Versión {}", update::current()), &shared.updates.status(), t("Buscar ahora")) {
        shared.updates.ask(ui.ctx());
    }
}

fn chat(ui: &mut Ui, settings: &mut Settings) {
    percent(ui, &mut settings.chat_opacity, CHAT_OPACITY, t("Opacidad del fondo"), "");
    slider(ui, Slider::new(&mut settings.chat_height, CHAT_HEIGHT).fixed_decimals(0), t("Alto"), "");
    slider(ui, Slider::new(&mut settings.chat_focus_height, CHAT_HEIGHT).fixed_decimals(0), t("Alto al escribir"), "");
    toggle(ui, &mut settings.chat_wide, t("Fondo de lado a lado"), "");
}

fn restore(ui: &mut Ui, settings: &mut Settings) {
    let (letters, name_size) = (settings.look().letters, settings.look().name_size);
    let original = Look { letters, name_size, ..Look::new(settings.mode) };
    if *settings.look() != original && ui.button(t("Dejarlo como venía")).clicked() {
        *settings.look_mut() = original;
    }
}

/// Las letras de la partida. Las mismas para todos los modos.
fn letters(ui: &mut Ui, settings: &mut Settings) {
    let (mut all, mut names) = (settings.look().letters, settings.look().name_size);
    clean::headline(ui, t("Números y avatares"), 19.0);
    ui.push_id("numeros", |ui| lettering::edit(ui, &mut all.number, true, true));
    heading(ui, t("Nombres"));
    ui.push_id("nombres", |ui| {
        slider(ui, Slider::new(&mut names, NAME_SIZE).fixed_decimals(0), t("Tamaño del nombre"), "");
        toggle(ui, &mut all.team_names, t("Del color de su equipo"), "");
        lettering::edit(ui, &mut all.name, false, !all.team_names);
    });
    heading(ui, t("Chat"));
    lettering::pick_face(ui, &mut all.chat, t("Letra del chat"));
    slider(ui, Slider::new(&mut all.chat_size, CHAT_SIZE).fixed_decimals(0), t("Tamaño del chat"), "");
    if all != settings.look().letters || names != settings.look().name_size {
        settings.set_letters(all);
        settings.looks.iter_mut().for_each(|look| look.name_size = names);
    }
    let usual = Look::new(settings.mode).name_size;
    if (all != Lettering::default() || names != usual) && ui.button(t("Dejarlo como venía")).clicked() {
        settings.set_letters(Lettering::default());
        settings.looks.iter_mut().for_each(|look| look.name_size = usual);
    }
}

/// Las repeticiones de los goles y sus clips.
pub fn encore(ui: &mut Ui, settings: &mut Settings) {
    let places = PLACES.map(|(place, _, name)| (place, t(name)));
    let help = t("En toda la pantalla solo dura lo que la celebración");
    choice(ui, &mut settings.encore, &places, t("Repetir los goles"), help);
    let keeps = KEEPS.map(|(keep, _, name)| (keep, t(name)));
    let help = t("Los últimos segundos de cada gol, en Análisis, Clips. Se quedan los 200 más nuevos");
    choice(ui, &mut settings.clips, &keeps, t("Guardar clips de los goles"), help);
}

/// Los tres modos, cada uno con una muestra redonda.
fn modes(ui: &mut Ui, settings: &mut Settings) {
    let (whole, _) = ui.allocate_exact_size(size(ui.available_width(), 158.0), Sense::hover());
    let width = (whole.width() / 3.0).min(180.0);
    for (i, (mode, _, name)) in MODES.into_iter().enumerate() {
        let name = t(name);
        let help = [t("Como HaxBall"), t("Pide menos"), t("Luz y sombras")][i];
        let rect = Rect::from_min_size(whole.min + size(width * i as f32, 0.0), size(width, whole.height()));
        let response = ui.interact(rect, ui.scope_id().with(name), Sense::click());
        let on = settings.mode == mode;
        response.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, on, name));
        let (painter, center) = (ui.painter(), rect.center_top() + size(0.0, 54.0));
        let grass = [
            Color32::from_rgb(0x4d, 0x7a, 0x4c),
            Color32::from_rgb(0x5a, 0x7d, 0x52),
            Color32::from_rgb(0x3f, 0x6a, 0x46),
        ];
        painter.circle_filled(center, 44.0, grass[i]);
        painter.vline(
            center.x,
            center.y - 44.0..=center.y + 44.0,
            Stroke::new(2.0, Color32::from_rgb(0xcf, 0xe3, 0xc9)),
        );
        for (offset, radius, color) in [
            (size(-19.0, 5.0), 11.0, clean::RED),
            (size(17.0, -10.0), 11.0, clean::BLUE),
            (size(0.0, 9.0), 4.5, Color32::WHITE),
        ] {
            if mode == Mode::Experimental {
                painter.circle_filled(center + offset + size(4.0, 5.0), radius * 1.1, Color32::from_black_alpha(100));
            }
            clean::disc(painter, center + offset, radius, color, "");
        }
        if on || response.has_focus() {
            painter.circle_stroke(center, 49.0, Stroke::new(if on { 3.0 } else { 1.5 }, Color32::WHITE));
        }
        let bright = on || response.hovered();
        let top = pos2(center.x, rect.top() + 110.0);
        let color = if bright { Color32::WHITE } else { QUIET };
        painter.text(top, egui::Align2::CENTER_TOP, name, strong(if on { 18.0 } else { 16.5 }), color);
        painter.text(top + size(0.0, 23.0), egui::Align2::CENTER_TOP, help, text(14.5), QUIET);
        if response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            settings.mode = mode;
        }
    }
}

/// El modo y todo lo que se puede cambiar en él.
fn graphics(ui: &mut Ui, settings: &mut Settings, reset: bool) {
    modes(ui, settings);
    let original = Look::new(settings.mode);
    if let Some(depth) = &mut settings.look_mut().depth {
        volume(ui, depth);
        arena(ui, settings);
    }
    let look = settings.look_mut();
    let reds = [original.red, [0xb3, 0x27, 0x1f], [0xe0, 0x86, 0x2f], [0xc2, 0x41, 0x7c]];
    let blues = [original.blue, [0x1c, 0x35, 0x68], [0x2f, 0x9c, 0x9c], [0x7a, 0x63, 0xc9]];
    clean::color(ui, &mut look.red, &reds, t("Equipo rojo"));
    clean::color(ui, &mut look.blue, &blues, t("Equipo azul"));
    toggle(
        ui,
        &mut look.room_colors,
        t("Usar los colores de la sala"),
        t("Si la sala viste a los equipos, manda ella"),
    );
    let mut own = look.grass.is_some();
    toggle(ui, &mut own, t("Césped de otro color"), "");
    if own != look.grass.is_some() {
        look.grass = own.then_some([0x4f, 0x8a, 0x58]);
    }
    if let Some(grass) = &mut look.grass {
        let ready = [[0x4f, 0x8a, 0x58], [0x71, 0x8c, 0x5a], [0x2f, 0x5b, 0x44], [0x3d, 0x5a, 0x80]];
        clean::color(ui, grass, &ready, t("Color del césped"));
    }
    percent(ui, &mut look.stripes, 0.0..=1.0, t("Franjas del césped"), "");
    if look.stripes > 0.0 {
        slider(ui, Slider::new(&mut look.stripe_width, STRIPE).fixed_decimals(0), t("Ancho de franja"), "");
    }
    percent(ui, &mut look.ring, 0.0..=1.0, t("Tu aro"), t("El que marca a tu jugador"));
    toggle(ui, &mut look.names, t("Nombres"), "");
    if look.names {
        toggle(ui, &mut look.own_name, t("También el tuyo"), "");
    }
    toggle(ui, &mut look.avatars, t("Avatares"), "");
    toggle(
        ui,
        &mut look.wake,
        t("Estela en las fakes"),
        t("Tres cintas de luz tras quien amaga con patear y no patea"),
    );
    toggle(ui, &mut look.typing, t("Globo de quien escribe"), "");
    toggle(ui, &mut look.arrows, t("Flechas"), t("Hacia la pelota y los jugadores que no se ven"));
    if reset {
        restore(ui, settings);
    }
    ui.weak(t("Cada modo recuerda lo suyo."));
}

/// Lo que solo tiene el modo experimental.
fn volume(ui: &mut Ui, depth: &mut Depth) {
    let styles = STYLES.map(|(name, style)| (style, t(name)));
    choice(ui, depth, &styles, t("Estilo"), "");
    let open = |ui: &mut Ui| {
        for (_, name, value) in depth.values() {
            let help = if name == t("Inclinar la cámara") { t("Inclinada, las distancias engañan") } else { "" };
            percent(ui, value, 0.0..=1.0, name, help);
        }
    };
    let title = RichText::new(t("Afinar el estilo")).font(strong(16.0)).color(QUIET);
    CollapsingHeader::new(title).id_salt("estilo").show_unindented(ui, open);
}

/// El estadio, para todos, y DLSS 5, que sin la clave solo enseña dónde escribirla.
fn arena(ui: &mut Ui, settings: &mut Settings) {
    let mut on = settings.extra.stadium;
    toggle(ui, &mut on, t("Estadio 3D"), t("Gradas, público, focos y porterías de verdad. Pide más a la gráfica"));
    if on != settings.extra.stadium {
        settings.set_arena(on);
    }
    if !on {
        return;
    }
    if arena::broken() {
        ui.colored_label(BAD, t("Tu tarjeta gráfica no puede con el estadio 3D"));
        return;
    }
    let extra = &mut settings.extra;
    row(ui, t("Estadio"), "", 230.0, |ui| {
        ComboBox::from_id_salt("estadio").selected_text(extra.venue.name()).width(210.0).show_ui(ui, |ui| {
            for (venue, ..) in arena::VENUES {
                ui.selectable_value(&mut extra.venue, venue, venue.name());
            }
        });
    });
    sights(ui, extra);
    if !extra.unlocked() {
        row(ui, "DLSS 5", t("En pruebas. Hace falta una clave"), 230.0, |ui| {
            let edit = TextEdit::singleline(&mut extra.key).password(true).char_limit(40).margin(EDIT);
            ui.add(edit.hint_text(t("Escribe la clave")).desired_width(210.0));
        });
        return;
    }
    toggle(ui, &mut extra.neural, "DLSS 5", t("Solo tarjetas RTX. Añade unos milisegundos a cada imagen"));
    if !extra.neural {
        return;
    }
    let styles = [(0, t("Normal")), (1, t("Natural")), (2, t("Cine"))];
    choice(ui, &mut extra.style, &styles, t("Acabado de DLSS 5"), "");
    percent(ui, &mut extra.force, 0.0..=1.0, t("Intensidad de DLSS 5"), "");
    let (word, color) = match arena::state() {
        arena::State::Off => (t("Al entrar en una partida").to_owned(), QUIET),
        arena::State::Loading => (t("Preparando…").to_owned(), GOLD),
        arena::State::On => (t("Funcionando").to_owned(), GOOD),
        arena::State::Missing => (t("Faltan sus archivos").to_owned(), BAD),
        arena::State::Failed(step) => (tr!("No se pudo ({})", step), BAD),
    };
    row(ui, t("Estado de DLSS 5"), "", 230.0, |ui| {
        ui.label(RichText::new(word).font(strong(16.0)).color(color));
    });
}

/// Cómo se ve la partida dentro del estadio.
pub fn sights(ui: &mut Ui, extra: &mut arena::Extra) {
    let people = [(false, t("Fichas")), (true, t("Muñecos"))];
    choice(ui, &mut extra.people, &people, t("Jugadores"), "");
    row(ui, t("Cámara"), t("Al jugar se cambia con una tecla: V, si no la has cambiado"), 230.0, |ui| {
        ComboBox::from_id_salt("camara-estadio").selected_text(extra.view.name()).width(210.0).show_ui(ui, |ui| {
            for (view, ..) in arena::VIEWS {
                ui.selectable_value(&mut extra.view, view, view.name());
            }
        });
    });
    let qualities = arena::QUALITIES.map(|(quality, _, name)| (quality, t(name)));
    choice(
        ui,
        &mut extra.quality,
        &qualities,
        t("Calidad"),
        t("Ligera para equipos modestos, máxima para tarjetas potentes"),
    );
    if extra.view != arena::View::Classic {
        toggle(ui, &mut extra.map, t("Minimapa"), "");
    }
    if extra.view.follows() {
        toggle(ui, &mut extra.steer, t("Teclas según la cámara"), t("Arriba es hacia delante, mires donde mires"));
    }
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
        let places = [(7, (158.0, -48.0)), (10, (235.0, 15.0)), (5, (290.0, -26.0)), (1, (305.0, 48.0))];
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

    /// `mask` es lo que hay detrás, para que las esquinas salgan redondas.
    fn draw(&mut self, ui: &Ui, rect: Rect, radius: f32, settings: &Settings, mask: Mask) {
        let shot = Shot { camera: vec2(222.0, 0.0), scale: 1.1, clear: rect };
        let painter = ui.painter_at(rect);
        let (look, wardrobe) = (settings.look(), &settings.wardrobe);
        self.1.show(
            &painter,
            &self.0,
            10,
            &shot,
            &Style {
                mode: settings.mode,
                look,
                wardrobe,
                extra: None,
                whole: None,
                snug: settings.gameplay == Gameplay::Classic,
            },
        );
        mask.round(&painter.with_clip_rect(rect.expand(1.0).intersect(ui.clip_rect())), rect, radius);
    }
}
