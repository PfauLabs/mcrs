use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_shape::Leaf;
use mcrs_minecraft_item_shape::Typed;
use mcrs_minecraft_item_shape::TypedWrite;
use mcrs_minecraft_item_shape::ValueRef;
use mcrs_minecraft_item_shape::ValueView;
use serde::Serialize;
use serde::Serializer;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Damage(pub i32);

impl Typed<'_> for Damage {
    const TYPE: ComponentType = ComponentType(DataComponentType::Damage.id().number());

    fn read(value: ValueRef<'_>) -> Option<Self> {
        match ValueView::of(value) {
            Ok(ValueView::Leaf(Leaf::Int(number))) => Some(Self(number)),
            _ => None,
        }
    }
}

impl Serialize for Damage {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_i32(self.0)
    }
}

impl TypedWrite<'_> for Damage {}
