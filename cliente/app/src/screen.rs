//! Qué pantalla toca: la lista de salas, los ajustes, el captcha o la partida.

use idiomas::{t, tr};
use std::{
    sync::{Arc, atomic::Ordering},
    time::{Duration, Instant, UNIX_EPOCH},
};

use egui::{Align2, Button, Id, Key, Margin, Rect, Role, TextEdit, Ui, UiBuilder, Vec2, WidgetInfo, vec2 as size};
use nucleo::stadium::Team;
use red::{
    hosting::Notice,
    identity::Identity,
    session::{End, Join, Open, Rejection, RoomId, Servers, Session, Status},
    sync::Profile,
};

use crate::{
    Shared,
    analysis::Analysis,
    backdrop::Scene,
    captcha::{Captcha, Outcome},
    chat::readable,
    clean,
    create::{self, Create},
    discord::{self, Doing, Presence},
    keys::Sight,
    lobby::{Choice, Lobby},
    lock,
    menu::{Around, Menu},
    options::{self, Options},
    pilot::News,
    playing::Playing,
    recordings::{self, Saving},
    settings::{self, FrameRate, LastRoom, MAX_NICK, Settings},
    theme,
};

/// Lo necesario para entrar en una sala, o para volver a ella.
#[derive(Clone)]
struct Visit {
    room: RoomId,
    name: String,
    password: Option<String>,
    token: Option<String>,
}

/// A dónde se iba cuando algo falló o hizo falta un captcha.
#[derive(Clone)]
enum Target {
    Visit(Visit),
    /// Crear una sala con esta contraseña.
    Create(String),
    /// La sala propia ya está abierta, pero HaxBall pide otro permiso.
    Renew,
}

/// Por qué se está de vuelta en la lista, y si tiene sentido volver a entrar.
struct Problem {
    text: String,
    retry: bool,
}

pub struct Screen {
    shared: Arc<Shared>,
    settings: Settings,
    /// Se está eligiendo el nick.
    naming: bool,
    lobby: Lobby,
    menu: Menu,
    options: Options,
    problem: Option<Problem>,
    /// La sala que pide contraseña, y lo escrito hasta ahora.
    asking: Option<(Visit, String)>,
    create: Option<Create>,
    captcha: Option<(Captcha, Target)>,
    last: Option<Target>,
    /// Permiso de HaxBall para crear salas. Solo se recuerda mientras el programa está abierto.
    host_token: Option<String>,
    /// Se acaba de conseguir y todavía no se ha probado.
    fresh_token: bool,
    game: Option<Playing>,
    /// En la sala de ahora se llegó a entrar.
    entered: bool,
    saving: Saving,
    presence: Presence,
    /// Cuándo se miró por última vez cómo va la partida para contarlo.
    looked: Option<Instant>,
    /// Se eligió salir del programa.
    pub closing: bool,
}

impl Screen {
    pub fn new(shared: Arc<Shared>, context: &egui::Context) -> Self {
        let trial = shared.trial.is_some();
        let settings = if trial { Settings::default() } else { Settings::load() };
        idiomas::set(settings.language);
        // Las pruebas no se mezclan con las partidas del jugador.
        let folder = if trial { std::env::temp_dir().join("haxball-prueba") } else { recordings::folder() };
        let cache = settings::folder().filter(|_| !trial).map(|folder| folder.join("analisis.json"));
        *lock(&shared.controls) = settings.controls.clone();
        shared.music.start(context, &settings.music, settings::folder().filter(|_| !trial));
        let mut screen = Self {
            shared,
            settings,
            naming: false,
            lobby: Lobby::default(),
            menu: Menu::new(Analysis::new(cache)),
            closing: false,
            options: Options::default(),
            problem: None,
            asking: None,
            create: None,
            captcha: None,
            last: None,
            host_token: None,
            fresh_token: false,
            game: None,
            entered: false,
            saving: Saving::new(folder),
            presence: Presence::default(),
            looked: None,
        };
        if let Some(trial) = screen.shared.trial.clone() {
            screen.settings.profile_mut().nick = "prueba".into();
            if trial.classic {
                screen.settings.gameplay = settings::Gameplay::Classic;
            }
            if trial.create {
                screen.settings.room_name = "Sala local".into();
                screen.host(String::new());
                return screen;
            }
            screen.enter(Visit { room: trial.room(), name: "Sala local".into(), password: None, token: None });
        } else {
            screen.naming = screen.settings.profile().nick.trim().is_empty();
            screen.lobby.refresh(context);
        }
        screen
    }

    /// Si la partida se mueve y hay que dibujar sin parar.
    pub fn animated(&self) -> bool {
        self.game.is_some() || self.menu.is_playing()
    }

    pub fn fullscreen(&self) -> bool {
        self.settings.fullscreen
    }

    pub fn toggle_fullscreen(&mut self) {
        self.settings.fullscreen = !self.settings.fullscreen;
    }

    pub fn frame_rate(&self) -> FrameRate {
        self.settings.frame_rate
    }

    /// Solo la partida se dibuja con menos resolución: en las listas no hace falta.
    pub fn resolution(&self) -> f32 {
        self.game.as_ref().map_or(1.0, |game| game.pilot.resolution(self.settings.resolution))
    }

    /// Una imagen más de la partida, en una pantalla de `rate` por segundo.
    pub fn measured(&mut self, time: f32, rate: f32) {
        let Some(game) = &mut self.game else { return };
        let target = if let FrameRate::Limit(limit) = self.settings.frame_rate { rate.min(limit as f32) } else { rate };
        let settings = &self.settings;
        let news = game.pilot.frame(time, target, settings.pilot, settings.look(), settings.resolution);
        let mut drawing = lock(&self.shared.drawing);
        (drawing.fps, drawing.target, drawing.removed) = (game.pilot.fps, target, game.pilot.removed());
        if let (Some(news), Some(folder)) = (news, settings::folder()) {
            let what = match news {
                News::Down(what) => format!("a {:.0} FPS de {target:.0}, sigue {what}", drawing.fps),
                News::Up => format!("va bien, devuelve algo y sigue {}", drawing.removed.unwrap_or("con todo")),
                News::Pixels => "bajar la resolución no ayudó, la devuelve".into(),
                News::Useless => "quitar efectos no ayudó, lo devuelve todo".into(),
            };
            // Si no se puede apuntar, no hay nada más que hacer.
            let _ = recordings::log(&folder, &format!("piloto automático: {what}"));
        }
    }

    pub fn toggle_recording(&mut self) {
        if let Some(game) = &mut self.game {
            game.toggle_recording();
        }
    }

    pub fn toggle_pause(&self) {
        if let Some(game) = &self.game {
            game.toggle_pause();
        }
    }

    /// La cámara de ese número del teclado.
    pub fn set_camera(&mut self, key: u8) {
        self.settings.zoom = settings::zoom(key);
    }

    /// Otra cámara del estadio, u otra manera de ver a los jugadores.
    pub fn change_sight(&mut self, sight: Sight) {
        let news = self.settings.change_sight(sight);
        self.save();
        if let Some(game) = &mut self.game {
            game.tell_sight(news);
        }
    }

    /// Antes de cerrar el programa: nada se queda a medias.
    pub fn quit(&mut self) {
        self.leave(None);
        self.menu.analysis.library.close();
        self.saving.wait();
    }

    fn save(&self) {
        if self.shared.trial.is_none() {
            self.settings.save();
        }
    }

    fn servers(&self) -> Servers {
        self.shared.trial.as_ref().map_or_else(Servers::default, |trial| trial.servers())
    }

    fn profile(&mut self) -> Option<Profile> {
        let profile = self.settings.profile();
        let (nick, avatar) = (profile.nick.trim(), profile.avatar.trim());
        if nick.is_empty() {
            self.naming = true;
            return None;
        }
        Some(Profile {
            name: nick.into(),
            flag: self.lobby.flag().into(),
            avatar: (!avatar.is_empty()).then(|| avatar.into()),
        })
    }

    fn play(&mut self, session: Session, room: Option<RoomId>, name: String, target: Target) -> &mut Playing {
        let session = Arc::new(session);
        self.shared.set_session(Some(Arc::clone(&session)));
        self.shared.typing.store(false, Ordering::Relaxed);
        (self.problem, self.asking, self.create) = (None, None, None);
        self.last = Some(target);
        self.entered = false;
        let maps = self.saving.folder().join("Mapas");
        self.game.insert(Playing::new(session, room, name, maps, &self.settings, Arc::clone(&self.shared.music)))
    }

    fn host(&mut self, password: String) {
        let Some(profile) = self.profile() else { return };
        self.save();
        let name = self.settings.room_name.trim().to_owned();
        let session = Session::host(Open {
            notice: Notice {
                name: name.clone(),
                password: (!password.is_empty()).then(|| password.clone()),
                max_players: self.settings.room_players,
                listed: self.settings.room_listed,
                flag: self.lobby.flag().into(),
                place: self.lobby.place(),
            },
            profile,
            servers: self.servers(),
            token: self.host_token.clone(),
            record_matches: self.settings.record_matches,
            extrapolation: self.settings.extrapolation,
        });
        self.play(session, None, name, Target::Create(password));
    }

    fn enter(&mut self, visit: Visit) {
        let Some(profile) = self.profile() else { return };
        self.save();
        let trial = self.shared.trial.is_some();
        let identity = if trial { Ok(Identity::generate()) } else { settings::identity(self.settings.profile().id) };
        let unknown = identity.is_err();
        let session = Session::join(Join {
            room: visit.room.clone(),
            password: visit.password.clone(),
            profile,
            // Mejor entrar con una clave de un solo uso que no poder jugar, pero diciéndolo.
            identity: identity.unwrap_or_else(|_| Identity::generate()),
            servers: self.servers(),
            token: visit.token.clone(),
            record_matches: self.settings.record_matches,
            extrapolation: self.settings.extrapolation,
        });
        let game = self.play(session, Some(visit.room.clone()), visit.name.clone(), Target::Visit(visit));
        if unknown {
            game.chat.say(t("Windows no dejó leer tu clave: entras con una temporal y la sala no te reconocerá"));
        }
    }

    fn leave(&mut self, end: Option<End>) {
        if let Some(mut game) = self.game.take() {
            // También si se cortó la conexión: lo grabado hasta ahí se conserva.
            game.session.stop_recording();
            if let (true, Some(Target::Visit(visit))) = (self.entered, &self.last) {
                let ping = game.session.health().ping;
                let ping = (ping.is_finite() && ping >= 1.0).then_some(ping.min(9999.0) as u32);
                self.settings.last_room = Some(LastRoom { id: visit.room.clone(), name: game.name.clone(), ping });
            }
            if let Some(scene) =
                game.session.snapshot().and_then(|(_, snapshot)| Scene::from_room(&snapshot.simulate()))
            {
                self.menu.backdrop().set(scene);
            }
            self.menu.analysis.refresh();
            game.update(&egui::Context::default(), &self.settings, &mut self.saving, true);
        }
        self.shared.set_session(None);
        // En la próxima sala, las teclas empiezan sin girar.
        self.shared.steer(None, Some(0));
        for busy in [&self.shared.typing, &self.shared.changing, &self.shared.capturing] {
            busy.store(false, Ordering::Relaxed);
        }
        self.save();
        let (Some(end), Some(target)) = (end, self.last.clone()) else { return };
        let text = end.to_string();
        let Target::Visit(mut visit) = target else {
            // Un permiso que ya no vale se cambia por otro. Uno recién sacado, no: sería no acabar nunca.
            if end == End::Rejected(Rejection::Captcha) && !self.fresh_token {
                self.host_token = None;
                self.captcha = Some((Captcha::open_for_host(&self.servers().origin), target));
            } else {
                self.problem = Some(Problem { text, retry: true });
            }
            self.fresh_token = false;
            return;
        };
        match end {
            // Con permiso y todo la sala lo vuelve a pedir: no se insiste solo.
            End::Rejected(Rejection::Captcha) if visit.token.is_none() => {
                let nick = self.settings.profile().nick.trim();
                let captcha = Captcha::open(&self.servers().origin, &visit.room, nick);
                self.captcha = Some((captcha, Target::Visit(visit)));
            }
            End::Rejected(Rejection::WrongPassword) => {
                let typed = visit.password.take().unwrap_or_default();
                let text = if typed.is_empty() { t("La sala pide contraseña").into() } else { text };
                self.problem = Some(Problem { text, retry: false });
                visit.token = None;
                self.asking = Some((visit, typed));
            }
            _ => {
                if let Some(Target::Visit(last)) = &mut self.last {
                    last.token = None;
                }
                self.problem = Some(Problem { text, retry: true });
            }
        }
    }

    /// Cuenta en Discord lo que se está haciendo.
    fn tell_discord(&mut self) {
        if self.shared.trial.is_some() || !self.settings.discord {
            return self.presence.tell(None);
        }
        let Some(game) = &self.game else {
            self.looked = None;
            return self.presence.tell(Some(if self.menu.is_analyzing() { Doing::Analysis } else { Doing::Menu }));
        };
        if self.looked.is_some_and(|at| at.elapsed() < Duration::from_secs(1)) {
            return;
        }
        self.looked = Some(Instant::now());
        let Some((me, snapshot)) = game.session.snapshot() else { return };
        let room = snapshot.simulate();
        let (public, places) = match (game.session.hosted(), &self.last) {
            (Some(own), _) => {
                let open = self.settings.room_listed && own.password.is_none();
                (own.room.filter(|_| open), Some(own.max_players))
            }
            (None, Some(Target::Visit(visit))) => {
                let listed = self.lobby.listed(&visit.room);
                let open = listed.is_some_and(|listed| !listed.password);
                (open.then(|| visit.room.clone()), listed.map(|listed| listed.max_players))
            }
            _ => (None, None),
        };
        let now = UNIX_EPOCH.elapsed().map_or(0, |since| since.as_secs() as i64);
        let score = |game: &nucleo::room::Game| discord::Score {
            red: game.red,
            blue: game.blue,
            since: (!game.is_paused()).then(|| now - game.time as i64),
        };
        self.presence.tell(Some(Doing::Room(Box::new(discord::Visit {
            public: public.map(|id| (readable(&game.name), id)),
            map: room.stadium.name.as_ref().map(|name| readable(&name.to_string())).unwrap_or_default(),
            team: room.player(me).map_or(Team::Spectators, |player| player.team),
            people: room.players.len(),
            places,
            game: room.game.as_ref().map(score),
        }))));
    }

    /// Lo que pasa sin que nadie mire, también con la ventana minimizada.
    pub fn update(&mut self, context: &egui::Context) {
        self.tell_discord();
        self.menu.analysis.library.hold(self.game.is_some());
        if self.game.is_none() && self.shared.trial.is_none() {
            // Lo último que se grabó puede acabar de guardarse ya fuera de la sala.
            for saved in self.saving.finished() {
                match saved {
                    Ok(_) => self.menu.analysis.refresh(),
                    Err(error) => {
                        let text = tr!("No se pudo guardar la grabación: {}", error);
                        self.problem = Some(Problem { text, retry: false });
                    }
                }
            }
            if self.menu.analysis.update(context, &mut self.settings, self.saving.folder()) {
                self.save();
            }
        }
        if let Some(game) = &mut self.game {
            game.update(context, &self.settings, &mut self.saving, false);
            if std::mem::take(&mut game.admin.wants_token) && self.captcha.is_none() {
                let site = self.shared.trial.as_ref().map_or_else(Servers::default, |trial| trial.servers()).origin;
                self.captcha = Some((Captcha::open_for_host(&site), Target::Renew));
            }
            if let Status::Ended(end) = game.session.status() {
                self.leave(Some(end));
                self.lobby.refresh(context);
            }
        }
        if let Some((captcha, target)) = &mut self.captcha {
            let problem = match captcha.poll() {
                Outcome::Waiting => {
                    context.request_repaint_after(Duration::from_millis(100));
                    return;
                }
                Outcome::Token(token) => {
                    let target = target.clone();
                    self.captcha = None;
                    return self.go(target, Some(token));
                }
                Outcome::Closed => t("No se resolvió el captcha"),
                Outcome::Unavailable => t(
                    "No se pudo abrir la ventana del captcha. Hace falta Microsoft Edge WebView2, que es gratuito. Las demás salas funcionan igual",
                ),
            };
            self.captcha = None;
            match &mut self.game {
                Some(game) => game.chat.say(problem),
                None => self.problem = Some(Problem { text: problem.into(), retry: true }),
            }
        }
    }

    /// Va a donde se iba, con el permiso nuevo si lo hay.
    fn go(&mut self, target: Target, token: Option<String>) {
        match target {
            Target::Visit(visit) => self.enter(Visit { token: token.or(visit.token), ..visit }),
            Target::Create(password) => {
                self.fresh_token = token.is_some();
                self.host_token = token.or(self.host_token.take());
                self.host(password);
            }
            Target::Renew => {
                if let (Some(game), Some(token)) = (&self.game, token) {
                    self.host_token = Some(token.clone());
                    game.session.announce_again(token);
                }
            }
        }
    }

    pub fn show(&mut self, ui: &mut Ui) {
        self.update(ui.ctx());
        if let Some(game) = &mut self.game {
            if game.session.status() == Status::Playing {
                self.entered = true;
                let leave = game.show(ui, &self.shared, &mut self.settings);
                if game.again {
                    self.leave(None);
                    if let Some(target) = self.last.clone() {
                        self.go(target, None);
                    }
                } else if leave {
                    self.leave(None);
                    self.lobby.refresh(ui.ctx());
                }
                return;
            }
            let contacting = game.session.status() == Status::Contacting;
            let text = match (game.session.hosted(), contacting) {
                (Some(_), _) => t("Abriendo la sala…"),
                (None, true) => t("Buscando la sala…"),
                (None, false) => t("Conectando con el anfitrión…"),
            };
            self.backdrop(ui);
            if waiting(ui, text) {
                self.leave(None);
            }
        } else if let Some((_, target)) = &self.captcha {
            let text = if let Target::Visit(_) = target {
                t("Esta sala pide un captcha. En la ventana que se ha abierto pulsa Ok y resuélvelo")
            } else {
                t(
                    "HaxBall pide un captcha para crear salas. Resuélvelo en la ventana que se ha abierto y pulsa el botón de enviar. La sala se abrirá sola",
                )
            };
            self.backdrop(ui);
            if waiting(ui, text) {
                self.captcha = None;
            }
        } else {
            self.show_home(ui);
        }
    }

    /// Lo que hay detrás de los cuadros, según el menú.
    fn backdrop(&mut self, ui: &mut Ui) {
        if self.is_clean() {
            clean::dress(ui);
            self.menu.backdrop().inside(ui.painter(), ui.max_rect());
        } else {
            theme::stripes(ui.painter());
        }
    }

    fn show_home(&mut self, ui: &mut Ui) {
        let choice = if self.is_clean() {
            clean::dress(ui);
            let covered = self.shared.updates.is_open()
                || self.naming
                || self.asking.is_some()
                || self.create.is_some()
                || self.lobby.is_editing();
            let around = Around {
                lobby: &mut self.lobby,
                options: &mut self.options,
                settings: &mut self.settings,
                shared: &self.shared,
                folder: self.saving.folder(),
                covered,
            };
            let choice = self.menu.show(ui, around);
            if self.problem.is_some() {
                let place = egui::Area::new(Id::unique("aviso")).anchor(Align2::CENTER_TOP, [0.0, 14.0]);
                place.show(ui.ctx(), |ui| {
                    clean::dress(ui);
                    self.show_problem(ui);
                });
            }
            choice
        } else {
            self.show_classic(ui)
        };
        if let Some(choice) = choice {
            self.choose(choice, ui.ctx());
        }
        self.ask_password(ui);
        self.ask_room(ui);
        self.ask_nick(ui);
        if self.settings.updates {
            self.shared.updates.watch(ui.ctx());
        }
        // De uno en uno: sin nick todavía no se puede jugar, y eso va antes.
        if !self.naming && self.asking.is_none() && self.create.is_none() {
            self.shared.updates.show(ui);
        }
        self.closing |= self.shared.updates.ready().is_some();
    }

    /// El menú limpio, o los ajustes y el análisis, que son los mismos con los dos menús.
    fn is_clean(&self) -> bool {
        self.settings.menu == settings::Menu::Clean || self.menu.is_shared()
    }

    /// Cuánto se agranda todo en ventanas grandes. La partida y el menú clásico se quedan como están.
    pub fn zoom(&self, window: Vec2) -> f32 {
        if self.game.is_some() || !self.is_clean() {
            return 1.0;
        }
        (window / size(1280.0, 720.0)).min_elem().clamp(1.0, 2.0)
    }

    /// El menú clásico: un cuadro en medio.
    fn show_classic(&mut self, ui: &mut Ui) -> Option<Choice> {
        theme::stripes(ui.painter());
        let full = ui.max_rect();
        let area = Rect::from_center_size(full.center(), size(880.0, 700.0).min(full.size() - size(20.0, 20.0)));
        ui.painter().rect_filled(area, 5.0, theme::BACKGROUND);
        ui.scope_builder(UiBuilder::new().max_rect(area.shrink2(size(14.0, 10.0))), |ui| {
            self.show_problem(ui);
            self.lobby.show(ui, &mut self.settings)
        })
        .inner
    }

    /// Elegir nick. Sin uno no se puede entrar en ninguna sala.
    fn ask_nick(&mut self, ui: &mut Ui) {
        if !self.naming {
            return;
        }
        let mut done = false;
        theme::dialog(ui, t("Elige tu nick"), 320.0, |ui| {
            let settings = &mut self.settings;
            options::choose_language(ui, settings);
            if settings.profiles.len() > 1 {
                options::choose_profile(ui, settings);
            }
            let nick = &mut settings.profile_mut().nick;
            let edit = ui.add(TextEdit::singleline(nick).char_limit(MAX_NICK).desired_width(f32::INFINITY));
            done = theme::focus(ui, &edit);
            let ready = !nick.trim().is_empty();
            done |= ui.add_enabled(ready, Button::new(t("Listo"))).clicked();
            done &= ready;
        });
        if done {
            self.naming = false;
            self.save();
        }
    }

    fn ask_room(&mut self, ui: &mut Ui) {
        let Some(create) = &mut self.create else { return };
        match create.show(ui, &mut self.settings) {
            Some(create::Outcome::Open) => {
                let password = std::mem::take(&mut create.password);
                self.create = None;
                self.host(password);
            }
            Some(create::Outcome::Cancel) => self.create = None,
            None => {}
        }
    }

    fn show_problem(&mut self, ui: &mut Ui) {
        let Some(problem) = &self.problem else { return };
        let (mut again, mut dismiss) = (false, false);
        let frame = if clean::is_dressed(ui) {
            clean::frame().inner_margin(Margin::symmetric(22, 12))
        } else {
            egui::Frame::new().fill(theme::DARK).corner_radius(5).inner_margin(Margin::symmetric(12, 8))
        };
        frame.show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(theme::BAD, &problem.text);
                if problem.retry && self.last.is_some() {
                    let visit = matches!(self.last, Some(Target::Visit(_)));
                    again = ui.button(if visit { t("Volver a entrar") } else { t("Volver a intentarlo") }).clicked();
                }
                dismiss = ui.button(t("Cerrar aviso")).clicked();
            });
        });
        if dismiss {
            self.problem = None;
        }
        if let (true, Some(target)) = (again, self.last.clone()) {
            self.go(target, None);
        }
    }

    fn choose(&mut self, choice: Choice, context: &egui::Context) {
        self.problem = None;
        match choice {
            Choice::Options => self.menu.open_options(),
            Choice::Saved => {
                self.save();
                self.lobby.refresh(context);
            }
            Choice::Keep => self.save(),
            Choice::Quit => self.closing = true,
            Choice::Host(password) => self.host(password),
            Choice::Nick => self.naming = true,
            Choice::Analysis => self.menu.open_analysis(),
            Choice::Skins => self.menu.open_skins(),
            Choice::Board => self.menu.open_board(),
            Choice::Grounds => self.menu.open_grounds(),
            Choice::Music => self.menu.open_music(),
            Choice::Create => {
                self.settings.name_room();
                self.create = Some(Create::default());
            }
            Choice::Link(room) => {
                self.enter(Visit { room, name: String::new(), password: None, token: None });
            }
            Choice::Room { id, name, password } => {
                let visit = Visit { room: id, name, password: None, token: None };
                if password {
                    self.asking = Some((visit, String::new()));
                } else {
                    self.enter(visit);
                }
            }
        }
    }

    fn ask_password(&mut self, ui: &mut Ui) {
        let Some((visit, typed)) = &mut self.asking else { return };
        let (mut go, mut cancel) = (false, ui.input(|i| i.key_pressed(Key::Escape)));
        theme::dialog(ui, t("Contraseña"), 320.0, |ui| {
            ui.label(if visit.name.is_empty() { t("Sala privada") } else { &visit.name });
            let edit = TextEdit::singleline(typed).password(true).char_limit(30).desired_width(f32::INFINITY);
            let edit = ui.add(edit);
            edit.widget_info(|| WidgetInfo::labeled(Role::TextInput, true, t("Contraseña")));
            go = theme::focus(ui, &edit);
            ui.horizontal(|ui| {
                go |= ui.button(t("Entrar")).clicked();
                cancel |= ui.button(t("Cancelar")).clicked();
            });
        });
        if go && !typed.is_empty() {
            let visit = Visit { password: Some(typed.clone()), ..visit.clone() };
            self.enter(visit);
        } else if cancel {
            (self.asking, self.problem) = (None, None);
        }
    }
}

/// Una espera que se puede cancelar.
fn waiting(ui: &mut Ui, text: &str) -> bool {
    let mut cancel = false;
    theme::dialog(ui, t("Conectando"), 340.0, |ui| {
        ui.vertical_centered(|ui| {
            ui.add_space(8.0);
            ui.spinner();
            ui.label(text);
            ui.add_space(8.0);
            cancel = ui.button(t("Cancelar")).clicked();
        });
    });
    cancel
}
