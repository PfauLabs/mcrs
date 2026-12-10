use core::num::NonZeroU8;

use crate::ItemComponent;
use crate::MaxStackSize;
use crate::Patch;
use crate::PatchEntry;

#[derive(Clone, Debug, PartialEq, Hash)]
pub struct ItemTemplate {
    pub kind: Kind,
    pub count: Count,
    patch: Patch,
}

impl ItemTemplate {
    #[must_use]
    pub fn new(kind: Kind, count: Count) -> Self {
        Self {
            kind,
            count,
            patch: Patch::default(),
        }
    }

    #[must_use]
    pub fn set<T: ItemComponent>(mut self, value: T) -> Self {
        self.patch.put_entry(value.into_entry());
        self
    }

    #[must_use]
    pub fn unset<T: ItemComponent>(mut self) -> Self {
        match T::builtin_key() {
            Some(key) => self.patch.put_entry(PatchEntry::Removal(key)),
            None => self.patch.remove::<T>(),
        };
        self
    }

    #[must_use]
    pub fn patch(&self) -> &Patch {
        &self.patch
    }

    pub fn patch_mut(&mut self) -> &mut Patch {
        &mut self.patch
    }

    #[doc(hidden)]
    #[must_use]
    pub fn with_entry(mut self, entry: PatchEntry) -> Self {
        self.put_entry(entry);
        self
    }

    pub fn put_entry(&mut self, entry: PatchEntry) {
        self.patch.put_entry(entry);
    }

    pub fn retain(&mut self, keep: impl FnMut(&PatchEntry) -> bool) {
        self.patch.retain(keep);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
pub struct Count(NonZeroU8);

impl Count {
    pub const MAX: u8 = 99;

    pub const ONE: Self = Self(NonZeroU8::MIN);

    #[must_use]
    pub fn new(count: u8) -> Option<Self> {
        NonZeroU8::new(count)
            .filter(|count| count.get() <= Self::MAX)
            .map(Self)
    }

    #[must_use]
    pub fn capacity(max: Option<&MaxStackSize>) -> u8 {
        max.map_or(1, |max| {
            u8::try_from(max.0.clamp(1, i32::from(Self::MAX))).unwrap_or(1)
        })
    }

    #[must_use]
    pub fn get(self) -> u8 {
        self.0.get()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
pub struct Kind(pub u16);
