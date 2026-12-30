use alloc::vec::Vec;

use mcrs_minecraft_entity_data_key::registry_keys::DamageType;
use mcrs_minecraft_resource_id::Id;

use crate::DamageTags;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "bevy", derive(bevy_ecs::resource::Resource))]
pub struct DamageTypeRules {
    rows: Vec<DamageTags>,
}

impl DamageTypeRules {
    #[must_use]
    pub fn new(rows: impl IntoIterator<Item = DamageTags>) -> Self {
        Self {
            rows: rows.into_iter().collect(),
        }
    }

    #[must_use]
    pub fn tags(&self, damage_type: Id<DamageType>) -> DamageTags {
        self.rows
            .get(damage_type.index())
            .copied()
            .unwrap_or_default()
    }
}
