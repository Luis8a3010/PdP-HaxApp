//! Lo que se ve y se oye dentro de una sala.

use idiomas::{t, tr};
use std::{
    path::PathBuf,
    sync::{Arc, atomic::Ordering},
    time::Instant,
};

use egui::{
    Align, Align2, Color32, CornerRadius, CursorIcon, Id, Key, Label, Layout, Rect, RichText, ScrollArea,
    Sense, Ui, UiBuilder, pos2, vec2 as size,
};
use nucleo::{
    event::Action,
    room::{Player, Room, phase},
    stadium::{Team, Vec2, vec2},
};
use red::{
    lines,
    link::Monitor,
    session::{RoomId, Session},
    sync::Notice,
};

use crate::{
    Shared,
    admin::Admin,
    arena,
    backdrop::Mask,
    bar::{self, Pressed},
    board::Style as BoardStyle,
    camera::Camera,
    chat::{Chat, Entry, Style, mentions, readable},
    classic,
    clean,
    crowd::Crowd,
    encore::{self, Encore, Keep, Place},
    field::{
        self, Shot,
        depth::{Effects, Style as View},
        team_color,
    },
    flags,
    hud::{self, Banner, Cheer, Quake},
    keys,
    lobby::address,
    look::{self, Mode},
    monitor,
    music::{
        Music, Song,
        view::{self, Toast},
    },
    options::Options,
    pilot::Pilot,
    recordings::{self, Saving},
    settings::{self, CHAT_HEIGHT, Menu, Settings, ZOOM},
    sound::{Audio, Sound},
    theme,
};

mod room;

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
    /// Están abiertos los niveles de sonido, y dónde está su botón.
    levels: bool,
    speaker: Rect,
    confirm_exit: bool,
    banner: Option<Banner>,
    /// El gol que anuncia el marcador.
    cheer: Option<Cheer>,
    music: Arc<Music>,
    toast: Toast,
    /// Hasta dónde baja el marcador.
    covered: f32,
    effects: Effects,
    /// Lo último que se cambió con una tecla.
    sight: Option<(String, Instant)>,
    /// La repetición del último gol.
    encore: Option<Encore>,
    /// Se tienen a mano los últimos segundos de la partida.
    reel: bool,
    /// Segundos de partida en la imagen anterior.
    time: f64,
    /// Lo que la sala sabe: si se escribe, si se graba sola, la extrapolación, a mano y automática.
    told: (bool, bool, i32),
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
            levels: false,
            speaker: Rect::NOTHING,
            confirm_exit: false,
            banner: None,
            cheer: None,
            music,
            toast: Toast::default(),
            covered: 0.0,
            effects: Effects::default(),
            sight: None,
            encore: None,
            reel: false,
            time: 0.0,
            told: (false, settings.record_matches, settings.extrapolation),
            pilot: Pilot::default(),
            ignored: false,
            again: false,
        }
    }

    /// Lo que hay que atender aunque la ventana esté minimizada.
    pub fn update(&mut self, context: &egui::Context, settings: &Settings, saving: &mut Saving, leaving: bool) {
        self.goals(context, settings, saving);
        for notice in self.session.take_notices() {
            self.note(&notice, settings);
        }
        self.announce();
        if let (Some(report), Some(folder)) = (self.session.take_report(), settings::folder()) {
            let health = self.session.health();
            let ahead = settings.extrapolation;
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

    /// Las repeticiones y los clips de los goles que acaba de haber.
    fn goals(&mut self, context: &egui::Context, settings: &Settings, saving: &mut Saving) {
        let wanted = settings.encore != Place::No || settings.clips != Keep::No;
        if wanted != self.reel && self.session.snapshot().is_some() {
            self.session.keep_reel(wanted);
            self.reel = wanted;
        }
        for clip in self.session.take_clips() {
            if clip.instant {
                if settings.encore != Place::No {
                    self.encore = Some(Encore::new(clip, settings.encore, context));
                }
                continue;
            }
            let me = self.session.snapshot().map_or(-1, |(me, _)| me);
            let own = encore::is_own(clip.author.as_ref(), me, |name| settings.is_me(name));
            if settings.clips == Keep::All || settings.clips == Keep::Own && own {
                saving.clip(clip, &self.name);
            }
        }
        for saved in saving.clips() {
            if let Err(error) = saved {
                self.chat.add(tr!("No se pudo guardar el clip: {}", error), theme::BAD, Style::default());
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

    pub fn tell_sight(&mut self, news: String) {
        self.sight = Some((news, Instant::now()));
    }

    /// Devuelve si el jugador quiere salir.
    pub fn show(&mut self, ui: &mut Ui, shared: &Shared, settings: &mut Settings) -> bool {
        // Sin esto `egui` supone 60 imágenes por segundo al medir el tiempo entre dos.
        ui.ctx().request_repaint();
        // Antes de dibujar el chat: el Esc que lo cierra no debe abrir también el menú.
        let was_typing = shared.typing.load(Ordering::Relaxed);
        shared.about_to_draw();
        if settings.mode == Mode::Classic {
            classic::prepare(ui.ctx(), &shared.originals);
        }
        let Some((me, snapshot)) = self.session.snapshot() else { return false };
        let sure = lines::Sure::new(snapshot.sure());
        let mut room = snapshot.simulate();
        if settings.true_out {
            sure.hold(&mut room);
        }
        if let Some(name) = &room.name {
            self.name = name.to_string();
        }
        let crowd = self.crowd.follow(&room, f64::from(ui.input(|i| i.stable_dt.min(0.1))));
        let crowd = if settings.crowd_sound { crowd * settings.crowd_volume } else { 0.0 };
        self.audio.set(settings.volume, crowd, shared.originals.kit(settings.kit));

        let full = ui.max_rect();
        let mut typing = was_typing;
        let chat = self.chat_rect(ui, full, typing, settings);
        let clear = Rect::from_min_max(full.min + size(0.0, hud::BAR), pos2(full.right(), chat.top()));
        let veiled = self.is_veiled(&room, clear, settings);
        self.draw_field(ui, &room, me, clear, chat, settings, veiled);
        let turns = settings.mode == Mode::Experimental
            && settings.extra.stadium
            && settings.extra.steer
            && !field::is_panel(&room);
        shared.steer(None, Some(if turns { self.effects.eighth() } else { 0 }));
        let link = self.session.monitor();
        let health = self.draw_health(ui, pos2(full.left() + 4.0, full.bottom() - 4.0), &link, settings);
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
        if !veiled {
            self.show_bar(ui, full, &mut typing, settings);
            // Lo que se cambie en los niveles se guarda al cerrarlos.
            if self.levels && !self.menu && self.options.is_none() {
                self.levels = !self.show_levels(ui, settings);
                if !self.levels && shared.trial.is_none() {
                    settings.save();
                }
            }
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
        let letters = &settings.look().letters;
        self.chat.font = Some((letters.chat, letters.chat_size));
        self.chat.classic = self.classic(settings);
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
            } else if !egui::Popup::is_any_open(ui.ctx()) {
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
        let leave = open && self.show_menu(ui, &room, me, clear, settings, song);
        if let Some(news) = self.admin.windows(ui, &room, &self.session) {
            self.chat.say(news);
        }
        // Mientras se escribe un motivo, se busca un mapa o se cambian los ajustes, las teclas no mueven.
        shared.changing.store(self.admin.busy() || self.options.is_some(), Ordering::Relaxed);
        leave
    }

    /// Cuenta a la sala lo que ha cambiado aquí.
    fn tell(&mut self, typing: bool, settings: &Settings) {
        let now = (typing, settings.record_matches, settings.extrapolation);
        if now.0 != self.told.0 {
            self.session.typing(now.0);
        }
        if now.1 != self.told.1 {
            self.session.record_matches(now.1);
        }
        if now.2 != self.told.2 {
            self.session.set_extrapolation(now.2);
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
                settings.extrapolation = ms;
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

    #[allow(clippy::too_many_arguments)]
    fn draw_field(
        &mut self,
        ui: &mut Ui,
        room: &Room,
        me: i32,
        clear: Rect,
        chat: Rect,
        settings: &mut Settings,
        veiled: bool,
    ) {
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
        let panel = field::is_panel(room);
        let mode = if panel { Mode::Classic } else { settings.mode };
        let chosen = if panel { &settings.looks[mode as usize] } else { settings.look() };
        let tilt = chosen.depth.map_or(0.0, |depth| depth.tilt);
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
        let look = &self.pilot.look(chosen);
        // Mientras nadie juega, un paseo por el estadio.
        let arena = mode == Mode::Experimental && settings.extra.stadium && !arena::broken();
        let whole = (arena && room.game.is_none()).then(|| arena::stroll(ui.input(|i| i.time)));
        let extra = arena.then_some(&settings.extra);
        let style = View { mode, look, wardrobe: &settings.wardrobe, extra, whole };
        self.encore.take_if(|encore| !encore.follow(room, seconds));
        match &mut self.encore {
            Some(encore) if encore.covers() => encore.draw_whole(&painter, clear, scale, me, seconds, &style),
            _ => self.effects.show(&painter, room, me, &shot, &style),
        }
        if !veiled
            && !self.menu
            && self.encore.as_mut().is_some_and(|encore| {
                // Si la jugada, o uno mismo, pasa por debajo, estorba.
                let on_screen = |pos: Vec2| {
                    let away = pos - shot.camera;
                    clear.center() + size(away.x as f32, away.y as f32) * scale
                };
                let game = room.game.as_ref().filter(|game| game.phase < phase::AFTER_GOAL);
                let ball = game.and_then(|game| game.discs.first());
                let own = game.and_then(|game| game.discs.get(room.player(me)?.disc?));
                let keep: Vec<_> = ball.into_iter().chain(own).map(|disc| on_screen(disc.pos)).collect();
                !encore.covers()
                    && encore.draw_corner(ui, clear.with_min_y(clear.top() + 34.0), me, seconds, &style, &keep)
            })
        {
            self.encore = None;
        }
        if let Some(quake) = &self.quake {
            quake.light(&painter);
        }
        self.sight.take_if(|(news, at)| !hud::notice(&painter, clear, news, at.elapsed().as_secs_f32()));
        if veiled {
            room::veil(&painter, ui.max_rect(), clear.bottom(), whole.is_some());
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
            hud::paused(&painter, clear, game.pause, mode);
        } else if !veiled && self.banner.as_ref().is_some_and(|banner| !banner.show(&painter, clear, mode)) {
            self.banner = None;
        }
    }

    /// Ping, imágenes por segundo y si se graba, en la esquina de abajo. Pulsarlo abre el monitor.
    fn draw_health(&self, ui: &Ui, corner: egui::Pos2, link: &Monitor, settings: &Settings) -> egui::Response {
        let health = self.session.health();
        let fps = 1.0 / ui.input(|i| i.stable_dt).max(0.001);
        // El de siempre y el peor del último minuto.
        let worst = link.worst().unwrap_or(health.ping).max(health.ping);
        let classic = self.classic(settings);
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
        if classic {
            let rect = classic::stats(ui.painter(), corner, &lines, link);
            let sense = ui.interact(rect, ui.scope_id().with("medidas"), Sense::CLICK);
            return sense.on_hover_text(t("Monitor de conexión"));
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

    /// Se juega con el aspecto de HaxBall.
    fn classic(&self, settings: &Settings) -> bool {
        settings.mode == Mode::Classic
    }

    /// Los botones de arriba a la derecha.
    fn show_bar(&mut self, ui: &mut Ui, full: Rect, typing: &mut bool, settings: &Settings) {
        let state = bar::State {
            modern: settings.menu == Menu::Clean,
            recording: self.session.health().recording,
            muted: settings.volume <= 0.0,
            open: self.levels,
            menu: self.menu,
        };
        let (speaker, pressed) = bar::show(ui, full, state);
        self.speaker = speaker;
        match pressed {
            Some(Pressed::Record) => self.toggle_recording(),
            Some(Pressed::Chat) => *typing = !*typing,
            Some(Pressed::Sound) => self.levels = !self.levels,
            Some(Pressed::Options) => self.options = Some(Options::default()),
            Some(Pressed::Menu) => (self.menu, self.confirm_exit) = (!self.menu, false),
            None => {}
        }
    }

    /// Partida, público y música. Devuelve si se han cerrado.
    fn show_levels(&self, ui: &Ui, settings: &mut Settings) -> bool {
        let song = self.music.now().song.clone();
        let mut music = song.as_ref().and_then(|song| song.volume).unwrap_or(settings.music.volume);
        let mut crowd = if settings.crowd_sound { settings.crowd_volume } else { 0.0 };
        let before = (music, crowd);
        let levels = &mut [(t("Partida"), &mut settings.volume), (t("Público"), &mut crowd), (t("Música"), &mut music)];
        let close = bar::sounds(ui, self.speaker, settings.menu == Menu::Clean, levels);
        if (crowd - before.1).abs() > 0.001 {
            // Al mínimo se apaga, y se vuelve a encender con el nivel que se ponga.
            settings.crowd_sound = crowd > 0.0;
            if crowd > 0.0 {
                settings.crowd_volume = crowd;
            }
        }
        if (music - before.0).abs() > 0.001 {
            self.music.volume(music);
            // El de otro programa no es el de la carpeta propia.
            if song.is_none_or(|song| song.own) {
                settings.music.volume = music;
            }
        }
        close || ui.input(|i| i.key_pressed(Key::Escape))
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

    fn note(&mut self, notice: &Notice, settings: &Settings) {
        let mention = matches!(notice, Notice::Chat { text, .. } if mentions(text, settings.profile().nick.trim()));
        if let Some((text, color, mut style)) = line(notice) {
            style.bold |= mention;
            self.chat.add(text, color, style);
        }
        match notice {
            Notice::GameStarted => self.menu = false,
            Notice::Kick(player) => self.effects.kick(*player),
            Notice::Fake(player) => self.effects.fake(*player),
            Notice::Goal { team, author } => {
                self.effects.goal(*team);
                // El Clásico solo saca el rótulo, como HaxBall.
                if settings.goal_effect && settings.mode != Mode::Classic {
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
fn help(settings: &Settings) -> Vec<String> {
    let actions = keys::ACTIONS.iter().map(|(action, name)| {
        let name = t(name);
        let used = settings.controls.game.iter().filter(|(_, a)| a == action);
        let used: Vec<_> = used.map(|(key, _)| keys::label(*key)).collect();
        format!("{name}: {}", if used.is_empty() { t("sin tecla").into() } else { used.join(", ") })
    });
    let actions: Vec<_> = actions.collect();
    let mut lines =
        vec![actions.join(" · "), t("Enter o Tab: escribir · Esc: sala y ajustes · 0 a 7 o la rueda: acercar").into()];
    if settings.mode == Mode::Experimental && settings.extra.stadium {
        let sights = keys::SIGHTS.iter().filter_map(|(sight, _, name)| {
            let (key, _) = settings.controls.sights.iter().find(|(_, own)| own == sight)?;
            Some(format!("{}: {}", t(name), keys::label(*key)))
        });
        lines.push(sights.collect::<Vec<_>>().join(" · "));
        lines.retain(|line| !line.is_empty());
    }
    lines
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
    let grip = Rect::from_center_size(chat.center_top() + size(0.0, 2.5), size(20.0, 5.0));
    ui.painter().rect_filled(grip, 2.0, Color32::from_white_alpha(if strong { 130 } else { 50 }));
}

fn sound(notice: &Notice, mention: bool, settings: &Settings) -> Option<Sound> {
    let chat = settings.chat_sound.then_some(Sound::Chat);
    let highlight = if settings.mention_sound { Some(Sound::Mention) } else { chat };
    match notice {
        Notice::Kick(_) => Some(Sound::Kick),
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
        match team_color(settings.look(), *team) {
            // HaxBall escribe los rótulos del azul en uno más vivo.
            blue if settings.mode == Mode::Classic && blue == field::opaque(look::BLUE) => Color32::from_rgb(9, 139, 195),
            color => color,
        },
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
        Notice::Goal { .. } | Notice::Kick(_) | Notice::Fake(_) => return None,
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
        assert_eq!(sound(&Notice::Kick(1), false, &settings), Some(Sound::Kick));
    }
}
