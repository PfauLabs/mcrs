#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EntityLight {
    pub block: u8,
    pub sky: u8,
}

impl EntityLight {
    pub const OPEN_SKY: EntityLight = EntityLight { block: 0, sky: 15 };
}

#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HostLight;

#[cfg_attr(feature = "bevy", derive(bevy_ecs::schedule::SystemSet))]
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct EntityLightSystems;
