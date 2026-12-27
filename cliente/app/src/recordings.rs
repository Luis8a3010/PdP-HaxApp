//! Guarda las grabaciones en `Documentos\HaxBall`.

use std::{
    fs::{self, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
    thread::{self, JoinHandle},
};

use red::sync::Recording;

use crate::system;

/// Una partida automática más corta suele ser un reinicio.
const SHORTEST: u32 = 30;

pub fn folder() -> PathBuf {
    dirs::document_dir().unwrap_or_else(std::env::temp_dir).join("HaxBall")
}

/// Enseña la carpeta de las grabaciones.
pub fn open_folder() {
    show_folder(&folder());
}

/// Abre una carpeta en el Explorador.
pub fn show_folder(folder: &Path) {
    if fs::create_dir_all(folder).is_ok() {
        let _ = std::process::Command::new("explorer").arg(folder).spawn();
    }
}

/// Grabaciones que se están escribiendo.
pub struct Saving {
    folder: PathBuf,
    threads: Vec<JoinHandle<io::Result<String>>>,
}

impl Saving {
    pub fn new(folder: PathBuf) -> Self {
        Self { folder, threads: Vec::new() }
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// Comprime y guarda en otro hilo, para no frenar el dibujo.
    pub fn save(&mut self, recording: Recording, room: &str) {
        if recording.seconds() < SHORTEST && !recording.by_hand {
            return;
        }
        let name = format!("{} {}", system::timestamp(), safe_name(room));
        let folder = self.folder.clone();
        self.threads.push(thread::spawn(move || write(&folder, name.trim(), "hbr2", &recording.into_file())));
    }

    /// Lo que ha terminado: el nombre del archivo, o el fallo.
    pub fn finished(&mut self) -> Vec<io::Result<String>> {
        let done = self.threads.extract_if(.., |thread| thread.is_finished());
        done.map(|thread| thread.join().unwrap_or_else(|_| Err(io::Error::other("fallo al guardar")))).collect()
    }

    /// Espera a que todo esté en el disco.
    pub fn wait(&mut self) {
        self.threads.drain(..).for_each(|thread| drop(thread.join()));
    }
}

/// Apunta un fallo en `diagnostico.txt`, sin dejar que el archivo crezca para siempre.
pub fn log(folder: &Path, text: &str) -> io::Result<()> {
    const MAX: u64 = 256 << 10;
    fs::create_dir_all(folder)?;
    let path = folder.join("diagnostico.txt");
    let full = fs::metadata(&path).is_ok_and(|data| data.len() > MAX);
    let mut file = OpenOptions::new().create(true).write(true).append(!full).truncate(full).open(path)?;
    writeln!(file, "{}\n{text}", system::timestamp())
}

/// El nombre de la sala lo elige otra persona: fuera lo que Windows no admite en un archivo.
pub fn safe_name(room: &str) -> String {
    let kept: String = room.chars().map(|c| if c.is_alphanumeric() || " -_+".contains(c) { c } else { ' ' }).collect();
    kept.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(40).collect()
}

/// Guarda un archivo nuevo sin pisar ninguno. Devuelve su nombre.
pub fn write(folder: &Path, name: &str, extension: &str, bytes: &[u8]) -> io::Result<String> {
    fs::create_dir_all(folder)?;
    for copy in 1..100 {
        let name = if copy == 1 { format!("{name}.{extension}") } else { format!("{name} ({copy}).{extension}") };
        match OpenOptions::new().write(true).create_new(true).open(folder.join(&name)) {
            Ok(mut file) => return file.write_all(bytes).map(|()| name),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
    Err(io::ErrorKind::AlreadyExists.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_nombre_de_la_sala_no_puede_salir_de_la_carpeta() {
        assert_eq!(safe_name(r"..\..\Windows: <x11> 🦠 | RS ñ"), "Windows x11 RS ñ");
        assert_eq!(safe_name("🙂"), "");
        assert_eq!(safe_name(&"a".repeat(99)).len(), 40);
    }

    #[test]
    fn nunca_pisa_un_archivo() {
        let folder = std::env::temp_dir().join(format!("haxball-prueba-{}", std::process::id()));
        let names = [(); 2].map(|()| write(&folder, "partida", "hbr2", b"x").unwrap());
        fs::remove_dir_all(&folder).unwrap();
        assert_eq!(names, ["partida.hbr2", "partida (2).hbr2"]);
    }

    #[test]
    fn el_diagnostico_se_acumula_pero_no_crece_sin_fin() {
        let folder = std::env::temp_dir().join(format!("haxball-diagnostico-{}", std::process::id()));
        let read = || fs::read_to_string(folder.join("diagnostico.txt")).unwrap();
        log(&folder, "uno").unwrap();
        log(&folder, "dos").unwrap();
        let both = read();
        log(&folder, &"x".repeat(300 << 10)).unwrap();
        log(&folder, "tres").unwrap();
        let last = read();
        fs::remove_dir_all(&folder).unwrap();
        assert!(both.contains("uno") && both.contains("dos"));
        assert!(last.contains("tres") && last.len() < 100);
    }

    #[test]
    fn la_hora_tiene_la_forma_esperada() {
        let time = system::timestamp();
        assert_eq!((time.len(), &time[4..5], &time[13..14]), (19, "-", "h"));
    }
}
