use sha2::{Digest, Sha256};

pub fn hash(data: &[u8]) -> String {
    let digest = Sha256::digest(data);
    hex::encode(digest)
}

#[cfg(test)]
mod tests {
    use super::hash;

    #[test]
    fn same_input_has_same_hash() {
        assert_eq!(hash(b"keplr"), hash(b"keplr"));
    }

    #[test]
    fn different_input_has_different_hash() {
        assert_ne!(hash(b"keplr"), hash(b"backup"));
    }

    #[test]
    fn hash_length_is_sixty_four_chars() {
        assert_eq!(hash(b"keplr").len(), 64);
    }
}
