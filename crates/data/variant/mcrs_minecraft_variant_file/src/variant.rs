use alloc::collections::BTreeMap;
use alloc::vec::Vec;
use core::fmt;

use mcrs_minecraft_codec::is_default;
use mcrs_minecraft_entity::variant::{
    CatVariant, ChickenModel, ChickenVariant, CowModel, CowVariant, FrogVariant, PigModel,
    PigVariant, WolfVariant, WolfVariantAssets, ZombieNautilusModel, ZombieNautilusVariant,
};
use mcrs_minecraft_registries::{
    Named, Refs, Registries, Resolve, ResolveError, Resolved, registry_value,
};
use mcrs_minecraft_resource::{RegistryValue, ResourceLocationBuf};
use serde::{Deserialize, Serialize};

use mcrs_minecraft_entity::spawn_condition::SpawnSelector;

macro_rules! spawning_variant {
    (
        $file:ident for $value:ident {
            $($(#[$field_meta:meta])* $field:ident: $ty:ty),+ $(,)?
        }
    ) => {
        #[registry_value]
        #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
        #[serde(deny_unknown_fields)]
        pub struct $file<M: Refs = Resolved> {
            $($(#[$field_meta])* pub $field: $ty,)+
            pub spawn_conditions: Vec<SpawnSelector<M>>,
        }

        impl mcrs_minecraft_resource::RegistryValue for $file {
            type Registry = mcrs_minecraft_entity_data_key::registry_keys::$value;
        }

        impl SpawnConditions for $file {
            fn spawn_conditions(&self) -> &[SpawnSelector] {
                &self.spawn_conditions
            }
        }

        impl From<&$file> for $value {
            fn from(file: &$file) -> Self {
                $value { $($field: file.$field.clone(),)+ }
            }
        }

        impl From<$value> for $file {
            fn from(value: $value) -> Self {
                Self {
                    $($field: value.$field,)+
                    spawn_conditions: Vec::new(),
                }
            }
        }
    };
}

spawning_variant! {
    WolfVariantFile for WolfVariant {
        assets: WolfVariantAssets,
        baby_assets: WolfVariantAssets,
    }
}

spawning_variant! {
    PigVariantFile for PigVariant {
        #[serde(default, skip_serializing_if = "is_default")]
        model: PigModel,
        asset_id: ResourceLocationBuf,
        baby_asset_id: ResourceLocationBuf,
    }
}

spawning_variant! {
    CowVariantFile for CowVariant {
        #[serde(default, skip_serializing_if = "is_default")]
        model: CowModel,
        asset_id: ResourceLocationBuf,
        baby_asset_id: ResourceLocationBuf,
    }
}

spawning_variant! {
    ChickenVariantFile for ChickenVariant {
        #[serde(default, skip_serializing_if = "is_default")]
        model: ChickenModel,
        asset_id: ResourceLocationBuf,
        baby_asset_id: ResourceLocationBuf,
    }
}

spawning_variant! {
    ZombieNautilusVariantFile for ZombieNautilusVariant {
        #[serde(default, skip_serializing_if = "is_default")]
        model: ZombieNautilusModel,
        asset_id: ResourceLocationBuf,
    }
}

spawning_variant! {
    CatVariantFile for CatVariant {
        asset_id: ResourceLocationBuf,
        baby_asset_id: ResourceLocationBuf,
    }
}

spawning_variant! {
    FrogVariantFile for FrogVariant {
        asset_id: ResourceLocationBuf,
    }
}

pub trait SpawnConditions: Send + Sync + 'static {
    fn spawn_conditions(&self) -> &[SpawnSelector];
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SpawnSelectorsError {
    RegistryNotLoaded {
        type_name: &'static str,
    },
    Name {
        registry: ResourceLocationBuf,
        variant: ResourceLocationBuf,
        reason: ResolveError,
    },
}

impl fmt::Display for SpawnSelectorsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SpawnSelectorsError::RegistryNotLoaded { type_name } => {
                write!(f, "{type_name} is not loaded")
            }
            SpawnSelectorsError::Name {
                registry,
                variant,
                reason,
            } => write!(f, "{registry}: {variant}: {reason}"),
        }
    }
}

impl core::error::Error for SpawnSelectorsError {}

pub fn spawn_selectors<F: SpawnConditions + RegistryValue + 'static>(
    registries: &Registries,
) -> Result<BTreeMap<ResourceLocationBuf, Vec<SpawnSelector<Named>>>, SpawnSelectorsError> {
    let registry = registries
        .registry::<F>()
        .ok_or(SpawnSelectorsError::RegistryNotLoaded {
            type_name: core::any::type_name::<F>(),
        })?;
    registry
        .iter()
        .map(|(_, name, file)| {
            let selectors = file
                .spawn_conditions()
                .iter()
                .map(|selector| selector.name(registries))
                .collect::<Result<_, _>>()
                .map_err(|reason| SpawnSelectorsError::Name {
                    registry: registry.key().to_buf(),
                    variant: name.clone(),
                    reason,
                })?;
            Ok((name.clone(), selectors))
        })
        .collect()
}
