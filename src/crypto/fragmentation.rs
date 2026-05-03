use sharks::{Share, Sharks};

use crate::error::{KeplrError, Result};

pub struct Fragmenter {
    threshold: u8,
    total_shards: u8,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EncodedShards {
    pub shards: Vec<Vec<u8>>,
    pub shard_size: usize,
    pub original_len: usize,
}

pub struct ErasureCoder {
    data_shards: usize,
    total_shards: usize,
}

impl ErasureCoder {
    pub fn new(data_shards: usize, total_shards: usize) -> Result<Self> {
        if data_shards < 2 {
            return Err(KeplrError::Crypto(
                "erasure coding threshold must be at least 2".to_string(),
            ));
        }

        if data_shards > total_shards {
            return Err(KeplrError::Crypto(
                "erasure coding threshold cannot exceed total shards".to_string(),
            ));
        }

        Ok(Self {
            data_shards,
            total_shards,
        })
    }

    pub fn encode(&self, data: &[u8]) -> Result<EncodedShards> {
        let shard_size = data.len().div_ceil(self.data_shards).max(1);
        let mut shards = vec![vec![0u8; shard_size]; self.total_shards];
        for (index, byte) in data.iter().enumerate() {
            shards[index / shard_size][index % shard_size] = *byte;
        }

        if self.parity_shards() == 0 {
            return Ok(EncodedShards {
                shards,
                shard_size,
                original_len: data.len(),
            });
        }

        let reed_solomon = reed_solomon_erasure::galois_8::ReedSolomon::new(
            self.data_shards,
            self.parity_shards(),
        )
        .map_err(|err| KeplrError::Crypto(err.to_string()))?;
        reed_solomon
            .encode(&mut shards)
            .map_err(|err| KeplrError::Crypto(err.to_string()))?;

        Ok(EncodedShards {
            shards,
            shard_size,
            original_len: data.len(),
        })
    }

    pub fn reconstruct(
        &self,
        shards: Vec<Option<Vec<u8>>>,
        original_len: usize,
    ) -> Result<Vec<u8>> {
        let have = shards.iter().filter(|shard| shard.is_some()).count();
        if have < self.data_shards {
            return Err(KeplrError::InsufficientFragments {
                have,
                need: self.data_shards,
            });
        }

        if self.parity_shards() == 0 {
            let mut data = Vec::new();
            for shard in shards.iter().take(self.data_shards) {
                let shard = shard.as_ref().ok_or_else(|| {
                    KeplrError::Crypto("missing data shard for 5-of-5 reconstruction".to_string())
                })?;
                data.extend_from_slice(shard);
            }
            data.truncate(original_len);
            return Ok(data);
        }

        let reed_solomon = reed_solomon_erasure::galois_8::ReedSolomon::new(
            self.data_shards,
            self.parity_shards(),
        )
        .map_err(|err| KeplrError::Crypto(err.to_string()))?;
        let mut shards = shards;
        reed_solomon
            .reconstruct(&mut shards)
            .map_err(|err| KeplrError::Crypto(err.to_string()))?;

        let mut data =
            Vec::with_capacity(self.data_shards * shards[0].as_ref().map_or(0, Vec::len));
        for shard in shards.iter().take(self.data_shards) {
            let shard = shard.as_ref().ok_or_else(|| {
                KeplrError::Crypto("missing reconstructed data shard".to_string())
            })?;
            data.extend_from_slice(shard);
        }
        data.truncate(original_len);
        Ok(data)
    }

    fn parity_shards(&self) -> usize {
        self.total_shards - self.data_shards
    }
}

impl Fragmenter {
    pub fn new(threshold: u8, total_shards: u8) -> Result<Self> {
        if threshold < 2 {
            return Err(KeplrError::Crypto(
                "fragmentation threshold must be at least 2".to_string(),
            ));
        }

        if threshold > total_shards {
            return Err(KeplrError::Crypto(
                "fragmentation threshold cannot exceed total shards".to_string(),
            ));
        }

        Ok(Self {
            threshold,
            total_shards,
        })
    }

    pub fn fragment(&self, data: &[u8]) -> Result<Vec<Vec<u8>>> {
        let sharks = Sharks(self.threshold);
        let shares = sharks
            .dealer(data)
            .take(self.total_shards as usize)
            .map(|share| Vec::from(&share))
            .collect();

        Ok(shares)
    }

    pub fn reconstruct(&self, fragments: &[Vec<u8>]) -> Result<Vec<u8>> {
        if fragments.len() < self.threshold as usize {
            return Err(KeplrError::InsufficientFragments {
                have: fragments.len(),
                need: self.threshold as usize,
            });
        }

        let shares: Vec<Share> = fragments
            .iter()
            .map(|fragment| {
                Share::try_from(fragment.as_slice())
                    .map_err(|err| KeplrError::Crypto(err.to_string()))
            })
            .collect::<Result<_>>()?;

        let sharks = Sharks(self.threshold);
        sharks
            .recover(&shares)
            .map_err(|err| KeplrError::Crypto(err.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use rand::RngCore;

    use super::{ErasureCoder, Fragmenter};
    use crate::error::KeplrError;

    #[test]
    fn fragmentation_produces_three_fragments() {
        let fragmenter = Fragmenter::new(2, 3).unwrap();
        let fragments = fragmenter.fragment(b"keplr").unwrap();

        assert_eq!(fragments.len(), 3);
        assert!(fragments.iter().all(|fragment| !fragment.is_empty()));
    }

    #[test]
    fn reconstruct_from_any_two_of_three_combinations_works() {
        let fragmenter = Fragmenter::new(2, 3).unwrap();
        let data = b"distributed backup";
        let fragments = fragmenter.fragment(data).unwrap();

        let combo_01 = vec![fragments[0].clone(), fragments[1].clone()];
        let combo_02 = vec![fragments[0].clone(), fragments[2].clone()];
        let combo_12 = vec![fragments[1].clone(), fragments[2].clone()];

        assert_eq!(fragmenter.reconstruct(&combo_01).unwrap(), data);
        assert_eq!(fragmenter.reconstruct(&combo_02).unwrap(), data);
        assert_eq!(fragmenter.reconstruct(&combo_12).unwrap(), data);
    }

    #[test]
    fn below_threshold_returns_insufficient_fragments() {
        let fragmenter = Fragmenter::new(2, 3).unwrap();
        let fragments = fragmenter.fragment(b"backup").unwrap();
        let single = vec![fragments[0].clone()];

        let err = fragmenter.reconstruct(&single).unwrap_err();
        assert!(matches!(
            err,
            KeplrError::InsufficientFragments { have: 1, need: 2 }
        ));
    }

    #[test]
    fn invalid_threshold_returns_crypto_error() {
        assert!(matches!(Fragmenter::new(0, 3), Err(KeplrError::Crypto(_))));
        assert!(matches!(Fragmenter::new(1, 3), Err(KeplrError::Crypto(_))));
        assert!(matches!(Fragmenter::new(4, 3), Err(KeplrError::Crypto(_))));
    }

    #[test]
    fn roundtrip_with_binary_data_works() {
        let fragmenter = Fragmenter::new(2, 3).unwrap();
        let mut data = vec![0u8; 4096];
        rand::thread_rng().fill_bytes(&mut data);

        let fragments = fragmenter.fragment(&data).unwrap();
        let recovered = fragmenter
            .reconstruct(&[fragments[0].clone(), fragments[2].clone()])
            .unwrap();

        assert_eq!(recovered, data);
    }

    #[test]
    fn erasure_roundtrip_5_of_7_with_padding() {
        let coder = ErasureCoder::new(5, 7).unwrap();
        let encoded = coder.encode(b"not evenly divisible by five").unwrap();
        let mut shards = encoded
            .shards
            .into_iter()
            .map(Some)
            .collect::<Vec<Option<Vec<u8>>>>();
        shards[0] = None;
        shards[6] = None;

        let recovered = coder.reconstruct(shards, encoded.original_len).unwrap();

        assert_eq!(recovered, b"not evenly divisible by five");
    }

    #[test]
    fn erasure_roundtrip_5_of_6() {
        let coder = ErasureCoder::new(5, 6).unwrap();
        let encoded = coder.encode(b"adaptive tail").unwrap();
        let mut shards = encoded
            .shards
            .into_iter()
            .map(Some)
            .collect::<Vec<Option<Vec<u8>>>>();
        shards[2] = None;

        let recovered = coder.reconstruct(shards, encoded.original_len).unwrap();

        assert_eq!(recovered, b"adaptive tail");
    }

    #[test]
    fn erasure_roundtrip_5_of_5() {
        let coder = ErasureCoder::new(5, 5).unwrap();
        let encoded = coder.encode(b"minimum write set").unwrap();
        let shards = encoded
            .shards
            .into_iter()
            .map(Some)
            .collect::<Vec<Option<Vec<u8>>>>();

        let recovered = coder.reconstruct(shards, encoded.original_len).unwrap();

        assert_eq!(recovered, b"minimum write set");
    }
}
