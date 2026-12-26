use crate::DebugType;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct DebugTypes(i32);

impl DebugTypes {
    pub const NONE: Self = Self(0);

    #[must_use]
    pub const fn contains(self, kind: DebugType) -> bool {
        self.0 & 1 << kind as i32 != 0
    }

    #[must_use]
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    #[must_use]
    pub const fn difference(self, other: Self) -> Self {
        Self(self.0 & !other.0)
    }

    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }
}

impl FromIterator<DebugType> for DebugTypes {
    fn from_iter<I: IntoIterator<Item = DebugType>>(kinds: I) -> Self {
        Self(
            kinds
                .into_iter()
                .fold(0, |bits, kind| bits | 1 << kind as i32),
        )
    }
}
