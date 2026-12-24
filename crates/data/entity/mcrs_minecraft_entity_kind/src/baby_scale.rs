use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;

#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BabyScale(pub f32);

impl BabyScale {
    #[must_use]
    pub const fn of(entity_type: EntityType) -> Self {
        match entity_type {
            EntityType::Pig
            | EntityType::Cow
            | EntityType::Sheep
            | EntityType::Cat
            | EntityType::Wolf
            | EntityType::Zombie
            | EntityType::Husk
            | EntityType::Drowned
            | EntityType::Mooshroom
            | EntityType::PolarBear
            | EntityType::Villager
            | EntityType::ArmorStand => Self(0.5),
            _ => Self(1.0),
        }
    }
}
