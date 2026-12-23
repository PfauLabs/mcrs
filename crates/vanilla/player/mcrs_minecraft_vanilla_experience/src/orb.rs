use bevy_ecs::component::Component;
use bevy_ecs::entity::Entity;
use bevy_ecs::message::Message;
use glam::DVec3;
use mcrs_minecraft_engine_entity_data::EntryValue;
use mcrs_minecraft_entity_key::BirthSource;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_field::entity::MetaDataValue;

pub(crate) const ORB_VALUE_DATA_INDEX: u8 = 8;

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[component(immutable)]
pub(crate) struct ExperienceOrbValue(pub(crate) i16);

impl EntryValue for ExperienceOrbValue {
    fn entry(&self) -> MetaDataValue<'static> {
        MetaDataValue::VarInt(VarInt(i32::from(self.0)))
    }
}

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExperienceOrb {
    pub value: i16,
    pub count: i32,
    pub merge_group: u8,
    pub tick_count: u32,
    pub followed: Option<Entity>,
}

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct ExperienceTakeDelay(pub(crate) u8);

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct ExperienceDirty(pub(crate) bool);

#[derive(Message, Clone, Copy, Debug)]
pub struct ExperienceSpawnRequest {
    pub position: DVec3,
    pub direction: DVec3,
    pub amount: i32,
    pub source: BirthSource,
    pub split: bool,
}

#[derive(Message, Clone, Copy, Debug)]
pub(crate) struct ExperienceAward {
    pub(crate) player: Entity,
    pub(crate) points: i32,
}
