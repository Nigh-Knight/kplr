use sharks::{Share, Sharks};

use crate::error::{KeplrError, Result};

pub struct Fragmenter {
    threshold: u8,
    total_shards: u8,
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

    use super::Fragmenter;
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
}
