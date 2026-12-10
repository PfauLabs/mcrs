use alloc::vec::Vec;
use core::ops::Deref;

use mcrs_minecraft_item_component_key::component_type::ComponentType;

use crate::ItemComponent;
use crate::PatchEntry;
use crate::patch_key::PatchKey;

#[derive(Clone, Debug, Default, PartialEq, Hash)]
#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
pub struct Patch(Vec<PatchEntry>);

impl Deref for Patch {
    type Target = [PatchEntry];

    fn deref(&self) -> &[PatchEntry] {
        &self.0
    }
}

impl<'a> IntoIterator for &'a Patch {
    type Item = &'a PatchEntry;
    type IntoIter = core::slice::Iter<'a, PatchEntry>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl Patch {
    pub fn put_entry(&mut self, entry: PatchEntry) -> bool {
        match self
            .0
            .binary_search_by(|present| present.key().cmp(&entry.key()))
        {
            Ok(index) => match self.0.get_mut(index) {
                Some(present) if *present != entry => {
                    *present = entry;
                    true
                }
                _ => false,
            },
            Err(index) => {
                self.0.insert(index, entry);
                true
            }
        }
    }

    pub(crate) fn remove<T: ItemComponent>(&mut self) -> bool {
        let before = self.0.len();
        self.0.retain(|entry| !T::is_entry_of(entry));
        self.0.len() != before
    }

    pub fn remove_type(&mut self, component: ComponentType) -> bool {
        let before = self.0.len();
        self.0
            .retain(|entry| entry.key() != PatchKey::UndecodedWire(component));
        self.0.len() != before
    }

    pub fn set<T: ItemComponent>(&mut self, value: T, base: Option<&T>) -> bool {
        if base == Some(&value) {
            self.remove::<T>()
        } else {
            self.put_entry(value.into_entry())
        }
    }

    pub fn unset<T: ItemComponent>(&mut self, base: Option<&T>) -> bool {
        match (base, T::builtin_key()) {
            (Some(_), Some(key)) => self.put_entry(PatchEntry::Removal(key)),
            _ => self.remove::<T>(),
        }
    }

    pub(crate) fn retain(&mut self, keep: impl FnMut(&PatchEntry) -> bool) {
        self.0.retain(keep);
    }
}
