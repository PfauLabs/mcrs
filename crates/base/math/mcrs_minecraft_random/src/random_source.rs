use crate::Random;
use crate::legacy::LegacyRandom;
use crate::xoroshiro::XoroshiroRandom;
use core::convert::Infallible;
use glam::IVec3;
use rand_xoshiro::rand_core::{Rng, TryRng};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RandomSource {
    Legacy(LegacyRandom),
    Xoroshiro(XoroshiroRandom),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RandomAlgorithm {
    Legacy,
    Modern,
}

impl RandomSource {
    pub fn new(seed: u64, algorithm: RandomAlgorithm) -> Self {
        match algorithm {
            RandomAlgorithm::Legacy => RandomSource::Legacy(LegacyRandom::new(seed)),
            RandomAlgorithm::Modern => RandomSource::Xoroshiro(XoroshiroRandom::new(seed)),
        }
    }
}

macro_rules! delegate {
    ($source:expr, $rng:ident => wrap $body:expr) => {
        match $source {
            RandomSource::Legacy($rng) => RandomSource::Legacy($body),
            RandomSource::Xoroshiro($rng) => RandomSource::Xoroshiro($body),
        }
    };
    ($source:expr, $rng:ident => $body:expr) => {
        match $source {
            RandomSource::Legacy($rng) => $body,
            RandomSource::Xoroshiro($rng) => $body,
        }
    };
}

impl TryRng for RandomSource {
    type Error = Infallible;

    fn try_next_u32(&mut self) -> Result<u32, Self::Error> {
        Ok(delegate!(self, random => random.next_u32()))
    }

    fn try_next_u64(&mut self) -> Result<u64, Self::Error> {
        Ok(delegate!(self, random => random.next_u64()))
    }

    fn try_fill_bytes(&mut self, dest: &mut [u8]) -> Result<(), Self::Error> {
        delegate!(self, random => random.fill_bytes(dest));
        Ok(())
    }
}

impl Random for RandomSource {
    fn is_legacy(&self) -> bool {
        matches!(self, RandomSource::Legacy(_))
    }

    fn next_bool(&mut self) -> bool {
        delegate!(self, random => random.next_bool())
    }

    fn next_u32_bound(&mut self, bound: u32) -> u32 {
        delegate!(self, random => random.next_u32_bound(bound))
    }

    fn next_java_long(&mut self) -> i64 {
        delegate!(self, random => random.next_java_long())
    }

    fn next_f32(&mut self) -> f32 {
        delegate!(self, random => random.next_f32())
    }

    fn next_f64(&mut self) -> f64 {
        delegate!(self, random => random.next_f64())
    }

    fn next_gaussian(&mut self) -> f64 {
        delegate!(self, random => random.next_gaussian())
    }

    fn fork(&mut self) -> Self {
        delegate!(self, random => wrap random.fork())
    }

    fn fork_at<T>(&mut self, pos: T) -> Self
    where
        T: Into<IVec3>,
    {
        delegate!(self, random => wrap random.fork_at(pos))
    }

    fn fork_hash(&mut self, seed: impl AsRef<[u8]>) -> Self {
        delegate!(self, random => wrap random.fork_hash(seed))
    }
}
