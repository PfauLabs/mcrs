use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_shape::Leaf;
use mcrs_minecraft_item_shape::Typed;
use mcrs_minecraft_item_shape::ValueRef;
use mcrs_minecraft_item_shape::ValueView;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct MaxDamage(pub i32);

impl Typed<'_> for MaxDamage {
    const TYPE: ComponentType = ComponentType(DataComponentType::MaxDamage.id().number());

    fn read(value: ValueRef<'_>) -> Option<Self> {
        match ValueView::of(value) {
            Ok(ValueView::Leaf(Leaf::Int(number))) => Some(Self(number)),
            _ => None,
        }
    }
}
