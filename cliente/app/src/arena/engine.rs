//! Dibuja el estadio con OpenGL. Hay un solo motor para todo el programa, y se suelta cuando deja de usarse.
#![allow(unsafe_code)]

use std::{
    collections::HashMap,
    mem::{offset_of, size_of},
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use egui::{Color32, Rect};
use glow::HasContext;
use nucleo::stadium::Stadium;

pub use super::neural::ready;
use super::{
    Ball, Before, Bone, Dice, Fan, Figure, Frame, Matrix, P3, Point, Puck, Quality, Set, Venue, add, beams, build,
    cross, dot, figure, linear,
    neural::{self, Neural, State, Wish},
    person, puck, sign, sphere, sub, unit, up,
};

/// Los discos que hacen sombra de contacto. En `scene.frag` está el mismo número.
const DISCS: usize = 48;
const SAME: Matrix = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];
/// Lo que se guarda el motor sin usarse.
const IDLE: Duration = Duration::from_secs(5);

static ENGINE: Mutex<Option<Engine>> = Mutex::new(None);

struct Program {
    program: glow::Program,
    places: HashMap<String, glow::UniformLocation>,
}

struct Shape {
    array: glow::VertexArray,
    buffers: Vec<glow::Buffer>,
    count: i32,
}

/// Cómo son las imágenes intermedias: lo que miden, cuántas muestras llevan y si guardan el movimiento y la lejanía,
/// que solo le hacen falta a DLSS 5.
#[derive(Clone, Copy, PartialEq)]
struct Shot {
    size: [i32; 2],
    samples: i32,
    whole: bool,
}

struct Targets {
    shot: Shot,
    /// Con varias muestras por punto: color, movimiento, lejanía y profundidad.
    rough: glow::Framebuffer,
    samples: Vec<glow::Texture>,
    deep: glow::Renderbuffer,
    light: glow::Texture,
    plain: glow::Framebuffer,
    done: glow::Texture,
    finish: glow::Framebuffer,
}

/// El estadio que está levantado, y para qué se levantó.
struct Built {
    stadium: Arc<Stadium>,
    teams: [Color32; 2],
    venue: Venue,
    set: Set,
    shape: Shape,
    /// Dónde acaba cada parte: lo que hace sombra, lo alto y lo de delante.
    ends: [i32; 3],
}

/// Un muñeco con más o menos detalle, y dónde acaban su cuerpo y cada peinado.
struct Doll {
    shape: Shape,
    ends: Vec<i32>,
}

struct Engine {
    scene: Program,
    shadow: Program,
    sky: Program,
    resolve: Program,
    finish: Program,
    copy: Program,
    empty: glow::VertexArray,
    puck: Shape,
    ball: Shape,
    /// El de lejos y el de cerca.
    dolls: [Doll; 2],
    crowd: Shape,
    /// Dónde acaba en su malla la gente de lejos y empieza la de cerca.
    simple: i32,
    /// Cuántos hay siempre y cuántos más si se ve desde fuera.
    fans: [i32; 2],
    set: Option<Built>,
    loose: Shape,
    bright: Shape,
    /// Para no pedir memoria en cada imagen.
    glow: Vec<Point>,
    letters: glow::Texture,
    /// Los mapas de sombras y su lado.
    shadows: Option<(glow::Texture, i32)>,
    most: i32,
    shade: glow::Framebuffer,
    targets: Option<Targets>,
    neural: Neural,
    /// Cómo estaba todo en la imagen anterior.
    before: Option<(Matrix, Before, Matrix)>,
    used: Instant,
}

type Failure = String;

/// Los atributos de `scene.vert` y las salidas de los demás, por su número.
const INPUTS: [&str; 6] = ["at", "normal", "color", "extra", "seat", "dress"];

/// El mismo código para OpenGL 3.1: los números se dan aparte y no hay imágenes de varias muestras.
fn older(text: &str) -> (String, Vec<(u32, &str)>) {
    let mut outputs = Vec::new();
    let mut whole = String::new();
    for line in text.lines() {
        let numbered = line.strip_prefix("layout(location = ").and_then(|rest| rest.split_once(") "));
        let line = numbered.map_or(line, |(_, rest)| rest);
        if let Some((number, rest)) = numbered
            && rest.starts_with("out ")
            && let Some(name) = rest.trim_end_matches(';').split(' ').next_back()
        {
            outputs.push((number.parse().unwrap_or(0), name));
        }
        whole.push_str(&line.replace("sampler2DMS", "sampler2D"));
        whole.push('\n');
    }
    (whole, outputs)
}

unsafe fn compile(gl: &glow::Context, vertex: &str, fragment: &str) -> Result<Program, Failure> {
    // SAFETY: quien llama responde del contexto.
    unsafe {
        let program = gl.create_program()?;
        for (kind, text) in [(glow::VERTEX_SHADER, vertex), (glow::FRAGMENT_SHADER, fragment)] {
            let shader = gl.create_shader(kind)?;
            if old() {
                let (text, outputs) = older(text);
                gl.shader_source(shader, &format!("#version 140\n{text}"));
                outputs.into_iter().for_each(|(i, name)| gl.bind_frag_data_location(program, i, name));
            } else {
                gl.shader_source(shader, &format!("#version 330 core\n{text}"));
            }
            gl.compile_shader(shader);
            if !gl.get_shader_compile_status(shader) {
                return Err(gl.get_shader_info_log(shader));
            }
            gl.attach_shader(program, shader);
            gl.delete_shader(shader);
        }
        if old() {
            (0..).zip(INPUTS).for_each(|(i, name)| gl.bind_attrib_location(program, i, name));
        }
        gl.link_program(program);
        if !gl.get_program_link_status(program) {
            return Err(gl.get_program_info_log(program));
        }
        let names = (0..gl.get_program_parameter_i32(program, glow::ACTIVE_UNIFORMS) as u32)
            .filter_map(|i| gl.get_active_uniform(program, i));
        let places = names.filter_map(|uniform| {
            let place = gl.get_uniform_location(program, &uniform.name)?;
            Some((uniform.name.trim_end_matches("[0]").to_owned(), place))
        });
        let places = places.collect();
        Ok(Program { program, places })
    }
}

impl Program {
    fn at(&self, name: &str) -> Option<&glow::UniformLocation> {
        self.places.get(name)
    }

    unsafe fn floats(&self, gl: &glow::Context, name: &str, values: &[f32]) {
        // SAFETY: quien llama responde del contexto y de que el programa está en uso.
        unsafe {
            match values.len() {
                1 => gl.uniform_1_f32_slice(self.at(name), values),
                2 => gl.uniform_2_f32_slice(self.at(name), values),
                3 => gl.uniform_3_f32_slice(self.at(name), values),
                _ => gl.uniform_4_f32_slice(self.at(name), values),
            }
        }
    }

    unsafe fn whole(&self, gl: &glow::Context, name: &str, value: i32) {
        // SAFETY: lo mismo que arriba.
        unsafe { gl.uniform_1_i32(self.at(name), value) }
    }

    /// Las matrices van por filas.
    unsafe fn matrix(&self, gl: &glow::Context, name: &str, value: &[f32]) {
        // SAFETY: lo mismo que arriba.
        unsafe { gl.uniform_matrix_4_f32_slice(self.at(name), true, value) }
    }
}

fn bytes<T: Copy>(values: &[T]) -> &[u8] {
    // SAFETY: solo se usa con `Point` y `Fan`, que son listas de `f32` sin huecos.
    unsafe { std::slice::from_raw_parts(values.as_ptr().cast(), size_of_val(values)) }
}

unsafe fn shape(gl: &glow::Context, points: &[Point], usage: u32) -> Result<Shape, Failure> {
    // SAFETY: quien llama responde del contexto.
    unsafe {
        let (array, buffer) = (gl.create_vertex_array()?, gl.create_buffer()?);
        gl.bind_vertex_array(Some(array));
        gl.bind_buffer(glow::ARRAY_BUFFER, Some(buffer));
        gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, bytes(points), usage);
        for (i, size, from) in [
            (0, 3, offset_of!(Point, at)),
            (1, 3, offset_of!(Point, normal)),
            (2, 4, offset_of!(Point, color)),
            (3, 4, offset_of!(Point, extra)),
        ] {
            gl.enable_vertex_attrib_array(i);
            gl.vertex_attrib_pointer_f32(i, size, glow::FLOAT, false, size_of::<Point>() as i32, from as i32);
        }
        Ok(Shape { array, buffers: vec![buffer], count: points.len() as i32 })
    }
}

impl Shape {
    unsafe fn fill(&mut self, gl: &glow::Context, points: &[Point]) {
        // SAFETY: quien llama responde del contexto.
        unsafe {
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.buffers[0]));
            gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, bytes(points), glow::STREAM_DRAW);
        }
        self.count = points.len() as i32;
    }

    unsafe fn part(&self, gl: &glow::Context, from: i32, to: i32) {
        if (0..to).contains(&from) && to <= self.count {
            // SAFETY: quien llama responde del contexto; lo que se dibuja está dentro del búfer.
            unsafe {
                gl.bind_vertex_array(Some(self.array));
                gl.draw_arrays(glow::TRIANGLES, from, to - from);
            }
        }
    }

    unsafe fn draw(&self, gl: &glow::Context) {
        if self.count > 0 {
            // SAFETY: quien llama responde del contexto; `count` es lo que hay en el búfer.
            unsafe {
                gl.bind_vertex_array(Some(self.array));
                gl.draw_arrays(glow::TRIANGLES, 0, self.count);
            }
        }
    }

    unsafe fn drop(self, gl: &glow::Context) {
        // SAFETY: quien llama responde del contexto, y ya nadie los usa.
        unsafe {
            gl.delete_vertex_array(self.array);
            self.buffers.into_iter().for_each(|buffer| gl.delete_buffer(buffer));
        }
    }
}

unsafe fn texture(gl: &glow::Context, target: u32, filters: [u32; 2]) -> Result<glow::Texture, Failure> {
    // SAFETY: quien llama responde del contexto.
    unsafe {
        let texture = gl.create_texture()?;
        gl.bind_texture(target, Some(texture));
        if target != glow::TEXTURE_2D_MULTISAMPLE {
            for (name, value) in [
                (glow::TEXTURE_MIN_FILTER, filters[0]),
                (glow::TEXTURE_MAG_FILTER, filters[1]),
                (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE),
                (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE),
            ] {
                gl.tex_parameter_i32(target, name, value as i32);
            }
        }
        Ok(texture)
    }
}

unsafe fn buffer(gl: &glow::Context, colors: &[(u32, glow::Texture)]) -> Result<glow::Framebuffer, Failure> {
    // SAFETY: quien llama responde del contexto.
    unsafe {
        let buffer = gl.create_framebuffer()?;
        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(buffer));
        let slots: Vec<u32> = (0..colors.len() as u32).map(|i| glow::COLOR_ATTACHMENT0 + i).collect();
        for ((target, texture), slot) in colors.iter().zip(&slots) {
            gl.framebuffer_texture_2d(glow::FRAMEBUFFER, *slot, *target, Some(*texture), 0);
        }
        gl.draw_buffers(&slots);
        Ok(buffer)
    }
}

impl Targets {
    unsafe fn new(gl: &glow::Context, shot: Shot) -> Result<Self, Failure> {
        let Shot { size: [w, h], samples: count, whole } = shot;
        // SAFETY: quien llama responde del contexto.
        unsafe {
            let target = many();
            let sampled = |format: u32| -> Result<glow::Texture, Failure> {
                if old() {
                    let made = texture(gl, target, [glow::NEAREST; 2])?;
                    let none = glow::PixelUnpackData::Slice(None);
                    gl.tex_image_2d(target, 0, format as i32, w, h, 0, glow::RGBA, glow::HALF_FLOAT, none);
                    return Ok(made);
                }
                let made = texture(gl, glow::TEXTURE_2D_MULTISAMPLE, [0; 2])?;
                gl.tex_image_2d_multisample(glow::TEXTURE_2D_MULTISAMPLE, count, format as i32, w, h, true);
                Ok(made)
            };
            let mut samples = vec![sampled(glow::RGBA16F)?];
            if whole {
                samples.extend([sampled(glow::RG16F)?, sampled(glow::R32F)?]);
            }
            let colors: Vec<_> = samples.iter().map(|texture| (target, *texture)).collect();
            let rough = buffer(gl, &colors)?;
            let deep = gl.create_renderbuffer()?;
            gl.bind_renderbuffer(glow::RENDERBUFFER, Some(deep));
            if old() {
                gl.renderbuffer_storage(glow::RENDERBUFFER, glow::DEPTH_COMPONENT24, w, h);
            } else {
                gl.renderbuffer_storage_multisample(glow::RENDERBUFFER, count, glow::DEPTH_COMPONENT32F, w, h);
            }
            gl.framebuffer_renderbuffer(glow::FRAMEBUFFER, glow::DEPTH_ATTACHMENT, glow::RENDERBUFFER, Some(deep));
            if gl.check_framebuffer_status(glow::FRAMEBUFFER) != glow::FRAMEBUFFER_COMPLETE {
                return Err("sin imagen de varias muestras".into());
            }
            let flat = |format: u32, kind: u32, small: u32| -> Result<glow::Texture, Failure> {
                let made = texture(gl, glow::TEXTURE_2D, [small, glow::LINEAR])?;
                let none = glow::PixelUnpackData::Slice(None);
                gl.tex_image_2d(glow::TEXTURE_2D, 0, format as i32, w, h, 0, glow::RGBA, kind, none);
                Ok(made)
            };
            let light = flat(glow::RGBA16F, glow::HALF_FLOAT, glow::LINEAR_MIPMAP_LINEAR)?;
            let plain = buffer(gl, &[(glow::TEXTURE_2D, light)])?;
            let done = flat(glow::RGBA8, glow::UNSIGNED_BYTE, glow::LINEAR)?;
            let finish = buffer(gl, &[(glow::TEXTURE_2D, done)])?;
            Ok(Self { shot, rough, samples, deep, light, plain, done, finish })
        }
    }

    unsafe fn drop(self, gl: &glow::Context) {
        // SAFETY: quien llama responde del contexto, y ya nadie los usa.
        unsafe {
            [self.rough, self.plain, self.finish].into_iter().for_each(|buffer| gl.delete_framebuffer(buffer));
            gl.delete_renderbuffer(self.deep);
            self.samples.into_iter().chain([self.light, self.done]).for_each(|texture| gl.delete_texture(texture));
        }
    }
}

/// Mira de un sitio a otro con la abertura justa para que quepa un círculo de ese radio.
fn aim(from: P3, to: P3, radius: f32) -> Matrix {
    let (far, ahead) = (dot(sub(to, from), sub(to, from)).sqrt(), unit(sub(to, from)));
    let side = unit(cross(ahead, [0.0, 0.0, 1.0]));
    let high = cross(side, ahead);
    let zoom = (far / radius).max(0.45);
    let (near, deep) = ((far - radius * 2.2).max(far * 0.05).max(20.0), far + radius * 2.2);
    let row = |axis: P3, k: f32| [axis[0] * k, axis[1] * k, axis[2] * k, -dot(axis, from) * k];
    let mut z = row(ahead, (deep + near) / (deep - near));
    z[3] -= 2.0 * deep * near / (deep - near);
    let mut all = [0.0; 16];
    let rows = [row(side, zoom), row(high, zoom), z, row(ahead, 1.0)];
    all.iter_mut().zip(rows.into_iter().flatten()).for_each(|(into, from)| *into = from);
    all
}

fn standing(puck: &Puck, at: egui::Vec2) -> Matrix {
    let (r, h) = (puck.radius, puck.height);
    [r, 0.0, 0.0, at.x, 0.0, r, 0.0, at.y, 0.0, 0.0, h, 0.0, 0.0, 0.0, 0.0, 1.0]
}

fn rolling(ball: &Ball) -> Matrix {
    let (r, t) = (ball.radius, ball.turn);
    let row = |i: usize, move_: f32| [t[0][i] * r, t[1][i] * r, t[2][i] * r, move_];
    let rows = [row(0, ball.at.x), row(1, ball.at.y), row(2, r), [0.0, 0.0, 0.0, 1.0]];
    let mut all = [0.0; 16];
    all.iter_mut().zip(rows.into_iter().flatten()).for_each(|(into, from)| *into = from);
    all
}

/// Las luces de esta imagen: de noche los cuatro focos y de día el sol.
struct Lights {
    at: [P3; 4],
    color: [P3; 4],
    aim: [Matrix; 4],
    reach: f32,
}

impl Lights {
    fn new(frame: &Frame, set: &Set, screen: Rect) -> Self {
        let seen = screen.size().length() / frame.eye.scale * 0.5;
        let place = frame.eye.place();
        let place = egui::vec2(place[0], place[1]);
        let mut focus = frame.eye.camera;
        let mut least = 0.0;
        if frame.low() {
            // Mirando de lado, el centro de la imagen puede caer lejísimos: importa lo de cerca.
            let away = focus - place;
            (focus, least) = (place + away * (520.0 / away.length().max(1.0)).min(1.0), 620.0);
        }
        let radius = (seen * 1.25).max(least).min(set.bounds.length() * 1.15);
        let focus = up(focus, 0.0);
        let sun = frame.night < 0.5;
        let at = if sun { [add(focus, [-2600.0, -2100.0, 4300.0]); 4] } else { set.lamps };
        let color = |i: usize| match (sun, i) {
            (true, 0) => [5.6, 5.2, 4.5],
            (true, _) => [0.0; 3],
            // Los dos del fondo dan contraluz; los de este lado, algo menos.
            (false, 0 | 1) => [2.7, 2.62, 2.45],
            (false, _) => [1.75, 1.7, 1.62],
        };
        let far = sub(at[0], [0.0; 3]);
        Self {
            at,
            color: std::array::from_fn(color),
            aim: at.map(|lamp| aim(lamp, focus, radius)),
            reach: if sun { 1e6 } else { dot(far, far).sqrt() },
        }
    }
}

fn earlier(past: Option<&(egui::Vec2, [Bone; figure::BONES])>, now: &Figure) -> [Bone; figure::BONES] {
    // Un salto así es un saque, no alguien que corre.
    past.filter(|(at, _)| (*at - now.at).length() < 60.0).map_or(now.bones, |(_, bones)| *bones)
}

impl Engine {
    unsafe fn new(gl: &glow::Context) -> Result<Self, Failure> {
        let (scene, screen) = (include_str!("scene.vert"), include_str!("screen.vert"));
        // SAFETY: quien llama responde del contexto.
        unsafe {
            // Primero la gente sencilla, y detrás la que se ve de cerca.
            let mut people = person(false).0;
            let simple = people.len() as i32;
            people.extend(person(true).0);
            let mut crowd = shape(gl, &people, glow::STATIC_DRAW)?;
            let seats = gl.create_buffer()?;
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(seats));
            for (i, from) in [(4, offset_of!(Fan, at)), (5, offset_of!(Fan, dress))] {
                gl.enable_vertex_attrib_array(i);
                gl.vertex_attrib_pointer_f32(i, 4, glow::FLOAT, false, size_of::<Fan>() as i32, from as i32);
                if CROWDED.load(Ordering::Relaxed) {
                    gl.vertex_attrib_divisor(i, 1);
                }
            }
            crowd.buffers.push(seats);
            let (width, dots) = sign("PDP HAXAPP   LUIH   ");
            let letters = texture(gl, glow::TEXTURE_2D, [glow::NEAREST; 2])?;
            gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1);
            let dots = glow::PixelUnpackData::Slice(Some(&dots));
            gl.tex_image_2d(
                glow::TEXTURE_2D,
                0,
                glow::R8 as i32,
                width as i32,
                7,
                0,
                glow::RED,
                glow::UNSIGNED_BYTE,
                dots,
            );
            let doll = |fine: bool| -> Result<Doll, Failure> {
                let (solid, ends) = figure::mesh(fine);
                Ok(Doll { shape: shape(gl, &solid.0, glow::STATIC_DRAW)?, ends })
            };
            let most = if old() {
                [1; 2]
            } else {
                [glow::MAX_COLOR_TEXTURE_SAMPLES, glow::MAX_SAMPLES].map(|name| gl.get_parameter_i32(name))
            };
            Ok(Self {
                scene: compile(gl, scene, include_str!("scene.frag"))?,
                shadow: compile(gl, scene, "void main() {}")?,
                resolve: compile(gl, screen, include_str!("resolve.frag"))?,
                finish: compile(gl, screen, include_str!("finish.frag"))?,
                copy: compile(gl, screen, include_str!("copy.frag"))?,
                sky: compile(gl, screen, include_str!("sky.frag"))?,
                empty: gl.create_vertex_array()?,
                puck: shape(gl, &puck().0, glow::STATIC_DRAW)?,
                ball: shape(gl, &sphere(24, 32).0, glow::STATIC_DRAW)?,
                dolls: [doll(false)?, doll(true)?],
                crowd,
                simple,
                fans: [0; 2],
                set: None,
                loose: shape(gl, &[], glow::STREAM_DRAW)?,
                bright: shape(gl, &[], glow::STREAM_DRAW)?,
                glow: Vec::new(),
                letters,
                shadows: None,
                most: most[0].min(most[1]).max(1),
                shade: gl.create_framebuffer()?,
                targets: None,
                neural: Neural::default(),
                before: None,
                used: Instant::now(),
            })
        }
    }

    unsafe fn drop(mut self, gl: &glow::Context) {
        // SAFETY: quien llama responde del contexto, y nadie más tiene nada de esto.
        unsafe {
            self.neural.close(gl);
            for program in [&self.scene, &self.shadow, &self.sky, &self.resolve, &self.finish, &self.copy] {
                gl.delete_program(program.program);
            }
            gl.delete_vertex_array(self.empty);
            for shape in [self.puck, self.ball, self.crowd, self.loose, self.bright] {
                shape.drop(gl);
            }
            self.dolls.into_iter().for_each(|doll| doll.shape.drop(gl));
            if let Some(built) = self.set {
                built.shape.drop(gl);
            }
            gl.delete_texture(self.letters);
            if let Some((shadows, _)) = self.shadows {
                gl.delete_texture(shadows);
            }
            gl.delete_framebuffer(self.shade);
            if let Some(targets) = self.targets {
                targets.drop(gl);
            }
        }
    }

    /// Lo que no se mueve con el tiempo se hace una vez por mapa.
    unsafe fn furnish(&mut self, gl: &glow::Context, frame: &Frame) -> Result<(), Failure> {
        let same = |built: &Built| {
            Arc::ptr_eq(&built.stadium, &frame.stadium) && built.teams == frame.teams && built.venue == frame.venue
        };
        if self.set.as_ref().is_some_and(same) {
            return Ok(());
        }
        let mut set = build(&frame.stadium, frame.teams, frame.venue);
        let mut points = std::mem::take(&mut set.solid.0);
        let mut ends = [points.len() as i32; 3];
        for (end, more) in [(1, &mut set.high.0), (2, &mut set.front.0)] {
            points.append(more);
            ends[end] = points.len() as i32;
        }
        let mut people = std::mem::take(&mut set.crowd);
        let near = people.len();
        // Revueltos: así, si se dibuja solo una parte, queda gente en todas las gradas.
        let mut dice = Dice(5);
        (1..near).rev().for_each(|i| people.swap(i, (dice.roll() * (i + 1) as f32) as usize % (i + 1)));
        people.append(&mut set.crowd_front);
        // SAFETY: quien llama responde del contexto.
        unsafe {
            if let Some(old) = self.set.take() {
                old.shape.drop(gl);
            }
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.crowd.buffers[1]));
            gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, bytes(&people), glow::STATIC_DRAW);
            self.fans = [near as i32, people.len() as i32];
            let shape = shape(gl, &points, glow::STATIC_DRAW)?;
            let (stadium, teams, venue) = (Arc::clone(&frame.stadium), frame.teams, frame.venue);
            self.set = Some(Built { stadium, teams, venue, set, shape, ends });
        }
        Ok(())
    }

    /// Los mapas de sombras, del lado que pida la calidad.
    unsafe fn shades(&mut self, gl: &glow::Context, side: i32) -> Result<(), Failure> {
        if self.shadows.is_some_and(|(_, own)| own == side) {
            return Ok(());
        }
        // SAFETY: quien llama responde del contexto.
        unsafe {
            if let Some((old, _)) = self.shadows.take() {
                gl.delete_texture(old);
            }
            let made = texture(gl, glow::TEXTURE_2D_ARRAY, [glow::LINEAR; 2])?;
            gl.tex_image_3d(
                glow::TEXTURE_2D_ARRAY,
                0,
                glow::DEPTH_COMPONENT24 as i32,
                side,
                side,
                4,
                0,
                glow::DEPTH_COMPONENT,
                glow::UNSIGNED_INT,
                glow::PixelUnpackData::Slice(None),
            );
            let compare = glow::COMPARE_REF_TO_TEXTURE as i32;
            gl.tex_parameter_i32(glow::TEXTURE_2D_ARRAY, glow::TEXTURE_COMPARE_MODE, compare);
            gl.tex_parameter_i32(glow::TEXTURE_2D_ARRAY, glow::TEXTURE_COMPARE_FUNC, glow::LEQUAL as i32);
            self.shadows = Some((made, side));
        }
        Ok(())
    }

    /// Los muñecos, con el programa y la vista ya puestos.
    unsafe fn figures(&self, gl: &glow::Context, program: &Program, frame: &Frame, shaded: bool) {
        if frame.figures.is_empty() {
            return;
        }
        // SAFETY: quien llama responde del contexto.
        unsafe {
            program.whole(gl, "rig", 1);
            for own in &frame.figures {
                gl.uniform_4_f32_slice(program.at("bones"), own.bones.as_flattened().as_flattened());
                let mut fine = false;
                if shaded {
                    let past = self.before.as_ref().and_then(|(_, before, _)| before.figures.get(&own.id));
                    gl.uniform_4_f32_slice(program.at("boned"), earlier(past, own).as_flattened().as_flattened());
                    let dress = &own.dress;
                    let [a, b, c] = dress.shirt;
                    let number = dress.number.map_or(-1.0, f32::from);
                    let cut = [f32::from(dress.stripes), dress.angle, f32::from(dress.pattern), number];
                    let all = [a, b, c, dress.shorts, dress.socks, dress.boots, dress.skin, dress.hair, dress.ink, cut];
                    gl.uniform_4_f32_slice(program.at("wear"), all.as_flattened());
                    fine = frame.eye.len(figure::HEAD, own.at, 30.0) > frame.quality.detail();
                }
                let Doll { shape, ends } = &self.dolls[usize::from(fine)];
                let style = usize::from(own.dress.style).min(ends.len() - 2);
                shape.part(gl, 0, ends[0]);
                shape.part(gl, ends[style], ends[style + 1]);
            }
            program.whole(gl, "rig", 0);
        }
    }

    /// La hierba de cerca, brizna a brizna. No tiene malla: la inventa la tarjeta.
    unsafe fn lawn(&self, gl: &glow::Context, program: &Program, frame: &Frame) {
        let ((side, gap), place) = (frame.quality.grass(), frame.eye.place());
        if side == 0 || frame.ground.kind != 1 || frame.ground.texture < 0.2 || !frame.low() || place[2] > 260.0 {
            return;
        }
        let place = egui::vec2(place[0], place[1]);
        let ahead = (frame.eye.camera - place).normalized();
        let middle = place + ahead * side as f32 * gap * 0.42;
        // SAFETY: quien llama responde del contexto.
        unsafe {
            program.whole(gl, "grass", 1);
            program.floats(gl, "lawn", &[middle.x, middle.y, side as f32, gap]);
            gl.bind_vertex_array(Some(self.empty));
            gl.draw_arrays_instanced(glow::TRIANGLES, 0, 3, side * side);
            program.whole(gl, "grass", 0);
        }
    }

    /// Todo lo que hace sombra. Con el programa y la vista ya puestos.
    unsafe fn bodies(&self, gl: &glow::Context, program: &Program, frame: &Frame, shaded: bool) {
        let still = |matrix: Matrix| (matrix, matrix);
        // SAFETY: quien llama responde del contexto.
        unsafe {
            let stand = |(now, past): (Matrix, Matrix)| {
                program.matrix(gl, "model", &now);
                program.matrix(gl, "past", &past);
            };
            stand(still(SAME));
            program.whole(gl, "crowd", 0);
            program.whole(gl, "rig", 0);
            program.whole(gl, "grass", 0);
            program.whole(gl, "kitCount", 0);
            if let Some(Built { shape, ends, set, .. }) = &self.set {
                gl.bind_vertex_array(Some(shape.array));
                gl.draw_arrays(glow::TRIANGLES, 0, ends[if shaded { 1 + usize::from(around(frame, set)) } else { 0 }]);
            }
            self.loose.draw(gl);
            self.figures(gl, program, frame, shaded);
            let before = self.before.as_ref();
            for puck in &frame.pucks {
                let past = before.and_then(|(_, before, _)| before.pucks.get(&puck.id)).copied();
                // Un salto así es un saque, no alguien que corre.
                let past = past.filter(|past| (*past - puck.at).length() < 60.0).unwrap_or(puck.at);
                stand((standing(puck, puck.at), standing(puck, past)));
                if shaded {
                    program.floats(gl, "own", &[puck.at.x, puck.at.y, puck.radius, puck.angle]);
                    gl.uniform_4_f32_slice(program.at("kit"), puck.colors.as_flattened());
                    program.whole(gl, "kitCount", i32::from(puck.stripes));
                    program.floats(gl, "lit", &[f32::from(u8::from(puck.lit))]);
                }
                self.puck.draw(gl);
            }
            if let Some(ball) = &frame.ball {
                let now = rolling(ball);
                let past = before.map(|(_, _, past)| *past).filter(|past| (past[3] - now[3]).abs() < 90.0);
                stand((now, past.unwrap_or(now)));
                if shaded {
                    program.whole(gl, "kitCount", 0);
                    program.floats(gl, "kit", &ball.color);
                    let turn: Vec<f32> = (0..3).flat_map(|i| (0..3).map(move |j| ball.turn[j][i])).collect();
                    gl.uniform_matrix_3_f32_slice(program.at("spin"), true, &turn);
                }
                self.ball.draw(gl);
            }
            stand(still(SAME));
        }
    }

    unsafe fn cast(&self, gl: &glow::Context, frame: &Frame, lights: &Lights) {
        let Some(shadows) = self.shadows else { return };
        let [_, _, casts] = frame.quality.shadow();
        // SAFETY: quien llama responde del contexto.
        unsafe {
            gl.use_program(Some(self.shadow.program));
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(self.shade));
            gl.draw_buffers(&[glow::NONE]);
            let (texture, side) = shadows;
            gl.viewport(0, 0, side, side);
            gl.enable(glow::POLYGON_OFFSET_FILL);
            gl.polygon_offset(2.0, 4.0);
            for i in 0..casts {
                gl.framebuffer_texture_layer(glow::FRAMEBUFFER, glow::DEPTH_ATTACHMENT, Some(texture), 0, i);
                gl.clear(glow::DEPTH_BUFFER_BIT);
                if lights.color[i as usize][0] > 0.0 && frame.shadows > 0.0 {
                    self.shadow.matrix(gl, "view", &lights.aim[i as usize]);
                    self.shadow.matrix(gl, "before", &SAME);
                    self.shadow.floats(gl, "time", &[frame.time]);
                    self.bodies(gl, &self.shadow, frame, false);
                }
            }
            gl.disable(glow::POLYGON_OFFSET_FILL);
        }
    }

    unsafe fn scene(&self, gl: &glow::Context, frame: &Frame, lights: &Lights, view: &Matrix, size: [i32; 2]) {
        let (Some(Built { set, .. }), Some((shadows, _))) = (&self.set, self.shadows) else { return };
        let (program, ground) = (&self.scene, &frame.ground);
        // SAFETY: quien llama responde del contexto.
        unsafe {
            gl.use_program(Some(program.program));
            program.matrix(gl, "view", view);
            program.matrix(gl, "before", self.before.as_ref().map_or(view, |(past, _, _)| past));
            program.floats(gl, "eye", &frame.eye.place());
            program.floats(gl, "screen", &size.map(|side| side as f32));
            for (name, value) in [
                ("time", frame.time),
                ("night", frame.night),
                ("shade", frame.shadows),
                ("reach", lights.reach),
                // Con techo hay luz también para la grada, y desde fuera se quiere ver entera.
                (
                    "stand",
                    if frame.whole {
                        0.6
                    } else if frame.venue == Venue::Original {
                        0.2
                    } else {
                        0.42
                    },
                ),
                ("haze", f32::from(u8::from(frame.low()))),
                ("party", f32::from(u8::from(frame.cheer[0] < 4.0))),
            ] {
                program.floats(gl, name, &[value]);
            }
            let [_, taps, casts] = frame.quality.shadow();
            program.whole(gl, "taps", taps);
            program.whole(gl, "casts", casts);
            program.floats(gl, "cheer", &frame.cheer);
            program.matrix(gl, "lamps", lights.aim.as_flattened());
            gl.uniform_3_f32_slice(program.at("lampAt"), lights.at.as_flattened());
            gl.uniform_3_f32_slice(program.at("lampLight"), lights.color.as_flattened());
            program.floats(gl, "field", &[set.field.x, set.field.y]);
            program.floats(gl, "bounds", &[set.bounds.x, set.bounds.y]);
            program.floats(gl, "inside", &ground.inside);
            program.floats(gl, "around", &ground.around);
            program.floats(gl, "turf", &[ground.stripes, ground.stripe, ground.texture, ground.corner]);
            program.whole(gl, "floorKind", ground.kind);
            gl.uniform_4_f32_slice(program.at("teams"), frame.teams.map(linear).as_flattened());
            let round = frame.ball.iter().map(|ball| [ball.at.x, ball.at.y, ball.radius * 0.55, ball.radius * 1.4]);
            let discs = frame.pucks.iter().map(|puck| [puck.at.x, puck.at.y, puck.radius, puck.height]);
            let feet = frame.figures.iter().map(|own| [own.at.x, own.at.y, 5.0, 14.0]);
            let discs: Vec<[f32; 4]> = round.chain(discs).chain(feet).take(DISCS).collect();
            program.whole(gl, "discCount", discs.len() as i32);
            if !discs.is_empty() {
                gl.uniform_4_f32_slice(program.at("discs"), discs.as_flattened());
            }
            for (unit, name, target, texture) in
                [(0, "shadows", glow::TEXTURE_2D_ARRAY, shadows), (1, "letters", glow::TEXTURE_2D, self.letters)]
            {
                gl.active_texture(glow::TEXTURE0 + unit);
                gl.bind_texture(target, Some(texture));
                program.whole(gl, name, unit as i32);
            }
            self.bodies(gl, program, frame, true);
            self.lawn(gl, program, frame);
            program.whole(gl, "crowd", 1);
            program.whole(gl, "kitCount", 0);
            gl.bind_vertex_array(Some(self.crowd.array));
            // Sin sombras es que se busca ir deprisa: media grada.
            let share = if frame.shadows > 0.0 { frame.quality.crowd() } else { 0.5 };
            let fans = if around(frame, set) { self.fans[1] } else { (self.fans[0] as f32 * share) as i32 };
            // De lejos una cabeza son cuatro puntos: no hace falta que sea redonda.
            let near = frame.low() && frame.quality != Quality::Low;
            let (from, to) = if near { (self.simple, self.crowd.count) } else { (0, self.simple) };
            if CROWDED.load(Ordering::Relaxed) {
                gl.draw_arrays_instanced(glow::TRIANGLES, from, to - from, fans);
            }
            program.whole(gl, "crowd", 0);
            // Lo que brilla se suma al color y no cambia lo lejos que está nada.
            gl.enable(glow::BLEND);
            gl.blend_func(glow::ONE, glow::ONE);
            gl.depth_mask(false);
            if frame.neural.is_some() {
                gl.color_mask_draw_buffer(1, false, false, false, false);
                gl.color_mask_draw_buffer(2, false, false, false, false);
            }
            self.bright.draw(gl);
            gl.color_mask(true, true, true, true);
            gl.depth_mask(true);
            gl.disable(glow::BLEND);
        }
    }

    /// Una pasada por toda la imagen.
    unsafe fn pass(&self, gl: &glow::Context, program: &Program, inputs: &[(&str, u32, glow::Texture)]) {
        // SAFETY: quien llama responde del contexto.
        unsafe {
            gl.use_program(Some(program.program));
            for (unit, (name, target, texture)) in (0..).zip(inputs) {
                gl.active_texture(glow::TEXTURE0 + unit);
                gl.bind_texture(*target, Some(*texture));
                program.whole(gl, name, unit as i32);
            }
            gl.bind_vertex_array(Some(self.empty));
        }
    }

    unsafe fn draw(
        &mut self,
        gl: &glow::Context,
        info: &egui::PaintCallbackInfo,
        frame: &Frame,
    ) -> Result<(), Failure> {
        let port = info.viewport_in_pixels();
        let full = [port.width_px, port.height_px];
        if full.iter().any(|side| *side < 64) {
            return Ok(());
        }
        // DLSS 5 trabaja con la imagen entera.
        let share = if frame.neural.is_some() { 1.0 } else { frame.quality.share() };
        let share = if old() { share * 0.75 } else { share };
        let size = full.map(|side| ((side as f32 * share).round() as i32).max(64));
        let shot = Shot { size, samples: frame.quality.samples().min(self.most), whole: frame.neural.is_some() };
        let screen = info.viewport;
        // SAFETY: quien llama responde del contexto.
        unsafe {
            let home = gl.get_parameter_framebuffer(glow::DRAW_FRAMEBUFFER_BINDING);
            self.furnish(gl, frame)?;
            self.shades(gl, frame.quality.shadow()[0])?;
            let mut fresh = self.before.is_none();
            if self.targets.as_ref().is_none_or(|targets| targets.shot != shot) {
                if let Some(old) = self.targets.take() {
                    old.drop(gl);
                }
                self.targets = Some(Targets::new(gl, shot)?);
                fresh = true;
            }
            self.loose.fill(gl, &frame.loose.0);
            self.glow.clear();
            self.glow.extend_from_slice(&frame.bright.0);
            if frame.low()
                && frame.night > 0.5
                && let Some(built) = &self.set
            {
                self.glow.extend(beams(&built.set.lamps, frame.eye.place()).0);
            }
            self.bright.fill(gl, &self.glow);
            let shared = match frame.neural {
                Some((style, force)) => self.neural.images(gl, Wish { size, style, force }),
                None => {
                    if neural::state() == State::On {
                        self.neural.close(gl);
                    }
                    self.neural.retry();
                    None
                }
            };
            let (Some(Built { set, .. }), Some(targets)) = (&self.set, &self.targets) else { return Ok(()) };
            let lights = Lights::new(frame, set, screen);
            let view = frame.eye.matrix(screen);

            gl.disable(glow::SCISSOR_TEST);
            gl.disable(glow::BLEND);
            gl.disable(glow::CULL_FACE);
            gl.enable(glow::DEPTH_TEST);
            gl.depth_func(glow::LEQUAL);
            gl.depth_mask(true);
            gl.color_mask(true, true, true, true);
            self.cast(gl, frame, &lights);
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(targets.rough));
            gl.viewport(0, 0, size[0], size[1]);
            gl.clear_buffer_f32_slice(glow::COLOR, 0, &[0.004, 0.005, 0.009, 1.0]);
            if shot.whole {
                gl.clear_buffer_f32_slice(glow::COLOR, 1, &[0.0; 4]);
                gl.clear_buffer_f32_slice(glow::COLOR, 2, &[1.0; 4]);
            }
            gl.clear_buffer_f32_slice(glow::DEPTH, 0, &[1.0]);
            if frame.low() {
                gl.disable(glow::DEPTH_TEST);
                gl.use_program(Some(self.sky.program));
                self.sky.matrix(gl, "view", &view);
                self.sky.floats(gl, "time", &[frame.time]);
                self.sky.floats(gl, "night", &[frame.night]);
                gl.bind_vertex_array(Some(self.empty));
                gl.draw_arrays(glow::TRIANGLES, 0, 3);
                gl.enable(glow::DEPTH_TEST);
            }
            self.scene(gl, frame, &lights, &view, size);
            gl.disable(glow::DEPTH_TEST);

            // De varias muestras por punto a una.
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(targets.plain));
            let slots = [glow::COLOR_ATTACHMENT0, glow::COLOR_ATTACHMENT1, glow::COLOR_ATTACHMENT2];
            let extra = shared.map(|[_, depth, motion, _]| [motion, depth]);
            for (slot, i) in slots[1..].iter().zip(0..) {
                let texture = extra.map(|extra| extra[i]);
                gl.framebuffer_texture_2d(glow::FRAMEBUFFER, *slot, glow::TEXTURE_2D, texture, 0);
            }
            gl.draw_buffers(if extra.is_some() { &slots } else { &slots[..1] });
            let many = many();
            let inputs: Vec<_> = ["color", "motion", "depth"].into_iter().zip(&targets.samples).collect();
            let inputs: Vec<_> = inputs.into_iter().map(|(name, texture)| (name, many, *texture)).collect();
            self.pass(gl, &self.resolve, &inputs);
            self.resolve.whole(gl, "count", shot.samples);
            self.resolve.whole(gl, "whole", i32::from(shot.whole));
            // Cada lector en su sitio: dos de distinta clase en el mismo no valen.
            self.resolve.whole(gl, "motion", 1);
            self.resolve.whole(gl, "depth", 2);
            gl.draw_arrays(glow::TRIANGLES, 0, 3);
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, Some(targets.light));
            gl.generate_mipmap(glow::TEXTURE_2D);

            // El acabado: exposición, resplandor y color de pantalla.
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(targets.finish));
            let into = shared.map_or(targets.done, |[color, ..]| color);
            gl.framebuffer_texture_2d(glow::FRAMEBUFFER, glow::COLOR_ATTACHMENT0, glow::TEXTURE_2D, Some(into), 0);
            self.pass(gl, &self.finish, &[("light", glow::TEXTURE_2D, targets.light)]);
            self.finish.floats(gl, "expose", &[0.44 + frame.night * 0.24]);
            self.finish.floats(gl, "veil", &[0.12 + frame.night * 0.3]);
            gl.draw_arrays(glow::TRIANGLES, 0, 3);

            let done = match shared {
                Some([color, _, _, out]) => {
                    gl.bind_framebuffer(glow::FRAMEBUFFER, None);
                    if self.neural.run(gl, fresh) { out } else { color }
                }
                None => targets.done,
            };
            gl.bind_framebuffer(glow::FRAMEBUFFER, home);
            gl.viewport(port.left_px, port.from_bottom_px, port.width_px, port.height_px);
            self.pass(gl, &self.copy, &[("picture", glow::TEXTURE_2D, done)]);
            self.copy.floats(gl, "crisp", &[if share < 1.0 { 0.45 } else { 0.0 }]);
            gl.draw_arrays(glow::TRIANGLES, 0, 3);
            gl.bind_vertex_array(None);
            gl.active_texture(glow::TEXTURE0);

            let mut before = Before::default();
            if shot.whole {
                before.pucks = frame.pucks.iter().map(|puck| (puck.id, puck.at)).collect();
                before.figures = frame.figures.iter().map(|own| (own.id, (own.at, own.bones))).collect();
            }
            self.before = Some((view, before, frame.ball.as_ref().map_or(SAME, rolling)));
        }
        Ok(())
    }
}

/// Se ve el estadio por los cuatro lados: desde fuera, o desde dentro del campo.
fn around(frame: &Frame, set: &Set) -> bool {
    let [x, y, z] = frame.eye.place();
    frame.whole || frame.low() && z < 260.0 && x.abs() < set.bounds.x + 30.0 && y.abs() < set.bounds.y + 30.0
}

static BROKEN: AtomicBool = AtomicBool::new(false);
static OLD: AtomicBool = AtomicBool::new(false);
/// Si la tarjeta puede repetir a la gente de la grada. Las más antiguas la dejan vacía.
static CROWDED: AtomicBool = AtomicBool::new(true);

/// Lo que da de sí el OpenGL que se ha abierto.
pub fn fit(version: (u32, u32), many: bool) {
    OLD.store(version < (3, 3), Ordering::Relaxed);
    CROWDED.store(many, Ordering::Relaxed);
    BROKEN.store(version < (3, 1), Ordering::Relaxed);
}

/// Una gráfica de hace años: el estadio va con lo justo.
pub fn old() -> bool {
    OLD.load(Ordering::Relaxed)
}

fn many() -> u32 {
    if old() { glow::TEXTURE_2D } else { glow::TEXTURE_2D_MULTISAMPLE }
}

/// Esta tarjeta no puede con el estadio: se juega con la vista de siempre.
pub fn broken() -> bool {
    BROKEN.load(Ordering::Relaxed)
}

/// Lo llama la interfaz cuando le toca, con su contexto abierto.
pub fn draw(info: &egui::PaintCallbackInfo, gl: &glow::Context, frame: &Frame) {
    let mut engine = ENGINE.lock().unwrap_or_else(PoisonError::into_inner);
    if broken() {
        return;
    }
    // SAFETY: egui llama desde el hilo de dibujo, con el contexto abierto. El motor solo se toca aquí y en `tidy`.
    let done = unsafe {
        if engine.is_none() {
            match Engine::new(gl) {
                Ok(made) => *engine = Some(made),
                Err(error) => {
                    BROKEN.store(true, Ordering::Relaxed);
                    eprintln!("estadio: {error}");
                    return;
                }
            }
        }
        let Some(engine) = engine.as_mut() else { return };
        engine.used = Instant::now();
        engine.draw(gl, info, frame)
    };
    if let Err(error) = done {
        BROKEN.store(true, Ordering::Relaxed);
        eprintln!("estadio: {error}");
    }
}

/// Suelta el motor si hace rato que no se usa: son cientos de megas de la tarjeta.
pub fn tidy(gl: &glow::Context, now: bool) {
    let mut engine = ENGINE.lock().unwrap_or_else(PoisonError::into_inner);
    if engine.as_ref().is_some_and(|engine| now || engine.used.elapsed() > IDLE)
        && let Some(engine) = engine.take()
    {
        // SAFETY: lo llama el hilo de dibujo con el contexto abierto.
        unsafe { engine.drop(gl) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_codigo_para_graficas_antiguas_no_lleva_nada_nuevo() {
        let (text, outputs) = older(include_str!("resolve.frag"));
        assert_eq!(outputs, [(0, "light"), (1, "moved"), (2, "far")]);
        assert!(text.contains("uniform sampler2D color") && text.contains("\nout vec4 light;"));
        let (text, outputs) = older(include_str!("scene.vert"));
        assert!(outputs.is_empty() && INPUTS.iter().all(|name| text.contains(&format!(" {name};"))));
        for file in [include_str!("scene.vert"), include_str!("scene.frag"), include_str!("sky.frag")] {
            assert!(!older(file).0.contains("layout"));
        }
    }
}
