use std::collections::{BTreeMap, BTreeSet};

use mcrs_minecraft_dimension_key::registry_keys::DimensionType;
use mcrs_minecraft_fixtures::fixture;
use mcrs_minecraft_protocol::{Decode, Encode, VarInt};
use mcrs_minecraft_protocol_field::WireLookup;
use mcrs_minecraft_registries::{FromWire, Resolved, Resolver};
use mcrs_minecraft_registry_fixtures::{Stability, declared_registries, test_registries};
use mcrs_minecraft_resource::{ResourceKeyBuf, rl};
use mcrs_minecraft_resource_id::Id;

use crate::common::loaded_names;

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

fn loader_orders_as_the_game_does(include: impl Fn(&str) -> bool) {
    let set = test_registries();
    let loaded_registries = declared_registries(Stability::Unstable);
    let recorded = recorded_by_registry(&fixture("world_registry_ids").text());

    let mut compared = 0;
    for (registry, recorded) in recorded {
        if !loaded_registries.contains(&registry) || !include(&registry) {
            continue;
        }
        let known: BTreeSet<&str> = recorded.iter().map(String::as_str).collect();
        let loaded: Vec<String> = loaded_names(set, &registry)
            .into_iter()
            .filter(|name| known.contains(name.as_str()))
            .collect();
        assert_eq!(
            loaded, recorded,
            "{registry}: the loader numbers the entries differently from the game"
        );
        compared += 1;
    }
    assert!(compared > 0, "no world registry was compared");
}

#[test]
fn the_loader_orders_a_few_world_registries_as_the_game_does() {
    loader_orders_as_the_game_does(|registry| {
        matches!(
            registry,
            "minecraft:worldgen/biome" | "minecraft:dimension_type" | "minecraft:timeline"
        )
    });
}

mod exhaustive {
    #[test]
    fn the_loader_orders_every_loaded_world_registry_as_the_game_does() {
        super::loader_orders_as_the_game_does(|_| true);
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
