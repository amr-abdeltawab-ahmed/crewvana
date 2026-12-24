//! National ids and bank accounts are sealed before they reach the database, so that a dump
//! without ENCRYPTION_KEY does not show them.

use aes_gcm::{
    Aes256Gcm, KeyInit, Nonce,
    aead::{Aead, Payload},
};

use super::{Error, Result};

const NONCE: usize = 12;

pub struct Key(Aes256Gcm);

impl Key {
    /// From 64 hexadecimal digits.
    pub fn from_hex(hex: &str) -> Option<Self> {
        if hex.len() != 64 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let bytes: [u8; 32] =
            std::array::from_fn(|i| u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).unwrap_or(0));
        Some(Self(Aes256Gcm::new(&bytes.into())))
    }

    /// `place` names the row and column, so that a value moved elsewhere does not open.
    pub fn seal(&self, text: &str, place: &str) -> Result<Vec<u8>> {
        let nonce: [u8; NONCE] = rand::random();
        let payload = Payload {
            msg: text.as_bytes(),
            aad: place.as_bytes(),
        };
        let sealed = self
            .0
            .encrypt(&Nonce::from(nonce), payload)
            .map_err(|_| broken())?;
        Ok([nonce.as_slice(), &sealed].concat())
    }

    pub fn open(&self, sealed: &[u8], place: &str) -> Result<String> {
        let (nonce, sealed) = sealed.split_at_checked(NONCE).ok_or_else(broken)?;
        let nonce = <[u8; NONCE]>::try_from(nonce).map_err(|_| broken())?;
        let payload = Payload {
            msg: sealed,
            aad: place.as_bytes(),
        };
        let bytes = self
            .0
            .decrypt(&Nonce::from(nonce), payload)
            .map_err(|_| broken())?;
        String::from_utf8(bytes).map_err(|_| broken())
    }
}

fn broken() -> Error {
    Error::Internal(anyhow::anyhow!(
        "a sealed value could not be read or written: was ENCRYPTION_KEY changed?"
    ))
}
