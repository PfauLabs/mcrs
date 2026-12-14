use alloc::vec::Vec;
use core::mem;
use core::ops::Deref;

use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_shape::NameLookup;
use mcrs_minecraft_item_shape::TypedWrite;
use mcrs_minecraft_item_shape::shapes::SHAPES;
use mcrs_minecraft_item_shape_codec::SavedSeed;

use crate::PatchEntry;
use crate::Prototype;
use crate::SavedError;
use crate::UndecodedWireValue;
use crate::patch_entry::PatchKey;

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
                let mut carried = entry;
                for slot in self.0.iter_mut().skip(index) {
                    mem::swap(&mut carried, slot);
                }
                self.0.push(carried);
                true
            }
        }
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
