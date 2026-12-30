use mcrs_minecraft_entity_data_key::registry_keys::{FrogVariant, PigVariant};
use mcrs_minecraft_resource_id::Id;

#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
#[cfg_attr(feature = "bevy", component(immutable))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VariantId {
    Pig(Id<PigVariant>),
    Frog(Id<FrogVariant>),
}

impl VariantId {
    #[must_use]
    pub fn number(self) -> u16 {
        match self {
            Self::Pig(id) => id.number(),
            Self::Frog(id) => id.number(),
        }
    }
}
