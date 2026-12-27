//! Reproduce replays sin ventana:
//!   reproducir <replay.hbr2>...                      resumen de cada partida
//!   reproducir --comparar <huellas> <replay.hbr2>... comprueba que coinciden con node-haxball

use std::{
    env, fs,
    path::{Path, PathBuf},
    process::ExitCode,
    time::Instant,
};

use nucleo::{room::Observer, stadium::Team};
use replays::{Replay, reference};

fn main() -> ExitCode {
    let mut args: Vec<PathBuf> = env::args_os().skip(1).map(PathBuf::from).collect();
    let fingerprints = (args.len() >= 2 && args[0].as_os_str() == "--comparar").then(|| {
        args.remove(0);
        args.remove(0)
    });
    if args.is_empty() {
        eprintln!("Uso: reproducir [--comparar <carpeta de huellas>] <replay.hbr2>...");
        return ExitCode::FAILURE;
    }
    let mut failures = 0;
    let mut total = reference::Checked::default();
    for file in &args {
        let result = match &fingerprints {
            Some(folder) => compare(file, folder).map(|checked| {
                total.frames += checked.frames;
                total.checksums += checked.checksums;
                total.goals += checked.goals;
            }),
            None => summarize(file),
        };
        if let Err(error) = result {
            eprintln!("{}: {error}", file.display());
            failures += 1;
        }
    }
    if fingerprints.is_some() {
        println!(
            "{} de {} replays iguales: {} fotogramas, {} sumas de control y {} goles",
            args.len() - failures,
            args.len(),
            total.frames,
            total.checksums,
            total.goals
        );
    }
    if failures == 0 { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}

fn open(file: &Path) -> Result<Replay, String> {
    Replay::open(&fs::read(file).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
}

fn compare(file: &Path, folder: &Path) -> Result<reference::Checked, String> {
    let fingerprint = folder.join(file.with_extension("huella").file_name().ok_or("no es un archivo")?);
    reference::compare(open(file)?, &fs::read(fingerprint).map_err(|e| format!("sin huella: {e}"))?)
}

/// Apunta cada partida según ocurre.
#[derive(Default)]
struct Notes {
    started: bool,
    scorer: Option<Team>,
    winner: Option<Team>,
}
impl Observer for Notes {
    fn game_started(&mut self) {
        self.started = true;
    }
    fn goal(&mut self, scorer: Team) {
        self.scorer = Some(scorer);
    }
    fn game_won(&mut self, winner: Team) {
        self.winner = Some(winner);
    }
}

fn summarize(file: &Path) -> Result<(), String> {
    let start = Instant::now();
    let mut replay = open(file)?;
    println!("{}", file.display());
    println!("  Duración {}", clock(f64::from(replay.total_frames()) / 60.0));
    if replay.room().game.is_some() {
        print_stadium(&replay);
    }
    loop {
        let mut notes = Notes::default();
        if !replay.step(&mut notes) {
            break;
        }
        if notes.started {
            print_stadium(&replay);
        }
        let Some(game) = &replay.room().game else { continue };
        let score = format!("{}-{}", game.red, game.blue);
        if let Some(scorer) = notes.scorer {
            println!("    {} gol del {} ({score})", clock(game.time), name(scorer));
        }
        if let Some(winner) = notes.winner {
            println!("    {} gana el {} ({score})", clock(game.time), name(winner));
        }
    }
    let checks = replay.checks();
    println!("  Sumas del anfitrión: {} iguales y {} distintas", checks.equal, checks.wrong.len());
    if let Some((frame, own, host)) = checks.wrong.first() {
        println!("    La primera, en el fotograma {frame}: {own:08x} aquí y {host:08x} allí");
    }
    println!("  Simulado en {} ms", start.elapsed().as_millis());
    Ok(())
}

fn print_stadium(replay: &Replay) {
    let name = replay.room().stadium.name.as_ref().map(ToString::to_string).unwrap_or_default();
    println!("  Partida en {}", name.replace(char::is_control, " "));
}

fn clock(seconds: f64) -> String {
    format!("{:02}:{:02}", seconds as u64 / 60, seconds as u64 % 60)
}

fn name(team: Team) -> &'static str {
    match team {
        Team::Red => "rojo",
        Team::Blue => "azul",
        Team::Spectators => "nadie",
    }
}
