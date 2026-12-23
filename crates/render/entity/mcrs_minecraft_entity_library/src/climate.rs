use mcrs_minecraft_entity_animation::{PropertyDeclarations, PropertyError, PropertyKind};
use mcrs_molang::string_hash;

pub const CLIMATE_VARIANT: &str = "minecraft:climate_variant";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Climate {
    Temperate,
    Cold,
    Warm,
}

impl Climate {
    pub(crate) const ALL: [Self; 3] = [Self::Temperate, Self::Cold, Self::Warm];

    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Temperate => "temperate",
            Self::Cold => "cold",
            Self::Warm => "warm",
        }
    }

    pub(crate) const fn frog_number(self) -> f32 {
        match self {
            Self::Temperate => 0.0,
            Self::Cold => 1.0,
            Self::Warm => 2.0,
        }
    }

    pub(crate) fn hash(self) -> u64 {
        string_hash(self.name())
    }

    pub(crate) fn of_built_in(folder: &str, identifier: &str, asset: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|climate| {
            let name = climate.name();
            identifier.strip_prefix("minecraft:") == Some(name)
                && asset
                    .strip_prefix("minecraft:entity/")
                    .and_then(|path| path.strip_prefix(folder))
                    .and_then(|path| path.strip_prefix('/'))
                    .and_then(|file| file.strip_prefix(folder))
                    .and_then(|file| file.strip_prefix('_'))
                    == Some(name)
        })
    }
}

pub fn declare_host_properties(properties: &mut PropertyDeclarations) -> Result<(), PropertyError> {
    let values = [Climate::Temperate, Climate::Warm, Climate::Cold];
    let values = values.map(|climate| climate.name().to_owned()).to_vec();
    properties
        .declare(CLIMATE_VARIANT, PropertyKind::Text(values))
        .map(drop)
}

pub fn host_properties() -> Result<PropertyDeclarations, PropertyError> {
    let mut properties = PropertyDeclarations::default();
    declare_host_properties(&mut properties)?;
    Ok(properties)
}
