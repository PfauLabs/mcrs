use mcrs_minecraft_item_component::Unbreakable as Stored;
use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_shape::Holds;
use mcrs_minecraft_item_shape::Leaf;
use mcrs_minecraft_item_shape::Typed;
use mcrs_minecraft_item_shape::ValueRef;
use mcrs_minecraft_item_shape::ValueView;

use crate::Prototypes;
use crate::StackView;
use crate::StackWithTable;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unbreakable;

impl<'a> Typed<'a> for Unbreakable {
    const TYPE: ComponentType = ComponentType(DataComponentType::Unbreakable.id().number());

    fn read(value: ValueRef<'a>) -> Option<Self> {
        match value.view() {
            Ok(ValueView::Leaf(Leaf::Unit)) => Some(Self),
            _ => None,
        }
    }
}

impl<'a, P: Prototypes + ?Sized> Holds<'a, Unbreakable> for StackWithTable<'_, P> {
    fn get(&'a self) -> Option<Unbreakable> {
        StackView::get::<Stored>(self).map(|_| Unbreakable)
    }
}
