use std::collections::HashMap;

use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_entity_visual::VariantId;

use crate::frame_queries::VariantEntry;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VariantTextures {
    pub adult: &'static str,
    pub baby: Option<&'static str>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VariantInfo {
    pub adult: VariantEntry,
    pub baby_asset: Option<u64>,
    pub replaces: Option<VariantTextures>,
}

impl VariantInfo {
    #[must_use]
    pub fn entry(&self, baby: bool) -> VariantEntry {
        match (self.baby_asset, baby) {
            (Some(asset), true) => VariantEntry {
                asset,
                ..self.adult
            },
            _ => self.adult,
        }
    }

    #[must_use]
    pub fn replacement(&self, short: &str) -> Option<u64> {
        let replaced = self.replaces?;
        if short == replaced.adult {
            Some(self.adult.asset)
        } else if replaced.baby == Some(short) {
            Some(self.baby_asset.unwrap_or(self.adult.asset))
        } else {
            None
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct VariantKey {
    pub kind: EntityType,
    pub number: u16,
}

#[derive(Clone, Debug, Default)]
pub struct Variants {
    table: HashMap<VariantKey, VariantInfo>,
    kinds: HashMap<EntityType, VariantKind>,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct VariantKind {
    pub default: u16,
    pub unknown: VariantInfo,
}

impl Variants {
    pub(crate) fn insert(&mut self, key: VariantKey, info: VariantInfo) {
        self.table.insert(key, info);
    }

    pub(crate) fn insert_kind(&mut self, kind: EntityType, info: VariantKind) {
        self.kinds.insert(kind, info);
    }

    #[must_use]
    pub fn get(&self, kind: EntityType, variant: Option<VariantId>) -> Option<VariantInfo> {
        let of_kind = self.kinds.get(&kind)?;
        let number = variant.map_or(of_kind.default, VariantId::number);
        let entry = self.table.get(&VariantKey { kind, number }).copied();
        Some(entry.unwrap_or_else(|| {
            let unknown = of_kind.unknown;
            VariantInfo {
                replaces: variant.and(unknown.replaces),
                ..unknown
            }
        }))
    }
}
