use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct VariantIndices {
    pub variant: Option<u8>,
    pub sound_variant: Option<u8>,
}

impl VariantIndices {
    const NONE: Self = Self {
        variant: None,
        sound_variant: None,
    };

    const fn new(variant: u8, sound_variant: u8) -> Self {
        Self {
            variant: Some(variant),
            sound_variant: Some(sound_variant),
        }
    }

    #[must_use]
    pub const fn of(entity_type: EntityType) -> Self {
        match entity_type {
            EntityType::Pig => Self::new(19, 20),
            EntityType::Cow | EntityType::Chicken => Self::new(18, 19),
            _ => Self::NONE,
        }
    }
}
