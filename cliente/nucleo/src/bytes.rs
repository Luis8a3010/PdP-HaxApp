//! Números y textos tal como viajan en el protocolo.

use std::{fmt, sync::Arc};

/// Los datos se acaban antes de tiempo o no tienen sentido.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Malformed;

impl fmt::Display for Malformed {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("datos no válidos")
    }
}
impl std::error::Error for Malformed {}

pub type Result<T> = std::result::Result<T, Malformed>;

/// Texto en unidades UTF-16, como en el cliente web. Un nick recortado puede acabar en medio
/// emoji, y hay que conservarlo tal cual para que la sala siga siendo idéntica.
/// Copiarlo es barato: la partida se copia en cada imagen para adelantarla.
#[derive(Clone, PartialEq, Eq, Default)]
pub struct Text(Arc<[u16]>);

impl Text {
    /// Longitud en unidades UTF-16, la que usan los límites del protocolo.
    pub fn len(&self) -> usize {
        self.0.len()
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    pub fn truncate(&mut self, len: usize) {
        if len < self.len() {
            self.0 = self.0[..len].into();
        }
    }
}
impl From<&str> for Text {
    fn from(text: &str) -> Self {
        Self(text.encode_utf16().collect())
    }
}
impl fmt::Display for Text {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.pad(&String::from_utf16_lossy(&self.0))
    }
}
impl fmt::Debug for Text {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{:?}", self.to_string())
    }
}

pub struct Reader<'a> {
    rest: &'a [u8],
}

macro_rules! read_number {
    ($($name:ident: $type:ty),*) => {$(
        pub fn $name(&mut self) -> Result<$type> {
            let (bytes, rest) = self.rest.split_first_chunk().ok_or(Malformed)?;
            self.rest = rest;
            Ok(<$type>::from_be_bytes(*bytes))
        }
    )*};
}

impl<'a> Reader<'a> {
    pub fn new(bytes: &'a [u8]) -> Self {
        Self { rest: bytes }
    }

    pub fn is_empty(&self) -> bool {
        self.rest.is_empty()
    }

    pub fn remaining(&self) -> usize {
        self.rest.len()
    }

    /// Lo que falta por leer.
    pub fn rest(&self) -> &'a [u8] {
        self.rest
    }

    read_number!(u8: u8, i8: i8, u16: u16, i16: i16, u32: u32, i32: i32, f32: f32, f64: f64);

    pub fn bool(&mut self) -> Result<bool> {
        Ok(self.u8()? != 0)
    }

    pub fn bytes(&mut self, len: usize) -> Result<&'a [u8]> {
        let (bytes, rest) = self.rest.split_at_checked(len).ok_or(Malformed)?;
        self.rest = rest;
        Ok(bytes)
    }

    /// Entero de longitud variable: 7 bits por byte, los menores primero.
    pub fn varint(&mut self) -> Result<i32> {
        let mut value = 0u32;
        let mut shift = 0;
        loop {
            let byte = self.u8()?;
            if shift < 35 {
                value |= u32::from(byte & 127) << shift;
                shift += 7;
            }
            if byte & 128 == 0 {
                return Ok(value as i32);
            }
        }
    }

    pub fn len(&mut self) -> Result<usize> {
        usize::try_from(self.varint()?).map_err(|_| Malformed)
    }

    pub fn text(&mut self) -> Result<Text> {
        let len = self.len()?;
        decode(self.bytes(len)?)
    }

    pub fn optional_text(&mut self) -> Result<Option<Text>> {
        match self.varint()? {
            ..=0 => Ok(None),
            len => decode(self.bytes(len as usize - 1)?).map(Some),
        }
    }
}

fn decode(bytes: &[u8]) -> Result<Text> {
    let mut units = Vec::with_capacity(bytes.len());
    let mut rest = bytes;
    while let Some((&first, tail)) = rest.split_first() {
        // Cada mitad de un emoji llega como un carácter de 3 bytes, algo que UTF-8 no admite.
        let (extra, bits) = match first {
            0..0x80 => (0, first),
            0xc0..0xe0 => (1, first & 31),
            0xe0..0xf0 => (2, first & 15),
            0xf0..0xf8 => (3, first & 7),
            _ => return Err(Malformed),
        };
        let (following, tail) = tail.split_at_checked(extra).ok_or(Malformed)?;
        let code = following.iter().fold(u32::from(bits), |code, byte| code << 6 | u32::from(byte & 63));
        match u16::try_from(code) {
            Ok(unit) => units.push(unit),
            Err(_) => units.extend_from_slice(char::from_u32(code).ok_or(Malformed)?.encode_utf16(&mut [0; 2])),
        }
        rest = tail;
    }
    Ok(Text(units.into()))
}

#[derive(Default, Clone)]
pub struct Writer {
    bytes: Vec<u8>,
}

macro_rules! write_number {
    ($($name:ident: $type:ty),*) => {$(
        pub fn $name(&mut self, value: $type) {
            self.bytes.extend_from_slice(&value.to_be_bytes());
        }
    )*};
}

impl Writer {
    pub fn len(&self) -> usize {
        self.bytes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.bytes.is_empty()
    }

    write_number!(u8: u8, i8: i8, u16: u16, i16: i16, u32: u32, i32: i32, f32: f32, f64: f64);

    pub fn bool(&mut self, value: bool) {
        self.u8(value.into());
    }

    pub fn varint(&mut self, value: i32) {
        let mut value = value as u32;
        while value >= 128 {
            self.u8(value as u8 | 128);
            value >>= 7;
        }
        self.u8(value as u8);
    }

    pub fn bytes(&mut self, bytes: &[u8]) {
        self.bytes.extend_from_slice(bytes);
    }

    pub fn text(&mut self, text: &Text) {
        let encoded = encode(text);
        self.varint(encoded.len() as i32);
        self.bytes(&encoded);
    }

    pub fn optional_text(&mut self, text: Option<&Text>) {
        let Some(text) = text else {
            return self.varint(0);
        };
        let encoded = encode(text);
        self.varint(encoded.len() as i32 + 1);
        self.bytes(&encoded);
    }

    pub fn into_bytes(self) -> Vec<u8> {
        self.bytes
    }
}

/// Cada mitad de un emoji se codifica por separado, como espera el protocolo.
fn encode(text: &Text) -> Vec<u8> {
    let mut encoded = Vec::with_capacity(text.len());
    for &unit in text.0.iter() {
        let low = |shift: u32| (unit >> shift & 63) as u8 | 128;
        match unit {
            0..0x80 => encoded.push(unit as u8),
            0x80..0x800 => encoded.extend([(unit >> 6) as u8 | 0xc0, low(0)]),
            _ => encoded.extend([(unit >> 12) as u8 | 0xe0, low(6), low(0)]),
        }
    }
    encoded
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enteros_de_longitud_variable() {
        for value in [0, 1, 127, 128, 16_383, 16_384, 2_097_152, 268_435_456, i32::MAX, -1] {
            let mut writer = Writer::default();
            writer.varint(value);
            let bytes = writer.into_bytes();
            let mut reader = Reader::new(&bytes);
            assert_eq!(reader.varint(), Ok(value));
            assert!(reader.is_empty());
        }
        assert_eq!(Reader::new(&[0x80]).varint(), Err(Malformed));
    }

    #[test]
    fn textos_con_tildes_emojis_y_emojis_partidos() {
        let mut half = Text::from("hola 🙂");
        half.truncate(half.len() - 1);
        for text in [Text::from(""), Text::from("Luih ñ € 🙂"), half] {
            let mut writer = Writer::default();
            writer.optional_text(Some(&text));
            let bytes = writer.into_bytes();
            assert_eq!(Reader::new(&bytes).optional_text(), Ok(Some(text)));
        }
        assert_eq!(Reader::new(&[0]).optional_text(), Ok(None));
    }

    #[test]
    fn un_emoji_son_dos_caracteres_de_tres_bytes() {
        let mut writer = Writer::default();
        writer.optional_text(Some(&"🙂".into()));
        assert_eq!(writer.into_bytes(), [7, 0xed, 0xa0, 0xbd, 0xed, 0xb9, 0x82]);
    }

    #[test]
    fn rechaza_textos_cortados_o_mal_codificados() {
        for bytes in [&[5, b'a'][..], &[2, 0xc3], &[2, 0xff], &[2, 0x80]] {
            assert_eq!(Reader::new(bytes).optional_text(), Err(Malformed));
        }
    }
}
