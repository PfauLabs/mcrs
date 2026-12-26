use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BabyBaseScale(pub f32);

impl BabyBaseScale {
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
