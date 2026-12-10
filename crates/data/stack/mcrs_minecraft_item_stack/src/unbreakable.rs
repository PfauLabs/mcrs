use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_shape::Leaf;
use mcrs_minecraft_item_shape::Typed;
use mcrs_minecraft_item_shape::ValueRef;
use mcrs_minecraft_item_shape::ValueView;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Unbreakable;

impl Typed<'_> for Unbreakable {
    const TYPE: ComponentType = ComponentType(DataComponentType::Unbreakable.id().number());

    fn read(value: ValueRef<'_>) -> Option<Self> {
        matches!(ValueView::of(value), Ok(ValueView::Leaf(Leaf::Unit))).then_some(Self)
    }
}
