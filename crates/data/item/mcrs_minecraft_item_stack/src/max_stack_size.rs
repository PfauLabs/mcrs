use crate::Prototypes;
use crate::StackView;
use crate::StackWithTable;
use mcrs_minecraft_item_component::MaxStackSize as Stored;
use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_shape::Holds;
use mcrs_minecraft_item_shape::Leaf;
use mcrs_minecraft_item_shape::Typed;
use mcrs_minecraft_item_shape::TypedWrite;
use mcrs_minecraft_item_shape::ValueRef;
use mcrs_minecraft_item_shape::ValueView;
use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct MaxStackSize(pub i32);

impl<'a> Typed<'a> for MaxStackSize {
    const TYPE: ComponentType = ComponentType(DataComponentType::MaxStackSize.id().number());

    fn read(value: ValueRef<'a>) -> Option<Self> {
        match value.view() {
            Ok(ValueView::Leaf(Leaf::Int(int))) => Some(Self(int)),
            _ => None,
        }
    }
}

impl<'a, P: Prototypes + ?Sized> Holds<'a, MaxStackSize> for StackWithTable<'_, P> {
    fn get(&'a self) -> Option<MaxStackSize> {
        StackView::get::<Stored>(self).map(|stored| MaxStackSize(stored.0))
    }
}

impl TypedWrite<'_> for MaxStackSize {}
