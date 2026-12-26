use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tame;

impl Tame {
    #[must_use]
    pub const fn of(entity_type: EntityType) -> Option<Self> {
        match entity_type {
            EntityType::Cat | EntityType::Wolf => Some(Self),
            _ => None,
        }
    }
}
