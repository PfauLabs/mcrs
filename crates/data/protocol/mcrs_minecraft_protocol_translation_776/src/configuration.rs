use alloc::string::ToString;
use alloc::vec::Vec;

use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_table::DefaultItems;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol::configuration::{ClientboundRegistryData, Entry};
use mcrs_minecraft_protocol::configuration::{RegistryTags, TagGroup};
use mcrs_minecraft_resource::{ResourceLocation, rl};

use mcrs_minecraft_protocol_translation_core::SessionState;
use mcrs_minecraft_protocol_translation_core::{Frame, MALFORMED, TranslateError};
use mcrs_minecraft_protocol_translation_rules::{AddedTag, Ctx, Handled, RegistryEntry};
use mcrs_minecraft_protocol_translation_rules::{decode_tags, insert_packet, map_tags};

use crate::body::{self, NBT_RULES};
use crate::state::State;
use mcrs_minecraft_protocol_layout::registry_ids::v776 as older;
use mcrs_minecraft_protocol_layout::registry_ids::v777 as newer;

const ADDED_TAGS: [AddedTag; 1] = [AddedTag {
    registry: "minecraft:block",
    name: rl!("minecraft:convertable_to_mud"),
    sources: &["minecraft:convertible_to_mud"],
}];

const ITEM: &str = "minecraft:item";

const BREWING_FUEL: ResourceLocation<'static> = rl!("minecraft:brewing_fuel");

const DECORATED_POT_PATTERN: &str = "minecraft:decorated_pot_pattern";

pub(crate) const CONFIGURED_FEATURE: &str = "minecraft:worldgen/configured_feature";

const CONFIGURED: [(&str, &str); 2] = [
    ("minecraft:worldgen/feature", CONFIGURED_FEATURE),
    (
        "minecraft:worldgen/carver",
        "minecraft:worldgen/configured_carver",
    ),
];

struct Renamed {
    source: &'static str,
    target: &'static str,
    source_keys: &'static [&'static str],
    target_keys: &'static [&'static str],
}

static RENAMED_REGISTRIES: [Renamed; 4] = [
    Renamed {
        source: "minecraft:worldgen/carver_type",
        target: "minecraft:worldgen/carver",
        source_keys: &newer::worldgen_carver_type::KEYS,
        target_keys: &older::worldgen_carver::KEYS,
    },
    Renamed {
        source: "minecraft:worldgen/feature_type",
        target: "minecraft:worldgen/feature",
        source_keys: &newer::worldgen_feature_type::KEYS,
        target_keys: &older::worldgen_feature::KEYS,
    },
    Renamed {
        source: "minecraft:worldgen/material_condition_type",
        target: "minecraft:worldgen/material_condition",
        source_keys: &newer::worldgen_material_condition_type::KEYS,
        target_keys: &older::worldgen_material_condition::KEYS,
    },
    Renamed {
        source: "minecraft:worldgen/material_rule_type",
        target: "minecraft:worldgen/material_rule",
        source_keys: &newer::worldgen_material_rule_type::KEYS,
        target_keys: &older::worldgen_material_rule::KEYS,
    },
];

pub(crate) fn renamed_registry(name: &str) -> Option<&'static str> {
    CONFIGURED
        .iter()
        .copied()
        .chain(
            RENAMED_REGISTRIES
                .iter()
                .map(|row| (row.source, row.target)),
        )
        .find_map(|(source, target)| (source == name).then_some(target))
}

pub(crate) fn without_counterpart(name: &str) -> bool {
    CONFIGURED.iter().all(|(source, _)| *source != name)
        && RENAMED_REGISTRIES.iter().any(|row| row.target == name)
}

fn record_pot_patterns(patterns: &mut Vec<Option<u16>>, entries: &[Entry<'_>]) {
    patterns.clear();
    for entry in entries {
        let index = older::decorated_pot_pattern::KEYS
            .iter()
            .position(|key| entry.id == *key)
            .and_then(|at| u16::try_from(at).ok());
        patterns.push(index);
    }
}

pub(crate) fn before(
    c: &mut Ctx<'_, State>,
    packet: &ClientboundRegistryData<'_>,
) -> Result<(), TranslateError> {
    if packet.registry == DECORATED_POT_PATTERN {
        record_pot_patterns(&mut c.state.decorated_pot_patterns, &packet.entries);
    }
    Ok(())
}

pub(crate) fn entry(
    c: &mut Ctx<'_, State>,
    entry: RegistryEntry<'_>,
) -> Result<(), TranslateError> {
    let removed = body::down(entry.registry, entry.tag);
    c.session.count_degraded(removed.degraded);
    c.session.count_pruned(removed.pruned);
    Ok(())
}

pub(crate) fn update_tags(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    let mut packet = map_tags(c, decode_tags(frame.body)?, &ADDED_TAGS, claim)?;
    if let Some(items) = packet
        .registries
        .iter_mut()
        .find(|group| group.registry == ITEM)
        && items.tags.iter().all(|tag| tag.name != BREWING_FUEL)
    {
        items.tags.push(TagGroup {
            name: BREWING_FUEL,
            entries: items_with_default(DataComponentType::BrewingFuel)?,
        });
    }
    let target = c.target()?;
    insert_packet(c, target, &packet)?;
    Ok(Handled::Done)
}

fn items_with_default(component: DataComponentType) -> Result<Vec<VarInt>, TranslateError> {
    let older = NBT_RULES.layouts.map(|pair| pair.older);
    let (Some(order), Some(defaults)) = (
        older.and_then(|layouts| layouts.items),
        older.and_then(|layouts| layouts.component_defaults),
    ) else {
        return Err(TranslateError::Internal);
    };
    let Some(row) = defaults.rows.iter().find(|row| row.component == component) else {
        return Ok(Vec::new());
    };
    let mut ids: Vec<u32> = match row.items {
        DefaultItems::Every => (0..).take(order.names().len()).collect(),
        DefaultItems::Listed(items) => items.iter().filter_map(|item| order.id(*item)).collect(),
    };
    ids.sort_unstable();
    ids.into_iter()
        .map(|id| {
            i32::try_from(id)
                .map(VarInt)
                .map_err(|_| TranslateError::Internal)
        })
        .collect()
}

fn claim<'b>(
    c: &mut Ctx<'_, State>,
    group: &RegistryTags<'b>,
) -> Result<Option<RegistryTags<'b>>, TranslateError> {
    if group.registry == DECORATED_POT_PATTERN {
        let patterns = &c.state.decorated_pot_patterns;
        let session = &mut *c.session;
        let tags = group
            .tags
            .iter()
            .map(|tag| TagGroup {
                name: tag.name,
                entries: pot_pattern_ids(session, patterns, &tag.entries),
            })
            .collect();
        return Ok(Some(RegistryTags {
            registry: group.registry,
            tags,
        }));
    }
    let name = group.registry.to_string();
    let Some(renamed) = RENAMED_REGISTRIES.iter().find(|row| row.source == name) else {
        return Ok(None);
    };
    let mut tags = Vec::with_capacity(group.tags.len());
    for tag in &group.tags {
        tags.push(TagGroup {
            name: tag.name,
            entries: join_keys(c.session, renamed, &tag.entries)?,
        });
    }
    Ok(Some(RegistryTags {
        registry: ResourceLocation::read(renamed.target).map_err(|_| TranslateError::Internal)?,
        tags,
    }))
}

fn pot_pattern_ids(
    session: &mut SessionState,
    patterns: &[Option<u16>],
    entries: &[VarInt],
) -> Vec<VarInt> {
    let mut ids = Vec::with_capacity(entries.len());
    for entry in entries {
        let id = usize::try_from(entry.0)
            .ok()
            .and_then(|at| patterns.get(at).copied().flatten());
        match id {
            Some(id) => ids.push(VarInt(i32::from(id))),
            None => session.count_pruned(1),
        }
    }
    ids
}

fn join_keys(
    session: &mut SessionState,
    renamed: &Renamed,
    entries: &[VarInt],
) -> Result<Vec<VarInt>, TranslateError> {
    let mut joined = Vec::with_capacity(entries.len());
    for entry in entries {
        let at = usize::try_from(entry.0).map_err(|_| MALFORMED)?;
        let target = renamed
            .source_keys
            .get(at)
            .and_then(|key| renamed.target_keys.iter().position(|other| other == key));
        let Some(target) = target else {
            session.count_pruned(1);
            continue;
        };
        joined.push(VarInt(
            i32::try_from(target).map_err(|_| TranslateError::Internal)?,
        ));
    }
    Ok(joined)
}
