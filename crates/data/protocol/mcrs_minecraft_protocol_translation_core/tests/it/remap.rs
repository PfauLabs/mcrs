use std::collections::BTreeMap;
use std::sync::LazyLock;

use mcrs_minecraft_protocol::table::TABLES;
use mcrs_minecraft_protocol_translation_core::Domain;
use mcrs_minecraft_protocol_translation_core::PlanError;
use mcrs_minecraft_protocol_translation_core::Registry;
use mcrs_minecraft_protocol_translation_core::Remap;
use mcrs_minecraft_protocol_translation_core::Schema;

use crate::reports;
use crate::wire_names;

fn domains() -> Vec<Domain> {
    Registry::all()
        .map(Domain::Registry)
        .chain([Domain::BlockState])
        .chain(
            TABLES
                .iter()
                .map(|table| Domain::Packets(table.state, table.side)),
        )
        .collect()
}

fn path(from: Schema, to: Schema) -> Vec<Schema> {
    let mut path: Vec<Schema> = Schema::all()
        .filter(|schema| from.min(to) <= *schema && *schema <= from.max(to))
        .collect();
    if from > to {
        path.reverse();
    }
    path
}

fn assert_composes(domain: Domain, from: Schema, to: Schema) {
    let path = path(from, to);
    let lacking = path
        .iter()
        .find(|schema| schema.domain_len(domain).is_none());
    let remap = Remap::new(from, to, domain);
    if let Some(&schema) = lacking {
        assert!(
            matches!(remap, Err(PlanError::NoTable { .. })),
            "{domain:?} is absent in {schema:?}"
        );
        return;
    }
    let remap = remap.unwrap();
    let hops: Vec<Remap> = path
        .windows(2)
        .map(|pair| Remap::new(pair[0], pair[1], domain).unwrap())
        .collect();
    for id in 0..=from.domain_len(domain).unwrap() {
        let stepped = hops.iter().try_fold(id, |id, hop| hop.get(id));
        assert_eq!(
            remap.get(id),
            stepped,
            "{domain:?} {id} from {from:?} to {to:?}"
        );
    }
}

#[test]
fn a_remap_on_and_off_the_star_equals_its_adjacent_hops_applied_in_order() {
    let native = Schema::native();
    let oldest = reports::oldest();
    let off_star = Schema::all().nth(1).unwrap();
    let newest = Schema::all().next_back().unwrap();
    for domain in domains() {
        for (from, to) in [(oldest, native), (native, oldest), (newest, off_star)] {
            assert_composes(domain, from, to);
        }
    }
}

#[test]
fn registry_entries_and_block_states_keep_their_names() {
    let native = Schema::native();
    let oldest = reports::oldest();
    for registry in Registry::all() {
        let (Some(old), Some(new)) = (
            wire_names::of(oldest, "registries.json").get(registry.name()),
            wire_names::of(native, "registries.json").get(registry.name()),
        ) else {
            continue;
        };
        let remap = Remap::new(native, oldest, Domain::Registry(registry)).unwrap();
        for (id, name) in new.iter().enumerate() {
            let substituted = path(native, oldest).into_iter().any(|schema| {
                schema != oldest
                    && wire_names::of(schema, "registries.json")
                        .get(registry.name())
                        .is_some_and(|keys| !keys.contains(name))
            });
            if substituted {
                continue;
            }
            let expected = old.iter().position(|other| other == name).or_else(|| {
                let target = substitute(registry.name(), name)?;
                old.iter().position(|other| *other == target)
            });
            let got = remap.get(u32::try_from(id).unwrap());
            assert_eq!(
                got.map(|id| id as usize),
                expected,
                "{} {name}",
                registry.name()
            );
        }
    }
    let remap = Remap::new(native, oldest, Domain::BlockState).unwrap();
    let old = &reports::of(oldest).blocks.blocks;
    for block in &reports::of(native).blocks.blocks {
        let substituted = path(native, oldest).into_iter().any(|schema| {
            schema != oldest
                && !reports::of(schema)
                    .blocks
                    .blocks
                    .iter()
                    .any(|other| other.name == block.name)
        });
        if substituted {
            continue;
        }
        let default = block.first_state + block.default_offset;
        let expected = old
            .iter()
            .find(|other| other.name == block.name)
            .filter(|other| other.properties == block.properties)
            .map(|other| other.first_state + block.default_offset);
        if old.iter().any(|other| other.name == block.name) && expected.is_none() {
            continue;
        }
        let target = substitute("minecraft:block", &block.name)
            .and_then(|target| old.iter().find(|other| other.name == target));
        if let (None, Some(target)) = (expected, target) {
            let got = remap.get(default).unwrap();
            if target.properties == block.properties {
                assert_eq!(
                    got,
                    target.first_state + block.default_offset,
                    "{}",
                    block.name
                );
                continue;
            }
            assert!(
                (target.first_state..target.first_state + state_count(target)).contains(&got),
                "{} maps to {got}, not a state of {}",
                block.name,
                target.name
            );
            continue;
        }
        assert_eq!(remap.get(default), expected, "{}", block.name);
    }
}

#[derive(serde::Deserialize)]
#[serde(untagged)]
enum Substitution {
    Key(String),
    Row { to: String },
}

type Manifest = BTreeMap<String, BTreeMap<String, Substitution>>;

static OLDEST_MANIFESTS: LazyLock<[Manifest; 2]> = LazyLock::new(|| {
    let oldest = reports::oldest();
    let next = Schema::all().nth(1).unwrap();
    ["renames", "substitutes"].map(|kind| {
        let path = format!(
            "{}/assets/mcrs/protocol_translation/manifest/{kind}/{}-{}.json",
            std::fs::canonicalize("../../../..").unwrap().display(),
            oldest.protocol(),
            next.protocol()
        );
        std::fs::read(&path)
            .map(|bytes| serde_json::from_slice(&bytes).unwrap())
            .unwrap_or_default()
    })
});

fn substitute(registry: &str, key: &str) -> Option<String> {
    let [renames, substitutes] = &*OLDEST_MANIFESTS;
    fn row<'a>(file: &'a Manifest, registry: &str, key: &str) -> Option<&'a Substitution> {
        file.get(registry)?.get(key)
    }
    let found = row(renames, registry, key)
        .or_else(|| row(substitutes, registry, key))
        .or_else(|| {
            (registry == "minecraft:item").then(|| row(substitutes, "minecraft:block", key))?
        })?;
    let text = match found {
        Substitution::Key(text) | Substitution::Row { to: text } => text,
    };
    Some(text.split('[').next()?.to_owned())
}

fn state_count(block: &reports::BlockRow) -> u32 {
    block
        .properties
        .iter()
        .map(|property| u32::try_from(property.values.len()).unwrap())
        .product()
}

fn target_777() -> Schema {
    Schema::of(777).unwrap()
}

fn registry(name: &str) -> Domain {
    Domain::Registry(Registry::named(name).unwrap())
}

fn key_id(schema: Schema, registry: &str, key: &str) -> u32 {
    let keys = &wire_names::of(schema, "registries.json")[registry];
    let id = keys.iter().position(|other| other == key);
    u32::try_from(id.unwrap_or_else(|| panic!("{key} is not in {registry}"))).unwrap()
}

fn state_id(schema: Schema, block: &str, values: &[(&str, &str)]) -> u32 {
    let row = reports::of(schema)
        .blocks
        .blocks
        .iter()
        .find(|row| row.name == block)
        .unwrap();
    let offset = row.properties.iter().fold(0, |offset, property| {
        let value = values
            .iter()
            .find(|(name, _)| *name == property.name)
            .unwrap_or_else(|| panic!("{block} needs {}", property.name))
            .1;
        let index = property
            .values
            .iter()
            .position(|other| other == value)
            .unwrap();
        offset * property.values.len() + index
    });
    row.first_state + u32::try_from(offset).unwrap()
}

#[test]
fn every_native_id_reaches_the_777_client_except_the_keys_the_spec_leaves_without_a_substitute() {
    let unmapped: [(&str, &[&str]); 9] = [
        ("minecraft:block", &[]),
        ("minecraft:item", &[]),
        ("minecraft:entity_type", &[]),
        ("minecraft:particle_type", &[]),
        ("minecraft:mob_effect", &[]),
        ("minecraft:potion", &[]),
        (
            "minecraft:sound_event",
            &[
                "minecraft:block.ice.ambient",
                "minecraft:block.ice_crystal.ambient",
                "minecraft:entity.ice_ball.break",
                "minecraft:entity.zombie_nautilus.riding",
                "minecraft:event.mob_effect.freezing",
                "minecraft:music_disc.flurry",
            ],
        ),
        (
            "minecraft:data_component_type",
            &["minecraft:dispense_behavior"],
        ),
        ("minecraft:menu", &["minecraft:jukebox"]),
    ];
    let native = Schema::native();
    for (name, exceptions) in unmapped {
        let remap = Remap::new(native, target_777(), registry(name)).unwrap();
        for (id, key) in wire_names::of(native, "registries.json")[name]
            .iter()
            .enumerate()
        {
            let got = remap.get(u32::try_from(id).unwrap());
            assert_eq!(
                got.is_none(),
                exceptions.contains(&key.as_str()),
                "{name} {key} maps to {got:?}"
            );
        }
    }
    let states = Remap::new(native, target_777(), Domain::BlockState).unwrap();
    let missing =
        (0..native.domain_len(Domain::BlockState).unwrap()).find(|id| states.get(*id).is_none());
    assert_eq!(missing, None, "a block state has no 777 id");
}

#[test]
fn a_source_only_key_maps_to_the_substitute_of_its_rule() {
    let rows = [
        ("minecraft:block", "minecraft:brittle_ice", "minecraft:ice"),
        (
            "minecraft:item",
            "minecraft:snow_brick_slab",
            "minecraft:polished_diorite_slab",
        ),
        (
            "minecraft:item",
            "minecraft:frostbite_spawn_egg",
            "minecraft:zombie_spawn_egg",
        ),
        (
            "minecraft:entity_type",
            "minecraft:frostbite",
            "minecraft:zombie",
        ),
        (
            "minecraft:sound_event",
            "minecraft:block.icicle.land",
            "minecraft:block.pointed_dripstone.land",
        ),
        (
            "minecraft:particle_type",
            "minecraft:freezing",
            "minecraft:snowflake",
        ),
        (
            "minecraft:mob_effect",
            "minecraft:freezing",
            "minecraft:slowness",
        ),
        (
            "minecraft:potion",
            "minecraft:long_freezing",
            "minecraft:long_slowness",
        ),
    ];
    let native = Schema::native();
    for (name, source, substitute) in rows {
        let remap = Remap::new(native, target_777(), registry(name)).unwrap();
        assert_eq!(
            remap.get(key_id(native, name, source)),
            Some(key_id(target_777(), name, substitute)),
            "{name} {source}"
        );
    }
    let states: [(&str, &[(&str, &str)], &str, &[(&str, &str)]); 3] = [
        (
            "minecraft:jukebox",
            &[("has_record", "true"), ("playlist_mode", "false")],
            "minecraft:jukebox",
            &[("has_record", "true")],
        ),
        (
            "minecraft:brittle_ice",
            &[("age", "2")],
            "minecraft:ice",
            &[],
        ),
        (
            "minecraft:icicle",
            &[
                ("attached", "true"),
                ("thickness", "frustum"),
                ("vertical_direction", "down"),
                ("waterlogged", "true"),
            ],
            "minecraft:pointed_dripstone",
            &[
                ("thickness", "frustum"),
                ("vertical_direction", "down"),
                ("waterlogged", "true"),
            ],
        ),
    ];
    let remap = Remap::new(native, target_777(), Domain::BlockState).unwrap();
    for (block, values, substitute, kept) in states {
        assert_eq!(
            remap.get(state_id(native, block, values)),
            Some(state_id(target_777(), substitute, kept)),
            "{block} {values:?}"
        );
    }
}

mod exhaustive {
    use mcrs_minecraft_protocol_translation_core::Schema;

    use super::assert_composes;
    use super::domains;

    #[test]
    fn every_remap_equals_its_adjacent_hops_applied_in_order() {
        for domain in domains() {
            for from in Schema::all() {
                for to in Schema::all().filter(|to| *to != from) {
                    assert_composes(domain, from, to);
                }
            }
        }
    }
}
