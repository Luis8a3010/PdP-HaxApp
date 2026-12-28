//! Lo que se ve y se oye dentro de una sala.

use idiomas::{t, tr};
use std::{
    path::PathBuf,
    sync::{Arc, atomic::Ordering},
};

use egui::{
    Align, Align2, Button, Color32, CornerRadius, CursorIcon, Id, Key, Label, Layout, Margin, Rect, RichText,
    ScrollArea, Sense, Ui, UiBuilder, pos2, vec2 as size,
};
use nucleo::{
    event::Action,
    room::{Player, Room},
    stadium::{Team, vec2},
};
use red::{
    link::Monitor,
    session::{RoomId, Session},
    sync::Notice,
};

use crate::{
    Shared,
    admin::{self, Admin},
    backdrop::Mask,
    board::Style as BoardStyle,
    camera::Camera,
    chat::{Chat, Entry, Style, mentions, readable},
    clean,
    crowd::Crowd,
    field::{self, Shot, depth::Effects, team_color},
    flags,
    hud::{self, Banner, Cheer, Quake},
    keys,
    lobby::address,
    look::Mode,
    monitor,
    music::{
        Music, Song,
        view::{self, Toast},
    },
    options::Options,
    pilot::Pilot,
    recordings::{self, Saving},
    settings::{self, CHAT_HEIGHT, Settings, ZOOM},
    sound::{Audio, Sound},
    theme,
};

pub struct Playing {
    pub session: Arc<Session>,
    /// `None` si es propia: su enlace lo sabe la sesión, y puede cambiar.
    room: Option<RoomId>,
    /// El último enlace que se ha contado en el chat.
    announced: Option<RoomId>,
    pub admin: Admin,
    /// Nombre de la sala, para las grabaciones.
    pub name: String,
    camera: Camera,
    pub chat: Chat,
    audio: Audio,
    crowd: Crowd,
    quake: Option<Quake>,
    menu: bool,
    options: Option<Options>,
    confirm_exit: bool,
    banner: Option<Banner>,
    /// El gol que anuncia el marcador.
    cheer: Option<Cheer>,
    music: Arc<Music>,
    toast: Toast,
    /// Hasta dónde baja el marcador.
    covered: f32,
    effects: Effects,
    /// Segundos de partida en la imagen anterior.
    time: f64,
    /// Lo que la sala sabe: si se escribe, si se graba sola y la extrapolación, a mano y automática.
    told: (bool, bool, i32, bool),
    /// Se cerró el aviso de que la partida no coincide.
    ignored: bool,
    /// Se quiere salir y volver a entrar.
    pub again: bool,
    pub pilot: Pilot,
}

impl Playing {
    pub fn new(
        session: Arc<Session>,
        room: Option<RoomId>,
        name: String,
        maps: PathBuf,
        settings: &Settings,
        music: Arc<Music>,
    ) -> Self {
        let mut chat = Chat::default();
        for line in help(settings) {
            chat.say(line);
        }
        Self {
            session,
            room,
            announced: None,
            admin: Admin::new(maps),
            name,
            camera: Camera::default(),
            chat,
            audio: Audio::open(),
            crowd: Crowd::default(),
            quake: None,
            menu: false,
            options: None,
            confirm_exit: false,
            banner: None,
            cheer: None,
            music,
            toast: Toast::default(),
            covered: 0.0,
            effects: Effects::default(),
            time: 0.0,
            told: (false, settings.record_matches, settings.extrapolation, false),
            pilot: Pilot::default(),
            ignored: false,
            again: false,
        }
    }

    /// Lo que hay que atender aunque la ventana esté minimizada.
    pub fn update(&mut self, settings: &Settings, saving: &mut Saving, leaving: bool) {
        for notice in self.session.take_notices() {
            self.note(&notice, settings);
        }
        self.announce();
        if let (Some(report), Some(folder)) = (self.session.take_report(), settings::folder()) {
            let health = self.session.health();
            let ahead = if settings.automatic { health.automatic as i32 } else { settings.extrapolation };
            let text = format!("sala: {}, ping {:.0}, extrapolación {ahead}\n{report}", self.name, health.ping);
            // Si no se puede apuntar, no hay nada más que hacer.
            let _ = recordings::log(&folder, &text);
        }
        if let (Some(black_box), Some(folder)) = (self.session.take_black_box(leaving), settings::folder()) {
            let _ = recordings::keep_black_box(&folder.join("separadas"), &black_box.into_file());
        }
        for recording in self.session.take_recordings() {
            saving.save(recording, &self.name);
        }
        for saved in saving.finished() {
            match saved {
                Ok(file) => self.chat.say(tr!("Grabación guardada: {}", file)),
                Err(error) => {
                    self.chat.add(tr!("No se pudo guardar la grabación: {}", error), theme::BAD, Style::default());
                }
            }
        }
    }

    pub fn toggle_recording(&mut self) {
        if self.session.health().recording {
            self.session.stop_recording();
        } else {
            self.session.start_recording();
            self.chat.say(t("Grabando. F9 para terminar"));
        }
    }

    /// Cuenta en el chat el enlace de la sala propia cuando se abre, y si cambia.
    fn announce(&mut self) {
        let Some(link) = self.session.hosted().and_then(|h| h.room) else { return };
        if self.announced.as_ref() != Some(&link) {
            let text = if self.announced.is_some() {
                t("El enlace de tu sala ha cambiado")
            } else {
                t("Tu sala está abierta")
            };
            self.chat.say(format!("{text}: {}", address(&link)));
            self.announced = Some(link);
        }
    }

    pub fn toggle_pause(&self) {
        let Some((me, snapshot)) = self.session.snapshot() else { return };
        let room = snapshot.simulate();
        if let Some(game) = &room.game
            && room.player(me).is_some_and(|p| p.admin)
        {
            self.session.command(&Action::Pause(!game.is_paused()));
        }
    }

    /// Devuelve si el jugador quiere salir.
    pub fn show(&mut self, ui: &mut Ui, shared: &Shared, settings: &mut Settings) -> bool {
        // Sin esto `egui` supone 60 imágenes por segundo al medir el tiempo entre dos.
        ui.ctx().request_repaint();
        // Antes de dibujar el chat: el Esc que lo cierra no debe abrir también el menú.
        let was_typing = shared.typing.load(Ordering::Relaxed);
        shared.about_to_draw();
        let Some((me, snapshot)) = self.session.snapshot() else { return false };
        let room = snapshot.simulate();
        if let Some(name) = &room.name {
            self.name = name.to_string();
        }
        let crowd = self.crowd.follow(&room, f64::from(ui.input(|i| i.stable_dt.min(0.1))));
        let crowd = if settings.crowd_sound { crowd } else { 0.0 };
        self.audio.set(settings.volume, crowd, shared.originals.kit(settings.kit));

        let full = ui.max_rect();
        let mut typing = was_typing;
        let chat = self.chat_rect(ui, full, typing, settings);
        let clear = Rect::from_min_max(full.min + size(0.0, hud::BAR), pos2(full.right(), chat.top()));
        self.draw_field(ui, &room, me, clear, chat, settings);
        let link = self.session.monitor();
        let health = self.draw_health(ui, pos2(full.left() + 4.0, full.bottom() - 4.0), &link);
        if health.clicked() {
            settings.monitor = !settings.monitor;
            if shared.trial.is_none() {
                settings.save();
            }
        }
        if settings.monitor {
            // Al lado del chat si cabe; si no, encima, para no taparlo.
            let beside = !settings.chat_wide && chat.left() - full.left() > monitor::SIZE.x + 12.0;
            let bottom = if beside { health.rect.top() - 6.0 } else { chat.top() - 10.0 };
            let own = self.session.hosted().is_some();
            monitor::show(ui, pos2(full.left() + 4.0, bottom), &link, self.session.health().ping, own);
        }
        self.offer_return(ui, clear);
        if self.menu_button(ui, full) {
            (self.menu, self.confirm_exit) = (!self.menu, false);
        }

        let names: Vec<_> = room
            .players
            .iter()
            .filter(|p| p.id != me)
            .filter_map(|p| p.name.as_ref())
            .map(ToString::to_string)
            .collect();
        let back = if settings.chat_wide { chat.with_min_x(full.left()).with_max_x(full.right()) } else { chat };
        let fill = theme::BACKGROUND.gamma_multiply(settings.chat_opacity);
        ui.painter().rect_filled(back, CornerRadius { nw: 5, ne: 5, ..CornerRadius::ZERO }, fill);
        handle(ui, chat, settings);
        let builder = UiBuilder::new().max_rect(chat.shrink2(size(10.0, 6.0)));
        let entry = ui.scope_builder(builder, |ui| self.chat.show(ui, &mut typing, &names)).inner;
        if let Some(entry) = entry {
            self.run(entry, &room, me, settings);
        }
        if typing != was_typing {
            shared.typing.store(typing, Ordering::Relaxed);
        }
        self.tell(typing, settings);

        if self.options.is_some() {
            // Mientras se espera una tecla, Esc solo cancela esa espera.
            let waiting = shared.capturing.load(Ordering::Relaxed);
            if !waiting && !was_typing && ui.input(|i| i.key_pressed(Key::Escape))
                || self.show_options(ui, shared, settings)
            {
                self.options.take().unwrap_or_default().close(shared);
                shared.changing.store(false, Ordering::Relaxed);
                if shared.trial.is_none() {
                    settings.save();
                }
            }
            return false;
        }
        let admin = room.player(me).is_some_and(|p| p.admin);
        self.chat.ask(ui);
        if !was_typing && ui.input(|i| i.key_pressed(Key::Escape)) {
            if self.chat.is_asking() {
                self.chat.cancel();
            } else if self.admin.busy() {
                self.admin.cancel();
            } else {
                self.menu = !self.menu;
                self.confirm_exit = false;
            }
        }
        if admin {
            self.admin.take_dropped(ui);
        } else {
            self.admin.cancel();
        }
        let open = self.menu || room.game.is_none();
        let now = self.music.now();
        // En una ventana baja la sala lo tapa todo, también ese hueco.
        let corner = view::corner(full, chat).filter(|_| clear.height() >= LOW);
        match (&now.song, corner) {
            (Some(song), Some(corner)) if open => view::panel(ui, corner, song, &self.music),
            _ if open => {}
            _ => self.toast.show(ui, &now, settings.music.show, full, chat),
        }
        let song = now.song.as_ref().filter(|_| corner.is_none());
        let leave = open && self.show_menu(ui, &room, me, clear, shared, settings, song);
        if let Some(news) = self.admin.windows(ui, &room, &self.session) {
            self.chat.say(news);
        }
        // Mientras se escribe un motivo o se busca un mapa, las teclas no mueven.
        shared.changing.store(self.admin.busy() || self.options.is_some(), Ordering::Relaxed);
        leave
    }

    /// Cuenta a la sala lo que ha cambiado aquí.
    fn tell(&mut self, typing: bool, settings: &Settings) {
        let now = (typing, settings.record_matches, settings.extrapolation, settings.automatic);
        if now.0 != self.told.0 {
            self.session.typing(now.0);
        }
        if now.1 != self.told.1 {
            self.session.record_matches(now.1);
        }
        if now.2 != self.told.2 {
            self.session.set_extrapolation(now.2);
        }
        if now.3 != self.told.3 {
            self.session.set_automatic(now.3);
        }
        self.told = now;
    }

    fn run(&mut self, entry: Entry, room: &Room, me: i32, settings: &mut Settings) {
        let forbidden = match entry {
            Entry::Admin(_) if !room.player(me).is_some_and(|p| p.admin) => {
                t("Eso solo lo puede hacer un administrador")
            }
            Entry::Password(_) | Entry::Captcha(_) | Entry::ClearBans if self.session.hosted().is_none() => {
                t("Eso solo lo puede hacer quien creó la sala")
            }
            _ => "",
        };
        if !forbidden.is_empty() {
            return self.chat.say(forbidden);
        }
        match entry {
            Entry::Admin(action) => {
                self.session.command(&action);
                self.chat.say(t("Hecho"));
            }
            Entry::Password(password) => {
                self.session.set_password(password.as_deref());
                self.chat.say(if password.is_some() {
                    t("Contraseña cambiada")
                } else {
                    t("La sala ya no tiene contraseña")
                });
            }
            Entry::Captcha(wanted) => {
                self.session.set_captcha(wanted);
                self.chat.say(if wanted { t("Se pedirá un captcha para entrar") } else { t("Ya no se pide captcha") });
            }
            Entry::ClearBans => {
                self.session.clear_bans();
                self.chat.say(t("Los vetados pueden volver a entrar"));
            }
            Entry::SaveMap => self.save_map(room),
            Entry::Say(text) => self.session.chat(&text),
            Entry::Avatar(avatar) => {
                self.session.set_avatar(avatar.as_deref());
                self.chat.say(if avatar.is_some() { t("Avatar cambiado") } else { t("Avatar quitado") });
                settings.profile_mut().avatar = avatar.unwrap_or_default();
            }
            Entry::Extrapolation(ms) => {
                (settings.extrapolation, settings.automatic) = (ms, false);
                self.chat.say(tr!("Extrapolación: {} ms", ms));
            }
            Entry::Explain(text) => self.chat.say(text),
        }
    }

    fn save_map(&mut self, room: &Room) {
        match self.admin.save_map(room) {
            Ok(file) => self.chat.say(tr!("Mapa guardado: {}", file)),
            Err(problem) => self.chat.add(problem, theme::BAD, Style::default()),
        }
    }

    /// Dónde va el chat. Crece si hace falta mientras se escribe.
    fn chat_rect(&self, ui: &Ui, full: Rect, typing: bool, settings: &Settings) -> Rect {
        let wanted = if typing { settings.chat_height.max(settings.chat_focus_height) } else { settings.chat_height };
        let height = ui.ctx().animate_value_with_time(Id::unique("alto-chat"), wanted, 0.12);
        // A los lados caben las medidas de la conexión.
        let width = (full.width() - 2.0 * SIDE).clamp(200.0, 800.0);
        let size = size(width, height.min(full.height() * 0.6));
        Rect::from_min_size(pos2(full.center().x - width / 2.0, full.bottom() - size.y), size)
    }

    fn draw_field(&mut self, ui: &mut Ui, room: &Room, me: i32, clear: Rect, chat: Rect, settings: &mut Settings) {
        let height = ui.max_rect().height();
        let (wheel, inside) =
            ui.input(|i| (i.smooth_scroll_delta.y, i.pointer.hover_pos().is_some_and(|p| !chat.contains(p))));
        if wheel != 0.0 && inside && !self.menu && self.options.is_none() && room.game.is_some() {
            let zoom = settings.scale(height) * (wheel / 400.0).exp();
            settings.zoom = Some(zoom.clamp(*ZOOM.start(), *ZOOM.end()));
        }
        // El mapa puede limitar cuánto se ve, para que nadie juegue con ventaja.
        let limit = f32::from(room.stadium.max_view_width);
        let width = clear.width() / settings.scale(height);
        // Con la cámara inclinada se ve más ancho lo del fondo: el límite del mapa vale también para eso.
        let tilt = settings.look().depth.map_or(0.0, |depth| depth.tilt);
        let [far, near] = field::depth::spread(clear, tilt);
        let width = if limit > 0.0 { width.min(limit / far) } else { width };
        let scale = clear.width() / width;
        let view = vec2(f64::from(width * near), f64::from(clear.height() / scale));
        let seconds = f64::from(ui.input(|i| i.stable_dt.min(0.1)));
        let mut camera = self.camera.follow(room, me, view, seconds);
        self.quake.take_if(|quake| quake.is_over());
        if let Some(quake) = &self.quake {
            let shift = quake.shift() / scale;
            camera = camera + vec2(f64::from(shift.x), f64::from(shift.y));
        }
        let shot = Shot { camera, scale, clear };

        let painter = ui.painter_at(ui.max_rect());
        let (mode, look) = (settings.mode, &self.pilot.look(settings.look()));
        if mode == Mode::Experimental {
            self.effects.draw(&painter, room, me, &shot, look, &settings.wardrobe);
        } else {
            field::draw(&painter, room, me, &shot, mode, look, &settings.wardrobe);
        }
        if let Some(quake) = &self.quake {
            quake.light(&painter);
        }
        let spot = hud::score(&painter, room, mode, look, &settings.board);
        self.covered = spot.map_or(0.0, |(rect, _)| rect.bottom());
        if let (Some(spot), Some(cheer)) = (spot, &self.cheer) {
            let ours = (&settings.board, &settings.wardrobe);
            if !cheer.show(&painter, spot, room, me, look, ours) {
                self.cheer = None;
            }
        }
        let Some(game) = &room.game else {
            self.time = 0.0;
            return;
        };
        let limit = f64::from(room.time_limit) * 60.0;
        if limit > 0.0 && self.time > 0.0 && self.time < limit && game.time >= limit && game.red == game.blue {
            self.banner = Some(Banner::new([t("Se acabó"), t("el tiempo")], Color32::WHITE));
        }
        self.time = game.time;
        // Con la sala abierta el rótulo quedaría detrás de ella.
        if game.pause > 0 && !self.menu {
            hud::paused(&painter, clear, game.pause);
        } else if self.banner.as_ref().is_some_and(|banner| !banner.show(&painter, clear)) {
            self.banner = None;
        }
    }

    /// Ping, imágenes por segundo y si se graba, en la esquina de abajo. Pulsarlo abre el monitor.
    fn draw_health(&self, ui: &Ui, corner: egui::Pos2, link: &Monitor) -> egui::Response {
        let health = self.session.health();
        let fps = 1.0 / ui.input(|i| i.stable_dt).max(0.001);
        // El de siempre y el peor del último minuto.
        let worst = link.worst().unwrap_or(health.ping).max(health.ping);
        let mut lines = vec![
            (tr!("Ping: {} - {}", format_args!("{:.0}", health.ping), format_args!("{:.0}", worst)), Color32::WHITE),
            (tr!("FPS: {}", format_args!("{:.0}", fps)), Color32::WHITE),
        ];
        if health.recording {
            lines.insert(0, (t("● Grabando").into(), Color32::from_rgb(255, 110, 100)));
        }
        if health.waited > LONG_WAIT {
            let text = tr!("Sin datos {} s", format_args!("{:.0}", health.waited / 1000.0));
            lines.insert(0, (text, theme::BAD));
        }
        if health.desynced {
            lines.insert(0, (t("Sin sincronía").into(), theme::BAD));
        }
        let area = size(SIDE - 12.0, 12.0 + 19.0 * lines.len() as f32 + monitor::BARS.y);
        let rect = Rect::from_min_size(corner - size(0.0, area.y), area);
        ui.painter().rect_filled(rect, 0.0, theme::BACKGROUND.gamma_multiply(0.45));
        for (i, (text, color)) in lines.into_iter().enumerate() {
            let at = rect.left_top() + size(6.0, 4.0 + 19.0 * i as f32);
            ui.painter().text(at, Align2::LEFT_TOP, text, egui::FontId::proportional(13.5), color);
        }
        let bars = Rect::from_min_max(rect.max - monitor::BARS - size(6.0, 4.0), rect.max - size(6.0, 4.0));
        monitor::bars(ui.painter(), bars, link);
        ui.interact(rect, ui.scope_id().with("medidas"), Sense::CLICK).on_hover_text(t("Monitor de conexión"))
    }

    /// Una partida que ya no coincide solo se arregla entrando de nuevo.
    fn offer_return(&mut self, ui: &mut Ui, clear: Rect) {
        if !self.session.health().desynced {
            self.ignored = false;
            return;
        }
        if self.ignored || self.room.is_none() || self.menu || self.options.is_some() {
            return;
        }
        let rect =
            Rect::from_center_size(pos2(clear.center().x, clear.top().max(self.covered) + 26.0), size(470.0, 36.0));
        ui.painter().rect_filled(rect, 5.0, theme::BACKGROUND);
        ui.scope_builder(UiBuilder::new().max_rect(rect.shrink2(size(10.0, 4.0))), |ui| {
            ui.horizontal_centered(|ui| {
                ui.label(t("Tu partida ya no coincide con la del anfitrión"));
                self.again = ui.button(t("Volver a entrar")).clicked();
                self.ignored = ui.button("×").on_hover_text(t("Seguir así")).clicked();
            });
        });
    }

    fn menu_button(&self, ui: &mut Ui, full: Rect) -> bool {
        let rect = Rect::from_min_size(full.right_top() - size(78.0, 0.0), size(78.0, hud::BAR));
        ui.painter().rect_filled(rect, CornerRadius { sw: 5, ..CornerRadius::ZERO }, theme::BACKGROUND);
        ui.put(rect.shrink2(size(6.0, 4.0)), Button::new(t("Menú"))).on_hover_text("Esc").clicked()
    }

    fn show_options(&mut self, ui: &mut Ui, shared: &Shared, settings: &mut Settings) -> bool {
        let Some(options) = &mut self.options else { return false };
        let mut done = false;
        let screen = ui.max_rect();
        egui::Window::new(t("Ajustes"))
            .collapsible(false)
            .resizable(false)
            .title_bar(false)
            .frame(clean::frame())
            .anchor(Align2::CENTER_CENTER, size(0.0, 0.0))
            .show(ui.ctx(), |ui| {
                ui.set_width((screen.width() - 80.0).min(660.0));
                // Siempre igual de alta, para que las pestañas no salten de sitio.
                ui.set_height((screen.height() - 90.0).min(640.0));
                clean::dress(ui);
                ui.horizontal(|ui| {
                    clean::headline(ui, t("Ajustes"), 21.0);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        done = ui.button(t("Listo")).clicked();
                    });
                });
                let mask = Mask::Plain(ui.visuals().window_fill);
                options.show_in_room(ui, settings, shared, mask);
            });
        done
    }

    fn show_menu(
        &mut self,
        ui: &mut Ui,
        room: &Room,
        me: i32,
        clear: Rect,
        shared: &Shared,
        settings: &mut Settings,
        song: Option<&Song>,
    ) -> bool {
        let mut leave = false;
        let admin = room.player(me).is_some_and(|p| p.admin);
        let own = self.session.hosted();
        // Deja ver el chat, menos en una ventana tan pequeña que no cabría.
        let screen = ui.max_rect();
        let area = if clear.height() < LOW { screen } else { clear }.shrink(6.0);
        let width = area.width().min(900.0) - 24.0;
        let below = 216.0
            + if admin { 34.0 } else { 0.0 }
            + if own.is_some() { 32.0 } else { 0.0 }
            + if song.is_some() { 40.0 } else { 0.0 };
        let list = (area.height() - below).clamp(70.0, 330.0);
        egui::Window::new(t("Sala"))
            .title_bar(false)
            .resizable(false)
            .collapsible(false)
            .frame(theme::frame().inner_margin(Margin::symmetric(12, 8)))
            .anchor(Align2::CENTER_CENTER, area.center() - screen.center())
            .show(ui.ctx(), |ui| {
                ui.set_width(width);
                let spacing = ui.spacing_mut();
                (spacing.button_padding.y, spacing.interact_size.y, spacing.item_spacing.y) = (3.0, 24.0, 5.0);
                let height = area.height() - 16.0;
                ScrollArea::vertical().max_height(height).min_scrolled_height(height).show(ui, |ui| {
                    leave = self.header(ui, own.is_some(), shared, settings);
                    theme::line(ui);
                    if let Some(song) = song {
                        view::strip(ui, song, &self.music);
                    }
                    self.teams(ui, room, me, admin, list);
                    if admin {
                        Admin::show_dragged(ui);
                    }
                    ui.add_space(4.0);
                    let mut save = false;
                    centered(ui, 330.0, |ui| save = self.admin.limits(ui, room, &self.session, admin));
                    if save {
                        self.save_map(room);
                    }
                    if admin {
                        self.admin.own_room(ui, &self.session);
                        let width = if room.game.is_some() { 210.0 } else { 160.0 };
                        centered(ui, width, |ui| {
                            ui.horizontal(|ui| Admin::match_tools(ui, room, &self.session));
                        });
                    } else if room.teams_locked || room.game.is_some() {
                        let why = if room.teams_locked {
                            t("Los equipos están cerrados")
                        } else {
                            t("Hay partida en marcha")
                        };
                        ui.vertical_centered(|ui| ui.weak(tr!("{}: solo un administrador te cambia de equipo", why)));
                    }
                });
            });
        leave
    }

    /// El nombre de la sala y sus botones. Devuelve si se quiere salir.
    fn header(&mut self, ui: &mut Ui, own: bool, shared: &Shared, settings: &mut Settings) -> bool {
        let mut leave = false;
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if self.confirm_exit {
                    if ui.button(t("No")).clicked() {
                        self.confirm_exit = false;
                    }
                    leave = ui.button(if own { t("Sí, cerrarla") } else { t("Sí, salir") }).clicked();
                    ui.label(if own { t("¿Cerrar la sala? Saldrán todos") } else { t("¿Salir de la sala?") });
                    return;
                }
                self.confirm_exit = ui.button(if own { t("Cerrar sala") } else { t("Salir") }).clicked();
                if ui.button(t("Ajustes")).clicked() {
                    self.options = Some(Options::default());
                    // Las teclas dejan de mover mientras se cambian.
                    shared.changing.store(true, Ordering::Relaxed);
                }
                let link = self.room.clone().or(self.session.hosted().and_then(|h| h.room));
                if let Some(link) = link
                    && ui.button(t("Enlace")).on_hover_text(t("Copia el enlace de la sala")).clicked()
                {
                    ui.ctx().copy_text(address(&link));
                    self.chat.say(t("Enlace de la sala copiado"));
                }
                // El enlace de una sala propia cambia cada vez: no sirve guardarlo.
                if let Some(room) = &self.room {
                    let saved = settings.is_saved(room);
                    let text = if saved { t("★ Guardada") } else { t("☆ Guardar sala") };
                    let tip = t("En tus salas guardadas, para volver aunque no salga en la lista");
                    if ui.add_enabled(!saved, Button::new(text)).on_hover_text(tip).clicked() {
                        settings.keep_room(None, room.clone(), &readable(&self.name));
                        self.chat.say(t("Sala guardada. Está con tus salas guardadas"));
                    }
                }
                let recording = self.session.health().recording;
                let dot = if recording { Color32::from_rgb(235, 70, 60) } else { theme::QUIET };
                if ui.button(RichText::new(t("● Grabar")).color(dot)).on_hover_text("F9").clicked() {
                    self.toggle_recording();
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    ui.add(Label::new(RichText::new(readable(&self.name)).font(theme::bold(19.0))).truncate());
                });
            });
        });
        leave
    }

    fn teams(&mut self, ui: &mut Ui, room: &Room, me: i32, admin: bool, height: f32) {
        const GAP: f32 = 8.0;
        let tools = if admin { admin::TOOLS + GAP } else { 0.0 };
        let width = ((ui.available_width() - tools - 2.0 * GAP) / 3.0).min(220.0);
        let used = tools + 3.0 * width + 2.0 * GAP;
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.add_space((ui.available_width() - used).max(0.0) / 2.0);
            if admin {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 6.0;
                    ui.add_space(((height + 34.0 - 130.0) / 2.0).max(0.0));
                    Admin::team_tools(ui, room, &self.session);
                });
                ui.add_space(GAP);
            }
            for (team, name) in [(Team::Red, t("Rojo")), (Team::Spectators, t("Espectadores")), (Team::Blue, t("Azul"))]
            {
                ui.vertical(|ui| {
                    ui.set_width(width);
                    self.team(ui, room, me, team, name, height);
                });
                ui.add_space(GAP);
            }
        });
    }

    fn team(&mut self, ui: &mut Ui, room: &Room, me: i32, team: Team, name: &str, height: f32) {
        let own = room.player(me);
        let admin = own.is_some_and(|p| p.admin);
        let free = admin || !room.teams_locked && room.game.is_none();
        let allowed = free && own.is_some_and(|p| p.team != team);
        let top = ui.cursor().left_top();
        let button = Button::new(RichText::new(name).color(theme::team(team)));
        ui.vertical_centered(|ui| {
            if ui.add_enabled(allowed, button.min_size(size(110.0, 28.0))).clicked() {
                self.session.set_team(team);
            }
        });
        let list = Rect::from_min_size(ui.cursor().left_top(), size(ui.available_width(), height));
        ui.painter().rect_filled(list, 0.0, theme::DARK);
        let mut order = None;
        let inside = UiBuilder::new().max_rect(list.shrink(3.0));
        ui.scope_builder(inside, |ui| {
            ScrollArea::vertical().id_salt(name).max_height(height - 6.0).auto_shrink(false).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                for player in room.players.iter().filter(|p| p.team == team) {
                    order = self.row(ui, player, me, admin).or(order.take());
                }
            });
        });
        ui.expand_to_include_rect(list);
        if admin {
            order = Admin::drop_zone(ui, Rect::from_min_max(top, list.max), team).or(order);
        }
        if let Some(order) = order {
            self.session.command(&order);
        }
    }

    /// Un jugador de la lista: país, nombre y ping. Los administradores van en dorado.
    fn row(&mut self, ui: &mut Ui, player: &Player, me: i32, admin: bool) -> Option<Action> {
        let area = Rect::from_min_size(ui.cursor().left_top(), size(ui.available_width(), 26.0));
        // Se coge por cualquier sitio de la fila.
        let order = admin.then(|| {
            let response = ui.interact(area, ui.scope_id().with(player.id), Sense::click_and_drag());
            self.admin.player(&response, player, me)
        });
        if ui.rect_contains_pointer(area) && !Admin::is_dragging(ui.ctx()) {
            ui.painter().rect_filled(area, 0.0, theme::ROW_HOVER.gamma_multiply(0.6));
        }
        ui.allocate_ui_with_layout(area.size(), Layout::right_to_left(Align::Center), |ui| {
            ui.style_mut().interaction.selectable_labels = !admin;
            // El que se arrastra deja su hueco apagado.
            if Admin::dragged(ui.ctx()) == Some(player.id) {
                ui.set_opacity(0.3);
            }
            ui.spacing_mut().item_spacing.x = 5.0;
            ui.add_space(3.0);
            ui.label(RichText::new(player.ping.to_string()).size(13.0));
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.add_space(3.0);
                let flag = player.flag.as_ref().map(ToString::to_string).unwrap_or_default();
                let flag = match flags::text(&flag) {
                    Some(flag) => RichText::new(flag).font(theme::flag()),
                    None => RichText::new(flag.to_uppercase()).size(11.0).color(theme::QUIET),
                };
                ui.add_sized([22.0, 20.0], Label::new(flag));
                let font = if player.id == me { theme::bold(14.5) } else { egui::FontId::proportional(14.5) };
                let name = player.name.as_ref().map(|name| readable(&name.to_string())).unwrap_or_default();
                let name = RichText::new(name).font(font).color(if player.admin { theme::GOLD } else { theme::TEXT });
                ui.add(Label::new(name).truncate());
            });
        });
        order.flatten()
    }

    fn note(&mut self, notice: &Notice, settings: &Settings) {
        let mention = matches!(notice, Notice::Chat { text, .. } if mentions(text, settings.profile().nick.trim()));
        if let Some((text, color, mut style)) = line(notice) {
            style.bold |= mention;
            self.chat.add(text, color, style);
        }
        match notice {
            Notice::GameStarted => self.menu = false,
            Notice::Kick => self.effects.kick(),
            Notice::Goal { team, author } => {
                self.effects.goal(*team);
                if settings.goal_effect {
                    self.quake = Some(Quake::new(team_color(settings.look(), *team)));
                }
                if settings.music.duck {
                    self.music.goal();
                }
                let board = &settings.board;
                self.cheer =
                    (board.announce && board.style != BoardStyle::Original).then(|| Cheer::new(*team, author.clone()));
            }
            _ => {}
        }
        if let Some(banner) = banner(notice, settings) {
            self.banner = Some(banner);
        }
        if let Some(sound) = sound(notice, mention, settings) {
            self.audio.play(sound);
        }
    }
}

/// Milisegundos sin datos a partir de los que se avisa. Un corte corto no se nota.
const LONG_WAIT: f64 = 1000.0;

/// Alto de cancha con el que la sala cabe sin tapar el chat.
const LOW: f32 = 380.0;

/// Lo que ocupan las medidas de la conexión a cada lado del chat.
const SIDE: f32 = 116.0;

/// Las teclas de cada cosa, para quien entra por primera vez.
fn help(settings: &Settings) -> [String; 2] {
    let actions = keys::ACTIONS.iter().map(|(action, name)| {
        let name = t(name);
        let used = settings.controls.game.iter().filter(|(_, a)| a == action);
        let used: Vec<_> = used.map(|(key, _)| keys::label(*key)).collect();
        format!("{name}: {}", if used.is_empty() { t("sin tecla").into() } else { used.join(", ") })
    });
    let actions: Vec<_> = actions.collect();
    [actions.join(" · "), t("Enter o Tab: escribir · Esc: sala y ajustes · 0 a 7 o la rueda: acercar").into()]
}

/// Reserva un hueco centrado de ese ancho.
fn centered(ui: &mut Ui, width: f32, content: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        ui.add_space(((ui.available_width() - width) / 2.0).max(0.0));
        ui.vertical(|ui| {
            ui.set_width(width);
            content(ui);
        });
    });
}

/// El tirador de encima del chat: se arrastra para cambiar su alto.
fn handle(ui: &mut Ui, chat: Rect, settings: &mut Settings) {
    let rect = Rect::from_center_size(chat.center_top(), size(chat.width() - 20.0, 10.0));
    let response =
        ui.interact(rect, ui.scope_id().with("alto-chat"), Sense::drag()).on_hover_cursor(CursorIcon::ResizeVertical);
    if response.dragged() {
        let height = settings.chat_height - response.drag_delta().y;
        settings.chat_height = height.clamp(*CHAT_HEIGHT.start(), *CHAT_HEIGHT.end());
    }
    let strong = response.hovered() || response.dragged();
    let grip = Rect::from_center_size(chat.center_top() + size(0.0, 3.0), size(20.0, 4.0));
    ui.painter().rect_filled(grip, 2.0, Color32::from_white_alpha(if strong { 130 } else { 50 }));
}

fn sound(notice: &Notice, mention: bool, settings: &Settings) -> Option<Sound> {
    let chat = settings.chat_sound.then_some(Sound::Chat);
    let highlight = if settings.mention_sound { Some(Sound::Mention) } else { chat };
    match notice {
        Notice::Kick => Some(Sound::Kick),
        Notice::Goal { .. } => Some(Sound::Goal),
        Notice::Joined(_) => Some(Sound::Join),
        Notice::Left { .. } => Some(Sound::Leave),
        Notice::Chat { .. } => {
            if mention {
                highlight
            } else {
                chat
            }
        }
        // El anuncio dice cómo quiere sonar: 0 nada, 1 normal, 2 llamando la atención.
        Notice::Announcement { sound: 1, .. } => chat,
        Notice::Announcement { sound: 2, .. } => highlight,
        _ => None,
    }
}

fn team_name(team: Team) -> &'static str {
    match team {
        Team::Red => t("rojo"),
        Team::Blue => t("azul"),
        Team::Spectators => t("espectadores"),
    }
}

fn banner(notice: &Notice, settings: &Settings) -> Option<Banner> {
    let board = &settings.board;
    let (first, team) = match notice {
        // Los demás marcadores lo anuncian ellos.
        Notice::Goal { team, .. } if board.announce && board.style == BoardStyle::Original => (t("Gol del"), team),
        Notice::Won(team) => (t("Gana el"), team),
        _ => return None,
    };
    Some(Banner::new(
        [first, if *team == Team::Red { t("rojo") } else { t("azul") }],
        team_color(settings.look(), *team),
    ))
}

/// Cómo se cuenta cada cosa en el chat.
fn line(notice: &Notice) -> Option<(String, Color32, Style)> {
    let quiet = theme::NOTICE;
    let (text, color) = match notice {
        Notice::Chat { from, text, .. } => (format!("{from}: {text}"), theme::TEXT),
        Notice::Announcement { text, color, style, .. } => {
            return Some((text.clone(), field::rgb(*color), Style::from_protocol(*style)));
        }
        Notice::Joined(name) => (tr!("{} ha entrado", name), quiet),
        Notice::Left { name, reason, ban } => match reason {
            None => (tr!("{} ha salido", name), quiet),
            Some(reason) => {
                let what = if *ban { t("ha sido vetado") } else { t("ha sido expulsado") };
                let reason = if reason.is_empty() { String::new() } else { format!(": {reason}") };
                (format!("{name} {what}{reason}"), quiet)
            }
        },
        Notice::Moved { name, team: Team::Spectators } => (tr!("{} pasa a espectadores", name), quiet),
        Notice::Moved { name, team } => (tr!("{} pasa al equipo {}", name, team_name(*team)), quiet),
        Notice::GameStarted => (t("Empieza la partida").into(), quiet),
        Notice::GameStopped => (t("Partida detenida").into(), quiet),
        Notice::Paused(true) => (t("Partida en pausa").into(), quiet),
        Notice::Paused(false) => (t("Sigue la partida").into(), quiet),
        Notice::Won(team) => (tr!("Gana el equipo {}", team_name(*team)), quiet),
        Notice::Desynced(true) => (t("Tu partida ya no coincide con la del anfitrión").into(), theme::BAD),
        Notice::Desynced(false) => (t("Tu partida vuelve a coincidir con la del anfitrión").into(), quiet),
        // El gol ya se ve en grande.
        Notice::Goal { .. } | Notice::Kick => return None,
    };
    Some((text, color, Style::default()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cada_aviso_suena_como_se_ha_elegido() {
        let chat = Notice::Chat { from: "Ana".into(), team: Team::Red, text: "@Luih".into() };
        let shout = |sound| Notice::Announcement { text: String::new(), color: 0, style: 0, sound };
        let mut settings = Settings::default();
        assert_eq!(sound(&chat, false, &settings), Some(Sound::Chat));
        assert_eq!(sound(&chat, true, &settings), Some(Sound::Mention));
        assert_eq!(
            [0, 1, 2].map(|s| sound(&shout(s), false, &settings)),
            [None, Some(Sound::Chat), Some(Sound::Mention)]
        );
        settings.mention_sound = false;
        assert_eq!(sound(&chat, true, &settings), Some(Sound::Chat));
        settings.chat_sound = false;
        assert_eq!(sound(&chat, true, &settings), None);
        assert_eq!(sound(&Notice::Kick, false, &settings), Some(Sound::Kick));
    }
}
