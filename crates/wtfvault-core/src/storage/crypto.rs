use crate::error::{Result, VaultError};
use argon2::Argon2;
use chacha20poly1305::aead::{Aead, KeyInit};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use rand::RngCore;
use sha2::{Digest, Sha256};

const E2EE_MAGIC: &[u8; 4] = b"WTV1";
const SALT_LEN: usize = 16;
const NONCE_LEN: usize = 24;

#[derive(Debug, Clone, Default)]
pub struct CryptoConfig {
    pub passphrase: Option<String>,
}

impl CryptoConfig {
    pub fn none() -> Self {
        Self { passphrase: None }
    }

    pub fn with_passphrase(passphrase: impl Into<String>) -> Self {
        Self {
            passphrase: Some(passphrase.into()),
        }
    }

    pub fn is_enabled(&self) -> bool {
        self.passphrase
            .as_deref()
            .map(|p| !p.is_empty())
            .unwrap_or(false)
    }
}

pub fn sha256_hex(data: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(data);
    hex::encode(hasher.finalize())
}

pub fn compress_zstd(data: &[u8], level: i32) -> Result<Vec<u8>> {
    zstd::stream::encode_all(data, level)
        .map_err(|e| VaultError::Io(std::io::Error::new(std::io::ErrorKind::Other, e)))
}

pub fn decompress_zstd(data: &[u8]) -> Result<Vec<u8>> {
    zstd::stream::decode_all(data)
        .map_err(|e| VaultError::Io(std::io::Error::new(std::io::ErrorKind::InvalidData, e)))
}

fn derive_key(passphrase: &str, salt: &[u8; SALT_LEN]) -> Result<[u8; 32]> {
    let mut key = [0u8; 32];
    Argon2::default()
        .hash_password_into(passphrase.as_bytes(), salt, &mut key)
        .map_err(|e| VaultError::Crypto(format!("Argon2id key derivation failed: {e}")))?;
    Ok(key)
}

pub fn encrypt_bytes(plaintext: &[u8], passphrase: &str) -> Result<Vec<u8>> {
    let mut salt = [0u8; SALT_LEN];
    let mut nonce_bytes = [0u8; NONCE_LEN];
    let mut rng = rand::thread_rng();
    rng.fill_bytes(&mut salt);
    rng.fill_bytes(&mut nonce_bytes);

    let key = derive_key(passphrase, &salt)?;
    let cipher = XChaCha20Poly1305::new((&key).into());
    let ciphertext = cipher
        .encrypt(XNonce::from_slice(&nonce_bytes), plaintext)
        .map_err(|e| VaultError::Crypto(format!("XChaCha20-Poly1305 encrypt failed: {e}")))?;

    let mut out = Vec::with_capacity(E2EE_MAGIC.len() + SALT_LEN + NONCE_LEN + ciphertext.len());
    out.extend_from_slice(E2EE_MAGIC);
    out.extend_from_slice(&salt);
    out.extend_from_slice(&nonce_bytes);
    out.extend_from_slice(&ciphertext);
    Ok(out)
}

pub fn decrypt_bytes(blob: &[u8], passphrase: &str) -> Result<Vec<u8>> {
    let header_len = E2EE_MAGIC.len() + SALT_LEN + NONCE_LEN;
    if blob.len() < header_len || &blob[..4] != E2EE_MAGIC {
        return Err(VaultError::Crypto("Invalid encrypted blob header".into()));
    }
    let mut salt = [0u8; SALT_LEN];
    salt.copy_from_slice(&blob[4..4 + SALT_LEN]);
    let nonce_bytes = &blob[4 + SALT_LEN..header_len];
    let ciphertext = &blob[header_len..];

    let key = derive_key(passphrase, &salt)?;
    let cipher = XChaCha20Poly1305::new((&key).into());
    cipher
        .decrypt(XNonce::from_slice(nonce_bytes), ciphertext)
        .map_err(|_| VaultError::Crypto("Decryption failed (wrong passphrase or corrupted blob)".into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zstd_and_e2ee_roundtrip() {
        let raw = b"WTFVaultDB = { ['populated'] = true, ['data'] = 'repeated repeated repeated' }";
        let compressed = compress_zstd(raw, 3).unwrap();
        let encrypted = encrypt_bytes(&compressed, "hunter2-super-secret").unwrap();
        let decrypted = decrypt_bytes(&encrypted, "hunter2-super-secret").unwrap();
        let decompressed = decompress_zstd(&decrypted).unwrap();
        assert_eq!(raw.as_slice(), decompressed.as_slice());

        // Wrong passphrase must fail
        assert!(decrypt_bytes(&encrypted, "wrong-pass").is_err());
    }
}
