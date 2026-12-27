//! Compara partidas inventadas con lo que calculó node-haxball (`arbitro/huellas.mjs`).

use std::{fs, path::Path};

use replays::{Replay, reference};

fn scenes() -> Vec<std::path::PathBuf> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../pruebas");
    let mut files: Vec<_> = fs::read_dir(folder).unwrap().map(|f| f.unwrap().path()).collect();
    files.retain(|f| f.extension().is_some_and(|e| e == "hbr2"));
    files.sort();
    files
}

#[test]
fn coincide_con_node_haxball_en_los_mapas_oficiales_y_en_los_propios() {
    let files = scenes();
    assert_eq!(files.len(), 13);
    for file in files {
        let expected = fs::read(file.with_extension("huella")).unwrap();
        let replay = Replay::open(&fs::read(&file).unwrap()).unwrap();
        if let Err(difference) = reference::compare(replay, &expected) {
            panic!("{}: {difference}", file.display());
        }
    }
}

#[test]
fn detecta_una_diferencia_minima() {
    let file = &scenes()[0];
    let mut expected = fs::read(file.with_extension("huella")).unwrap();
    expected[4 * 1000] ^= 1;
    let replay = Replay::open(&fs::read(file).unwrap()).unwrap();
    let difference = reference::compare(replay, &expected).unwrap_err();
    assert!(difference.contains("fotograma 1000"), "{difference}");
}

#[test]
fn rechaza_lo_que_no_es_un_replay() {
    let bytes = fs::read(&scenes()[0]).unwrap();
    let error = |bytes: &[u8]| Replay::open(bytes).err().unwrap().to_string();
    assert_eq!(error(b""), "No es un replay válido");
    assert_eq!(error(b"HBR2"), "No es un replay válido");
    assert_eq!(error(&bytes[..bytes.len() / 2]), "No es un replay válido");
    let mut version = bytes.clone();
    version[7] = 9;
    assert_eq!(error(&version), "Versión de replay no compatible");
    let mut long = bytes;
    long[8] = 0xff;
    assert_eq!(error(&long), "El replay es demasiado largo");
}

/// Un archivo dañado puede dar error o una partida absurda, pero nunca un cierre.
#[test]
fn un_replay_danado_no_cierra_el_programa() {
    let mut seed = 7u32;
    let mut random = move |limit: usize| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 8) as usize % limit
    };
    let mut opened = 0;
    for file in scenes() {
        let bytes = fs::read(&file).unwrap();
        let content = miniz_oxide::inflate::decompress_to_vec(&bytes[12..]).unwrap();
        for _ in 0..60 {
            let mut damaged = content.clone();
            for _ in 0..=random(4) {
                let at = random(damaged.len());
                damaged[at] = random(256) as u8;
            }
            let mut file = bytes[..12].to_vec();
            file.extend(miniz_oxide::deflate::compress_to_vec(&damaged, 1));
            if let Ok(mut replay) = Replay::open(&file) {
                opened += 1;
                while replay.step(&mut ()) {}
                replay.room().checksum();
            }
        }
    }
    assert!(opened > 100, "solo se abrieron {opened}: la prueba no ejercita la simulación");
}

#[test]
fn volver_a_un_punto_y_seguir_da_lo_mismo_que_no_haber_vuelto() {
    for file in scenes() {
        let mut replay = Replay::open(&fs::read(&file).unwrap()).unwrap();
        let half = replay.total_frames() / 2;
        while replay.frame() < half {
            replay.step(&mut ());
        }
        let mark = replay.mark();
        assert_eq!(mark.frame(), half);
        let finish = |replay: &mut Replay| {
            while replay.step(&mut ()) {}
            replay.room().checksum()
        };
        let first = finish(&mut replay);
        replay.go_to(&mark);
        assert_eq!(replay.frame(), half);
        assert_eq!(finish(&mut replay), first, "{}", file.display());
    }
}
