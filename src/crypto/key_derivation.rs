use argon2::{Algorithm, Argon2, Params, Version};
use rand::RngCore;

use crate::error::{KeplrError, Result};

pub fn derive_key(passphrase: &str, salt: &[u8; 16]) -> Result<[u8; 32]> {
    let params =
        Params::new(65_536, 3, 4, Some(32)).map_err(|err| KeplrError::Crypto(err.to_string()))?;
    let argon2 = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);

    let mut key = [0u8; 32];
    argon2
        .hash_password_into(passphrase.as_bytes(), salt, &mut key)
        .map_err(|err| KeplrError::Crypto(err.to_string()))?;

    Ok(key)
}

pub fn generate_salt() -> [u8; 16] {
    let mut salt = [0u8; 16];
    rand::thread_rng().fill_bytes(&mut salt);
    salt
}

#[cfg(test)]
mod tests {
    use super::{derive_key, generate_salt};

    #[test]
    fn same_passphrase_and_salt_produces_same_key() {
        let salt = [7u8; 16];

        let key1 = derive_key("correct horse battery staple", &salt).unwrap();
        let key2 = derive_key("correct horse battery staple", &salt).unwrap();

        assert_eq!(key1, key2);
    }

    #[test]
    fn different_salts_produce_different_keys() {
        let salt1 = [1u8; 16];
        let salt2 = [2u8; 16];

        let key1 = derive_key("passphrase", &salt1).unwrap();
        let key2 = derive_key("passphrase", &salt2).unwrap();

        assert_ne!(key1, key2);
    }

    #[test]
    fn different_passphrases_produce_different_keys() {
        let salt = [3u8; 16];

        let key1 = derive_key("first passphrase", &salt).unwrap();
        let key2 = derive_key("second passphrase", &salt).unwrap();

        assert_ne!(key1, key2);
    }

    #[test]
    fn generate_salt_returns_sixteen_bytes() {
        let salt = generate_salt();

        assert_eq!(salt.len(), 16);
    }

    #[test]
    fn generate_salt_is_random() {
        let salt1 = generate_salt();
        let salt2 = generate_salt();

        assert_ne!(salt1, salt2);
    }
}
