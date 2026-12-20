use alloc::string::ToString;
use alloc::vec::Vec;

use mcrs_minecraft_protocol::Decode;
use mcrs_minecraft_protocol::configuration::{ClientboundRegistryData, ClientboundUpdateTags};
use mcrs_minecraft_protocol::configuration::{Entry, RegistryTags, TagGroup};
use mcrs_minecraft_protocol::nbt::without_nbt_budget;
use mcrs_minecraft_protocol_clientbound::packet_ids::v774 as clientbound_v774;
use mcrs_minecraft_resource::{ResourceLocation, rl};

use mcrs_minecraft_protocol_translation_core::RegistryKeys;
use mcrs_minecraft_protocol_translation_core::TranslateError;
use mcrs_minecraft_protocol_translation_core::{Domain, HopContext, Registry};
use mcrs_minecraft_protocol_translation_core::{Frame, MALFORMED, Records, SessionState};
use mcrs_minecraft_protocol_translation_rules::{Ctx, Handled};
use mcrs_minecraft_protocol_translation_rules::{Fluids, TagJoin};

use crate::body;
use crate::state::State;

const WORLD_CLOCK: &str = "minecraft:world_clock";
const SESSION_CLOCK: &str = "minecraft:overworld";
const SOURCE_ONLY_REGISTRIES: [&str; 5] = [
    "minecraft:pig_sound_variant",
    "minecraft:cat_sound_variant",
    "minecraft:cow_sound_variant",
    "minecraft:chicken_sound_variant",
    WORLD_CLOCK,
];
const KEYED_REGISTRIES: [&str; 3] = [
    "minecraft:jukebox_song",
    "minecraft:instrument",
    "minecraft:trim_material",
];
const BLOCK: &str = "minecraft:block";
const ITEM: &str = "minecraft:item";

struct AddedTag {
    registry: &'static str,
    name: ResourceLocation<'static>,
    source: &'static str,
}

const ADDED_TAGS: [AddedTag; 8] = [
    AddedTag {
        registry: BLOCK,
        name: rl!("minecraft:bamboo_plantable_on"),
        source: "minecraft:supports_bamboo",
    },
    AddedTag {
        registry: BLOCK,
        name: rl!("minecraft:big_dripleaf_placeable"),
        source: "minecraft:supports_big_dripleaf",
    },
    AddedTag {
        registry: BLOCK,
        name: rl!("minecraft:dry_vegetation_may_place_on"),
        source: "minecraft:supports_dry_vegetation",
    },
    AddedTag {
        registry: BLOCK,
        name: rl!("minecraft:mushroom_grow_block"),
        source: "minecraft:overrides_mushroom_light_requirement",
    },
    AddedTag {
        registry: BLOCK,
        name: rl!("minecraft:small_dripleaf_placeable"),
        source: "minecraft:supports_small_dripleaf",
    },
    AddedTag {
        registry: BLOCK,
        name: rl!("minecraft:snow_layer_can_survive_on"),
        source: "minecraft:support_override_snow_layer",
    },
    AddedTag {
        registry: BLOCK,
        name: rl!("minecraft:snow_layer_cannot_survive_on"),
        source: "minecraft:cannot_support_snow_layer",
    },
    AddedTag {
        registry: ITEM,
        name: rl!("minecraft:dyeable"),
        source: "minecraft:cauldron_can_remove_dye",
    },
];

pub(crate) fn registry_data_packet(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    registry_data(c.hop, c.session, frame.body, &mut c.out).map(|()| Handled::Done)
}

pub(crate) fn tags_packet(
    c: &mut Ctx<'_, State>,
    target: i32,
    body: &[u8],
) -> Result<Handled, TranslateError> {
    tags(c.hop, c.session, target, body, &mut c.out).map(|()| Handled::Done)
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
    if registry == WORLD_CLOCK {
        session.writer_facts.edit().clock = session_clock(&packet.entries);
    }
    if SOURCE_ONLY_REGISTRIES.contains(&registry.as_str()) {
        session.count_pruned(1);
        return Ok(());
    }
    if KEYED_REGISTRIES.contains(&registry.as_str()) {
        record_keys(session, &registry, &packet.entries);
    }
    session.note_synced_registry(hop.older, &registry);
    for entry in &mut packet.entries {
        let data = entry.data.as_mut().ok_or(TranslateError::Unsupported)?;
        let changes = body::down(&registry, data.to_mut());
        session.count_degraded(changes.degraded);
        session.count_pruned(changes.pruned);
    }
    let target = clientbound_v774::configuration_clientbound::REGISTRY_DATA;
    out.edit(&mut session.edits, target, &[], |e| {
        let here = e.here();
        e.insert(&here, &packet)
    })
}

fn session_clock(entries: &[Entry<'_>]) -> i32 {
    entries
        .iter()
        .position(|entry| entry.id == SESSION_CLOCK)
        .and_then(|at| i32::try_from(at).ok())
        .unwrap_or_default()
}

fn record_keys(session: &mut SessionState, registry: &str, entries: &[Entry<'_>]) {
    let registry_keys = &mut session.reader_facts.edit().registry_keys;
    registry_keys.retain(|keys| keys.registry != registry);
    registry_keys.push(RegistryKeys {
        registry: registry.to_string(),
        keys: entries.iter().map(|entry| entry.id.to_string()).collect(),
    });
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
        if SOURCE_ONLY_REGISTRIES.contains(&name.as_str()) {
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
        for added in ADDED_TAGS.iter().filter(|added| added.registry == name) {
            let entries = tags
                .iter()
                .find(|group| group.name == added.source)
                .map(|group| group.entries.clone());
            if let Some(entries) = entries {
                tags.push(TagGroup {
                    name: added.name,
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
