use core::marker::PhantomData;

pub trait Label<const N: usize>: Copy + PartialEq + 'static {
    const ALL: [Self; N];

    fn name(self) -> &'static str;
}

#[macro_export]
macro_rules! labels {
    ($label:ident { $($variant:ident => $name:literal),+ $(,)? }) => {
        impl $crate::Label<{ [$($name),+].len() }> for $label {
            const ALL: [Self; [$($name),+].len()] = [$(Self::$variant),+];

            fn name(self) -> &'static str {
                match self {
                    $(Self::$variant => $name),+
                }
            }
        }
    };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tally<L, const N: usize> {
    counts: [u64; N],
    label: PhantomData<L>,
}

impl<L, const N: usize> Default for Tally<L, N> {
    fn default() -> Self {
        Self {
            counts: [0; N],
            label: PhantomData,
        }
    }
}

impl<L: Label<N>, const N: usize> Tally<L, N> {
    pub fn count(&mut self, label: L) {
        self.add(label, 1);
    }

    pub fn add(&mut self, label: L, amount: u64) {
        for (slot, _) in self
            .counts
            .iter_mut()
            .zip(L::ALL)
            .filter(|(_, listed)| *listed == label)
        {
            *slot = slot.saturating_add(amount);
        }
    }

    #[must_use]
    pub fn get(&self, label: L) -> u64 {
        self.iter()
            .find(|(listed, _)| *listed == label)
            .map_or(0, |(_, count)| count)
    }

    pub fn iter(&self) -> impl Iterator<Item = (L, u64)> {
        L::ALL.into_iter().zip(self.counts)
    }
}
