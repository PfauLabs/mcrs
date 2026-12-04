use core::fmt;

use mcrs_minecraft_registries::{Registries, Registry};
use mcrs_minecraft_resource::{Registered, RegistryValue, ResourceLocation};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct LootRegistriesMissing {
    pub registry: ResourceLocation<'static>,
}

impl LootRegistriesMissing {
    pub fn require<V: RegistryValue + 'static>(
        registries: &Registries,
    ) -> Result<&Registry<V>, Self> {
        registries.registry::<V>().ok_or(Self {
            registry: V::Registry::REGISTRY.location(),
        })
    }
}

impl fmt::Display for LootRegistriesMissing {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "the registry {} is not declared", self.registry)
    }
}

impl core::error::Error for LootRegistriesMissing {}
