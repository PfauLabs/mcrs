use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use mcrs_minecraft_dimension_key::registry_keys::DimensionType;
use mcrs_minecraft_game_registries::registry_load::test_registries;
use mcrs_minecraft_protocol::{Decode, Encode, VarInt};
use mcrs_minecraft_protocol_game::item::WireLookup;
use mcrs_minecraft_registries::{FromWire, Resolved, Resolver};
use mcrs_minecraft_resource::{ResourceKeyBuf, rl};
use mcrs_minecraft_resource_id::Id;

use crate::common::loaded_names;

fn crate_path(relative: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(relative)
}

fn read(relative: &str) -> String {
    let path = crate_path(relative);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn recorded_by_registry(text: &str) -> BTreeMap<String, Vec<String>> {
    let mut registries: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for line in text.lines() {
        let mut parts = line.split(' ');
        let registry = parts.next().expect("a line names its registry");
        let names = registries.entry(registry.to_string()).or_default();
        if let (Some(_id), Some(name)) = (parts.next(), parts.next()) {
            names.push(name.to_string());
        }
    }
    registries
}

#[test]
fn the_loader_keeps_every_recorded_world_registry_id() {
    let set = test_registries();
    let changed: BTreeSet<String> =
        std::fs::read_to_string(crate_path("tests/fixtures/world_registry_id_changes.txt"))
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect();

    for (registry, recorded) in recorded_by_registry(&read("tests/fixtures/world_registry_ids.txt"))
    {
        let loaded = loaded_names(set, &registry);
        if changed.contains(&registry) {
            assert_ne!(
                loaded, recorded,
                "{registry} is listed as renumbered but keeps its recorded order"
            );
            let loaded: BTreeSet<_> = loaded.into_iter().collect();
            let recorded: BTreeSet<_> = recorded.into_iter().collect();
            assert_eq!(loaded, recorded, "{registry}: the set of names changed");
        } else {
            assert_eq!(
                loaded, recorded,
                "{registry}: the loader numbers the entries differently from the recorded ids"
            );
        }
    }
}

#[test]
fn a_world_registry_without_files_is_empty() {
    let names = loaded_names(test_registries(), "minecraft:dimension");
    assert!(names.is_empty(), "{names:?}");
}

#[test]
fn unknown_wire_id_is_refused_and_holder_id_round_trips() {
    let registries = test_registries();
    let ctx = WireLookup::new(registries);
    let past = |registry: &str, offset: usize| {
        let len = loaded_names(registries, registry).len();
        let mut wire = Vec::new();
        VarInt(i32::try_from(len + offset).unwrap())
            .encode(&mut wire)
            .unwrap();
        wire
    };

    let error =
        checked::<Id<DimensionType>>(&ctx, &past("minecraft:dimension_type", 0)).unwrap_err();
    assert!(error.contains("minecraft:dimension_type"), "{error}");

    type Sound = mcrs_minecraft_sound::Sound<Resolved>;
    let error = checked::<Sound>(&ctx, &past("minecraft:sound_event", 1)).unwrap_err();
    assert!(error.contains("minecraft:sound_event"), "{error}");

    let item_break = ResourceKeyBuf::from_location(rl!("minecraft:entity.item.break").to_buf());
    let sound = Sound::Id(registries.id(&item_break).unwrap());
    let mut wire = Vec::new();
    sound.to_wire(&ctx).unwrap().encode(&mut wire).unwrap();
    assert_eq!(checked::<Sound>(&ctx, &wire).unwrap(), sound);
}

fn checked<T: FromWire<Wire: for<'a> Decode<'a>>>(
    lookup: &WireLookup<'_>,
    wire: &[u8],
) -> Result<T, String> {
    let mut r = wire;
    let value = T::Wire::decode(&mut r).map_err(|e| e.to_string())?;
    assert!(r.is_empty(), "{} trailing bytes", r.len());
    T::from_wire(value, lookup).map_err(|e| e.to_string())
}
