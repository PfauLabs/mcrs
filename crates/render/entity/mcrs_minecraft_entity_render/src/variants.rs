use std::collections::HashMap;

use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_entity_visual::VariantId;

use crate::frame_queries::VariantEntry;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VariantInfo {
    pub adult: VariantEntry,
    pub baby_asset: Option<u64>,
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
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct VariantKey {
    pub kind: EntityType,
    pub number: u16,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Variants {
    table: HashMap<VariantKey, VariantInfo>,
    defaults: HashMap<EntityType, u16>,
}

impl Variants {
    pub(crate) fn insert(&mut self, key: VariantKey, info: VariantInfo) {
        self.table.insert(key, info);
    }

    pub(crate) fn set_default(&mut self, kind: EntityType, number: u16) {
        self.defaults.insert(kind, number);
    }

    #[must_use]
    pub(crate) fn get(&self, kind: EntityType, variant: Option<VariantId>) -> Option<&VariantInfo> {
        let number = match variant {
            Some(id) => id.number(),
            None => *self.defaults.get(&kind)?,
        };
        self.table.get(&VariantKey { kind, number })
    }
}
