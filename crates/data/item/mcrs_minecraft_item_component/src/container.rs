use alloc::vec::Vec;
use core::num::NonZeroU8;

use crate::ItemComponent;
use crate::MaxStackSize;
use crate::PatchEntry;
use crate::entity_form::EntityForm;

#[derive(Clone, Debug, Default, PartialEq, Hash)]
#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
pub struct Container {
    slots: Vec<Option<ItemTemplate>>,
}

impl Container {
    pub const MAX_SLOTS: usize = 256;

    #[must_use]
    pub fn new(mut slots: Vec<Option<ItemTemplate>>) -> Option<Self> {
        while slots.last().is_some_and(Option::is_none) {
            slots.pop();
        }
        (slots.len() <= Self::MAX_SLOTS).then_some(Self { slots })
    }

    #[must_use]
    pub fn slots(&self) -> &[Option<ItemTemplate>] {
        &self.slots
    }
}

#[derive(Clone, Debug, PartialEq, Hash)]
pub struct ItemTemplate {
    pub kind: Kind,
    pub count: Count,
    pub(crate) patch: Vec<PatchEntry>,
}

impl ItemTemplate {
    #[must_use]
    pub fn new(kind: Kind, count: Count) -> Self {
        Self {
            kind,
            count,
            patch: Vec::new(),
        }
    }

    #[must_use]
    pub fn set<T: ItemComponent>(mut self, value: T) -> Self {
        set(&mut self.patch, value);
        self
    }

    #[must_use]
    pub fn unset<T: ItemComponent>(mut self) -> Self {
        unset::<T>(&mut self.patch);
        self
    }

    #[must_use]
    pub fn patch(&self) -> &[PatchEntry] {
        &self.patch
    }

    #[doc(hidden)]
    #[must_use]
    pub fn with_entry(mut self, entry: PatchEntry) -> Self {
        self.put_entry(entry);
        self
    }

    pub fn put_entry(&mut self, entry: PatchEntry) {
        put_entry(&mut self.patch, entry);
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

fn set<T: ItemComponent>(patch: &mut Vec<PatchEntry>, value: T) {
    put_entry(patch, value.into_entry());
}

fn unset<T: ItemComponent>(patch: &mut Vec<PatchEntry>) {
    if let Some(key) = T::builtin_key() {
        put_entry(patch, PatchEntry::Removal(key));
    } else {
        let key = T::patch_key();
        if let Ok(index) = patch.binary_search_by(|present| present.key().cmp(&key)) {
            patch.remove(index);
        }
    }
}

fn put_entry(patch: &mut Vec<PatchEntry>, entry: PatchEntry) {
    match patch.binary_search_by(|present| present.key().cmp(&entry.key())) {
        Ok(index) => {
            if let Some(present) = patch.get_mut(index) {
                *present = entry;
            }
        }
        Err(index) => patch.insert(index, entry),
    }
}

impl EntityForm for Container {}
