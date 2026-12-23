use std::collections::BTreeSet;

use mcrs_minecraft_entity::variant::PigModel;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_registries::Registries;
use mcrs_minecraft_resource::{RegistryValue, ResourceLocation, ResourceLocationBuf};
use mcrs_minecraft_variant_file::variant::{FrogVariantFile, PigVariantFile};
use mcrs_molang::string_hash;

use crate::climate::Climate;
use crate::frame_queries::VariantEntry;
use crate::variants::{VariantInfo, VariantKey, VariantKind, VariantTextures, Variants};

pub(crate) trait VariantSource: RegistryValue + 'static {
    const TEXTURES: VariantTextures;

    fn climate(&self, identifier: &str) -> Option<Climate>;

    fn number(_climate: Climate) -> f32 {
        0.0
    }

    fn asset(&self) -> &ResourceLocationBuf;

    fn baby_asset(&self) -> Option<&ResourceLocationBuf> {
        None
    }

    fn model(&self) -> &'static str {
        ""
    }
}

impl VariantSource for PigVariantFile {
    const TEXTURES: VariantTextures = VariantTextures {
        adult: "default",
        baby: Some("baby_default"),
    };

    fn climate(&self, identifier: &str) -> Option<Climate> {
        let climate = Climate::of_built_in("pig", identifier, self.asset_id.as_str())?;
        (self.baby_asset_id.as_str().strip_suffix("_baby") == Some(self.asset_id.as_str()))
            .then_some(climate)
    }

    fn asset(&self) -> &ResourceLocationBuf {
        &self.asset_id
    }

    fn baby_asset(&self) -> Option<&ResourceLocationBuf> {
        Some(&self.baby_asset_id)
    }

    fn model(&self) -> &'static str {
        match self.model {
            PigModel::Normal => "normal",
            PigModel::Cold => "cold",
        }
    }
}

impl VariantSource for FrogVariantFile {
    const TEXTURES: VariantTextures = VariantTextures {
        adult: "temperate",
        baby: None,
    };

    fn climate(&self, identifier: &str) -> Option<Climate> {
        Climate::of_built_in("frog", identifier, self.asset_id.as_str())
    }

    fn number(climate: Climate) -> f32 {
        climate.frog_number()
    }

    fn asset(&self) -> &ResourceLocationBuf {
        &self.asset_id
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VariantImages {
    Replacing,
    All,
}

#[derive(Clone, Copy, Debug)]
pub struct VariantRegistry {
    pub(crate) kind: EntityType,
    pub(crate) default: &'static str,
    pub add: fn(&Registries, &VariantRegistry, VariantImages, &mut Variants, &mut BTreeSet<String>),
}

pub const VARIANT_REGISTRIES: [VariantRegistry; 2] = [
    VariantRegistry {
        kind: EntityType::Pig,
        default: "minecraft:temperate",
        add: add_variants::<PigVariantFile>,
    },
    VariantRegistry {
        kind: EntityType::Frog,
        default: "minecraft:temperate",
        add: add_variants::<FrogVariantFile>,
    },
];

fn add_variants<V: VariantSource>(
    registries: &Registries,
    registry: &VariantRegistry,
    images: VariantImages,
    variants: &mut Variants,
    identifiers: &mut BTreeSet<String>,
) {
    let entries = registries.registry::<V>();
    for (id, identifier, entry) in entries.iter().flat_map(|entries| entries.iter()) {
        let asset = entry.asset().to_string();
        let baby_asset = entry.baby_asset().map(ToString::to_string);
        let identifier = identifier.to_string();
        let built_in = entry.climate(&identifier);
        let climate = built_in.unwrap_or(Climate::Temperate);
        let info = VariantInfo {
            adult: VariantEntry {
                id: V::number(climate),
                climate: climate.hash(),
                identifier: string_hash(&identifier),
                asset: string_hash(&asset),
                model: string_hash(entry.model()),
            },
            baby_asset: baby_asset.as_deref().map(string_hash),
            replaces: built_in.is_none().then_some(V::TEXTURES),
        };
        if images == VariantImages::All || info.replaces.is_some() {
            identifiers.insert(asset);
            identifiers.extend(baby_asset);
        }
        let key = VariantKey {
            kind: registry.kind,
            number: id.number(),
        };
        variants.insert(key, info);
    }
    let default = ResourceLocation::read(registry.default)
        .ok()
        .and_then(|name| entries?.by_name(name))
        .map_or(0, mcrs_minecraft_resource_id::Id::number);
    let empty = string_hash("");
    let unknown = VariantInfo {
        adult: VariantEntry {
            id: V::number(Climate::Temperate),
            climate: Climate::Temperate.hash(),
            identifier: empty,
            asset: empty,
            model: empty,
        },
        baby_asset: None,
        replaces: Some(V::TEXTURES),
    };
    variants.insert_kind(registry.kind, VariantKind { default, unknown });
}
