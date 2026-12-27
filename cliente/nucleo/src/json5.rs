//! JSON con las licencias que usan los mapas: comentarios, comas de más, nombres sin comillas,
//! textos con comilla simple y números como `.5` o `0xff`. Es lo que acepta el cliente web.

use std::fmt;

/// Un mapa normal no pasa de 4 niveles. Sin límite, un archivo malicioso agotaría la pila.
const MAX_DEPTH: usize = 40;

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Null,
    Bool(bool),
    Number(f64),
    Text(String),
    List(Vec<Self>),
    Object(Vec<(String, Self)>),
}

impl Value {
    /// `Null` si no es un objeto o no lo tiene. Si se repite, vale el último.
    pub fn get(&self, name: &str) -> &Self {
        match self {
            Self::Object(fields) => fields.iter().rev().find(|(n, _)| n == name).map_or(&Self::Null, |(_, v)| v),
            _ => &Self::Null,
        }
    }
}

/// Dónde deja de entenderse el texto.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unreadable {
    pub line: usize,
}

pub fn parse(text: &str) -> Result<Value, Unreadable> {
    let mut parser = Parser { text, at: 0 };
    let value = parser.value(0).and_then(|value| {
        parser.space()?;
        parser.rest().is_empty().then_some(value)
    });
    value.ok_or_else(|| Unreadable { line: 1 + text[..parser.at].matches('\n').count() })
}

struct Parser<'a> {
    text: &'a str,
    /// Siempre está al principio de un carácter.
    at: usize,
}

fn is_name(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '$' | '_')
}

impl<'a> Parser<'a> {
    fn rest(&self) -> &'a str {
        &self.text[self.at..]
    }

    fn peek(&self) -> Option<char> {
        self.rest().chars().next()
    }

    fn next(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.at += c.len_utf8();
        Some(c)
    }

    fn eat(&mut self, text: &str) -> bool {
        let found = self.rest().starts_with(text);
        if found {
            self.at += text.len();
        }
        found
    }

    fn take(&mut self, accept: impl Fn(char) -> bool) -> &'a str {
        let rest = self.rest();
        let len = rest.find(|c| !accept(c)).unwrap_or(rest.len());
        self.at += len;
        &rest[..len]
    }

    /// Salta espacios y comentarios. `None` si uno no se cierra.
    fn space(&mut self) -> Option<()> {
        loop {
            self.take(|c| c.is_whitespace() || c == '\u{feff}');
            if self.eat("//") {
                self.take(|c| !matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}'));
            } else if self.rest().starts_with("/*") {
                self.at += 2 + self.rest()[2..].find("*/")? + 2;
            } else {
                return Some(());
            }
        }
    }

    fn value(&mut self, depth: usize) -> Option<Value> {
        self.space()?;
        if depth > MAX_DEPTH {
            return None;
        }
        match self.peek()? {
            '{' => self.object(depth),
            '[' => self.list(depth),
            '"' | '\'' => self.string().map(Value::Text),
            '0'..='9' | '.' | '+' | '-' => self.number().map(Value::Number),
            _ => match self.take(is_name) {
                "null" => Some(Value::Null),
                "true" => Some(Value::Bool(true)),
                "false" => Some(Value::Bool(false)),
                "Infinity" => Some(Value::Number(f64::INFINITY)),
                "NaN" => Some(Value::Number(f64::NAN)),
                _ => None,
            },
        }
    }

    fn list(&mut self, depth: usize) -> Option<Value> {
        self.next();
        let mut items = Vec::new();
        loop {
            self.space()?;
            if self.eat("]") {
                return Some(Value::List(items));
            }
            items.push(self.value(depth + 1)?);
            self.space()?;
            if !self.eat(",") && self.peek()? != ']' {
                return None;
            }
        }
    }

    fn object(&mut self, depth: usize) -> Option<Value> {
        self.next();
        let mut fields = Vec::new();
        loop {
            self.space()?;
            if self.eat("}") {
                return Some(Value::Object(fields));
            }
            let name = match self.peek()? {
                '"' | '\'' => self.string()?,
                _ => Some(self.take(is_name)).filter(|name| !name.is_empty())?.to_owned(),
            };
            self.space()?;
            if !self.eat(":") {
                return None;
            }
            fields.push((name, self.value(depth + 1)?));
            self.space()?;
            if !self.eat(",") && self.peek()? != '}' {
                return None;
            }
        }
    }

    fn number(&mut self) -> Option<f64> {
        let negative = self.peek()? == '-';
        if matches!(self.peek()?, '+' | '-') {
            self.next();
        }
        let value = if self.eat("Infinity") {
            f64::INFINITY
        } else if self.eat("NaN") {
            f64::NAN
        } else if self.eat("0x") || self.eat("0X") {
            let digits = self.take(|c| c.is_ascii_hexdigit());
            u64::from_str_radix(digits, 16).ok()? as f64
        } else {
            let start = self.at;
            self.take(|c| c.is_ascii_digit());
            if self.eat(".") {
                self.take(|c| c.is_ascii_digit());
            }
            if self.at - start == 0 || &self.text[start..self.at] == "." {
                return None;
            }
            if self.eat("e") || self.eat("E") {
                let _ = self.eat("+") || self.eat("-");
                self.take(|c| c.is_ascii_digit());
            }
            self.text[start..self.at].parse().ok()?
        };
        if self.peek().is_some_and(is_name) {
            return None;
        }
        Some(if negative { -value } else { value })
    }

    fn string(&mut self) -> Option<String> {
        let quote = self.next()?;
        let mut text = String::new();
        loop {
            match self.next()? {
                c if c == quote => return Some(text),
                '\n' | '\r' => return None,
                '\\' => match self.next()? {
                    'n' => text.push('\n'),
                    't' => text.push('\t'),
                    'r' => text.push('\r'),
                    'b' => text.push('\u{8}'),
                    'f' => text.push('\u{c}'),
                    'v' => text.push('\u{b}'),
                    '0' => text.push('\0'),
                    'x' => text.push(char::from_u32(self.hex(2)?)?),
                    'u' => text.push(self.unicode()?),
                    // La línea sigue en la siguiente.
                    '\r' => {
                        let _ = self.eat("\n");
                    }
                    '\n' | '\u{2028}' | '\u{2029}' => {}
                    c => text.push(c),
                },
                c => text.push(c),
            }
        }
    }

    fn hex(&mut self, digits: usize) -> Option<u32> {
        let text = self.rest().get(..digits)?;
        if !text.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        self.at += digits;
        u32::from_str_radix(text, 16).ok()
    }

    /// Un emoji son dos códigos seguidos. Una mitad suelta se cambia por el signo de carácter roto.
    fn unicode(&mut self) -> Option<char> {
        let first = self.hex(4)?;
        if (0xd800..0xdc00).contains(&first) && self.rest().starts_with("\\u") {
            let back = self.at;
            self.at += 2;
            let second = self.hex(4)?;
            if (0xdc00..0xe000).contains(&second) {
                return char::from_u32(0x10000 + ((first - 0xd800) << 10) + (second - 0xdc00));
            }
            self.at = back;
        }
        Some(char::from_u32(first).unwrap_or(char::REPLACEMENT_CHARACTER))
    }
}

fn quoted(f: &mut fmt::Formatter, text: &str) -> fmt::Result {
    f.write_str("\"")?;
    for c in text.chars() {
        match c {
            '"' | '\\' => write!(f, "\\{c}")?,
            c if c.is_control() || matches!(c, '\u{2028}' | '\u{2029}') => write!(f, "\\u{:04x}", c as u32)?,
            c => write!(f, "{c}")?,
        }
    }
    f.write_str("\"")
}

/// JSON corriente, salvo los números infinitos.
impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::Null => f.write_str("null"),
            Self::Bool(value) => write!(f, "{value}"),
            Self::Number(value) if value.is_infinite() => {
                f.write_str(if *value > 0.0 { "Infinity" } else { "-Infinity" })
            }
            Self::Number(value) => write!(f, "{value}"),
            Self::Text(text) => quoted(f, text),
            Self::List(items) => {
                f.write_str("[")?;
                for (i, item) in items.iter().enumerate() {
                    write!(f, "{}{item}", if i > 0 { "," } else { "" })?;
                }
                f.write_str("]")
            }
            Self::Object(fields) => {
                f.write_str("{")?;
                for (i, (name, value)) in fields.iter().enumerate() {
                    f.write_str(if i > 0 { "," } else { "" })?;
                    quoted(f, name)?;
                    write!(f, ":{value}")?;
                }
                f.write_str("}")
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn acepta_las_licencias_de_los_mapas() {
        let text = "\u{feff}// mapa\n{ name: 'Luih\\'s \\u00f1 \\ud83d\\ude42', /* a, } */ \"n\": [ .5, +1, -2., 0xFF, 1e3, -Infinity, ],\n $a_1: null, b: true, n2: {}, }\n";
        let value = parse(text).unwrap();
        assert_eq!(value.get("name"), &Value::Text("Luih's ñ 🙂".into()));
        let numbers = [0.5, 1.0, -2.0, 255.0, 1000.0, f64::NEG_INFINITY].map(Value::Number).to_vec();
        assert_eq!(value.get("n"), &Value::List(numbers));
        assert_eq!((value.get("b"), value.get("falta")), (&Value::Bool(true), &Value::Null));
        assert_eq!(parse("{a:1,a:2}").unwrap().get("a"), &Value::Number(2.0));
    }

    #[test]
    fn dice_en_que_linea_esta_el_fallo() {
        for (text, line) in [("", 1), ("{\n a: 1\n b: 2}", 3), ("{\n\n a: 'x\n'}", 4), ("[1 2]", 1), ("{}\n x", 2)] {
            assert_eq!(parse(text), Err(Unreadable { line }), "{text}");
        }
        for text in ["[1,,2]", "/* sin cerrar", "[.]", "[1a]", "'\\u12'", "{a}", "[0x]", "tru", "'\\ud83", "[-]"] {
            assert!(parse(text).is_err(), "{text}");
        }
        assert!(parse(&"[".repeat(100_000)).is_err());
    }

    #[test]
    fn lo_escrito_se_vuelve_a_leer() {
        let value = parse("{a:[1.1,-0.0,1e21,Infinity,null,true],'b \"\\\\\\n':'ñ🙂'}").unwrap();
        assert_eq!(parse(&value.to_string()), Ok(value));
    }
}
