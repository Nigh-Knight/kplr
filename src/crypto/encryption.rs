use aes_gcm::aead::Aead;
use aes_gcm::{Aes256Gcm, KeyInit, Nonce};
use rand::RngCore;

use crate::error::{KeplrError, Result};

const NONCE_LEN: usize = 12;
const TAG_LEN: usize = 16;

pub struct Cipher {
    key: [u8; 32],
}

impl Cipher {
    pub fn new(key: [u8; 32]) -> Self {
        Self { key }
    }

    pub fn encrypt(&self, plaintext: &[u8]) -> Result<Vec<u8>> {
        let cipher = Aes256Gcm::new_from_slice(&self.key)
            .map_err(|err| KeplrError::Crypto(err.to_string()))?;

        let mut nonce_bytes = [0u8; NONCE_LEN];
        rand::thread_rng().fill_bytes(&mut nonce_bytes);

        let nonce = Nonce::from_slice(&nonce_bytes);
        let ciphertext = cipher
            .encrypt(nonce, plaintext)
            .map_err(|err| KeplrError::Crypto(err.to_string()))?;

        let mut output = Vec::with_capacity(NONCE_LEN + ciphertext.len());
        output.extend_from_slice(&nonce_bytes);
        output.extend_from_slice(&ciphertext);
        Ok(output)
    }

    pub fn decrypt(&self, data: &[u8]) -> Result<Vec<u8>> {
        if data.len() < NONCE_LEN + TAG_LEN {
            return Err(KeplrError::Crypto(
                "encrypted payload too short".to_string(),
            ));
        }

        let cipher = Aes256Gcm::new_from_slice(&self.key)
            .map_err(|err| KeplrError::Crypto(err.to_string()))?;

        let (nonce_bytes, ciphertext) = data.split_at(NONCE_LEN);
        let nonce = Nonce::from_slice(nonce_bytes);

        cipher
            .decrypt(nonce, ciphertext)
            .map_err(|err| KeplrError::Crypto(err.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::Cipher;

    fn sample_key(byte: u8) -> [u8; 32] {
        [byte; 32]
    }

    #[test]
    fn roundtrip_encrypt_decrypt_works() {
        let cipher = Cipher::new(sample_key(1));
        let plaintext = b"keplr secret data";

        let encrypted = cipher.encrypt(plaintext).unwrap();
        let decrypted = cipher.decrypt(&encrypted).unwrap();

        assert_eq!(decrypted, plaintext);
        assert_ne!(&encrypted[12..], plaintext);
    }

    #[test]
    fn wrong_key_fails_decryption() {
        let cipher = Cipher::new(sample_key(1));
        let wrong_cipher = Cipher::new(sample_key(2));

        let encrypted = cipher.encrypt(b"top secret").unwrap();

        assert!(wrong_cipher.decrypt(&encrypted).is_err());
    }

    #[test]
    fn tampered_ciphertext_fails_decryption() {
        let cipher = Cipher::new(sample_key(3));
        let mut encrypted = cipher.encrypt(b"do not modify").unwrap();
        let last_index = encrypted.len() - 1;
        encrypted[last_index] ^= 0x01;

        assert!(cipher.decrypt(&encrypted).is_err());
    }

    #[test]
    fn empty_plaintext_works() {
        let cipher = Cipher::new(sample_key(4));

        let encrypted = cipher.encrypt(&[]).unwrap();
        let decrypted = cipher.decrypt(&encrypted).unwrap();

        assert!(decrypted.is_empty());
    }

    #[test]
    fn large_plaintext_works() {
        let cipher = Cipher::new(sample_key(5));
        let plaintext = vec![0xAB; 1024 * 1024];

        let encrypted = cipher.encrypt(&plaintext).unwrap();
        let decrypted = cipher.decrypt(&encrypted).unwrap();

        assert_eq!(decrypted, plaintext);
    }
}
