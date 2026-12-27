//! Compara la lectura de mapas con la de node-haxball (`arbitro/mapas.mjs`).

use std::fmt::Write;

use nucleo::{
    bytes::{Reader, Writer},
    hbs,
    stadium::Stadium,
};

fn bytes(stadium: &Stadium) -> String {
    let mut w = Writer::default();
    stadium.write(&mut w);
    w.into_bytes().iter().fold(String::new(), |mut text, byte| {
        write!(text, "{byte:02x}").unwrap();
        text
    })
}

/// Los 82 del repositorio, o los del archivo de `MAPAS`.
fn maps() -> String {
    match std::env::var_os("MAPAS") {
        Some(file) => std::fs::read_to_string(file).unwrap(),
        None => include_str!("../../pruebas/mapas.txt").into(),
    }
}

#[test]
fn entiende_los_mapas_igual_que_node_haxball() {
    let maps = maps();
    let mut lines = maps.lines();
    let mut count = 0;
    while let (Some(text), Some(expected)) = (lines.next(), lines.next()) {
        let stadium = hbs::parse(text).unwrap_or_else(|e| panic!("{e}\n{text}"));
        // Se compara el mapa y no sus bytes: un color ilegible o el signo de un número que no
        // existe se pueden escribir de dos formas que significan lo mismo.
        let expected: Vec<_> = (0..expected.len()).step_by(2).map(|i| &expected[i..i + 2]).collect();
        let expected: Vec<_> = expected.iter().map(|byte| u8::from_str_radix(byte, 16).unwrap()).collect();
        let expected = bytes(&Stadium::read(&mut Reader::new(&expected)).unwrap());
        let same_nan = |bytes: String| bytes.replace("fff8000000000000", "7ff8000000000000");
        assert_eq!(same_nan(bytes(&stadium)), same_nan(expected), "{text}");
        let mut copy = hbs::parse(&hbs::export(&stadium)).unwrap();
        for (copy, original) in copy.planes.iter_mut().zip(&stadium.planes) {
            // Al leer una pared se vuelve a ajustar su dirección, y puede cambiar el último bit.
            let gap = copy.normal - original.normal;
            if gap.x.abs() < 1e-15 && gap.y.abs() < 1e-15 {
                copy.normal = original.normal;
            }
        }
        assert_eq!(same_nan(bytes(&copy)), same_nan(bytes(&stadium)), "{text}");
        count += 1;
    }
    assert!(count >= 82, "{count}");
}

#[test]
fn un_archivo_danado_no_cierra_el_programa() {
    let maps = maps();
    let mut seed = 3u32;
    let mut random = move |limit: usize| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 8) as usize % limit
    };
    let mut accepted = 0;
    for text in maps.lines().step_by(2).take(82) {
        for _ in 0..100 {
            let mut damaged = text.as_bytes().to_vec();
            for _ in 0..=random(3) {
                let at = random(damaged.len());
                damaged[at] = b"0123456789-.,:[]{}\"'aeu\\/*"[random(26)];
            }
            if let Ok(stadium) = hbs::parse(&String::from_utf8_lossy(&damaged)) {
                accepted += 1;
                let mut w = Writer::default();
                stadium.write(&mut w);
                assert!(Stadium::read(&mut Reader::new(&w.into_bytes())).is_ok());
            }
        }
    }
    assert!(accepted > 100, "{accepted}");
}
