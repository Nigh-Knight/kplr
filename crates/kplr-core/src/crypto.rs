use crate::{Error, Result};
use aes_gcm::{
    aead::{Aead, Payload},
    Aes256Gcm, KeyInit, Nonce,
};
use sha2::{Digest, Sha256};

pub fn generate_key() -> [u8; 32] {
    let mut key = [0; 32];
    getrandom::getrandom(&mut key).expect("operating system secure random source unavailable");
    key
}
pub fn hex_key(key: &[u8; 32]) -> String {
    hex::encode(key)
}
pub fn parse_key(value: &str) -> Result<[u8; 32]> {
    let bytes = hex::decode(value.trim())
        .map_err(|_| Error::Invalid("vault key must be 64 hexadecimal characters".into()))?;
    bytes
        .try_into()
        .map_err(|_| Error::Invalid("vault key must be 32 bytes".into()))
}
pub(crate) fn hash(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

pub(crate) fn seal(key: &[u8; 32], context: &[u8], bytes: &[u8]) -> Result<Vec<u8>> {
    let cipher = Aes256Gcm::new_from_slice(key).map_err(|_| Error::Integrity)?;
    let mut nonce = [0u8; 12];
    getrandom::getrandom(&mut nonce).map_err(|_| Error::Unavailable)?;
    let body = cipher
        .encrypt(
            Nonce::from_slice(&nonce),
            Payload {
                msg: bytes,
                aad: context,
            },
        )
        .map_err(|_| Error::Integrity)?;
    let mut out = b"KPLR\x01".to_vec();
    out.extend_from_slice(&nonce);
    out.extend_from_slice(&body);
    Ok(out)
}
pub(crate) fn open(key: &[u8; 32], context: &[u8], bytes: &[u8]) -> Result<Vec<u8>> {
    if bytes.len() < 33 || &bytes[..5] != b"KPLR\x01" {
        return Err(Error::Integrity);
    }
    Aes256Gcm::new_from_slice(key)
        .map_err(|_| Error::Integrity)?
        .decrypt(
            Nonce::from_slice(&bytes[5..17]),
            Payload {
                msg: &bytes[17..],
                aad: context,
            },
        )
        .map_err(|_| Error::Integrity)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn authenticated_envelope_rejects_wrong_key_context_tampering_and_every_truncation() {
        let key = generate_key();
        let plain = b"synthetic exact bytes\0\xff";
        let sealed = seal(&key, b"file:chunk:policy", plain).unwrap();
        assert_eq!(open(&key, b"file:chunk:policy", &sealed).unwrap(), plain);
        assert!(open(&generate_key(), b"file:chunk:policy", &sealed).is_err());
        assert!(open(&key, b"different", &sealed).is_err());
        for end in 0..sealed.len() {
            assert!(open(&key, b"file:chunk:policy", &sealed[..end]).is_err());
        }
        for i in 0..sealed.len() {
            let mut bad = sealed.clone();
            bad[i] ^= 1;
            assert!(open(&key, b"file:chunk:policy", &bad).is_err());
        }
        assert_ne!(sealed, seal(&key, b"file:chunk:policy", plain).unwrap());
        assert_eq!(parse_key(&hex_key(&key)).unwrap(), key);
        assert!(parse_key("not a key").is_err());
    }
}
