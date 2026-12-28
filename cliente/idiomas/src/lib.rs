//! Los idiomas del programa. En el código los textos van en español, y `textos.txt` da los demás.

use std::{
    collections::HashMap,
    fmt::Display,
    sync::{
        LazyLock,
        atomic::{AtomicU8, Ordering},
    },
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Language {
    #[default]
    Spanish,
    English,
    Portuguese,
}

/// Con su código y con su nombre en ese mismo idioma.
pub const LANGUAGES: [(Language, &str, &str); 3] = [
    (Language::Spanish, "es", "Español"),
    (Language::English, "en", "English"),
    (Language::Portuguese, "pt", "Português (Brasil)"),
];

impl Language {
    pub fn code(self) -> &'static str {
        LANGUAGES[self as usize].1
    }

    /// El que toca a un código como `pt-BR`. Lo que no se conoce, en inglés.
    pub fn of(code: &str) -> Self {
        let short = code.split(['-', '_']).next().unwrap_or_default().to_lowercase();
        LANGUAGES.iter().find(|(_, known, _)| *known == short).map_or(Self::English, |(language, ..)| *language)
    }
}

static NOW: AtomicU8 = AtomicU8::new(0);

pub fn set(language: Language) {
    NOW.store(language as u8, Ordering::Relaxed);
}

pub fn now() -> Language {
    LANGUAGES[usize::from(NOW.load(Ordering::Relaxed)).min(LANGUAGES.len() - 1)].0
}

/// Grupos de tres líneas: español, inglés y portugués.
const SOURCE: &str = include_str!("textos.txt");

static TEXTS: LazyLock<HashMap<&'static str, [&'static str; 2]>> = LazyLock::new(|| {
    let mut lines = SOURCE.lines().filter(|line| !line.is_empty() && !line.starts_with('#'));
    std::iter::from_fn(|| Some((lines.next()?, [lines.next()?, lines.next()?]))).collect()
});

fn find(language: Language, key: &str) -> Option<&'static str> {
    let at = (language as usize).checked_sub(1)?;
    TEXTS.get(key).map(|other| other[at])
}

/// El texto en el idioma elegido. Si no está traducido, tal cual.
pub fn t(key: &'static str) -> &'static str {
    find(now(), key).unwrap_or(key)
}

/// Como `t`, para un texto que se guardó en español.
pub fn retell(text: &str) -> String {
    let tell = |text| find(now(), text).unwrap_or(text);
    match text.split_once(": ") {
        // Detrás va lo que dijo Windows, que ya sale en su idioma.
        Some((what, why)) if tell(text) == text => format!("{}: {why}", tell(what)),
        _ => tell(text).to_owned(),
    }
}

/// Como `format!`, traducido. En `textos.txt` los huecos son `{}`, o `{0}` y `{1}` si cambian de orden.
#[macro_export]
macro_rules! tr {
    ($key:literal $(, $value:expr)* $(,)?) => {
        $crate::fill($crate::t($key), &[$(&$value as &dyn ::std::fmt::Display),*])
    };
}

pub fn fill(template: &str, values: &[&dyn Display]) -> String {
    let mut text = String::with_capacity(template.len() + 16);
    let mut next = 0;
    let mut rest = template;
    while let Some((before, after)) = rest.split_once('{') {
        text.push_str(before);
        let Some((which, after)) = after.split_once('}') else { break };
        let at = which.parse().unwrap_or(next);
        next += 1;
        if let Some(value) = values.get(at) {
            text.push_str(&value.to_string());
        }
        rest = after;
    }
    text.push_str(rest);
    text
}

/// Un número con decimales, con la coma o el punto que toque.
pub fn decimal(value: f64, places: usize) -> String {
    let text = format!("{value:.places$}");
    if now() == Language::English { text } else { text.replace('.', ",") }
}

#[cfg(test)]
mod tests {
    use std::{collections::BTreeSet, fs, path::Path};

    use super::*;

    fn lines() -> Vec<&'static str> {
        SOURCE.lines().filter(|line| !line.is_empty() && !line.starts_with('#')).collect()
    }

    /// Los huecos de un texto, por su número.
    fn holes(text: &str) -> BTreeSet<usize> {
        let parts = text.split('{').skip(1).enumerate();
        parts.map(|(i, part)| part.split_once('}').and_then(|(n, _)| n.parse().ok()).unwrap_or(i)).collect()
    }

    /// Lo que hay entre comillas desde el principio de `code`, sin los saltos de línea del código.
    fn literal(code: &str) -> Option<String> {
        let mut text = String::new();
        let mut chars = code.trim_start().strip_prefix('"')?.chars().peekable();
        loop {
            match chars.next()? {
                '"' => return Some(text),
                '\\' => match chars.next()? {
                    '\n' => while chars.next_if(|c| c.is_whitespace()).is_some() {},
                    'n' => text.push('\n'),
                    other => text.push(other),
                },
                c => text.push(c),
            }
        }
    }

    /// El código de los programas, sin sus pruebas.
    fn code(folder: &Path, into: &mut String) {
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                code(&path, into);
            } else if path.extension().is_some_and(|e| e == "rs") {
                let text = fs::read_to_string(path).unwrap().replace("\r\n", "\n");
                into.push_str(text.split("#[cfg(test)]\nmod").next().unwrap());
            }
        }
    }

    #[test]
    fn cada_texto_esta_en_los_tres_idiomas() {
        let lines = lines();
        assert_eq!(lines.len() % 3, 0);
        for group in lines.chunks(3) {
            let [spanish, others @ ..] = group else { unreachable!() };
            for other in others {
                assert_eq!(holes(spanish), holes(other), "«{spanish}» y «{other}»");
                // En los cortos el punto es de una abreviatura.
                let same = spanish.len() < 25 || spanish.ends_with('.') == other.ends_with('.');
                assert!(same, "«{spanish}» y «{other}»");
            }
        }
        assert_eq!(TEXTS.len() * 3, lines.len(), "hay textos repetidos");
    }

    #[test]
    fn no_falta_ni_sobra_ningun_texto() {
        let mut all = String::new();
        for part in ["app", "analisis", "red", "nucleo", "replays"] {
            code(&Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join(part).join("src"), &mut all);
        }
        for mark in ["t(", "tr!("] {
            for (at, _) in all.match_indices(mark) {
                let before = all[..at].chars().next_back().unwrap_or(' ');
                if before.is_alphanumeric() || "_.".contains(before) {
                    continue;
                }
                if let Some(key) = literal(&all[at + mark.len()..]) {
                    assert!(TEXTS.contains_key(key.as_str()), "falta traducir «{key}»");
                }
            }
        }
        // Las tablas traducen al usarse: basta con que el texto siga en el código.
        let quoted: BTreeSet<_> = all.match_indices('"').filter_map(|(at, _)| literal(&all[at..])).collect();
        for key in TEXTS.keys() {
            let stored = ["No se pudo leer"].contains(key);
            assert!(stored || quoted.contains(*key), "ya no se usa «{key}»");
        }
    }

    #[test]
    fn rellena_los_huecos_en_su_orden() {
        assert_eq!(fill("{} de {}", &[&3, &"10"]), "3 de 10");
        assert_eq!(fill("{1}: {0}", &[&"a", &"b"]), "b: a");
        assert_eq!(find(Language::English, "Jugar"), Some("Play"));
        assert_eq!(find(Language::Portuguese, "Jugar"), Some("Jogar"));
        assert_eq!(find(Language::Spanish, "Jugar"), None);
    }

    #[test]
    fn reconoce_el_idioma_por_su_codigo() {
        for (language, code, _) in LANGUAGES {
            assert_eq!((Language::of(code), language.code()), (language, code));
        }
        assert_eq!(Language::of("pt-BR"), Language::Portuguese);
        assert_eq!(Language::of("fr"), Language::English);
    }
}
