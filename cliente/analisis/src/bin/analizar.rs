//! Analiza replays sin ventana:
//!   analizar <replay.hbr2>...                      resumen de cada partida
//!   analizar --comparar <carpeta> <replay.hbr2>... comprueba que coinciden con `arbitro/analisis.mjs`

use std::{
    env, fs,
    ops::ControlFlow,
    path::{Path, PathBuf},
    process::ExitCode,
    time::Instant,
};

use analisis::{
    evolution::Entry,
    extract::extract,
    report::{differences, evolution_report, report},
    summary::Summary,
};
use nucleo::stadium::Team;
use serde_json::Value;

fn main() -> ExitCode {
    let mut args: Vec<PathBuf> = env::args_os().skip(1).map(PathBuf::from).collect();
    let folder = (args.len() >= 2 && args[0].as_os_str() == "--comparar").then(|| {
        args.remove(0);
        args.remove(0)
    });
    if args.is_empty() {
        eprintln!("Uso: analizar [--comparar <carpeta>] <replay.hbr2>...");
        return ExitCode::FAILURE;
    }
    let start = Instant::now();
    let failures = match folder {
        Some(folder) => compare_all(&args, &folder),
        None => {
            args.iter().filter(|file| show(file).map_err(|e| eprintln!("{}: {e}", file.display())).is_err()).count()
        }
    };
    println!("{} replays en {:.1} s", args.len(), start.elapsed().as_secs_f64());
    if failures == 0 { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}

fn show(file: &Path) -> Result<(), String> {
    let bytes = fs::read(file).map_err(|e| e.to_string())?;
    let start = Instant::now();
    let matches = extract(&bytes, |_| ControlFlow::Continue(())).map_err(|e| e.to_string())?;
    let summary = Summary::of(&matches);
    println!("{} ({} ms)", file.display(), start.elapsed().as_millis());
    for game in &summary.matches {
        let printable = |text: &str| text.replace(char::is_control, " ");
        println!("  {} · {} min · {}-{}", printable(&game.stadium), game.minutes, game.red, game.blue);
        let Some(players) = &game.players else {
            println!("    Sin estadísticas: el mapa no tiene un único balón");
            continue;
        };
        for p in players {
            let or_dash = |value: Option<u32>| value.map_or("-".into(), |value| value.to_string());
            println!(
                "    {} {:<25} {:>5.1} min  {} goles  {} asist.  {} tiros  {} pases  {} pérdidas  {} atajadas",
                if p.team == Team::Red { "rojo" } else { "azul" },
                printable(&p.name),
                p.minutes,
                p.goals,
                p.assists,
                or_dash(p.shots),
                p.passes,
                p.losses,
                or_dash(p.saves)
            );
        }
    }
    Ok(())
}

fn compare_all(files: &[PathBuf], folder: &Path) -> usize {
    let mut failures = 0;
    let mut check = |name: &str, own: &Value| {
        let expected = fs::read_to_string(folder.join(name)).map_err(|e| e.to_string());
        let expected = expected.and_then(|text| serde_json::from_str(&text).map_err(|e| e.to_string()));
        let problems = match expected {
            Ok(expected) => differences(own, &expected),
            Err(error) => vec![format!(": {error}")],
        };
        problems.iter().for_each(|problem| println!("{name}{problem}"));
        failures += problems.len();
    };
    let (mut summaries, mut games, mut events) = (Vec::new(), 0, 0);
    for file in files {
        let own = report(&fs::read(file).unwrap_or_default());
        let name = file.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        check(&format!("{name}.json"), &own);
        let matches = own["matches"].as_array().map(Vec::as_slice).unwrap_or_default();
        games += matches.len();
        events += matches.iter().filter_map(|m| m["stats"]["events"].as_array()).map(Vec::len).sum::<usize>();
        summaries.extend(Summary::from_json(&own["summary"]).map(|summary| (name, summary)));
    }
    let entries: Vec<_> =
        (0..).zip(&summaries).map(|(date, (name, summary))| Entry { id: name, date, summary }).collect();
    let evolution = evolution_report(&entries);
    check("evolucion.json", &evolution);
    let nicks = evolution.as_object().map_or(0, serde_json::Map::len);
    println!("{failures} diferencias: {games} partidas, {events} jugadas y la evolución de {nicks} nicks");
    failures
}
