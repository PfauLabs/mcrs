use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::Res;
use bevy_ecs::system::ResMut;
use mcrs_minecraft_damage::DamageTags;
use mcrs_minecraft_damage::DamageTypeRules;
use mcrs_minecraft_entity::EntityTypeData;
use mcrs_minecraft_entity_data_key::damage_type_tag_keys;
use mcrs_minecraft_entity_data_key::registry_keys::DamageType;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_entity_type_key::entity_type_tag_keys;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_resource::TagKey;

struct TagBit {
    tag: TagKey<'static, DamageType>,
    bit: DamageTags,
}

const TAGS: [TagBit; 8] = [
    TagBit {
        tag: damage_type_tag_keys::BYPASSES_ARMOR,
        bit: DamageTags::BYPASSES_ARMOR,
    },
    TagBit {
        tag: damage_type_tag_keys::BYPASSES_COOLDOWN,
        bit: DamageTags::BYPASSES_COOLDOWN,
    },
    TagBit {
        tag: damage_type_tag_keys::BYPASSES_EFFECTS,
        bit: DamageTags::BYPASSES_EFFECTS,
    },
    TagBit {
        tag: damage_type_tag_keys::BYPASSES_RESISTANCE,
        bit: DamageTags::BYPASSES_RESISTANCE,
    },
    TagBit {
        tag: damage_type_tag_keys::IS_FIRE,
        bit: DamageTags::IS_FIRE,
    },
    TagBit {
        tag: damage_type_tag_keys::IS_FALL,
        bit: DamageTags::IS_FALL,
    },
    TagBit {
        tag: damage_type_tag_keys::NO_KNOCKBACK,
        bit: DamageTags::NO_KNOCKBACK,
    },
    TagBit {
        tag: damage_type_tag_keys::BYPASSES_INVULNERABILITY,
        bit: DamageTags::BYPASSES_INVULNERABILITY,
    },
];

pub(crate) fn bake_damage_types(
    registries: Res<CurrentRegistries>,
    mut rules: ResMut<DamageTypeRules>,
) {
    let count = registries
        .entries::<DamageType>()
        .map_or(0, |entries| entries.len());
    let mut rows = vec![DamageTags::empty(); count];
    if let Some(tags) = registries.tags::<DamageType>() {
        for TagBit { tag, bit } in TAGS {
            let Some(tag) = tags.id(tag) else {
                continue;
            };
            for member in tags.members(tag) {
                if let Some(row) = rows.get_mut(member.index()) {
                    *row = row.union(bit);
                }
            }
        }
    }
    let baked = DamageTypeRules::new(rows);
    if *rules != baked {
        *rules = baked;
    }
}

#[derive(Resource, Debug, PartialEq, Eq)]
pub struct ImmunityTable {
    rows: Vec<DamageTags>,
}

impl Default for ImmunityTable {
    fn default() -> Self {
        Self::baked(None)
    }
}

impl ImmunityTable {
    #[must_use]
    pub fn immune(&self, entity_type: EntityType) -> DamageTags {
        self.rows
            .get(entity_type.id().number() as usize)
            .copied()
            .unwrap_or_default()
    }

    fn baked(registries: Option<&CurrentRegistries>) -> Self {
        let mut rows = vec![DamageTags::empty(); EntityType::ALL.len()];
        let fall_immune = registries.and_then(|registries| {
            let tags = registries.tags::<EntityType>()?;
            let tag = tags.id(entity_type_tag_keys::FALL_DAMAGE_IMMUNE)?;
            let entries = registries.entries::<EntityType>()?;
            Some((tags, tag, entries))
        });
        for &entity_type in EntityType::ALL {
            let Some(row) = rows.get_mut(entity_type.id().number() as usize) else {
                continue;
            };
            if EntityTypeData::of(entity_type).is_some_and(|kind| kind.fire_immune) {
                *row = row.union(DamageTags::IS_FIRE);
            }
            let fall = fall_immune.as_ref().is_some_and(|(tags, tag, entries)| {
                entries
                    .by_name(entity_type.location())
                    .is_some_and(|id| tags.contains(*tag, id))
            });
            if fall {
                *row = row.union(DamageTags::IS_FALL);
            }
        }
        Self { rows }
    }
}

pub(crate) fn bake_immunity(registries: Res<CurrentRegistries>, mut table: ResMut<ImmunityTable>) {
    table.set_if_neq(ImmunityTable::baked(Some(&registries)));
}
