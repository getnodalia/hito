// SPDX-License-Identifier: MIT OR Apache-2.0
//! File encryption: each attachment gets its own XChaCha20-Poly1305 key, which travels inside
//! the task's sealed content. The server stores `nonce ‖ ciphertext ‖ tag`.

use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use chacha20poly1305::aead::{Aead, KeyInit, OsRng};
use chacha20poly1305::{AeadCore, Key, XChaCha20Poly1305, XNonce};

use crate::{ClientError, Result};

/// Bytes of the nonce at the head of every stored file.
pub const NONCE_LEN: usize = 24;

/// Encrypt `plain` under a fresh key. Returns the bytes to upload and the key, base64.
pub fn seal(plain: &[u8]) -> Result<(Vec<u8>, String)> {
    let key = XChaCha20Poly1305::generate_key(&mut OsRng);
    let cipher = XChaCha20Poly1305::new(&key);
    let nonce = XChaCha20Poly1305::generate_nonce(&mut OsRng);
    let sealed = cipher
        .encrypt(&nonce, plain)
        .map_err(|_| ClientError::Encryption("could not encrypt the file".into()))?;
    let mut out = Vec::with_capacity(NONCE_LEN + sealed.len());
    out.extend_from_slice(&nonce);
    out.extend_from_slice(&sealed);
    Ok((out, STANDARD.encode(key)))
}

/// Decrypt what [`seal`] produced with the key from the task.
pub fn open(data: &[u8], key: &str) -> Result<Vec<u8>> {
    let bad = || {
        ClientError::Encryption(
            "this file cannot be opened: it was changed or the key is wrong".into(),
        )
    };
    let key = STANDARD.decode(key).map_err(|_| bad())?;
    if key.len() != 32 || data.len() < NONCE_LEN {
        return Err(bad());
    }
    let (nonce, sealed) = data.split_at(NONCE_LEN);
    XChaCha20Poly1305::new(Key::from_slice(&key))
        .decrypt(XNonce::from_slice(nonce), sealed)
        .map_err(|_| bad())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sealed_file_opens_only_with_its_key_and_unchanged() {
        let (data, key) = seal(b"presupuesto").unwrap();
        assert_eq!(open(&data, &key).unwrap(), b"presupuesto");
        let (_, other) = seal(b"x").unwrap();
        assert!(open(&data, &other).is_err());
        let mut changed = data.clone();
        if let Some(b) = changed.last_mut() {
            *b ^= 1;
        }
        assert!(open(&changed, &key).is_err());
        assert!(open(&data[..5], &key).is_err());
        assert!(open(&data, "not base64!").is_err());
        assert_eq!(key.len(), 44, "a base64 256-bit key: what core checks for");
    }

    #[test]
    fn an_empty_file_is_still_long_enough_for_the_server() {
        let (data, key) = seal(b"").unwrap();
        assert!(data.len() >= 40);
        assert_eq!(open(&data, &key).unwrap(), b"");
    }
}
