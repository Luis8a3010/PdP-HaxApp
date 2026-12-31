//! Lo que se recuerda entre una vez y otra. Las claves van aparte, cifradas por Windows.

use idiomas::{Language, t, tr};
use std::{fs, path::PathBuf};

use analisis::evolution::same_nick;
use red::{identity::Identity, session::RoomId, sync::EXTRAPOLATION};
use serde_json::{Map, Value, json};
use winit::keyboard::KeyCode;

use crate::{
    arena::Extra,
    board::Board,
    encore::{KEEPS, Keep, PLACES, Place},
    keys::{ACTIONS, Controls, SIGHTS, Sight},
    lettering::Lettering,
    library::Sources,
    look::{Look, MODES, Mode},
    music::{Press, Taste},
    skin::Wardrobe,
    sound::{KITS, Kit},
    system,
};

pub const MAX_NICK: usize = 25;
/// Unidades del mapa que caben a lo alto de la ventana si la cámara va sola. Lo mismo que en HaxBall.
pub const VIEW_HEIGHT: f32 = 610.0;
/// Puntos de pantalla por unidad del mapa, si se elige a mano.
pub const ZOOM: std::ops::RangeInclusive<f32> = 0.4..=4.0;
pub const CHAT_HEIGHT: std::ops::RangeInclusive<f32> = 80.0..=400.0;
pub const CHAT_OPACITY: std::ops::RangeInclusive<f32> = 0.5..=1.0;
pub const RESOLUTION: std::ops::RangeInclusive<f32> = 0.6..=1.0;
pub const FPS: std::ops::RangeInclusive<u32> = 30..=1000;
pub const MAX_ROOM_NAME: usize = 40;
/// Las mismas plazas que ofrece la web.
pub const ROOM_PLAYERS: std::ops::RangeInclusive<u8> = 2..=20;
const MAX_PROFILES: usize = 30;
const MAX_FAVORITES: usize = 500;
const MAX_SAVED: usize = 200;
const MAX_NICKS: usize = 30;
/// Hay salas que cambian los nicks por otros más largos.
const MAX_OTHER_NICK: usize = 64;
const MAX_SOURCES: usize = 500;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Profile {
    /// Con qué nombre se guarda su clave. El 0 es el primero que hubo.
    pub id: u32,
    pub nick: String,
    pub avatar: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameRate {
    Screen,
    Limit(u32),
    Unlimited,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Order {
    Distance,
    Players,
    Name,
}

const ORDERS: [(Order, &str); 3] =
    [(Order::Distance, "distancia"), (Order::Players, "jugadores"), (Order::Name, "nombre")];

const PRESSES: [(Press, &str); 3] =
    [(Press::Previous, "anterior"), (Press::Pause, "pausa"), (Press::Next, "siguiente")];

/// Cómo es la pantalla de inicio.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Menu {
    /// Texto sobre la cancha.
    Clean,
    /// La tabla de HaxBall.
    Classic,
}

pub const MENUS: [(Menu, &str, &str); 2] = [(Menu::Clean, "limpio", "Moderno"), (Menu::Classic, "clasico", "Clásico")];

/// La última sala ajena donde se jugó, para volver a ella.
#[derive(Debug, Clone, PartialEq)]
pub struct LastRoom {
    pub id: RoomId,
    pub name: String,
    /// El ping que hubo, en milisegundos. La lista de salas no lo trae.
    pub ping: Option<u32>,
}

/// Una sala guardada por su enlace, con el nombre que le pone el jugador.
#[derive(Debug, Clone, PartialEq)]
pub struct SavedRoom {
    pub id: RoomId,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    /// Siempre hay al menos uno.
    pub profiles: Vec<Profile>,
    pub current: usize,
    /// Cuánto acerca la cámara, dentro de `ZOOM`. Sin elegir, depende del alto de la ventana.
    pub zoom: Option<f32>,
    pub controls: Controls,
    pub frame_rate: FrameRate,
    pub fullscreen: bool,
    /// Parte de la resolución de la pantalla con la que se dibuja la partida.
    pub resolution: f32,
    pub volume: f32,
    pub chat_sound: bool,
    pub mention_sound: bool,
    pub crowd_sound: bool,
    /// Lo fuerte que se oye, aparte del volumen general.
    pub crowd_volume: f32,
    pub kit: Kit,
    /// La cámara tiembla y la pantalla se ilumina con un gol.
    pub goal_effect: bool,
    /// Los amigos ven en Discord a qué se juega.
    pub discord: bool,
    /// Avisar de las versiones nuevas.
    pub updates: bool,
    /// La opción en pruebas del modo experimental.
    pub extra: Extra,
    pub chat_height: f32,
    /// Lo que mide como poco mientras se escribe.
    pub chat_focus_height: f32,
    pub chat_opacity: f32,
    /// El fondo del chat va de lado a lado.
    pub chat_wide: bool,
    /// El monitor de conexión, encima del ping.
    pub monitor: bool,
    pub language: Language,
    pub menu: Menu,
    pub mode: Mode,
    /// Un aspecto por modo, en el orden de `MODES`.
    pub looks: [Look; MODES.len()],
    pub board: Board,
    pub wardrobe: Wardrobe,
    pub music: Taste,
    pub extrapolation: i32,
    /// En Real Soccer, no enseñar fuera un balón que la sala no ha dado por salido.
    pub true_out: bool,
    pub pilot: bool,
    pub record_matches: bool,
    /// Dónde se repiten los goles, y cuáles se guardan.
    pub encore: Place,
    pub clips: Keep,
    /// Otros nicks con los que ha jugado, para encontrarle en los replays.
    pub nicks: Vec<String>,
    /// Dónde más hay replays, además de la carpeta de grabaciones.
    pub replays: Sources,
    /// Nombres de sala: el identificador cambia cada vez que se abre.
    pub favorites: Vec<String>,
    pub saved: Vec<SavedRoom>,
    pub last_room: Option<LastRoom>,
    pub order: Order,
    pub only_free: bool,
    pub only_open: bool,
    /// Cómo fue la última sala creada.
    pub room_name: String,
    pub room_players: u8,
    pub room_listed: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            profiles: vec![Profile::default()],
            current: 0,
            zoom: None,
            controls: Controls::default(),
            frame_rate: FrameRate::Screen,
            fullscreen: false,
            resolution: 1.0,
            volume: 0.6,
            chat_sound: true,
            mention_sound: true,
            crowd_sound: true,
            crowd_volume: 0.7,
            kit: Kit::Modern,
            goal_effect: true,
            discord: true,
            updates: true,
            extra: Extra::default(),
            chat_height: 160.0,
            chat_focus_height: 160.0,
            chat_opacity: 0.8,
            chat_wide: false,
            monitor: false,
            language: Language::Spanish,
            menu: Menu::Clean,
            mode: Mode::Classic,
            looks: MODES.map(|(mode, ..)| Look::new(mode)),
            board: Board::default(),
            wardrobe: Wardrobe::default(),
            music: Taste::default(),
            extrapolation: 0,
            true_out: true,
            pilot: true,
            record_matches: false,
            encore: Place::Corner,
            clips: Keep::Own,
            nicks: Vec::new(),
            replays: Sources::default(),
            favorites: Vec::new(),
            saved: Vec::new(),
            last_room: None,
            order: Order::Distance,
            only_free: false,
            only_open: false,
            room_name: String::new(),
            room_players: 12,
            room_listed: true,
        }
    }
}

pub fn limited(text: &str, max: usize) -> String {
    text.chars().filter(|c| !c.is_control()).take(max).collect()
}

pub fn number(value: &Value, into: &mut f32, range: &std::ops::RangeInclusive<f32>) {
    if let Some(number) = value.as_f64() {
        *into = (number as f32).clamp(*range.start(), *range.end());
    }
}

pub fn flag(value: &Value, into: &mut bool) {
    *into = value.as_bool().unwrap_or(*into);
}

fn key(value: &Value) -> Option<KeyCode> {
    serde_json::from_value(value.clone()).ok()
}

/// Dónde guarda sus cosas el programa.
pub fn folder() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("APPDATA")?).join("haxball-cliente"))
}

/// La cámara de cada número del teclado, con los tamaños de HaxBall. El 0 la deja sola.
pub fn zoom(key: u8) -> Option<f32> {
    (key > 0).then(|| 1.0 + 0.25 * f32::from(key - 1))
}

impl Settings {
    /// Puntos de pantalla por unidad del mapa en una ventana de ese alto.
    pub fn scale(&self, height: f32) -> f32 {
        self.zoom.unwrap_or(height.max(1.0) / VIEW_HEIGHT)
    }

    fn path() -> Option<PathBuf> {
        folder().map(|folder| folder.join("ajustes.json"))
    }

    pub fn load() -> Self {
        match Self::path().map(fs::read_to_string) {
            Some(Ok(text)) => Self::parse(&text),
            // La primera vez, el idioma de Windows.
            _ => Self { language: system::language(), ..Self::default() },
        }
    }

    pub fn is_saved(&self, id: &RoomId) -> bool {
        self.saved.iter().any(|room| room.id == *id)
    }

    /// Guarda una sala, o cambia la que tenía el enlace `old`. Cada enlace está una sola vez.
    pub fn keep_room(&mut self, old: Option<&RoomId>, id: RoomId, name: &str) {
        let name = limited(name.trim(), MAX_ROOM_NAME);
        let name = if name.is_empty() { id.as_str().to_owned() } else { name };
        let room = SavedRoom { id, name };
        let place = |id: &RoomId, all: &[SavedRoom]| all.iter().position(|saved| saved.id == *id);
        match old.and_then(|old| place(old, &self.saved)).or_else(|| place(&room.id, &self.saved)) {
            Some(at) => {
                let id = room.id.clone();
                self.saved[at] = room;
                let mut index = 0;
                self.saved.retain(|saved| {
                    index += 1;
                    index - 1 == at || saved.id != id
                });
            }
            None if self.saved.len() < MAX_SAVED => self.saved.push(room),
            None => {}
        }
    }

    pub fn profile(&self) -> &Profile {
        &self.profiles[self.current]
    }

    pub fn profile_mut(&mut self) -> &mut Profile {
        &mut self.profiles[self.current]
    }

    /// Todos los nicks del jugador: los de sus perfiles y los que ha dicho que son suyos.
    pub fn my_nicks(&self) -> Vec<String> {
        let own = self.profiles.iter().map(|profile| &profile.nick).filter(|nick| !nick.trim().is_empty());
        own.chain(&self.nicks).cloned().collect()
    }

    pub fn is_me(&self, name: &str) -> bool {
        self.my_nicks().iter().any(|nick| same_nick(nick, name))
    }

    /// Apunta un nick como suyo.
    pub fn add_nick(&mut self, nick: &str) {
        let nick = limited(nick.trim(), MAX_OTHER_NICK);
        if !nick.is_empty() && self.nicks.len() < MAX_NICKS && !self.is_me(&nick) {
            self.nicks.push(nick);
        }
    }

    pub fn look(&self) -> &Look {
        &self.looks[self.mode as usize]
    }

    /// Enciende o apaga el estadio 3D. Desde arriba del todo no se vería nada de lo que se levanta.
    pub fn set_arena(&mut self, on: bool) {
        self.extra.stadium = on;
        if let Some(depth) = &mut self.looks[Mode::Experimental as usize].depth
            && on
            && depth.tilt < 0.4
        {
            depth.tilt = 0.65;
        }
    }

    /// Cambia lo que dice esa tecla, y devuelve lo que hay que contar.
    pub fn change_sight(&mut self, sight: Sight) -> String {
        if self.mode != Mode::Experimental || !self.extra.stadium {
            return t("Las cámaras y los muñecos son del estadio 3D: Ajustes, Gráficos").into();
        }
        match sight {
            Sight::Camera => {
                self.extra.view = self.extra.view.next();
                tr!("Cámara: {}", self.extra.view.name())
            }
            Sight::People => {
                self.extra.people = !self.extra.people;
                t(if self.extra.people { "Muñecos" } else { "Fichas" }).into()
            }
        }
    }

    /// Las letras son las mismas en todos los modos.
    pub fn set_letters(&mut self, letters: Lettering) {
        self.looks.iter_mut().for_each(|look| look.letters = letters);
    }

    pub fn look_mut(&mut self) -> &mut Look {
        &mut self.looks[self.mode as usize]
    }

    /// Una sala propia necesita algún nombre. Se propone uno si no lo hay.
    pub fn name_room(&mut self) {
        if self.room_name.trim().is_empty() {
            self.room_name = match self.profile().nick.trim() {
                "" => t("Mi sala").into(),
                nick => tr!("Sala de {}", nick),
            };
        }
    }

    /// Un archivo dañado o de otra versión no impide abrir: lo que falte toma su valor inicial.
    fn parse(text: &str) -> Self {
        let value: Value = serde_json::from_str(text).unwrap_or_default();
        let mut s = Self::default();
        let profile = |value: &Value, id| Profile {
            id,
            nick: limited(value["nick"].as_str().unwrap_or_default(), MAX_NICK),
            avatar: limited(value["avatar"].as_str().unwrap_or_default(), 2),
        };
        let mut profiles: Vec<Profile> = Vec::new();
        for saved in value["perfiles"].as_array().into_iter().flatten().take(MAX_PROFILES) {
            if let Some(id) = saved["id"].as_u64().and_then(|id| u32::try_from(id).ok())
                && profiles.iter().all(|p| p.id != id)
            {
                profiles.push(profile(saved, id));
            }
        }
        if profiles.is_empty() {
            // Antes solo había uno, sin lista.
            profiles.push(profile(&value, 0));
        }
        s.current = value["perfil"].as_u64().map_or(0, |i| i as usize).min(profiles.len() - 1);
        s.profiles = profiles;

        // Antes era "vista", un ancho: no se conserva, para empezar como en HaxBall.
        s.zoom = value["camara"].as_f64().map(|zoom| (zoom as f32).clamp(*ZOOM.start(), *ZOOM.end()));
        number(&value["resolucion"], &mut s.resolution, &RESOLUTION);
        number(&value["volumen"], &mut s.volume, &(0.0..=1.0));
        number(&value["alto_chat"], &mut s.chat_height, &CHAT_HEIGHT);
        number(&value["alto_escribiendo"], &mut s.chat_focus_height, &CHAT_HEIGHT);
        number(&value["opacidad_chat"], &mut s.chat_opacity, &CHAT_OPACITY);
        flag(&value["chat_ancho"], &mut s.chat_wide);
        flag(&value["monitor"], &mut s.monitor);
        // Antes se guardaba como "menu", pero sin distinguir a quien eligió el clásico de quien lo tenía de serie.
        if let Some(code) = value["idioma"].as_str() {
            s.language = Language::of(code);
        }
        if let Some((menu, ..)) = MENUS.iter().find(|(_, name, _)| value["inicio"] == *name) {
            s.menu = *menu;
        }
        let last = &value["ultima_sala"];
        s.last_room = last["id"].as_str().and_then(RoomId::parse).map(|id| LastRoom {
            id,
            name: limited(last["nombre"].as_str().unwrap_or_default(), MAX_ROOM_NAME),
            ping: last["ping"].as_u64().map(|ping| ping.min(9999) as u32),
        });
        if let Some((mode, ..)) = MODES.iter().find(|(_, name, _)| value["modo"] == *name) {
            s.mode = *mode;
        }
        s.looks = MODES.map(|(mode, name, _)| Look::read(mode, &value["aspecto"][name]));
        s.set_letters(Lettering::read(&value["letras"]));
        s.board = Board::read(&value["marcador"]);
        // Desde la 1.5.1 el Clásico es como HaxBall: la primera vez se quita lo que se había cambiado en él.
        if s.mode == Mode::Classic && value["clasico_haxball"] != true {
            s.looks[Mode::Classic as usize] = Look::new(Mode::Classic);
            s.set_letters(Lettering::default());
            s.board = Board::default();
        }
        s.wardrobe = Wardrobe::read(&value["skins"]);
        s.music = Taste::read(&value["musica"]);
        flag(&value["pantalla_completa"], &mut s.fullscreen);
        flag(&value["sonido_chat"], &mut s.chat_sound);
        flag(&value["sonido_mencion"], &mut s.mention_sound);
        // Antes era "sonido_publico" y venía apagado para todos.
        flag(&value["publico"], &mut s.crowd_sound);
        number(&value["volumen_publico"], &mut s.crowd_volume, &(0.0..=1.0));
        flag(&value["efecto_gol"], &mut s.goal_effect);
        flag(&value["discord"], &mut s.discord);
        flag(&value["avisar_versiones"], &mut s.updates);
        s.extra = Extra::read(&value["pruebas"]);
        if let Some((kit, ..)) = KITS.iter().find(|(_, name, _)| value["sonidos"] == *name) {
            s.kit = *kit;
        }
        flag(&value["grabar_partidas"], &mut s.record_matches);
        if let Some((place, ..)) = PLACES.iter().find(|(_, name, _)| value["repeticion_gol"] == *name) {
            s.encore = *place;
        }
        if let Some((keep, ..)) = KEEPS.iter().find(|(_, name, _)| value["clips"] == *name) {
            s.clips = *keep;
        }
        flag(&value["salida_real"], &mut s.true_out);
        flag(&value["piloto_automatico"], &mut s.pilot);
        flag(&value["con_sitio"], &mut s.only_free);
        flag(&value["sin_clave"], &mut s.only_open);
        flag(&value["sala_visible"], &mut s.room_listed);
        s.room_name = limited(value["sala_nombre"].as_str().unwrap_or_default(), MAX_ROOM_NAME);
        if let Some(players) = value["sala_plazas"].as_u64() {
            s.room_players = players.clamp((*ROOM_PLAYERS.start()).into(), (*ROOM_PLAYERS.end()).into()) as u8;
        }
        if let Some(ms) = value["extrapolacion"].as_i64() {
            s.extrapolation = ms.clamp((*EXTRAPOLATION.start()).into(), (*EXTRAPOLATION.end()).into()) as i32;
        }
        s.frame_rate = match (&value["fps"], value["fps"].as_u64()) {
            (_, Some(limit)) => FrameRate::Limit(limit.clamp((*FPS.start()).into(), (*FPS.end()).into()) as u32),
            (Value::String(text), _) if text == "libre" => FrameRate::Unlimited,
            _ => FrameRate::Screen,
        };
        if let Some((order, _)) = ORDERS.iter().find(|(_, name)| value["orden"] == *name) {
            s.order = *order;
        }
        let texts = |name: &str| value[name].as_array().into_iter().flatten().filter_map(Value::as_str);
        let nicks = texts("otros_nicks").map(|nick| limited(nick, MAX_OTHER_NICK));
        s.nicks = nicks.filter(|nick| !nick.trim().is_empty()).take(MAX_NICKS).collect();
        let paths = |name| texts(name).map(PathBuf::from).filter(|path| path.is_absolute()).take(MAX_SOURCES).collect();
        s.replays = Sources { folders: paths("carpetas_replays"), files: paths("replays") };
        let favorites = value["favoritas"].as_array().into_iter().flatten().filter_map(Value::as_str);
        s.favorites = favorites.take(MAX_FAVORITES).map(|name| limited(name, 40)).collect();
        for saved in value["guardadas"].as_array().into_iter().flatten() {
            if let Some(id) = saved["id"].as_str().and_then(RoomId::parse) {
                s.keep_room(None, id, saved["nombre"].as_str().unwrap_or_default());
            }
        }
        if let Some(saved) = value["teclas"].as_array() {
            s.controls.game.clear();
            for pair in saved.iter().take(100) {
                if let (Some(key), Some(action)) = (key(&pair[0]), pair[1].as_i64())
                    && let Some((action, _)) = ACTIONS.iter().find(|(a, _)| i64::from(*a) == action)
                {
                    s.controls.assign(key, *action);
                }
            }
        }
        for pair in value["mensajes"].as_array().into_iter().flatten().take(100) {
            if let (Some(key), Some(text)) = (key(&pair[0]), pair[1].as_str()) {
                s.controls.assign_message(key, limited(text, nucleo::event::MAX_CHAT));
            }
        }
        if let Some(saved) = value["teclas_camara"].as_array() {
            s.controls.sights.clear();
            for pair in saved.iter().take(SIGHTS.len()) {
                let sight = SIGHTS.iter().find(|(_, name, _)| pair[1] == *name);
                if let (Some(key), Some((sight, ..))) = (key(&pair[0]), sight) {
                    s.controls.assign_sight(key, *sight);
                }
            }
        }
        // Sin guardar todavía, se quedan las iniciales que no se usaran ya para otra cosa.
        if let Some(saved) = value["teclas_musica"].as_array() {
            s.controls.music.clear();
            for pair in saved.iter().take(PRESSES.len()) {
                if let (Some(key), Some((press, _))) =
                    (key(&pair[0]), PRESSES.iter().find(|(_, name)| pair[1] == *name))
                {
                    s.controls.assign_press(key, *press);
                }
            }
        }
        s
    }

    fn text(&self) -> String {
        let profiles: Vec<_> =
            self.profiles.iter().map(|p| json!({ "id": p.id, "nick": p.nick, "avatar": p.avatar })).collect();
        let order = ORDERS.iter().find(|(order, _)| *order == self.order).map(|(_, name)| *name);
        let mut all = Map::new();
        let mut put = |name: &str, value: Value| all.insert(name.into(), value);
        put("perfiles", profiles.into());
        put("perfil", self.current.into());
        put("camara", self.zoom.into());
        put("resolucion", self.resolution.into());
        put("volumen", self.volume.into());
        put("alto_chat", self.chat_height.into());
        put("alto_escribiendo", self.chat_focus_height.into());
        put("opacidad_chat", self.chat_opacity.into());
        put("chat_ancho", self.chat_wide.into());
        put("monitor", self.monitor.into());
        put("idioma", self.language.code().into());
        put("inicio", MENUS[self.menu as usize].1.into());
        if let Some(last) = &self.last_room {
            put("ultima_sala", json!({ "id": last.id.as_str(), "nombre": last.name, "ping": last.ping }));
        }
        put("modo", MODES[self.mode as usize].1.into());
        let looks = MODES.iter().zip(&self.looks).map(|((_, name, _), look)| ((*name).to_owned(), look.write()));
        put("aspecto", Value::Object(looks.collect()));
        put("letras", self.look().letters.write());
        put("marcador", self.board.write());
        put("clasico_haxball", true.into());
        put("skins", self.wardrobe.write());
        put("musica", self.music.write());
        put("pantalla_completa", self.fullscreen.into());
        put("sonido_chat", self.chat_sound.into());
        put("sonido_mencion", self.mention_sound.into());
        put("publico", self.crowd_sound.into());
        put("volumen_publico", self.crowd_volume.into());
        put("efecto_gol", self.goal_effect.into());
        put("discord", self.discord.into());
        put("avisar_versiones", self.updates.into());
        put("pruebas", self.extra.write());
        put("sonidos", KITS[self.kit as usize].1.into());
        put("grabar_partidas", self.record_matches.into());
        put("repeticion_gol", PLACES[self.encore as usize].1.into());
        put("clips", KEEPS[self.clips as usize].1.into());
        put("otros_nicks", self.nicks.clone().into());
        // Una ruta con letras imposibles no se puede escribir aquí.
        let paths =
            |list: &[PathBuf]| list.iter().filter_map(|path| path.to_str().map(Value::from)).collect::<Vec<_>>();
        put("carpetas_replays", paths(&self.replays.folders).into());
        put("replays", paths(&self.replays.files).into());
        put("con_sitio", self.only_free.into());
        put("sin_clave", self.only_open.into());
        put("sala_nombre", self.room_name.clone().into());
        put("sala_plazas", self.room_players.into());
        put("sala_visible", self.room_listed.into());
        put("extrapolacion", self.extrapolation.into());
        put("salida_real", self.true_out.into());
        put("piloto_automatico", self.pilot.into());
        put(
            "fps",
            match self.frame_rate {
                FrameRate::Screen => "pantalla".into(),
                FrameRate::Limit(limit) => limit.into(),
                FrameRate::Unlimited => "libre".into(),
            },
        );
        put("orden", order.into());
        put("favoritas", self.favorites.clone().into());
        let saved: Vec<_> = self.saved.iter().map(|r| json!({ "id": r.id.as_str(), "nombre": r.name })).collect();
        put("guardadas", saved.into());
        put("teclas", json!(self.controls.game));
        put("mensajes", json!(self.controls.messages));
        let name = |press: Press| PRESSES.iter().find(|(p, _)| *p == press).map(|(_, name)| *name);
        let music: Vec<_> = self.controls.music.iter().map(|(key, press)| json!([key, name(*press)])).collect();
        put("teclas_musica", music.into());
        let sights = self.controls.sights.iter().map(|(key, own)| json!([key, SIGHTS[*own as usize].1]));
        put("teclas_camara", sights.collect::<Vec<_>>().into());
        serde_json::to_string_pretty(&all).unwrap_or_default()
    }

    pub fn save(&self) {
        // Si no se puede guardar, se juega igual.
        if let Some(path) = Self::path()
            && let Some(folder) = path.parent()
            && fs::create_dir_all(folder).is_ok()
        {
            // Se escribe aparte y se cambia de golpe: un corte de luz no deja medio archivo.
            let draft = path.with_extension("nuevo");
            if fs::write(&draft, self.text()).is_ok() {
                let _ = fs::rename(draft, path);
            }
        }
    }
}

fn entry(id: u32) -> Result<keyring::Entry, KeyProblem> {
    let user = if id == 0 { "identidad".to_owned() } else { format!("identidad-{id}") };
    keyring::Entry::new("haxball-cliente", &user).map_err(|_| KeyProblem)
}

/// Windows no deja leer o guardar una clave. No dice más, para no enseñar nada de ella.
#[derive(Debug)]
pub struct KeyProblem;

/// La clave de un perfil, guardada en el Administrador de credenciales. Si no tiene, se crea.
pub fn identity(id: u32) -> Result<Identity, KeyProblem> {
    let entry = entry(id)?;
    match entry.get_password() {
        Ok(secret) => Identity::parse(&secret).ok_or(KeyProblem),
        Err(keyring::Error::NoEntry) => {
            let identity = Identity::generate();
            entry.set_password(&identity.secret()).map_err(|_| KeyProblem)?;
            Ok(identity)
        }
        Err(_) => Err(KeyProblem),
    }
}

/// Guarda la clave de un perfil nuevo y devuelve su número. Nunca pisa una que ya exista.
pub fn store_new(taken: &[Profile], identity: &Identity) -> Result<u32, KeyProblem> {
    let first = taken.iter().map(|p| p.id.saturating_add(1)).max().unwrap_or(0);
    for id in first..first.saturating_add(1000) {
        let entry = entry(id)?;
        match entry.get_password() {
            Err(keyring::Error::NoEntry) => {
                entry.set_password(&identity.secret()).map_err(|_| KeyProblem)?;
                return Ok(id);
            }
            Ok(_) => {}
            Err(_) => return Err(KeyProblem),
        }
    }
    Err(KeyProblem)
}

pub fn forget(id: u32) -> Result<(), KeyProblem> {
    match entry(id)?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(_) => Err(KeyProblem),
    }
}

#[cfg(test)]
mod tests {
    use nucleo::room::input;

    use super::*;
    use crate::{
        board::Style,
        look::{Depth, NIGHT, STYLES},
        skin::{Design, Wear},
    };

    #[test]
    fn se_guarda_y_se_recupera() {
        let mut settings = Settings {
            profiles: vec![
                Profile { id: 0, nick: "ñandú 🙂".into(), avatar: "10".into() },
                Profile { id: 7, nick: "otro".into(), avatar: String::new() },
            ],
            current: 1,
            zoom: Some(1.75),
            frame_rate: FrameRate::Limit(144),
            fullscreen: true,
            resolution: 0.75,
            volume: 0.25,
            chat_sound: false,
            crowd_sound: false,
            crowd_volume: 0.4,
            kit: Kit::Original,
            goal_effect: false,
            discord: false,
            updates: false,
            extra: Extra { stadium: true, venue: crate::arena::Venue::SanSiro, style: 2, ..Extra::default() },
            board: Board { style: Style::LaLiga, size: 0.8, ..Board::default() },
            wardrobe: Wardrobe { own: Some(Wear::new(Design::Gold)), number: "10".into(), ..Wardrobe::default() },
            extrapolation: 40,
            true_out: false,
            pilot: false,
            record_matches: true,
            encore: Place::Whole,
            clips: Keep::All,
            nicks: vec!["Otro nick".into()],
            replays: Sources { folders: vec!["C:\\ñ".into()], files: vec![r"D:\a.hbr2".into()] },
            favorites: vec!["Real Soccer".into()],
            saved: vec![SavedRoom { id: RoomId::parse("sala-de-amigos").unwrap(), name: "Los ñus ⚽".into() }],
            order: Order::Players,
            only_free: true,
            room_name: "Sala de ñandú".into(),
            room_players: 8,
            room_listed: false,
            mode: Mode::Light,
            chat_opacity: 0.6,
            chat_focus_height: 220.0,
            chat_wide: true,
            monitor: true,
            language: Language::Portuguese,
            menu: Menu::Classic,
            last_room: Some(LastRoom {
                id: RoomId::parse("sala-de-ayer").unwrap(),
                name: "Futsal ñ".into(),
                ping: Some(28),
            }),
            ..Settings::default()
        };
        settings.look_mut().grass = Some([1, 2, 255]);
        settings.look_mut().red = [200, 0, 9];
        settings.look_mut().ring = 0.75;
        settings.looks[0].stripes = 0.25;
        settings.looks[0].names = false;
        settings.looks[2].depth = Some(STYLES[2].1);
        settings.controls.assign(KeyCode::KeyQ, input::KICK);
        settings.controls.assign_message(KeyCode::F1, "gg wp".into());
        assert_eq!(Settings::parse(&settings.text()), settings);
        settings.frame_rate = FrameRate::Unlimited;
        assert_eq!(Settings::parse(&settings.text()), settings);
    }

    #[test]
    fn cada_sala_guardada_esta_una_sola_vez() {
        let id = |text: &str| RoomId::parse(text).unwrap();
        let mut settings = Settings::default();
        settings.keep_room(None, id("primera"), " Una ");
        settings.keep_room(None, id("segunda"), "");
        settings.keep_room(None, id("primera"), "Otra");
        let all = |s: &Settings| s.saved.iter().map(|r| format!("{}={}", r.id.as_str(), r.name)).collect::<Vec<_>>();
        assert_eq!(all(&settings), ["primera=Otra", "segunda=segunda"]);
        // El dueño la ha vuelto a abrir con otro enlace.
        settings.keep_room(Some(&id("primera")), id("tercera"), "Otra");
        assert_eq!(all(&settings), ["tercera=Otra", "segunda=segunda"]);
        settings.keep_room(Some(&id("segunda")), id("tercera"), "Junta");
        assert_eq!(all(&settings), ["tercera=Junta"]);
        assert!(settings.is_saved(&id("tercera")) && !settings.is_saved(&id("segunda")));
        // Lo que venga mal en el archivo no se carga.
        let odd = r#"{"guardadas":[{"id":"no vale/"},{"nombre":"sin enlace"},7,{"id":"buena1","nombre":"x"}]}"#;
        assert_eq!(all(&Settings::parse(odd)), ["buena1=x"]);
    }

    #[test]
    fn mis_nicks_son_los_de_los_perfiles_y_los_apuntados() {
        let mut settings = Settings::parse(r#"{"nick":"Luih","otros_nicks":["", " ", 3, "Ana"],"replays":["a.hbr2"]}"#);
        assert_eq!((settings.my_nicks(), &settings.replays), (vec!["Luih".into(), "Ana".into()], &Sources::default()));
        for nick in ["luih ", "  ", "ANA", "Beto\n"] {
            settings.add_nick(nick);
        }
        assert_eq!(settings.nicks, ["Ana", "Beto"]);
        assert!(settings.is_me("beto") && !settings.is_me("Bet"));
    }

    #[test]
    fn conserva_el_perfil_de_la_version_anterior() {
        let settings = Settings::parse(r#"{"nick":"Luih","avatar":"10","vista":1200}"#);
        assert_eq!(settings.profiles, [Profile { id: 0, nick: "Luih".into(), avatar: "10".into() }]);
        assert_eq!(settings.zoom, None);
        assert_eq!(settings.controls, Controls::default());
    }

    #[test]
    fn los_numeros_acercan_como_en_haxball() {
        assert_eq!([0, 1, 2, 5, 7].map(zoom), [None, Some(1.0), Some(1.25), Some(2.0), Some(2.5)]);
        let mut settings = Settings::default();
        assert_eq!((settings.scale(610.0), settings.scale(1220.0)), (1.0, 2.0));
        settings.zoom = zoom(3);
        assert_eq!((settings.scale(610.0), settings.scale(1220.0)), (1.5, 1.5));
    }

    #[test]
    fn cada_modo_recuerda_su_aspecto() {
        let mut settings = Settings::default();
        assert_eq!((settings.mode, settings.look()), (Mode::Classic, &Look::new(Mode::Classic)));
        settings.look_mut().avatars = false;
        settings.mode = Mode::Light;
        assert!(settings.look().avatars);
        settings.mode = Mode::Classic;
        assert!(!settings.look().avatars);
    }

    #[test]
    fn el_clasico_empieza_una_vez_como_haxball() {
        let old = r#"{"modo":"clasico","aspecto":{"clasico":{"aro":0.9}},"letras":{"chat":"comic"},"marcador":{"estilo":"central"}}"#;
        let mut settings = Settings::parse(old);
        assert_eq!((settings.look(), settings.board.style), (&Look::new(Mode::Classic), crate::board::Style::Original));
        settings.look_mut().ring = 0.9;
        assert_eq!(Settings::parse(&settings.text()).look().ring, 0.9, "lo que se cambie después se queda");
        // Quien juega con otro modo no nota nada.
        let other = Settings::parse(&old.replacen("clasico", "ligero", 1));
        assert_eq!(other.board.style, crate::board::Style::Central);
    }

    #[test]
    fn un_aspecto_danado_se_queda_en_su_sitio() {
        let odd = Settings::parse(
            r#"{"modo":"secreto","clasico_haxball":true,"opacidad_chat":0,"aspecto":{"clasico":
            {"cesped":[1,2],"rojo":[300,0,0],"azul":"x","franjas":7,"ancho_franjas":0,"letra_nombres":1e30},"ligero":3,
            "experimental":{"luz":9,"relieve":-2,"inclinacion":"x"}}}"#,
        );
        let expected = Look { stripes: 1.0, stripe_width: 16.0, name_size: 24.0, ..Look::new(Mode::Classic) };
        assert_eq!((odd.mode, odd.look()), (Mode::Classic, &expected));
        assert_eq!((&odd.looks[1], odd.chat_opacity), (&Look::new(Mode::Light), 0.5));
        assert_eq!(odd.looks[2].depth, Some(Depth { light: 1.0, relief: 0.0, ..NIGHT }));
    }

    #[test]
    fn un_archivo_danado_no_impide_abrir() {
        for text in ["", "{", "[]", r#"{"nick":3,"camara":"x","perfiles":[{}],"perfil":9,"fps":[],"teclas":3}"#] {
            assert_eq!(Settings::parse(text), Settings::default(), "{text}");
        }
        let odd = json!({
            "nick": "a".repeat(99), "camara": 1e9, "fps": 5, "extrapolacion": -9999, "sala_plazas": 200,
            "menu": "clasico", "inicio": 3, "ultima_sala": { "id": "no vale/", "nombre": "x" },
            "teclas": [["KeyQ", 16], ["NoExiste", 1], ["KeyE", 99], [], ["Enter", 1]],
        });
        let odd = Settings::parse(&odd.to_string());
        assert_eq!((odd.profile().nick.len(), odd.zoom), (MAX_NICK, Some(*ZOOM.end())));
        assert_eq!((odd.room_players, odd.menu, &odd.last_room), (20, Menu::Clean, &None));
        assert_eq!((odd.frame_rate, odd.extrapolation), (FrameRate::Limit(30), -200));
        assert_eq!(odd.controls.game, [(KeyCode::KeyQ, input::KICK)]);
    }

    #[test]
    #[ignore = "guarda y borra una clave de prueba en el Administrador de credenciales"]
    fn las_claves_se_guardan_y_no_se_pisan() {
        // Números altos, para no acercarse a las de verdad.
        let taken = |id| vec![Profile { id, ..Profile::default() }];
        let (a, b) = (Identity::generate(), Identity::generate());
        let first = store_new(&taken(3_900_000_000), &a).unwrap();
        let second = store_new(&taken(3_900_000_000), &b).unwrap();
        let read = [first, second].map(|id| identity(id).unwrap().public().to_owned());
        forget(first).unwrap();
        forget(second).unwrap();
        assert_ne!(first, second);
        assert_eq!(read, [a.public(), b.public()]);
    }

    #[test]
    fn las_camaras_solo_se_cambian_en_el_estadio() {
        let mut s = Settings::default();
        s.change_sight(Sight::Camera);
        s.change_sight(Sight::People);
        assert_eq!(s.extra, Settings::default().extra);
        (s.mode, s.extra.stadium) = (Mode::Experimental, true);
        s.change_sight(Sight::Camera);
        s.change_sight(Sight::People);
        assert!(s.extra.people && s.extra.view == crate::arena::View::Tv);
        assert!(s.controls.assign_sight(KeyCode::KeyC, Sight::Camera));
        let read = Settings::parse(&s.text());
        assert_eq!((read.extra, read.controls), (s.extra, s.controls));
    }

    #[test]
    fn las_teclas_de_musica_no_quitan_las_que_ya_se_usaban() {
        let old = r#"{ "mensajes": [["F6", "gg"]], "teclas": [["F5", 16]] }"#;
        let s = Settings::parse(old);
        assert_eq!(s.controls.music, [(KeyCode::F7, Press::Next)]);
        assert_eq!(s.controls.message(KeyCode::F6), Some("gg"));
        let mut s = Settings::default();
        assert!(s.controls.assign_press(KeyCode::KeyM, Press::Pause));
        assert!(!s.controls.assign_press(KeyCode::F9, Press::Pause));
        s.controls.music.retain(|(_, press)| *press != Press::Next);
        assert_eq!(Settings::parse(&s.text()).controls, s.controls);
    }
}
