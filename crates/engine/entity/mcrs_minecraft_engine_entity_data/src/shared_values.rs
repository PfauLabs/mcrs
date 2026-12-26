use bevy_ecs::component::Component;
use mcrs_minecraft_item::Text;
use mcrs_minecraft_protocol_field::entity::MetaDataValue;
use mcrs_minecraft_protocol_field::entity_data_index::{
    SHARED_FLAG_GLOWING, SHARED_FLAG_INVISIBLE, SHARED_FLAG_ON_FIRE,
};
use mcrs_minecraft_registries::Named;

use crate::entry_value::{EntryValue, entry_value, flag_value};

flag_value!(OnFire = SHARED_FLAG_ON_FIRE);
flag_value!(Invisible = SHARED_FLAG_INVISIBLE);
flag_value!(Glowing = SHARED_FLAG_GLOWING);
entry_value!(NameVisible(bool) = false => MetaDataValue::Boolean);

#[derive(Component, Clone, Debug, Default, PartialEq)]
#[component(immutable)]
pub struct CustomName(pub Option<Text<Named>>);

impl EntryValue for CustomName {
    fn entry(&self) -> MetaDataValue<'static> {
        MetaDataValue::OptionalText(self.0.clone())
    }
}
