use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AgeScale(pub f32);

impl AgeScale {
    #[must_use]
    pub const fn of(entity_type: EntityType) -> Self {
        match entity_type {
            EntityType::HappyGhast => Self(0.2375),
            EntityType::Turtle => Self(0.3),
            EntityType::Goat => Self(0.55),
            EntityType::Camel | EntityType::CamelHusk | EntityType::Armadillo => Self(0.6),
            EntityType::Dolphin => Self(0.65),
            _ => Self(0.5),
        }
    }
}
