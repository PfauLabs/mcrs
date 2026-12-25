use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::Res;
use bevy_ecs::system::ResMut;
use mcrs_minecraft_damage::DamageSource;
use mcrs_minecraft_damage::DamageTags;
use mcrs_minecraft_damage::DamageTypeRules;
use mcrs_minecraft_engine_dimension::GameRules;
use mcrs_minecraft_entity_data_key::damage_type_tag_keys;
use mcrs_minecraft_entity_data_key::registry_keys::{DAMAGE_TYPE, DamageType};
use mcrs_minecraft_entity_kind::FireImmune;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_entity_type_key::entity_type_tag_keys;
use mcrs_minecraft_game_rule_key::game_rule_keys::GameRule;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_resource::{Registered, ResourceKey, TagKey};
use mcrs_minecraft_resource_id::Id;

struct TagBit<R> {
    tag: TagKey<'static, R>,
    bit: DamageTags,
}

const TAGS: [TagBit<DamageType>; 11] = [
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
    TagBit {
        tag: damage_type_tag_keys::IS_DROWNING,
        bit: DamageTags::IS_DROWNING,
    },
    TagBit {
        tag: damage_type_tag_keys::IS_FREEZING,
        bit: DamageTags::IS_FREEZING,
    },
    TagBit {
        tag: damage_type_tag_keys::BYPASSES_ENCHANTMENTS,
        bit: DamageTags::BYPASSES_ENCHANTMENTS,
    },
];

const FALL_IMMUNE: TagBit<EntityType> = TagBit {
    tag: entity_type_tag_keys::FALL_DAMAGE_IMMUNE,
    bit: DamageTags::IS_FALL,
};

const SWITCHES: [(GameRule, DamageTags); 4] = [
    (GameRule::FallDamage, DamageTags::IS_FALL),
    (GameRule::FireDamage, DamageTags::IS_FIRE),
    (GameRule::DrowningDamage, DamageTags::IS_DROWNING),
    (GameRule::FreezeDamage, DamageTags::IS_FREEZING),
];

pub(crate) fn switched_off(rules: &GameRules) -> DamageTags {
    SWITCHES
        .into_iter()
        .filter(|&(rule, _)| !rules.is_on(rule))
        .fold(DamageTags::empty(), |tags, (_, tag)| tags.union(tag))
}

#[must_use]
pub fn damage_type_of(source: &DamageSource) -> Option<Id<DamageType>> {
    Id::checked(u16::try_from(source.damage_type).ok()?, usize::MAX)
}

#[must_use]
pub fn damage_type_id(
    registries: &CurrentRegistries,
    key: ResourceKey<'static, DamageType>,
) -> Option<u32> {
    let id = registries.id_of(DAMAGE_TYPE.location(), key.location());
    if id.is_none() {
        tracing::error!(
            damage_type = %key.location(),
            "the registries hold no such damage type; its hits do not occur"
        );
    }
    id.map(u32::from)
}

fn mark_members<R: Registered>(
    registries: &CurrentRegistries,
    bits: impl IntoIterator<Item = TagBit<R>>,
    rows: &mut [DamageTags],
) {
    let Some(tags) = registries.tags::<R>() else {
        return;
    };
    for TagBit { tag, bit } in bits {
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

pub(crate) fn bake_damage_types(
    registries: Res<CurrentRegistries>,
    mut rules: ResMut<DamageTypeRules>,
) {
    let count = registries
        .entries::<DamageType>()
        .map_or(0, |entries| entries.len());
    let mut rows = vec![DamageTags::empty(); count];
    mark_members(&registries, TAGS, &mut rows);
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
        for &entity_type in EntityType::ALL {
            let Some(row) = rows.get_mut(entity_type.id().number() as usize) else {
                continue;
            };
            if FireImmune::of(entity_type).0 {
                *row = row.union(DamageTags::IS_FIRE);
            }
        }
        if let Some(registries) = registries {
            mark_members(registries, [FALL_IMMUNE], &mut rows);
        }
        Self { rows }
    }
}

pub(crate) fn bake_immunity(registries: Res<CurrentRegistries>, mut table: ResMut<ImmunityTable>) {
    table.set_if_neq(ImmunityTable::baked(Some(&registries)));
}
