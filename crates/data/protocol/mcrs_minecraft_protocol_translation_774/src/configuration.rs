use alloc::string::{String, ToString};

use mcrs_minecraft_protocol::configuration::{ClientboundRegistryData, Entry};
use mcrs_minecraft_resource::rl;

use mcrs_minecraft_protocol_translation_core::RegistryKeys;
use mcrs_minecraft_protocol_translation_core::SessionState;
use mcrs_minecraft_protocol_translation_core::TranslateError;
use mcrs_minecraft_protocol_translation_rules::{AddedTag, Ctx, RegistryEntry};

use crate::body;
use crate::state::State;

const WORLD_CLOCK: &str = "minecraft:world_clock";
const SESSION_CLOCK: &str = "minecraft:overworld";
const KEYED_REGISTRIES: [&str; 6] = [
    "minecraft:jukebox_song",
    "minecraft:instrument",
    "minecraft:trim_material",
    "minecraft:chicken_variant",
    "minecraft:zombie_nautilus_variant",
    "minecraft:damage_type",
];
const BLOCK: &str = "minecraft:block";
const ITEM: &str = "minecraft:item";

pub(crate) const ADDED_TAGS: [AddedTag; 8] = [
    AddedTag {
        registry: BLOCK,
        name: rl!("minecraft:bamboo_plantable_on"),
        sources: &["minecraft:supports_bamboo"],
    },
    AddedTag {
        registry: BLOCK,
        name: rl!("minecraft:big_dripleaf_placeable"),
        sources: &["minecraft:supports_big_dripleaf"],
    },
    AddedTag {
        registry: BLOCK,
        name: rl!("minecraft:dry_vegetation_may_place_on"),
        sources: &["minecraft:supports_dry_vegetation"],
    },
    AddedTag {
        registry: BLOCK,
        name: rl!("minecraft:mushroom_grow_block"),
        sources: &["minecraft:overrides_mushroom_light_requirement"],
    },
    AddedTag {
        registry: BLOCK,
        name: rl!("minecraft:small_dripleaf_placeable"),
        sources: &["minecraft:supports_small_dripleaf"],
    },
    AddedTag {
        registry: BLOCK,
        name: rl!("minecraft:snow_layer_can_survive_on"),
        sources: &["minecraft:support_override_snow_layer"],
    },
    AddedTag {
        registry: BLOCK,
        name: rl!("minecraft:snow_layer_cannot_survive_on"),
        sources: &["minecraft:cannot_support_snow_layer"],
    },
    AddedTag {
        registry: ITEM,
        name: rl!("minecraft:dyeable"),
        sources: &["minecraft:cauldron_can_remove_dye"],
    },
];

pub(crate) fn before(
    c: &mut Ctx<'_, State>,
    packet: &ClientboundRegistryData<'_>,
) -> Result<(), TranslateError> {
    if packet.registry == WORLD_CLOCK {
        c.session.registries.writer.edit().own().clock = session_clock(&packet.entries);
    }
    if KEYED_REGISTRIES
        .iter()
        .any(|keyed| packet.registry == *keyed)
    {
        record_keys(c.session, packet.registry.to_string(), &packet.entries);
    }
    Ok(())
}

pub(crate) fn entry(
    c: &mut Ctx<'_, State>,
    entry: RegistryEntry<'_>,
) -> Result<(), TranslateError> {
    let changes = body::down(entry.registry, entry.tag);
    c.session.count_degraded(changes.degraded);
    c.session.count_pruned(changes.pruned);
    Ok(())
}

fn session_clock(entries: &[Entry<'_>]) -> i32 {
    entries
        .iter()
        .position(|entry| entry.id == SESSION_CLOCK)
        .and_then(|at| i32::try_from(at).ok())
        .unwrap_or_default()
}

fn record_keys(session: &mut SessionState, registry: String, entries: &[Entry<'_>]) {
    let registry_keys = session.registries.keys.edit().own();
    registry_keys.retain(|keys| keys.registry != registry);
    registry_keys.push(RegistryKeys {
        registry,
        keys: entries.iter().map(|entry| entry.id.to_string()).collect(),
    });
}
