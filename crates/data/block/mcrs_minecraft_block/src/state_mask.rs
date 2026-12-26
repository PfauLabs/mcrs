use std::sync::Arc;

use fixedbitset::FixedBitSet;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StateMask {
    first_word: usize,
    words: Arc<[u64]>,
}

impl StateMask {
    const BITS: usize = u64::BITS as usize;

    #[must_use]
    pub fn contains(&self, state: usize) -> bool {
        (state / Self::BITS)
            .checked_sub(self.first_word)
            .and_then(|word| self.words.get(word))
            .is_some_and(|word| word >> (state % Self::BITS) & 1 != 0)
    }

    pub fn states(&self) -> impl Iterator<Item = usize> {
        (self.first_word..)
            .zip(self.words.iter())
            .flat_map(|(index, &word)| {
                (0..Self::BITS)
                    .filter(move |bit| word >> bit & 1 != 0)
                    .map(move |bit| index * Self::BITS + bit)
            })
    }

    #[must_use]
    pub fn union<'a>(masks: impl IntoIterator<Item = &'a Self>) -> Self {
        masks.into_iter().flat_map(Self::states).collect()
    }
}

impl FromIterator<usize> for StateMask {
    fn from_iter<T: IntoIterator<Item = usize>>(states: T) -> Self {
        let mut bits = FixedBitSet::new();
        bits.extend(states);
        Self::from(bits)
    }
}

impl From<FixedBitSet> for StateMask {
    fn from(bits: FixedBitSet) -> Self {
        let (Some(first), Some(last)) = (bits.minimum(), bits.maximum()) else {
            return Self::default();
        };
        let first_word = first / Self::BITS;
        let mut words = vec![0_u64; last / Self::BITS - first_word + 1];
        for state in bits.ones() {
            if let Some(word) = words.get_mut(state / Self::BITS - first_word) {
                *word |= 1 << (state % Self::BITS);
            }
        }
        Self {
            first_word,
            words: words.into(),
        }
    }
}
