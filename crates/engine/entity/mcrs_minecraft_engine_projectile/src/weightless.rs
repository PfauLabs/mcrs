use bevy_ecs::component::Component;
use mcrs_minecraft_engine_entity_data::EntryValue;
use mcrs_minecraft_protocol_field::entity::MetaDataValue;

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[component(immutable)]
pub(crate) struct Weightless(pub(crate) bool);

impl EntryValue for Weightless {
    fn entry(&self) -> MetaDataValue<'static> {
        MetaDataValue::Boolean(self.0)
    }
}
