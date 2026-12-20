use alloc::string::ToString;
use alloc::vec::Vec;

use mcrs_minecraft_protocol::configuration::{
    ClientboundRegistryData, ClientboundUpdateTags, Entry,
};
use mcrs_minecraft_protocol::configuration::{RegistryTags, TagGroup};
use mcrs_minecraft_protocol::nbt::without_nbt_budget;
use mcrs_minecraft_protocol::{Decode, VarInt};
use mcrs_minecraft_resource::{ResourceLocation, rl};

use mcrs_minecraft_protocol_translation_core::TranslateError;
use mcrs_minecraft_protocol_translation_core::ids::{v776, v777};
use mcrs_minecraft_protocol_translation_core::{Domain, HopContext, Registry};
use mcrs_minecraft_protocol_translation_core::{Malformed, Records, SessionState};
use mcrs_minecraft_protocol_translation_rules::TextPacket;
use mcrs_minecraft_protocol_translation_rules::{Fluids, TagJoin};

use crate::body;
use mcrs_minecraft_protocol_translation_core::registry_ids::{v776 as older, v777 as newer};

const DECORATED_POT_PATTERN: &str = "minecraft:decorated_pot_pattern";

const SOURCE_ONLY_REGISTRIES: [&str; 3] = [
    "minecraft:block_transformer",
    "minecraft:worldgen/block_state_provider",
    DECORATED_POT_PATTERN,
];

const SOURCE_ONLY_TAG_REGISTRIES: [&str; 5] = [
    "minecraft:block_transformer",
    "minecraft:worldgen/block_state_provider",
    "minecraft:context_float_provider_type",
    "minecraft:context_int_provider_type",
    "minecraft:context_key_set",
];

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
        source_keys: &newer::worldgen_carver_type::KEYS,
        target_keys: &older::worldgen_carver::KEYS,
    },
    Renamed {
        source: "minecraft:worldgen/feature_type",
        target: rl!("minecraft:worldgen/feature"),
        source_keys: &newer::worldgen_feature_type::KEYS,
        target_keys: &older::worldgen_feature::KEYS,
    },
    Renamed {
        source: "minecraft:worldgen/material_condition_type",
        target: rl!("minecraft:worldgen/material_condition"),
        source_keys: &newer::worldgen_material_condition_type::KEYS,
        target_keys: &older::worldgen_material_condition::KEYS,
    },
    Renamed {
        source: "minecraft:worldgen/material_rule_type",
        target: rl!("minecraft:worldgen/material_rule"),
        source_keys: &newer::worldgen_material_rule_type::KEYS,
        target_keys: &older::worldgen_material_rule::KEYS,
    },
];

fn malformed<E>(_: E) -> TranslateError {
    TranslateError::Malformed(Malformed::Body)
}

pub(crate) fn down(
    hop: &HopContext,
    session: &mut SessionState,
    id: i32,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<bool, TranslateError> {
    if id == v777::configuration_clientbound::REGISTRY_DATA {
        registry_data(hop, session, body, out)?;
        return Ok(true);
    }
    if id == v777::configuration_clientbound::UPDATE_TAGS {
        tags_packet(
            hop,
            session,
            v776::configuration_clientbound::UPDATE_TAGS,
            body,
            out,
        )?;
        return Ok(true);
    }
    let Some((target, layout)) = text_packet(id) else {
        return Ok(false);
    };
    let Some(degraded) = body::HOVERS.rewrite(out, &mut session.edits, target, layout, body)?
    else {
        return Ok(false);
    };
    session.count_degraded(degraded);
    Ok(true)
}

fn text_packet(id: i32) -> Option<(i32, TextPacket)> {
    let packet = match id {
        v777::configuration_clientbound::DISCONNECT => (
            v776::configuration_clientbound::DISCONNECT,
            TextPacket::Text,
        ),
        v777::configuration_clientbound::SERVER_LINKS => (
            v776::configuration_clientbound::SERVER_LINKS,
            TextPacket::ServerLinks,
        ),
        v777::configuration_clientbound::SHOW_DIALOG => (
            v776::configuration_clientbound::SHOW_DIALOG,
            TextPacket::Dialog,
        ),
        v777::configuration_clientbound::RESOURCE_PACK_PUSH => (
            v776::configuration_clientbound::RESOURCE_PACK_PUSH,
            TextPacket::ResourcePackPush,
        ),
        _ => return None,
    };
    Some(packet)
}

pub(crate) fn play_down(
    hop: &HopContext,
    session: &mut SessionState,
    id: i32,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<bool, TranslateError> {
    if id == v777::play_clientbound::UPDATE_TAGS {
        tags_packet(hop, session, v776::play_clientbound::UPDATE_TAGS, body, out)?;
        return Ok(true);
    }
    Ok(false)
}

fn record_pot_patterns(session: &mut SessionState, entries: &[Entry<'_>]) {
    session.decorated_pot_patterns.clear();
    for entry in entries {
        let index = older::decorated_pot_pattern::KEYS
            .iter()
            .position(|key| entry.id == *key)
            .and_then(|at| u16::try_from(at).ok());
        session.decorated_pot_patterns.push(index);
    }
}

fn registry_data(
    hop: &HopContext,
    session: &mut SessionState,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<(), TranslateError> {
    let mut input = body;
    let mut packet =
        without_nbt_budget(|| ClientboundRegistryData::decode(&mut input)).map_err(malformed)?;
    if !input.is_empty() {
        return Err(TranslateError::Malformed(Malformed::Body));
    }
    let registry = packet.registry;
    if SOURCE_ONLY_REGISTRIES.iter().any(|name| registry == *name) {
        if registry == DECORATED_POT_PATTERN {
            record_pot_patterns(session, &packet.entries);
        }
        session.count_pruned(1);
        return Ok(());
    }
    session.note_synced_registry(hop.older, &registry.to_string());
    for entry in &mut packet.entries {
        let data = entry.data.as_mut().ok_or(TranslateError::Unsupported)?;
        let removed = body::down(&registry.to_string(), data.to_mut());
        session.count_degraded(removed.degraded);
        session.count_pruned(removed.pruned);
    }
    out.edit(
        &mut session.edits,
        v776::configuration_clientbound::REGISTRY_DATA,
        &[],
        |e| {
            let here = e.here();
            e.insert(&here, &packet)
        },
    )
}

enum TagRemap {
    Keep,
    Drop,
    Rename(&'static Renamed),
    PotPatterns,
    Join(TagJoin),
}

impl TagRemap {
    fn of(hop: &HopContext, name: &str) -> Result<Self, TranslateError> {
        if SOURCE_ONLY_TAG_REGISTRIES.contains(&name) {
            return Ok(Self::Drop);
        }
        if name == DECORATED_POT_PATTERN {
            return Ok(Self::PotPatterns);
        }
        if let Some(renamed) = RENAMED_REGISTRIES.iter().find(|row| row.source == name) {
            return Ok(Self::Rename(renamed));
        }
        let Some(registry) = Registry::named(name) else {
            return Ok(Self::Keep);
        };
        let domain = Domain::Registry(registry);
        Ok(TagJoin::new(hop.newer, hop.older, domain, Fluids::Still)?
            .map_or(Self::Drop, Self::Join))
    }
}

fn tags_packet(
    hop: &HopContext,
    session: &mut SessionState,
    target: i32,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<(), TranslateError> {
    let packet = tags(hop, session, body)?;
    out.edit(&mut session.edits, target, &[], |e| {
        let here = e.here();
        e.insert(&here, &packet)
    })
}

fn tags<'a>(
    hop: &HopContext,
    session: &mut SessionState,
    body: &'a [u8],
) -> Result<ClientboundUpdateTags<'a>, TranslateError> {
    let mut input = body;
    let packet = ClientboundUpdateTags::decode(&mut input).map_err(malformed)?;
    if !input.is_empty() {
        return Err(TranslateError::Malformed(Malformed::Body));
    }
    let mut registries = Vec::with_capacity(packet.registries.len());
    let mut seen = Vec::new();
    for RegistryTags { registry, tags } in packet.registries {
        match TagRemap::of(hop, &registry.to_string())? {
            TagRemap::Keep => registries.push(RegistryTags { registry, tags }),
            TagRemap::Drop => session.count_pruned(1),
            TagRemap::Rename(renamed) => {
                let tags = tags
                    .into_iter()
                    .map(|TagGroup { name, entries }| {
                        let entries = join_keys(session, renamed, &entries)?;
                        Ok(TagGroup { name, entries })
                    })
                    .collect::<Result<_, TranslateError>>()?;
                registries.push(RegistryTags {
                    registry: renamed.target,
                    tags,
                });
            }
            TagRemap::PotPatterns => {
                let tags = tags
                    .into_iter()
                    .map(|TagGroup { name, entries }| TagGroup {
                        name,
                        entries: pot_pattern_ids(session, &entries),
                    })
                    .collect();
                registries.push(RegistryTags { registry, tags });
            }
            TagRemap::Join(join) => {
                let mut joined = Vec::with_capacity(tags.len());
                for TagGroup { name, entries } in tags {
                    let entries = join.entries(session, &entries, &mut seen)?;
                    joined.push(TagGroup { name, entries });
                }
                registries.push(RegistryTags {
                    registry,
                    tags: joined,
                });
            }
        }
    }
    Ok(ClientboundUpdateTags { registries })
}

fn pot_pattern_ids(session: &mut SessionState, entries: &[VarInt]) -> Vec<VarInt> {
    let mut ids = Vec::with_capacity(entries.len());
    for entry in entries {
        let id = usize::try_from(entry.0)
            .ok()
            .and_then(|at| session.decorated_pot_patterns.get(at).copied().flatten());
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
        let at = usize::try_from(entry.0).map_err(malformed)?;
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
