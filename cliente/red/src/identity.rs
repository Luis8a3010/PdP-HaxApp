//! La clave con la que HaxBall reconoce a un jugador, en el mismo formato que usa la web.
//! Quien la tenga puede hacerse pasar por su dueño: no debe aparecer en mensajes ni errores.

use std::fmt;

use data_encoding::BASE64URL_NOPAD;
use nucleo::bytes::{Reader, Text, Writer};
use p256::{
    ecdsa::{
        Signature, SigningKey, VerifyingKey,
        signature::{Signer, Verifier},
    },
    elliptic_curve::Generate,
};

#[derive(Clone)]
pub struct Identity {
    key: SigningKey,
    x: String,
    y: String,
}

impl fmt::Debug for Identity {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("Identity(…)")
    }
}

impl Identity {
    pub fn generate() -> Self {
        Self::from_key(SigningKey::generate())
    }

    fn from_key(key: SigningKey) -> Self {
        let point = key.verifying_key().to_sec1_point(false);
        // Un byte de formato y después las dos coordenadas.
        let (x, y) = point.as_bytes()[1..].split_at(32);
        let (x, y) = (BASE64URL_NOPAD.encode(x), BASE64URL_NOPAD.encode(y));
        Self { key, x, y }
    }

    /// Lee una clave `idkey.x.y.d`. Devuelve `None` si no es válida.
    pub fn parse(text: &str) -> Option<Self> {
        let mut parts = text.trim().split('.');
        let (Some("idkey"), Some(x), Some(y), Some(secret), None) =
            (parts.next(), parts.next(), parts.next(), parts.next(), parts.next())
        else {
            return None;
        };
        let key = SigningKey::from_slice(&BASE64URL_NOPAD.decode(secret.as_bytes()).ok()?).ok()?;
        Some(Self::from_key(key)).filter(|identity| identity.x == x && identity.y == y)
    }

    /// La clave completa, para guardarla cifrada.
    pub fn secret(&self) -> String {
        format!("idkey.{}.{}.{}", self.x, self.y, BASE64URL_NOPAD.encode(&self.key.to_bytes()))
    }

    /// Parte pública: lo que ven las salas.
    pub fn public(&self) -> &str {
        &self.x
    }

    /// Demuestra al anfitrión que se tiene la clave, sin enseñarla.
    pub(crate) fn sign(&self, challenge: &[u8]) -> Vec<u8> {
        let mut signed = Writer::default();
        signed.text(&Text::from(self.x.as_str()));
        signed.text(&Text::from(self.y.as_str()));
        signed.bytes(challenge);
        let signed = signed.into_bytes();
        let signature: Signature = self.key.sign(&signed);
        let mut w = Writer::default();
        w.u8(1);
        w.u16(signed.len() as u16);
        w.bytes(&signed);
        w.bytes(&signature.to_bytes());
        w.into_bytes()
    }
}

/// Comprueba la respuesta a un reto. Devuelve la parte pública de la clave, o `None` si no
/// demuestra tenerla.
pub(crate) fn verify(answer: &[u8], challenge: &[u8]) -> Option<String> {
    let mut r = Reader::new(answer);
    r.u8().ok()?;
    let len = r.u16().ok()?;
    let signed = r.bytes(len.into()).ok()?;
    let signature = Signature::from_slice(r.rest()).ok()?;
    let mut content = Reader::new(signed);
    let (x, y) = (content.text().ok()?.to_string(), content.text().ok()?.to_string());
    let mut point = vec![4];
    for coordinate in [&x, &y] {
        point.extend(BASE64URL_NOPAD.decode(coordinate.as_bytes()).ok().filter(|c| c.len() == 32)?);
    }
    let key = VerifyingKey::from_sec1_bytes(&point).ok()?;
    (content.rest() == challenge && key.verify(signed, &signature).is_ok()).then_some(x)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn se_guarda_y_se_recupera() {
        let identity = Identity::generate();
        let copy = Identity::parse(&identity.secret()).unwrap();
        assert_eq!(copy.public(), identity.public());
        assert_eq!(identity.public().len(), 43);
    }

    #[test]
    fn rechaza_claves_incompletas_o_mezcladas() {
        let (a, b) = (Identity::generate(), Identity::generate());
        let mixed = format!("idkey.{}.{}", b.x, a.secret().splitn(3, '.').nth(2).unwrap());
        for text in ["", "idkey", "idkey.a.b.c", &mixed, &format!("{}.x", a.secret())] {
            assert!(Identity::parse(text).is_none());
        }
    }

    #[test]
    fn solo_vale_la_firma_de_este_reto_y_de_esta_clave() {
        let (identity, other) = (Identity::generate(), Identity::generate());
        let answer = identity.sign(b"reto");
        assert_eq!(verify(&answer, b"reto").as_deref(), Some(identity.public()));
        assert_eq!(verify(&answer, b"otro"), None);
        // Los datos de uno con la firma de otro.
        let mixed = [&answer[..answer.len() - 64], &other.sign(b"reto")[answer.len() - 64..]].concat();
        assert_eq!(verify(&mixed, b"reto"), None);
        for at in 1..answer.len() {
            let mut damaged = answer.clone();
            damaged[at] ^= 1;
            assert_eq!(verify(&damaged, b"reto"), None, "{at}");
            assert_eq!(verify(&answer[..at], b"reto"), None, "{at}");
        }
    }

    #[test]
    fn no_se_escapa_en_los_registros() {
        assert_eq!(format!("{:?}", Identity::generate()), "Identity(…)");
    }
}
