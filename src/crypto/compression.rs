use std::io::Cursor;

use crate::error::{KeplrError, Result};

pub fn compress(data: &[u8]) -> Result<Vec<u8>> {
    zstd::encode_all(Cursor::new(data), 3).map_err(|err| KeplrError::Crypto(err.to_string()))
}

pub fn decompress(data: &[u8]) -> Result<Vec<u8>> {
    zstd::decode_all(Cursor::new(data)).map_err(|err| KeplrError::Crypto(err.to_string()))
}

#[cfg(test)]
mod tests {
    use super::{compress, decompress};

    #[test]
    fn compress_then_decompress_returns_original() {
        let data = b"keplr backup data".repeat(128);

        let compressed = compress(&data).unwrap();
        let decompressed = decompress(&compressed).unwrap();

        assert_eq!(decompressed, data);
    }

    #[test]
    fn compression_is_smaller_for_repetitive_data() {
        let data = vec![b'a'; 8192];

        let compressed = compress(&data).unwrap();

        assert!(compressed.len() < data.len());
    }
}
