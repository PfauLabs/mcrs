use alloc::string::ToString;
use alloc::vec::Vec;

use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol::configuration::{ClientboundRegistryData, Entry};
use mcrs_minecraft_protocol::configuration::{RegistryTags, TagGroup};
use mcrs_minecraft_resource::{ResourceLocation, rl};

use mcrs_minecraft_protocol_translation_core::SessionState;
use mcrs_minecraft_protocol_translation_core::{MALFORMED, TranslateError};
use mcrs_minecraft_protocol_translation_rules::{Ctx, RegistryEntry};

use crate::body;
use crate::state::State;
use mcrs_minecraft_protocol_translation_core::registry_ids::v776 as older;
use mcrs_minecraft_worldgen_carver::carver_type_keys::{CARVER_TYPE_776, CARVER_TYPE_777};
use mcrs_minecraft_worldgen_feature::feature_type_keys::{FEATURE_TYPE_776, FEATURE_TYPE_777};
use mcrs_minecraft_worldgen_surface::material_condition_type_keys::{
    MATERIAL_CONDITION_TYPE_776, MATERIAL_CONDITION_TYPE_777,
};
use mcrs_minecraft_worldgen_surface::material_rule_type_keys::{
    MATERIAL_RULE_TYPE_776, MATERIAL_RULE_TYPE_777,
};

const DECORATED_POT_PATTERN: &str = "minecraft:decorated_pot_pattern";

struct Renamed {
    source: &'static str,
    target: ResourceLocation<'static>,
    source_keys: &'static [&'static str],
    target_keys: &'static [&'static str],
}

static RENAMED_REGISTRIES: [Renamed; 4] = [
    Renamed {
        source: "minecraft:worldgen/carver_type",
        target: rl!("minecraft:worldgen/carver"),
        source_keys: CARVER_TYPE_777.names(),
        target_keys: CARVER_TYPE_776.names(),
    },
    Renamed {
        source: "minecraft:worldgen/feature_type",
        target: rl!("minecraft:worldgen/feature"),
        source_keys: FEATURE_TYPE_777.names(),
        target_keys: FEATURE_TYPE_776.names(),
    },
    Renamed {
        source: "minecraft:worldgen/material_condition_type",
        target: rl!("minecraft:worldgen/material_condition"),
        source_keys: MATERIAL_CONDITION_TYPE_777.names(),
        target_keys: MATERIAL_CONDITION_TYPE_776.names(),
    },
    Renamed {
        source: "minecraft:worldgen/material_rule_type",
        target: rl!("minecraft:worldgen/material_rule"),
        source_keys: MATERIAL_RULE_TYPE_777.names(),
        target_keys: MATERIAL_RULE_TYPE_776.names(),
    },
];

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

pub(crate) fn claim<'b>(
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
        registry: renamed.target,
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
