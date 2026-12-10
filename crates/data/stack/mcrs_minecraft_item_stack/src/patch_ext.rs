use alloc::vec::Vec;

use mcrs_minecraft_item_component::Patch;
use mcrs_minecraft_item_component::PatchEntry;
use mcrs_minecraft_item_component::UndecodedWireValue;
use mcrs_minecraft_item_shape::NameLookup;
use mcrs_minecraft_item_shape::SavedSeed;
use mcrs_minecraft_item_shape::TypedWrite;
use mcrs_minecraft_item_shape::shapes::SHAPES;

use crate::Prototype;
use crate::SavedError;

pub trait PatchExt {
    fn set_typed<'a, T: TypedWrite<'a>, L: NameLookup>(
        &mut self,
        value: &T,
        names: &L,
        prototype: Option<&Prototype>,
    ) -> Result<bool, SavedError>;
}

impl PatchExt for Patch {
    fn set_typed<'a, T: TypedWrite<'a>, L: NameLookup>(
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
            Ok(
                self.put_entry(PatchEntry::UndecodedWire(UndecodedWireValue::new(
                    T::TYPE,
                    None,
                    bytes,
                ))),
            )
        }
    }
}
