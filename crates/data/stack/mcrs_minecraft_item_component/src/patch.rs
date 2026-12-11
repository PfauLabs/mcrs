use alloc::vec::Vec;
use core::ops::Deref;

use mcrs_minecraft_item_component_key::component_type::ComponentType;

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

    pub fn remove_type(&mut self, component: ComponentType) -> bool {
        let before = self.0.len();
        self.0
            .retain(|entry| entry.key() != PatchKey::Type(component));
        self.0.len() != before
    }

    pub(crate) fn retain(&mut self, keep: impl FnMut(&PatchEntry) -> bool) {
        self.0.retain(keep);
    }
}
