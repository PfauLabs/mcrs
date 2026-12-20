use alloc::string::ToString;
use alloc::vec::Vec;

use mcrs_minecraft_protocol::configuration::{ClientboundRegistryData, ClientboundUpdateTags};
use mcrs_minecraft_protocol::configuration::{RegistryTags, TagGroup};
use mcrs_minecraft_protocol::nbt::without_nbt_budget;
use mcrs_minecraft_protocol::{Decode, VarInt};
use mcrs_minecraft_resource::{ResourceLocation, rl};

use mcrs_minecraft_protocol_translation_core::TranslateError;
use mcrs_minecraft_protocol_translation_core::ids::v773::configuration_clientbound as target;
use mcrs_minecraft_protocol_translation_core::ids::v774::configuration_clientbound as source;
use mcrs_minecraft_protocol_translation_core::ids::{v773, v774};
use mcrs_minecraft_protocol_translation_core::{Domain, HopContext, Registry};
use mcrs_minecraft_protocol_translation_core::{MALFORMED, Records, SessionState};
use mcrs_minecraft_protocol_translation_rules::TextPacket;
use mcrs_minecraft_protocol_translation_rules::{Fluids, TagJoin};

use crate::biome;
use crate::climate::Climate;
use crate::dimension;
use crate::enchantment;
use crate::saved;

const BIOME: &str = "minecraft:worldgen/biome";
const DIMENSION_TYPE: &str = "minecraft:dimension_type";
const ENCHANTMENT: &str = "minecraft:enchantment";
const IS_OVERWORLD: &str = "minecraft:is_overworld";
const IS_NETHER: &str = "minecraft:is_nether";
const IS_END: &str = "minecraft:is_end";
const OVERWORLD: &str = "minecraft:overworld";
const DIMENSION_TAGS: [(&str, &str); 3] = [
    (IS_OVERWORLD, OVERWORLD),
    (IS_NETHER, "minecraft:the_nether"),
    (IS_END, "minecraft:the_end"),
];
const HAS_CLOSER_WATER_FOG: ResourceLocation<'static> = rl!("minecraft:has_closer_water_fog");
const PLAYS_UNDERWATER_MUSIC: ResourceLocation<'static> = rl!("minecraft:plays_underwater_music");

pub(crate) fn down(
    hop: &HopContext,
    session: &mut SessionState,
    id: i32,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<bool, TranslateError> {
    if id == source::REGISTRY_DATA {
        hold(session, body)?;
        return Ok(true);
    }
    if id == source::UPDATE_TAGS {
        let mut input = body;
        let packet = ClientboundUpdateTags::decode(&mut input).map_err(|_| MALFORMED)?;
        if !input.is_empty() {
            return Err(MALFORMED);
        }
        release(hop, session, &packet.registries, out)?;
        tags(hop, session, target::UPDATE_TAGS, packet, out)?;
        return Ok(true);
    }
    if id == source::FINISH_CONFIGURATION && !session.held_registry_data.is_empty() {
        release(hop, session, &[], out)?;
        out.copy(target::FINISH_CONFIGURATION, body)?;
        return Ok(true);
    }
    let Some((target, layout)) = text_packet(id) else {
        return Ok(false);
    };
    let Some(degraded) = saved::HOVERS.rewrite(out, &mut session.edits, target, layout, body)?
    else {
        return Ok(false);
    };
    session.count_degraded(degraded);
    Ok(true)
}

fn text_packet(id: i32) -> Option<(i32, TextPacket)> {
    let packet = match id {
        source::DISCONNECT => (target::DISCONNECT, TextPacket::Text),
        source::SERVER_LINKS => (target::SERVER_LINKS, TextPacket::ServerLinks),
        source::SHOW_DIALOG => (target::SHOW_DIALOG, TextPacket::Dialog),
        source::RESOURCE_PACK_PUSH => (target::RESOURCE_PACK_PUSH, TextPacket::ResourcePackPush),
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
    if id != v774::play_clientbound::UPDATE_TAGS {
        return Ok(false);
    }
    let mut input = body;
    let packet = ClientboundUpdateTags::decode(&mut input).map_err(|_| MALFORMED)?;
    if !input.is_empty() {
        return Err(MALFORMED);
    }
    tags(
        hop,
        session,
        v773::play_clientbound::UPDATE_TAGS,
        packet,
        out,
    )?;
    Ok(true)
}

fn hold(session: &mut SessionState, body: &[u8]) -> Result<(), TranslateError> {
    let length = u32::try_from(body.len()).map_err(|_| TranslateError::Internal)?;
    session
        .held_registry_data
        .extend_from_slice(&length.to_be_bytes());
    session.held_registry_data.extend_from_slice(body);
    Ok(())
}

fn release(
    hop: &HopContext,
    session: &mut SessionState,
    tags: &[RegistryTags<'_>],
    out: &mut Records<'_>,
) -> Result<(), TranslateError> {
    let held = core::mem::take(&mut session.held_registry_data);
    let mut packets = Vec::new();
    let mut rest = held.as_slice();
    while let Some((length, tail)) = rest.split_first_chunk::<4>() {
        let length =
            usize::try_from(u32::from_be_bytes(*length)).map_err(|_| TranslateError::Internal)?;
        let (mut body, tail) = tail
            .split_at_checked(length)
            .ok_or(TranslateError::Internal)?;
        rest = tail;
        let packet = without_nbt_budget(|| ClientboundRegistryData::decode(&mut body))
            .map_err(|_| MALFORMED)?;
        if !body.is_empty() {
            return Err(MALFORMED);
        }
        packets.push(packet);
    }
    if !rest.is_empty() {
        return Err(TranslateError::Internal);
    }
    let climates = climates(&packets)?;
    session.closer_water_fog.clear();
    session.underwater_music.clear();
    for mut packet in packets {
        let registry = packet.registry.to_string();
        if !hop.older.has_data_registry(&registry) {
            session.count_pruned(1);
            continue;
        }
        session.note_synced_registry(hop.older, &registry);
        for (index, entry) in packet.entries.iter_mut().enumerate() {
            let data = entry.data.as_mut().ok_or(TranslateError::Unsupported)?;
            let tag = data.to_mut();
            let pruned = match registry.as_str() {
                DIMENSION_TYPE => dimension::down(&entry.id.to_string(), tag)?,
                BIOME => {
                    let climate = biome_climate(&climates, tags, index);
                    let (pruned, added) = biome::down(climate, tag)?;
                    let id = i32::try_from(index).map_err(|_| TranslateError::Internal)?;
                    if added.closer_water_fog {
                        session.closer_water_fog.push(id);
                    }
                    if added.underwater_music {
                        session.underwater_music.push(id);
                    }
                    pruned
                }
                ENCHANTMENT => {
                    session.count_degraded(enchantment::down(tag));
                    0
                }
                _ => 0,
            };
            session.count_pruned(pruned);
            session.count_degraded(saved::keys(&saved::HOVERS, tag));
        }
        out.edit(&mut session.edits, target::REGISTRY_DATA, &[], |e| {
            let here = e.here();
            e.insert(&here, &packet)
        })?;
    }
    Ok(())
}

fn climates(packets: &[ClientboundRegistryData<'_>]) -> Result<Vec<Climate>, TranslateError> {
    let Some(types) = packets
        .iter()
        .find(|packet| packet.registry == DIMENSION_TYPE)
    else {
        return Ok(Vec::new());
    };
    types
        .entries
        .iter()
        .map(|entry| {
            let data = entry.data.as_ref().ok_or(TranslateError::Unsupported)?;
            Ok(Climate::of(&entry.id.to_string(), data))
        })
        .collect()
}

fn biome_climate<'c>(
    climates: &'c [Climate],
    tags: &[RegistryTags<'_>],
    index: usize,
) -> Option<&'c Climate> {
    let id = i32::try_from(index).ok()?;
    let biomes = tags.iter().find(|registry| registry.registry == BIOME);
    let key = DIMENSION_TAGS
        .iter()
        .find(|(tag, _)| {
            biomes.is_some_and(|biomes| {
                biomes
                    .tags
                    .iter()
                    .any(|group| group.name == *tag && group.entries.contains(&VarInt(id)))
            })
        })
        .map_or(OVERWORLD, |(_, key)| key);
    climates.iter().find(|climate| climate.key == key)
}

fn tags(
    hop: &HopContext,
    session: &mut SessionState,
    target: i32,
    packet: ClientboundUpdateTags<'_>,
    out: &mut Records<'_>,
) -> Result<(), TranslateError> {
    let mut registries = Vec::with_capacity(packet.registries.len());
    let mut seen = Vec::new();
    for RegistryTags { registry, mut tags } in packet.registries {
        let name = registry.to_string();
        if let Some(static_registry) = Registry::named(&name) {
            let domain = Domain::Registry(static_registry);
            let Some(join) = TagJoin::new(hop.newer, hop.older, domain, Fluids::Still)? else {
                session.count_pruned(1);
                continue;
            };
            for group in &mut tags {
                group.entries = join.entries(session, &group.entries, &mut seen)?;
            }
        } else if !hop.older.has_data_registry(&name) {
            session.count_pruned(1);
            continue;
        }
        if name == BIOME {
            for (name, ids) in [
                (HAS_CLOSER_WATER_FOG, &session.closer_water_fog),
                (PLAYS_UNDERWATER_MUSIC, &session.underwater_music),
            ] {
                tags.push(TagGroup {
                    name,
                    entries: ids.iter().copied().map(VarInt).collect(),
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
