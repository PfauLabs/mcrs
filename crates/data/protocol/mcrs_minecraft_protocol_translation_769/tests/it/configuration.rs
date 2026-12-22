use std::borrow::Cow;

use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol::configuration::{
    ClientboundRegistryData, ClientboundUpdateTags, Entry, RegistryTags, TagGroup,
};
use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_protocol_clientbound::packet_ids::v769::configuration_clientbound as older;
use mcrs_minecraft_protocol_clientbound::packet_ids::v770::configuration_clientbound as newer;
use mcrs_minecraft_protocol_serverbound::packet_ids::v769::configuration_serverbound as sent_up;
use mcrs_minecraft_protocol_serverbound::packet_ids::v770::configuration_serverbound as received_up;
use mcrs_minecraft_protocol_translation_core::Phase;
use mcrs_minecraft_resource::ResourceLocation;
use serde_json::json;

use crate::run::{NEWER, OLDER, Run, encoded, id, tag, var};

fn location(key: &str) -> ResourceLocation<'_> {
    ResourceLocation::read(key).unwrap()
}

fn registry_data(registry: &str, id: &str, body: NbtTag) -> Vec<u8> {
    encoded(ClientboundRegistryData {
        registry: location(registry),
        entries: vec![Entry {
            id: location(id),
            data: Some(Cow::Owned(body)),
        }],
    })
}

fn wolf(older_form: bool) -> NbtTag {
    if !older_form {
        return tag(&json!({
            "assets": { "wild": "w", "tame": "t", "angry": "a" },
            "spawn_conditions": [],
        }));
    }
    let mut body = NbtCompound::new();
    body.put_string("wild_texture", "w".to_string());
    body.put_string("tame_texture", "t".to_string());
    body.put_string("angry_texture", "a".to_string());
    body.put_list("biomes", Vec::new());
    NbtTag::Compound(body)
}

#[test]
fn a_wolf_variant_gets_the_older_body() {
    let mut run = Run::new();
    let registry = "minecraft:wolf_variant";
    assert_eq!(
        run.frames(
            Phase::Configuration,
            false,
            newer::REGISTRY_DATA,
            &registry_data(registry, "minecraft:pale", wolf(false)),
        ),
        [(
            older::REGISTRY_DATA,
            registry_data(registry, "minecraft:pale", wolf(true))
        )]
    );
    assert_eq!(run.session.counters.pruned, 0);
}

#[test]
fn a_registry_that_the_older_client_lacks_is_not_sent() {
    for registry in ["minecraft:cat_variant", "minecraft:pig_variant"] {
        let mut run = Run::new();
        assert_eq!(
            run.frames(
                Phase::Configuration,
                false,
                newer::REGISTRY_DATA,
                &registry_data(registry, "minecraft:black", tag(&json!({}))),
            ),
            [],
            "{registry}"
        );
        assert_eq!(run.session.counters.pruned, 1, "{registry}");
    }
}

fn block_tags(protocol: i32, groups: &[(&'static str, &[&str])]) -> RegistryTags<'static> {
    let block = |key: &&str| VarInt(id(protocol, "block", key));
    RegistryTags {
        registry: location("minecraft:block"),
        tags: groups
            .iter()
            .map(|(name, keys)| TagGroup {
                name: location(name),
                entries: keys.iter().map(block).collect(),
            })
            .collect(),
    }
}

#[test]
fn a_tag_loses_the_source_only_entries_and_gains_the_dead_bush_tag() {
    let removed = RegistryTags {
        registry: location("minecraft:pig_variant"),
        tags: Vec::new(),
    };
    let sent = encoded(ClientboundUpdateTags {
        registries: vec![
            block_tags(
                NEWER,
                &[(
                    "minecraft:dry_vegetation_may_place_on",
                    &["sand", "test_block"],
                )],
            ),
            removed,
        ],
    });
    let expected = encoded(ClientboundUpdateTags {
        registries: vec![block_tags(
            OLDER,
            &[
                ("minecraft:dry_vegetation_may_place_on", &["sand"]),
                ("minecraft:dead_bush_may_place_on", &["sand"]),
            ],
        )],
    });
    let mut run = Run::new();
    assert_eq!(
        run.frames(Phase::Configuration, false, newer::UPDATE_TAGS, &sent),
        [(older::UPDATE_TAGS, expected)]
    );
}

#[test]
fn the_server_learns_no_known_pack() {
    let pack = [encoded("minecraft"), encoded("core"), encoded("1.21.4")].concat();
    let mut run = Run::new();
    assert_eq!(
        run.frames(
            Phase::Configuration,
            true,
            sent_up::SELECT_KNOWN_PACKS,
            &[var(1), pack].concat(),
        ),
        [(received_up::SELECT_KNOWN_PACKS, var(0))]
    );
    assert_eq!(run.session.counters.pruned, 1);
}
