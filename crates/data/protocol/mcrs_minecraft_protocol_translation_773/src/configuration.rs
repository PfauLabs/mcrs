use alloc::string::ToString;
use alloc::vec::Vec;
use mcrs_minecraft_protocol_translation_core::Direction;

use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol::configuration::{
    ClientboundRegistryData, ClientboundUpdateTags, RegistryTags, TagGroup,
};
use mcrs_minecraft_resource::{ResourceLocation, rl};

use mcrs_minecraft_protocol::record_packets;
use mcrs_minecraft_protocol_clientbound::packet_ids::v773::configuration_clientbound as target;
use mcrs_minecraft_protocol_translation_core::TranslateError;
use mcrs_minecraft_protocol_translation_core::decode_registry_data;
use mcrs_minecraft_protocol_translation_core::{Frame, put_raw};
use mcrs_minecraft_protocol_translation_rules::decode_tags;
use mcrs_minecraft_protocol_translation_rules::{AddedTag, Ctx, Handled, Outcome, RegistryEntry};
use mcrs_minecraft_protocol_translation_rules::{drop_source_only_effects, translate_registry};
use mcrs_minecraft_protocol_translation_rules::{insert_packet, map_tags, no_before, no_claim};

use crate::biome;
use crate::body;
use crate::climate::Climate;
use crate::dimension;
use crate::state::State;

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
const ADDED_TAGS: [AddedTag; 1] = [AddedTag {
    registry: "minecraft:item",
    name: rl!("minecraft:enchantable/sword"),
    sources: &["minecraft:enchantable/sweeping"],
}];
const HAS_CLOSER_WATER_FOG: ResourceLocation<'static> = rl!("minecraft:has_closer_water_fog");
const PLAYS_UNDERWATER_MUSIC: ResourceLocation<'static> = rl!("minecraft:plays_underwater_music");

pub(crate) fn registry_data(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    put_raw(&mut c.state.held_registry_data, frame.body)?;
    Ok(Handled::Done)
}

pub(crate) fn update_tags(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    let packet = decode_tags(frame.body)?;
    release(c, &packet.registries)?;
    biome_tags(c, packet)
}

pub(crate) fn finish_configuration(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    if c.state.held_registry_data.is_empty() {
        return Ok(Handled::Pass);
    }
    release(c, &[])?;
    c.out.copy(target::FINISH_CONFIGURATION, frame.body)?;
    Ok(Handled::Done)
}

pub(crate) fn play_update_tags(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    biome_tags(c, decode_tags(frame.body)?)
}

fn release(c: &mut Ctx<'_, State>, tags: &[RegistryTags<'_>]) -> Result<(), TranslateError> {
    let held = core::mem::take(&mut c.state.held_registry_data);
    let mut packets = Vec::new();
    for body in record_packets(&held) {
        packets.push(decode_registry_data(body?)?);
    }
    let climates = climates(&packets)?;
    c.state.closer_water_fog.clear();
    c.state.underwater_music.clear();
    for mut packet in packets {
        let outcome = translate_registry(c, &mut packet, no_before, |c, entry| {
            rewrite(c, &climates, tags, entry)
        })?;
        if outcome == Outcome::Translated {
            insert_packet(c, target::REGISTRY_DATA, &packet)?;
        }
    }
    Ok(())
}

fn rewrite(
    c: &mut Ctx<'_, State>,
    climates: &[Climate],
    tags: &[RegistryTags<'_>],
    entry: RegistryEntry<'_>,
) -> Result<(), TranslateError> {
    let RegistryEntry {
        registry,
        index,
        id,
        tag,
    } = entry;
    let pruned = match registry {
        DIMENSION_TYPE => dimension::down(&id.to_string(), tag)?,
        BIOME => {
            let climate = biome_climate(climates, tags, index);
            let (pruned, added) = biome::down(climate, tag)?;
            let slot = i32::try_from(index).map_err(|_| TranslateError::Internal)?;
            if added.closer_water_fog {
                c.state.closer_water_fog.push(slot);
            }
            if added.underwater_music {
                c.state.underwater_music.push(slot);
            }
            pruned
        }
        ENCHANTMENT => {
            let lost = drop_source_only_effects(body::NBT_RULES.layouts, tag);
            c.session.count_degraded(lost);
            0
        }
        _ => 0,
    };
    c.session.count_pruned(pruned);
    c.session
        .count_degraded(body::NBT_RULES.body(Direction::Down, tag));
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
            Ok(Climate::of(&entry.id.to_string(), data.view()))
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

fn biome_tags(
    c: &mut Ctx<'_, State>,
    packet: ClientboundUpdateTags<'_>,
) -> Result<Handled, TranslateError> {
    let mut packet = map_tags(c, packet, &ADDED_TAGS, no_claim)?;
    for group in packet
        .registries
        .iter_mut()
        .filter(|group| group.registry == BIOME)
    {
        for (name, ids) in [
            (HAS_CLOSER_WATER_FOG, &c.state.closer_water_fog),
            (PLAYS_UNDERWATER_MUSIC, &c.state.underwater_music),
        ] {
            group.tags.push(TagGroup {
                name,
                entries: ids.iter().copied().map(VarInt).collect(),
            });
        }
    }
    let target = c.target()?;
    insert_packet(c, target, &packet)?;
    Ok(Handled::Done)
}
