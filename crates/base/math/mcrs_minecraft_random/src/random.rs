use alloc::vec::Vec;
use glam::IVec3;
use rand_xoshiro::rand_core::Rng;

pub trait Random: Rng + Clone {
    fn is_legacy(&self) -> bool;

    fn next_bool(&mut self) -> bool;

    fn next_i32(&mut self) -> i32 {
        self.next_u32() as i32
    }

    fn next_u32_bound(&mut self, bound: u32) -> u32;

    fn next_i32_bound(&mut self, bound: i32) -> i32 {
        self.next_u32_bound(bound as u32) as i32
    }

    fn next_int_between_inclusive(&mut self, min: i32, max: i32) -> i32 {
        self.next_i32_bound(max - min + 1) + min
    }

    fn next_i64(&mut self) -> i64 {
        self.next_u64() as i64
    }

    fn next_java_long(&mut self) -> i64 {
        self.next_i64()
    }

    fn next_f32(&mut self) -> f32;

    fn next_f64(&mut self) -> f64;

    fn next_gaussian(&mut self) -> f64;

    fn fork(&mut self) -> Self;

    fn fork_at<T>(&mut self, pos: T) -> Self
    where
        T: Into<IVec3>;

    fn fork_hash(&mut self, seed: impl AsRef<[u8]>) -> Self;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct GaussianBank(Option<u64>);

impl GaussianBank {
    pub(crate) fn next(&mut self, mut next_double: impl FnMut() -> f64) -> f64 {
        if let Some(bits) = self.0.take() {
            return f64::from_bits(bits);
        }
        loop {
            let x = 2.0 * next_double() - 1.0;
            let y = 2.0 * next_double() - 1.0;
            let radius_squared = x * x + y * y;
            if radius_squared < 1.0 && radius_squared != 0.0 {
                let multiplier = libm::sqrt(-2.0 * libm::log(radius_squared) / radius_squared);
                self.0 = Some((y * multiplier).to_bits());
                return x * multiplier;
            }
        }
    }
}

pub fn block_pos_seed<T>(pos: T) -> u64
where
    T: Into<IVec3>,
{
    let pos = pos.into();
    let mut l = i64::from(pos.x.wrapping_mul(3129871))
        ^ i64::from(pos.z).wrapping_mul(116129781)
        ^ i64::from(pos.y);
    l = l
        .wrapping_mul(l)
        .wrapping_mul(42317861)
        .wrapping_add(l.wrapping_mul(11));
    (l >> 16) as u64
}

pub fn shuffle<T, R: Random>(items: &mut [T], rng: &mut R) {
    let mut rest = items;
    while let Some((last, head)) = core::mem::take(&mut rest).split_last_mut()
        && !head.is_empty()
    {
        let swap_to = rng.next_i32_bound((head.len() + 1) as i32) as usize;
        if let Some(other) = head.get_mut(swap_to) {
            core::mem::swap(last, other);
        }
        rest = head;
    }
}

pub fn shuffled<T: Clone, R: Random>(items: &[T], rng: &mut R) -> Vec<T> {
    let mut copy = items.to_vec();
    shuffle(&mut copy, rng);
    copy
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::legacy::LegacyRandom;

    #[test]
    fn block_pos_seed_matches_java() {
        for (pos, expected) in [
            ([100, 64, 100], -52100398098179i64),
            ([5, 64, 19], -38667155502638),
            ([-2048, -64, 3000], -67643415488191),
            ([0, 0, 0], 0),
            ([-1, -1, -1], 60311958933234),
        ] {
            let pos = IVec3::new(pos[0], pos[1], pos[2]);
            assert_eq!(block_pos_seed(pos) as i64, expected, "{pos:?}");
        }
    }

    #[test]
    fn a_legacy_positional_factory_matches_java() {
        let mut root = LegacyRandom::new(42);
        assert_eq!(
            root.clone().fork_hash("minecraft:bedrock_roof"),
            LegacyRandom::new(-5025562857781560243i64 as u64)
        );
        assert_eq!(
            root.clone().fork_hash("minecraft:bedrock_floor"),
            LegacyRandom::new(-5025562856259330031i64 as u64)
        );
        assert_eq!(
            root.clone().fork_hash("octave_-3"),
            LegacyRandom::new(-5025562857811928990i64 as u64)
        );
        assert_eq!(
            root.fork_at(IVec3::new(100, 64, 100)),
            LegacyRandom::new(5025539619815019018i64 as u64)
        );
    }
}
