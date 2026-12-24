use alloc::vec::Vec;

use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_shape::Leaf;
use mcrs_minecraft_item_shape::Typed;
use mcrs_minecraft_item_shape::ValueRef;
use mcrs_minecraft_item_shape::ValueView;

use crate::PatchEntry;
use crate::UndecodedWireValue;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CreativeSlotLock;

impl Typed<'_> for CreativeSlotLock {
    const TYPE: ComponentType = ComponentType(DataComponentType::CreativeSlotLock.id().number());

    fn read(value: ValueRef<'_>) -> Option<Self> {
        matches!(ValueView::of(value), Ok(ValueView::Leaf(Leaf::Unit))).then_some(Self)
    }
}

impl CreativeSlotLock {
    #[must_use]
    pub fn patch_entry() -> PatchEntry {
        PatchEntry::Value(UndecodedWireValue::new(Self::TYPE, Vec::new()))
    }
}
