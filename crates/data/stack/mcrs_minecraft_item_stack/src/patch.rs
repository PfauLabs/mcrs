use alloc::vec::Vec;
use core::ops::Deref;

use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_shape::NameLookup;
use mcrs_minecraft_item_shape::TypedWrite;
use mcrs_minecraft_item_shape::shapes::SHAPES;
use mcrs_minecraft_item_shape_codec::SavedSeed;
use mcrs_minecraft_numeric::{OnEqual, SortKey, SortedVec};

use crate::PatchEntry;
use crate::Prototype;
use crate::SavedError;
use crate::UndecodedWireValue;
use crate::patch_entry::PatchKey;

#[derive(Clone, Debug, Default, PartialEq, Hash)]
#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
pub struct Patch(SortedVec<PatchEntry, ByPatchKey>);

struct ByPatchKey;

impl<'a> SortKey<'a, PatchEntry> for ByPatchKey {
    type Key = PatchKey<'a>;

    fn key(entry: &'a PatchEntry) -> PatchKey<'a> {
        entry.key()
    }
}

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
        let unchanged = self
            .0
            .binary_search_by(|present| present.key().cmp(&entry.key()))
            .ok()
            .and_then(|index| self.0.get(index))
            .is_some_and(|present| *present == entry);
        if !unchanged {
            self.0.insert(entry, OnEqual::Replace);
        }
        !unchanged
    }

    pub fn set_typed<'a, T: TypedWrite<'a>, L: NameLookup>(
        &mut self,
        value: &T,
        names: &L,
        prototype: Option<&Prototype>,
    ) -> Result<bool, SavedError> {
        let mut bytes = Vec::new();
        SavedSeed::new(SHAPES, T::TYPE, names, &mut bytes)
            .ok_or(SavedError::UnknownComponentType)?
            .write(value)
            .map_err(|_| SavedError::BadShapedValue(T::TYPE))?;
        if prototype.is_some_and(|prototype| prototype.opaque_same(T::TYPE, &bytes)) {
            Ok(self.remove_type(T::TYPE))
        } else {
            Ok(self.put_entry(PatchEntry::Value(UndecodedWireValue::new(T::TYPE, bytes))))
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
