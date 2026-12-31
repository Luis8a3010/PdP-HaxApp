//! El menú limpio: los apartados como texto grande sobre la cancha, y lo de dentro de cada uno.

use idiomas::{t, tr};
use std::{path::Path, sync::atomic::Ordering};

use egui::{
    Color32, Key, Margin, Painter, Rect, Role, Slider, Stroke, TextEdit, Ui, UiBuilder, WidgetInfo, pos2, vec2 as size,
};

use crate::{
    Shared,
    analysis::{self, Analysis, Story},
    backdrop::Backdrop,
    board::Style,
    clean::{self, Plan, QUIET, row, slider, strong, tapped, text, toggle},
    create::MAX_PASSWORD,
    dresser::{self, CREATE, Dresser, PICTURE, TEAMS},
    grounds::{self, Grounds},
    keys::label,
    lobby::{Choice, Lobby},
    look::MODES,
    music::{
        Press,
        view::{self, View},
    },
    options::{self, Options},
    settings::{FrameRate, MAX_ROOM_NAME, ROOM_PLAYERS, Settings},
    skin,
};

const HOME: [&str; 8] = ["Jugar", "Análisis", "Skins", "Marcador", "Estadios", "Música", "Ajustes", "Salir"];
const PLAY: [&str; 5] = ["Salas", "Favoritas", "Guardadas", "Crear sala", "Con enlace"];

#[derive(Default, Clone, Copy, PartialEq, Debug)]
enum Page {
    #[default]
    Home,
    Play,
    Analysis,
    Skins,
    Board,
    Grounds,
    Music,
    Options,
}

/// Lo que el menú enseña y cambia, pero no es suyo.
pub struct Around<'a> {
    pub lobby: &'a mut Lobby,
    pub options: &'a mut Options,
    pub settings: &'a mut Settings,
    pub shared: &'a Shared,
    /// Dónde están las grabaciones.
    pub folder: &'a Path,
    /// Hay un cuadro delante: el teclado es para él.
    pub covered: bool,
}

#[derive(Default)]
pub struct Menu {
    page: Page,
    pub analysis: Analysis,
    dresser: Dresser,
    grounds: Grounds,
    music: View,
    at: usize,
    play: usize,
    password: String,
    backdrop: Backdrop,
    /// Al acabar la imagen anterior se escribía o el teclado estaba en un botón.
    busy: bool,
}

/// Lo de la derecha del menú principal.
struct Showcase {
    title: String,
    detail: String,
    button: Option<(&'static str, Action)>,
}

enum Action {
    Go(Choice),
    /// La última partida.
    Watch,
    /// De dónde salen los replays y qué nicks usa.
    Sources,
}

impl Menu {
    pub fn new(analysis: Analysis) -> Self {
        Self { analysis, ..Self::default() }
    }

    /// Todo menos el inicio y Jugar es lo mismo con los dos menús.
    pub fn is_shared(&self) -> bool {
        !matches!(self.page, Page::Home | Page::Play)
    }

    pub fn is_analyzing(&self) -> bool {
        self.page == Page::Analysis
    }

    pub fn is_playing(&self) -> bool {
        self.page == Page::Analysis && self.analysis.is_playing()
    }

    pub fn open_analysis(&mut self) {
        self.page = Page::Analysis;
        self.analysis.close_viewer();
        self.analysis.go(0);
        self.analysis.refresh();
    }

    pub fn open_skins(&mut self) {
        self.page = Page::Skins;
    }

    pub fn open_board(&mut self) {
        self.page = Page::Board;
    }

    pub fn open_grounds(&mut self) {
        self.page = Page::Grounds;
    }

    pub fn open_music(&mut self) {
        self.page = Page::Music;
    }

    pub fn open_options(&mut self) {
        self.page = Page::Options;
    }

    pub fn backdrop(&mut self) -> &mut Backdrop {
        &mut self.backdrop
    }

    pub fn show(&mut self, ui: &mut Ui, mut around: Around) -> Option<Choice> {
        // Esc suelta la caja donde se escribía. No debe además salir del apartado.
        let keys = !self.busy && !around.covered;
        let choice = match self.page {
            Page::Home => self.home(ui, &mut around, keys),
            Page::Play => self.play(ui, &mut around, keys),
            Page::Analysis => self.analyze(ui, &mut around, keys),
            Page::Skins | Page::Board => self.dress(ui, &mut around, keys),
            Page::Grounds => self.grounds(ui, &mut around, keys),
            Page::Music => self.music(ui, &mut around, keys),
            Page::Options => self.options(ui, &mut around, keys),
        };
        self.busy = ui.memory(|m| m.focused().is_some());
        choice
    }

    fn home(&mut self, ui: &mut Ui, around: &mut Around, keys: bool) -> Option<Choice> {
        let area = ui.max_rect();
        self.backdrop.home(ui.painter(), area);
        let plan = Plan::new(area, 0.0);
        if keys {
            let pressed = |key| ui.input(|i| i.key_pressed(key));
            let step = usize::from(pressed(Key::ArrowDown)) + (HOME.len() - 1) * usize::from(pressed(Key::ArrowUp));
            self.at = (self.at + step) % HOME.len();
        }
        ui.painter().text(plan.left, egui::Align2::LEFT_CENTER, crate::NAME, strong(16.0), QUIET);
        let mut choice = None;
        let profile = around.settings.profile();
        if clean::me(ui, plan.right, &profile.nick, &profile.avatar).clicked() {
            choice = Some(Choice::Nick);
        }

        let big = (area.width() * 0.033).clamp(24.0, 42.0);
        let nav =
            Rect::from_min_max(pos2(plan.left.x, plan.nav.top()), pos2(plan.left.x + big * 10.8, plan.foot.top()));
        let step = (nav.height() / HOME.len() as f32).min(72.0);
        // Basta con mover el ratón por encima para elegir. Quieto, manda el teclado.
        let pointer = ui.input(|i| (i.pointer.delta() != egui::Vec2::ZERO).then(|| i.pointer.hover_pos()).flatten());
        if let Some(at) = pointer.filter(|p| nav.contains(*p) && !around.covered) {
            let over = ((at.y - nav.top()) / step) as usize;
            self.at = if over < HOME.len() { over } else { self.at };
        }
        let clicked = clean::nav(ui, nav, &HOME.map(t), self.at, [big * 0.66, big], step);
        if let Some(at) = clicked.or((keys && tapped(ui, Key::Enter)).then_some(self.at)) {
            self.at = at;
            match at {
                0 => {
                    self.page = Page::Play;
                    around.lobby.refresh(ui.ctx());
                }
                1 => self.open_analysis(),
                2 => self.open_skins(),
                3 => self.open_board(),
                4 => self.open_grounds(),
                5 => self.open_music(),
                6 => self.page = Page::Options,
                _ => choice = Some(Choice::Quit),
            }
        }

        let left = nav.right().max(area.left() + area.width() * 0.4375);
        let place = Rect::from_min_max(pos2(left, nav.top() + 10.0), pos2(plan.right.x, plan.foot.top() - 8.0));
        let builder = UiBuilder::new().max_rect(place).id_salt(("vitrina", self.at));
        let mut inside = ui.new_child(builder);
        inside.set_clip_rect(place.expand(6.0).with_max_x(area.right()).intersect(ui.clip_rect()));
        choice = self.showcase(&mut inside, around).or(choice);
        clean::foot(ui, plan.foot, &[("Enter", t("Elegir")), ("↑ ↓", t("Moverte"))]);
        choice
    }

    /// Lo que se cuenta del apartado elegido.
    fn about(&mut self, around: &mut Around) -> Showcase {
        match self.at {
            0 => {
                let featured = around.lobby.featured(around.settings);
                let button = featured.button.map(|(text, choice)| (text, Action::Go(choice)));
                Showcase { title: featured.title, detail: featured.detail, button }
            }
            1 => {
                let Story { title, detail, game } = self.analysis.story(around.settings);
                let button =
                    if game { (t("Ver la partida"), Action::Watch) } else { (t("Abrir replays"), Action::Sources) };
                Showcase { title, detail, button: Some(button) }
            }
            2 => Showcase {
                title: around.settings.wardrobe.own.as_ref().map_or(t("Sin skin"), |wear| wear.design.name()).into(),
                detail: t("Camisetas, materiales, escudos o tu propia imagen. Solo las ves tú.").into(),
                button: None,
            },
            3 => Showcase {
                title: around.settings.board.style.name().into(),
                detail: t("El diseño, los nombres, los colores y el aviso de gol.").into(),
                button: None,
            },
            4 => Showcase {
                title: around.settings.extra.venue.name().into(),
                detail: t("Juega rodeado de gradas, público y focos, con diez estadios famosos.").into(),
                button: None,
            },
            5 => {
                let song = around.shared.music.now().song.clone();
                Showcase {
                    title: song.as_ref().map_or(t("No suena nada").into(), |song| song.title.clone()),
                    detail: song.as_ref().map(view::credits).filter(|text| !text.is_empty()).unwrap_or_else(|| {
                        t("Lo que suene en Spotify, en el navegador o en otro programa, y tus canciones.").into()
                    }),
                    button: None,
                }
            }
            6 => Showcase {
                title: t("Personalizado").into(),
                detail: t("Gráficos, teclas, sonido, conexión y tu perfil.").into(),
                button: None,
            },
            _ => {
                Showcase { title: t("Hasta la próxima").into(), detail: t("Cierra el programa.").into(), button: None }
            }
        }
    }

    fn showcase(&mut self, ui: &mut Ui, around: &mut Around) -> Option<Choice> {
        let about = self.about(around);
        let points = (ui.available_width() / 22.0).clamp(18.0, 29.0);
        clean::headline(ui, &about.title, points);
        ui.label(egui::RichText::new(about.detail).font(text(18.0)).color(Color32::WHITE));
        let mut choice = None;
        if let Some((text, action)) = about.button {
            ui.add_space(6.0);
            if clean::primary(ui, text).clicked() {
                match action {
                    Action::Go(go) => choice = Some(go),
                    Action::Watch => {
                        self.page = Page::Analysis;
                        self.analysis.open_last(ui.ctx());
                    }
                    Action::Sources => {
                        self.open_analysis();
                        self.analysis.go(4);
                    }
                }
            }
        }
        ui.add_space(18.0);
        let free = ui.available_rect_before_wrap();
        if self.at == 0 && self.analysis.has_recent() {
            if self.analysis.recent(ui) {
                self.page = Page::Analysis;
            }
        } else if free.height() > 130.0 && free.width() > 230.0 {
            if self.at == 4 {
                let wide = free.width().min(free.height() * 1.9).min(560.0);
                let place = Rect::from_min_size(free.min, size(wide, wide / 1.9));
                self.grounds.picture(ui, place, around.settings.extra.venue, 22);
                grounds::showcase(ui.painter(), place, around.settings);
            } else if self.at == 5 {
                let radius = (free.height() * 0.46).min(130.0);
                let center = pos2(free.left() + free.width() * 0.4, free.top() + radius * 1.05);
                view::draw_cover(ui.painter(), center, radius, around.shared.music.now().song.as_ref(), 1.0);
            } else {
                draw(ui.painter(), free, self.at, around.settings);
            }
        }
        choice
    }

    fn play(&mut self, ui: &mut Ui, around: &mut Around, keys: bool) -> Option<Choice> {
        let mut choice = None;
        self.backdrop.inside(ui.painter(), ui.max_rect());
        let (plan, clicked, back) = frame(ui, around.settings, t("Jugar"), &PLAY.map(t), self.play, &mut choice);
        let mut wanted = clicked;
        if keys {
            // Arriba y abajo son para la lista, así que los apartados cambian a los lados.
            let pressed = |key| ui.input(|i| i.key_pressed(key));
            if pressed(Key::ArrowRight) {
                wanted = Some((self.play + 1).min(PLAY.len() - 1));
            } else if pressed(Key::ArrowLeft) {
                wanted = Some(self.play.saturating_sub(1));
            }
        }
        if let Some(wanted) = wanted.filter(|wanted| *wanted != self.play) {
            self.play = wanted;
            self.password.clear();
            around.lobby.forget_link();
            if wanted == 3 {
                around.settings.name_room();
            }
        }
        let mut foot = vec![("← →", t("Cambiar de apartado")), ("Esc", t("Volver"))];
        let form = UiBuilder::new().max_rect(plan.main);
        match self.play {
            0 | 1 => {
                foot.splice(0..0, [("Enter", t("Entrar a la sala")), ("F", t("Favorita"))]);
                let favorites = self.play == 1;
                choice = around.lobby.show_rooms(ui, &plan, around.settings, favorites, keys).or(choice);
            }
            2 => choice = ui.scope_builder(form, |ui| around.lobby.show_saved(ui, around.settings)).inner.or(choice),
            3 => {
                let create = ui.scope_builder(form, |ui| self.create(ui, around.settings));
                choice = create.inner.or(choice);
            }
            _ => choice = ui.scope_builder(form, |ui| around.lobby.show_link(ui)).inner.or(choice),
        }
        let status = if self.play >= 2 {
            0.0
        } else if plan.narrow {
            120.0
        } else {
            440.0
        };
        clean::foot(ui, plan.foot.with_max_x(plan.foot.right() - status), &foot);
        if around.lobby.ask_saved(ui, around.settings) {
            choice = choice.or(Some(Choice::Keep));
        }
        if back || keys && tapped(ui, Key::Escape) {
            self.page = Page::Home;
            self.password.clear();
            around.lobby.forget_link();
        }
        choice
    }

    fn create(&mut self, ui: &mut Ui, settings: &mut Settings) -> Option<Choice> {
        let margin = Margin::symmetric(14, 8);
        let mut entered = false;
        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .show(ui, |ui| {
                ui.set_max_width(ui.available_width() - 14.0);
                for (value, name, help, hint, most) in [
                    (&mut settings.room_name, t("Nombre"), "", "", MAX_ROOM_NAME),
                    (
                        &mut self.password,
                        t("Contraseña"),
                        t("No se recuerda para otra vez"),
                        t("Sin contraseña"),
                        MAX_PASSWORD,
                    ),
                ] {
                    row(ui, name, help, 236.0, |ui| {
                        let edit = TextEdit::singleline(value).char_limit(most).hint_text(hint).margin(margin);
                        let edit = ui.add(edit.desired_width(236.0));
                        edit.widget_info(|| WidgetInfo::labeled(Role::TextInput, true, name));
                        entered |= edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                    });
                }
                slider(ui, Slider::new(&mut settings.room_players, ROOM_PLAYERS), t("Plazas"), "");
                let who = if settings.room_listed {
                    t("La verá cualquiera, con tu país y una distancia aproximada")
                } else {
                    t("Solo entrará quien tenga el enlace")
                };
                toggle(ui, &mut settings.room_listed, t("En la lista pública"), who);
                ui.weak(t("La sala vive en tu PC: si cierras el programa, se cierra para todos."));
                ui.add_space(8.0);
                let ready = !settings.room_name.trim().is_empty();
                let open = ui.add_enabled_ui(ready, |ui| clean::primary(ui, t("Crear sala"))).inner.clicked();
                (ready && (open || entered)).then(|| Choice::Host(std::mem::take(&mut self.password)))
            })
            .inner
    }

    fn analyze(&mut self, ui: &mut Ui, around: &mut Around, keys: bool) -> Option<Choice> {
        let mut choice = None;
        if let Some(viewer) = self.analysis.viewer().filter(|viewer| viewer.is_big()) {
            viewer.show_big(ui, around.settings, keys);
            return None;
        }
        let mask = self.backdrop.inside(ui.painter(), ui.max_rect());
        // Con una lista desplegada, Esc y las flechas son suyas.
        let keys = keys && !egui::Popup::is_any_open(ui.ctx());
        let escape = keys && tapped(ui, Key::Escape);
        let settings = &mut *around.settings;
        if let Some(viewer) = self.analysis.viewer() {
            let title = viewer.title.clone();
            let (plan, clicked, back) =
                frame(ui, settings, &title, &analysis::GAME_TABS.map(t), viewer.tab, &mut choice);
            if let Some(at) = clicked {
                viewer.tab = at;
            } else if keys {
                viewer.tab = moved(ui, viewer.tab, analysis::GAME_TABS.len());
            }
            if viewer.show(ui, &plan, settings, mask, keys) {
                choice = Some(Choice::Keep);
            }
            let watch = [
                (t("Espacio"), t("Pausar")),
                ("← →", t("Saltar 5 segundos")),
                (t("Rueda"), t("Acercar")),
                ("Esc", t("Volver")),
            ];
            let read = [("↑ ↓", t("Cambiar de apartado")), ("Esc", t("Volver"))];
            clean::foot(ui, plan.foot, if viewer.tab == 0 { &watch } else { &read });
            if back || escape {
                self.analysis.close_viewer();
            }
            return choice;
        }
        let tab = self.analysis.tab;
        let (plan, clicked, back) = frame(ui, settings, t("Análisis"), &analysis::TABS.map(t), tab, &mut choice);
        let pressed = |key| keys && ui.input(|i| i.key_pressed(key));
        let step = if pressed(Key::ArrowRight) {
            (tab + 1).min(analysis::TABS.len() - 1)
        } else {
            tab.saturating_sub(usize::from(pressed(Key::ArrowLeft)))
        };
        if let Some(at) = clicked.or(Some(step)).filter(|at| *at != tab) {
            self.analysis.go(at);
        }
        if self.analysis.show(ui, &plan, settings, around.folder, keys) {
            choice = Some(Choice::Keep);
        }
        let mut foot = vec![("← →", t("Cambiar de apartado")), ("Esc", t("Volver"))];
        if tab == 0 {
            foot.insert(0, ("Enter", t("Ver la partida")));
        }
        clean::foot(ui, plan.foot, &foot);
        if back || escape {
            self.page = Page::Home;
        }
        choice
    }

    /// Skins y Marcador.
    fn dress(&mut self, ui: &mut Ui, around: &mut Around, keys: bool) -> Option<Choice> {
        let mut choice = None;
        self.backdrop.inside(ui.painter(), ui.max_rect());
        // Con una lista o un color abiertos, el teclado es suyo.
        let keys = keys && !egui::Popup::is_any_open(ui.ctx());
        let escape = keys && tapped(ui, Key::Escape);
        let skins = self.page == Page::Skins;
        let settings = &mut *around.settings;
        let (plan, back) = if skins {
            let tab = self.dresser.skin_tab;
            let (plan, clicked, back) = frame(ui, settings, t("Skins"), &dresser::SKIN_TABS.map(t), tab, &mut choice);
            self.dresser.skin_tab = clicked.unwrap_or(tab);
            self.dresser.skins(ui, &plan, settings, keys);
            (plan, back)
        } else {
            let tab = self.dresser.board_tab;
            let (plan, clicked, back) =
                frame(ui, settings, t("Marcador"), &dresser::BOARD_TABS.map(t), tab, &mut choice);
            self.dresser.board_tab = clicked.unwrap_or(tab);
            self.dresser.boards(ui, &plan, settings, keys);
            (plan, back)
        };
        let mut foot = vec![("Enter", t("Usar")), ("Esc", t("Volver"))];
        let nothing = self.dresser.skin_tab == PICTURE && !skin::has_picture(ui.ctx());
        if skins && (self.dresser.skin_tab == TEAMS || nothing) {
            foot.remove(0);
        } else if skins && self.dresser.skin_tab == CREATE {
            foot[0] = ("Enter", t("Guardar y usar"));
        } else if skins && self.dresser.skin_tab < PICTURE {
            foot.insert(1, ("N", t("Cambiar el número")));
        }
        clean::foot(ui, plan.foot, &foot);
        if back || escape {
            self.page = Page::Home;
            self.dresser.close();
            choice = Some(Choice::Keep);
        }
        choice
    }

    fn grounds(&mut self, ui: &mut Ui, around: &mut Around, keys: bool) -> Option<Choice> {
        let mut choice = None;
        let mask = self.backdrop.inside(ui.painter(), ui.max_rect());
        let tab = self.grounds.tab;
        let (plan, clicked, back) = frame(ui, around.settings, t("Estadios"), &grounds::TABS.map(t), tab, &mut choice);
        self.grounds.tab = clicked.unwrap_or(tab);
        self.grounds.show(ui, &plan, around.settings, keys, mask);
        clean::foot(ui, plan.foot, &[("Enter", t("Usar")), ("Esc", t("Volver"))]);
        if back || keys && tapped(ui, Key::Escape) {
            self.page = Page::Home;
            self.grounds.close();
            choice = Some(Choice::Keep);
        }
        choice
    }

    fn music(&mut self, ui: &mut Ui, around: &mut Around, keys: bool) -> Option<Choice> {
        let mut choice = None;
        self.backdrop.inside(ui.painter(), ui.max_rect());
        let keys = keys && !around.shared.capturing.load(Ordering::Relaxed);
        let tab = self.music.tab;
        let (plan, clicked, back) = frame(ui, around.settings, t("Música"), &view::TABS.map(t), tab, &mut choice);
        let wanted = clicked.unwrap_or(if keys { moved(ui, tab, view::TABS.len()) } else { tab });
        if wanted != tab {
            self.music.choose(wanted, around.shared);
        }
        if self.music.show(ui, &plan, around.settings, around.shared) {
            choice = Some(Choice::Keep);
        }
        let used = |press| around.settings.controls.music.iter().find(|(_, p)| *p == press).map(|(k, _)| label(*k));
        let named = [(used(Press::Pause), t("Pausar")), (used(Press::Next), t("Siguiente"))];
        let mut foot: Vec<_> = named.iter().filter_map(|(key, name)| Some((key.as_deref()?, *name))).collect();
        foot.push(("Esc", t("Volver")));
        clean::foot(ui, plan.foot, &foot);
        if back || keys && tapped(ui, Key::Escape) {
            self.page = Page::Home;
            self.music.close(around.shared);
            choice = Some(Choice::Keep);
        }
        choice
    }

    fn options(&mut self, ui: &mut Ui, around: &mut Around, keys: bool) -> Option<Choice> {
        let mut choice = None;
        let mask = self.backdrop.inside(ui.painter(), ui.max_rect());
        let waiting = around.shared.capturing.load(Ordering::Relaxed);
        let chosen = around.options.chosen();
        let (plan, clicked, back) =
            frame(ui, around.settings, t("Ajustes"), &options::NAMES.map(t), chosen, &mut choice);
        if let Some(at) = clicked {
            around.options.choose(at);
        } else if keys && !waiting {
            let pressed = |key| ui.input(|i| i.key_pressed(key));
            if pressed(Key::ArrowDown) {
                around.options.choose(chosen + 1);
            } else if pressed(Key::ArrowUp) {
                around.options.choose(chosen.saturating_sub(1));
            }
        }
        ui.scope_builder(UiBuilder::new().max_rect(plan.main), |ui| {
            around.options.show(ui, around.settings, around.shared, plan.side, mask);
        });
        clean::foot(ui, plan.foot, &[("↑ ↓", t("Cambiar de apartado")), ("Esc", t("Guardar y volver"))]);
        if back || keys && !waiting && tapped(ui, Key::Escape) {
            self.page = Page::Home;
            around.options.close(around.shared);
            choice = Some(Choice::Saved);
        }
        choice
    }
}

/// La opción de al lado, con las flechas de arriba y abajo.
fn moved(ui: &Ui, at: usize, count: usize) -> usize {
    let pressed = |key| usize::from(ui.input(|i| i.key_pressed(key)));
    (at + pressed(Key::ArrowDown)).min(count - 1).saturating_sub(pressed(Key::ArrowUp))
}

/// La primera línea y las opciones de un apartado. Devuelve la opción que se pulsa y si se quiere volver.
fn frame(
    ui: &mut Ui,
    settings: &Settings,
    name: &str,
    items: &[&str],
    chosen: usize,
    choice: &mut Option<Choice>,
) -> (Plan, Option<usize>, bool) {
    let area = ui.max_rect();
    let plan = Plan::new(area, if items.len() > 5 { 2.0 } else { 1.0 });
    let back = clean::back(ui, plan.left, name);
    let profile = settings.profile();
    if clean::me(ui, plan.right, &profile.nick, &profile.avatar).clicked() {
        *choice = Some(Choice::Nick);
    }
    let clicked = if plan.narrow {
        ui.scope_builder(UiBuilder::new().max_rect(plan.nav), |ui| clean::nav_row(ui, items, chosen)).inner
    } else {
        let step = (plan.nav.height() / items.len() as f32).min(54.0);
        clean::nav(ui, plan.nav, items, chosen, [18.0, 25.0], step)
    };
    (plan, clicked, back)
}

/// El dibujo de cada apartado, en el hueco que queda.
fn draw(painter: &Painter, free: Rect, at: usize, settings: &Settings) {
    let profile = settings.profile();
    let avatar = clean::avatar(&profile.nick, &profile.avatar);
    let shadow = |center: egui::Pos2, radius: f32| {
        painter.circle_filled(center + size(0.18, 0.22) * radius, radius * 1.08, Color32::from_black_alpha(90));
    };
    match at {
        0 => {
            let radius = (free.height() * 0.46).min(130.0);
            let center = pos2(free.center().x + radius * 0.4, free.top() + radius * 1.05);
            let ball = center + size(-1.45, 0.72) * radius;
            shadow(center, radius);
            shadow(ball, radius * 0.24);
            clean::disc(painter, center, radius, clean::RED, avatar);
            clean::disc(painter, ball, radius * 0.24, Color32::from_rgb(245, 245, 240), "");
        }
        1 => {
            let height = free.height().min(free.width() * 0.56).min(320.0);
            let field = Rect::from_min_size(free.min, size(height / 0.56, height)).shrink(14.0);
            let line = Stroke::new(3.0, Color32::from_white_alpha(170));
            // Oscurecida, para no confundirla con la cancha del fondo.
            painter.rect_filled(field.expand(14.0), 26.0, Color32::from_black_alpha(130));
            painter.rect_stroke(field, 0.0, line, egui::StrokeKind::Middle);
            painter.vline(field.center().x, field.y_range(), line);
            painter.circle_stroke(field.center(), height * 0.19, line);
            let at = |x: f32, y: f32| field.lerp_inside(egui::vec2(x, y));
            let (from, to) = (at(0.58, 0.78), at(0.97, 0.42));
            for i in 0..18 {
                painter.circle_filled(from + (to - from) * (i as f32 / 18.0), 2.0, Color32::WHITE);
            }
            let players = [
                (0.58, 0.78, clean::RED, avatar),
                (0.36, 0.25, clean::RED, "7"),
                (0.17, 0.55, clean::RED, "4"),
                (0.79, 0.32, clean::BLUE, "5"),
                (0.89, 0.68, clean::BLUE, "1"),
            ];
            for (x, y, color, avatar) in players {
                clean::disc(painter, at(x, y), height * 0.075, color, avatar);
            }
            clean::disc(painter, at(0.9, 0.49), height * 0.036, Color32::from_rgb(245, 245, 240), "");
        }
        2 => {
            let radius = (free.height() * 0.46).min(130.0);
            let center = pos2(free.left() + free.width() * 0.4, free.top() + radius * 1.05);
            shadow(center, radius);
            dresser::draw_skin(painter, center, radius, settings);
        }
        3 if settings.board.style != Style::Original => {
            let place = free.with_max_y(free.top() + free.height().min(170.0));
            dresser::draw_board(painter, place, settings.board.style, settings, 1.3);
        }
        6 => {
            let rate = match settings.frame_rate {
                FrameRate::Screen => t("Por defecto").into(),
                FrameRate::Limit(limit) => tr!("Hasta {}", limit),
                FrameRate::Unlimited => t("Sin límite").into(),
            };
            let lines = [
                (t(MODES[settings.mode as usize].2).to_owned(), t("Gráficos")),
                (rate, t("Imágenes por segundo")),
                (options::title(profile), t("Perfil")),
            ];
            let step = (free.height() / 3.0).min(92.0);
            let points = (free.width() / 13.0).clamp(20.0, 36.0).min(step * 0.42);
            for (i, (value, name)) in lines.into_iter().enumerate() {
                let top = free.min + size(0.0, step * i as f32);
                let value = painter.text(
                    top,
                    egui::Align2::LEFT_TOP,
                    value.to_uppercase(),
                    clean::wide(points),
                    Color32::WHITE,
                );
                painter.text(value.left_bottom() + size(0.0, 1.0), egui::Align2::LEFT_TOP, name, text(16.0), QUIET);
            }
        }
        _ => {}
    }
}
