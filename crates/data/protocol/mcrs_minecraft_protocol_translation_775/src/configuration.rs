use alloc::string::ToString;
use alloc::vec::Vec;

use mcrs_minecraft_protocol::Decode;
use mcrs_minecraft_protocol::configuration::{ClientboundRegistryData, ClientboundUpdateTags};
use mcrs_minecraft_protocol::configuration::{Entry, RegistryTags, TagGroup};
use mcrs_minecraft_protocol::nbt::without_nbt_budget;
use mcrs_minecraft_resource::rl;

use mcrs_minecraft_protocol_translation_core::HolderId;
use mcrs_minecraft_protocol_translation_core::TranslateError;
use mcrs_minecraft_protocol_translation_core::ids::{v775, v776};
use mcrs_minecraft_protocol_translation_core::{Domain, HopContext, Registry};
use mcrs_minecraft_protocol_translation_core::{MALFORMED, Records, SessionState};
use mcrs_minecraft_protocol_translation_rules::DefaultValue;
use mcrs_minecraft_protocol_translation_rules::TextPacket;
use mcrs_minecraft_protocol_translation_rules::{Fluids, TagJoin};

use crate::body;
use crate::data::DEFAULT_PATCHES;

const SULFUR_CUBE_ARCHETYPE: &str = "minecraft:sulfur_cube_archetype";
const BLOCK: &str = "minecraft:block";
const CONCRETE_POWDERS: &str = "minecraft:concrete_powders";

pub(crate) fn down(
    hop: &HopContext,
    session: &mut SessionState,
    id: i32,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<bool, TranslateError> {
    if id == v776::configuration_clientbound::REGISTRY_DATA {
        registry_data(hop, session, body, out)?;
        return Ok(true);
    }
    if id == v776::configuration_clientbound::UPDATE_TAGS {
        let target = v775::configuration_clientbound::UPDATE_TAGS;
        tags(hop, session, target, body, out)?;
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
        v776::configuration_clientbound::DISCONNECT => (
            v775::configuration_clientbound::DISCONNECT,
            TextPacket::Text,
        ),
        v776::configuration_clientbound::SERVER_LINKS => (
            v775::configuration_clientbound::SERVER_LINKS,
            TextPacket::ServerLinks,
        ),
        v776::configuration_clientbound::SHOW_DIALOG => (
            v775::configuration_clientbound::SHOW_DIALOG,
            TextPacket::Dialog,
        ),
        v776::configuration_clientbound::RESOURCE_PACK_PUSH => (
            v775::configuration_clientbound::RESOURCE_PACK_PUSH,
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
    if id == v776::play_clientbound::UPDATE_TAGS {
        let target = v775::play_clientbound::UPDATE_TAGS;
        tags(hop, session, target, body, out)?;
        return Ok(true);
    }
    Ok(false)
}

fn registry_data(
    hop: &HopContext,
    session: &mut SessionState,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<(), TranslateError> {
    let mut input = body;
    let mut packet = without_nbt_budget(|| ClientboundRegistryData::decode(&mut input))
        .map_err(|_| MALFORMED)?;
    if !input.is_empty() {
        return Err(MALFORMED);
    }
    let registry = packet.registry.to_string();
    if registry == SULFUR_CUBE_ARCHETYPE {
        session.count_pruned(1);
        return Ok(());
    }
    session.note_synced_registry(hop.older, &registry);
    record_holders(session, &registry, &packet.entries);
    for entry in &mut packet.entries {
        let data = entry.data.as_mut().ok_or(TranslateError::Unsupported)?;
        session.count_degraded(body::down(&registry, data.to_mut()));
    }
    let target = v775::configuration_clientbound::REGISTRY_DATA;
    out.edit(&mut session.edits, target, &[], |e| {
        let here = e.here();
        e.insert(&here, &packet)
    })
}

fn record_holders(session: &mut SessionState, registry: &str, entries: &[Entry<'_>]) {
    for row in &DEFAULT_PATCHES {
        let DefaultValue::Holder {
            registry: name,
            key,
        } = row.value
        else {
            continue;
        };
        if name != registry {
            continue;
        }
        let holder_ids = &mut session.writer_facts.edit().holder_ids;
        holder_ids.retain(|holder| holder.registry != name || holder.key != key);
        let id = entries
            .iter()
            .position(|entry| entry.id == key)
            .and_then(|at| u32::try_from(at).ok());
        if let Some(id) = id {
            holder_ids.push(HolderId {
                registry: name.into(),
                key: key.into(),
                id,
            });
        }
    }
}

fn tags(
    hop: &HopContext,
    session: &mut SessionState,
    target: i32,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<(), TranslateError> {
    let mut input = body;
    let packet = ClientboundUpdateTags::decode(&mut input).map_err(|_| MALFORMED)?;
    if !input.is_empty() {
        return Err(MALFORMED);
    }
    let mut registries = Vec::with_capacity(packet.registries.len());
    let mut seen = Vec::new();
    for RegistryTags { registry, mut tags } in packet.registries {
        let name = registry.to_string();
        if name == SULFUR_CUBE_ARCHETYPE {
            session.count_pruned(1);
            continue;
        }
        if let Some(static_registry) = Registry::named(&name) {
            let domain = Domain::Registry(static_registry);
            let Some(join) = TagJoin::new(hop.newer, hop.older, domain, Fluids::Still)? else {
                session.count_pruned(1);
                continue;
            };
            for group in &mut tags {
                group.entries = join.entries(session, &group.entries, &mut seen)?;
            }
        }
        if name == BLOCK {
            let powders = tags
                .iter()
                .find(|group| group.name == CONCRETE_POWDERS)
                .map(|group| group.entries.clone());
            if let Some(entries) = powders {
                tags.push(TagGroup {
                    name: rl!("minecraft:concrete_powder"),
                    entries,
                });
            }
        }
        registries.push(RegistryTags { registry, tags });
    }
    let packet = ClientboundUpdateTags { registries };
    out.edit(&mut session.edits, target, &[], |e| {
        let here = e.here();
        e.insert(&here, &packet)
    })
}
