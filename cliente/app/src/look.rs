//! Los modos gráficos y lo que se puede personalizar en cada uno.

use idiomas::t;
use serde_json::{Value, json};

use crate::{
    lettering::Lettering,
    settings::{flag, number},
};

pub type Rgb = [u8; 3];

pub const RED: Rgb = [0xe5, 0x6e, 0x56];
pub const BLUE: Rgb = [0x56, 0x89, 0xe5];
pub const STRIPE: std::ops::RangeInclusive<f32> = 16.0..=160.0;
pub const NAME_SIZE: std::ops::RangeInclusive<f32> = 8.0..=24.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Como HaxBall.
    Classic,
    /// Colores lisos, lo que menos cuesta dibujar.
    Light,
    /// Con volumen, luz y sombras.
    Experimental,
}

pub const MODES: [(Mode, &str, &str); 3] = [
    (Mode::Classic, "clasico", "Clásico"),
    (Mode::Light, "ligero", "Ligero"),
    (Mode::Experimental, "experimental", "Experimental"),
];

/// Lo que solo tiene el modo experimental. Todo va de 0 a 1, y con 0 no se dibuja.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Depth {
    pub texture: f32,
    /// Con 0 es de día; con 1, de noche y con los focos encendidos.
    pub light: f32,
    pub shadows: f32,
    pub relief: f32,
    pub trail: f32,
    pub net: f32,
    pub tilt: f32,
}

pub const NIGHT: Depth = Depth { texture: 0.7, light: 0.7, shadows: 0.7, relief: 0.6, trail: 0.6, net: 0.7, tilt: 0.0 };

pub const STYLES: [(&str, Depth); 3] = [
    ("De día", Depth { light: 0.0, shadows: 0.45, relief: 0.45, trail: 0.35, ..NIGHT }),
    ("Noche con focos", NIGHT),
    ("Cámara 3D", Depth { texture: 0.8, light: 0.8, shadows: 0.85, relief: 1.0, trail: 0.6, net: 0.8, tilt: 0.65 }),
];

impl Depth {
    /// Cómo se guarda cada valor, cómo se llama en los ajustes y dónde está.
    pub fn values(&mut self) -> [(&'static str, &'static str, &mut f32); 7] {
        [
            ("textura", t("Textura del césped"), &mut self.texture),
            ("luz", t("Luz de los focos"), &mut self.light),
            ("sombras", t("Sombras"), &mut self.shadows),
            ("relieve", t("Relieve"), &mut self.relief),
            ("estela", t("Estela y chispas"), &mut self.trail),
            ("redes", t("Movimiento de la red"), &mut self.net),
            ("inclinacion", t("Inclinar la cámara"), &mut self.tilt),
        ]
    }
}

/// Cambia lo que se ve, nunca dónde está nadie.
#[derive(Debug, Clone, PartialEq)]
pub struct Look {
    /// `None` deja el del mapa.
    pub grass: Option<Rgb>,
    /// Cuánto se notan las franjas del césped. Con 0 no se dibujan.
    pub stripes: f32,
    /// En unidades del mapa.
    pub stripe_width: f32,
    pub red: Rgb,
    pub blue: Rgb,
    /// Los colores que ponga la sala mandan sobre los de los equipos.
    pub room_colors: bool,
    /// El aro que marca a tu jugador. Con 0 no se dibuja.
    pub ring: f32,
    pub names: bool,
    pub own_name: bool,
    pub name_size: f32,
    pub avatars: bool,
    /// Un globo sobre quien está escribiendo.
    pub typing: bool,
    /// Flechas hacia la pelota y los jugadores que quedan fuera.
    pub arrows: bool,
    /// Las cintas de luz que deja quien hace una fake.
    pub wake: bool,
    /// Las mismas en todos los modos: se cambian con `Settings::set_letters`.
    pub letters: Lettering,
    /// Solo en el modo experimental.
    pub depth: Option<Depth>,
}

impl Look {
    pub fn new(mode: Mode) -> Self {
        let (classic, deep) = (mode == Mode::Classic, mode == Mode::Experimental);
        Self {
            grass: None,
            stripes: if mode == Mode::Light { 0.0 } else { 0.5 },
            stripe_width: if deep { 70.0 } else { 46.0 },
            red: if deep { [232, 84, 62] } else { RED },
            blue: if deep { [58, 126, 240] } else { BLUE },
            room_colors: true,
            ring: if deep { 0.7 } else { 0.3 },
            names: true,
            own_name: !classic,
            name_size: 13.0,
            avatars: true,
            typing: true,
            arrows: true,
            wake: true,
            letters: Lettering::default(),
            depth: deep.then_some(NIGHT),
        }
    }
}

impl Look {
    /// Lo que falte o no tenga sentido se queda como venga el modo.
    pub fn read(mode: Mode, value: &Value) -> Self {
        let mut look = Self::new(mode);
        let color = |name: &str| -> Option<Rgb> { serde_json::from_value(value[name].clone()).ok() };
        look.grass = color("cesped");
        look.red = color("rojo").unwrap_or(look.red);
        look.blue = color("azul").unwrap_or(look.blue);
        for (name, into, range) in [
            ("franjas", &mut look.stripes, 0.0..=1.0),
            ("ancho_franjas", &mut look.stripe_width, STRIPE),
            ("aro", &mut look.ring, 0.0..=1.0),
            ("letra_nombres", &mut look.name_size, NAME_SIZE),
        ] {
            number(&value[name], into, &range);
        }
        for (name, into) in [
            ("colores_sala", &mut look.room_colors),
            ("nombres", &mut look.names),
            ("mi_nombre", &mut look.own_name),
            ("avatares", &mut look.avatars),
            ("escribiendo", &mut look.typing),
            ("flechas", &mut look.arrows),
            ("estela_fakes", &mut look.wake),
        ] {
            flag(&value[name], into);
        }
        if let Some(depth) = &mut look.depth {
            for (name, _, into) in depth.values() {
                number(&value[name], into, &(0.0..=1.0));
            }
        }
        look
    }

    pub fn write(&self) -> Value {
        let mut value = json!({
            "cesped": self.grass,
            "rojo": self.red,
            "azul": self.blue,
            "franjas": self.stripes,
            "ancho_franjas": self.stripe_width,
            "aro": self.ring,
            "letra_nombres": self.name_size,
            "colores_sala": self.room_colors,
            "nombres": self.names,
            "mi_nombre": self.own_name,
            "avatares": self.avatars,
            "escribiendo": self.typing,
            "flechas": self.arrows,
            "estela_fakes": self.wake,
        });
        for (name, _, depth) in self.depth.clone().iter_mut().flat_map(Depth::values) {
            value[name] = json!(depth);
        }
        value
    }
}
