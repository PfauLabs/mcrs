use mcrs_minecraft_item_component::Count;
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
pub struct MaxStackSize(pub i32);

impl MaxStackSize {
    #[must_use]
    pub fn capacity(max: Option<Self>) -> u8 {
        max.map_or(1, |max| {
            u8::try_from(max.0.clamp(1, i32::from(Count::MAX))).unwrap_or(1)
        })
    }
}

impl Typed<'_> for MaxStackSize {
    const TYPE: ComponentType = ComponentType(DataComponentType::MaxStackSize.id().number());

    fn read(value: ValueRef<'_>) -> Option<Self> {
        match ValueView::of(value) {
            Ok(ValueView::Leaf(Leaf::Int(number))) => Some(Self(number)),
            _ => None,
        }
    }
}

impl Serialize for MaxStackSize {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_i32(self.0)
    }
}

impl TypedWrite<'_> for MaxStackSize {}
