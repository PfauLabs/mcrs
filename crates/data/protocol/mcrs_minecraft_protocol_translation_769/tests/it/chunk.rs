use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_protocol_clientbound::packet_ids::v769::play_clientbound as older;
use mcrs_minecraft_protocol_clientbound::packet_ids::v770::play_clientbound as newer;

use crate::run::{NEWER, OLDER, Run, encoded, id, state, tag, var};

const BLOCKS: usize = 4096;

fn words(words: &[u64]) -> Vec<u8> {
    words.iter().flat_map(|word| word.to_be_bytes()).collect()
}

fn longs(bits: usize, value: u64) -> Vec<u8> {
    let per_long = 64 / bits;
    let word = (0..per_long).fold(0u64, |word, at| word | value << (at * bits));
    let cells = (0..BLOCKS).step_by(per_long);
    words(&cells.map(|_| word).collect::<Vec<_>>())
}

fn counted(protocol: i32, count: usize) -> Vec<u8> {
    if protocol == OLDER {
        var(i32::try_from(count).unwrap())
    } else {
        Vec::new()
    }
}

fn section(protocol: i32, block: &str) -> Vec<u8> {
    let stone = state(protocol, "stone");
    let other = state(protocol, block);
    let biome = [vec![0], var(1), counted(protocol, 0)].concat();
    let direct = u64::try_from(other).unwrap();
    [
        [
            vec![0x10, 0],
            vec![15],
            counted(protocol, 1024),
            longs(15, direct),
        ]
        .concat(),
        biome.clone(),
        [
            vec![0x10, 0],
            vec![4],
            var(2),
            var(stone),
            var(other),
            counted(protocol, 256),
            longs(4, 1),
        ]
        .concat(),
        biome.clone(),
        [vec![0x10, 0], vec![0], var(other), counted(protocol, 0)].concat(),
        biome,
    ]
    .concat()
}

fn heightmaps(protocol: i32) -> Vec<u8> {
    if protocol == NEWER {
        let map = |kind, long: u64| [var(kind), var(1), words(&[long])].concat();
        return [var(3), map(1, 11), map(4, 44), map(5, 55)].concat();
    }
    let mut maps = NbtCompound::new();
    maps.put("WORLD_SURFACE", NbtTag::LongArray(vec![11]));
    maps.put("MOTION_BLOCKING", NbtTag::LongArray(vec![44]));
    encoded(NbtTag::Compound(maps))
}

fn block_entity(protocol: i32, kind: &str, nbt: NbtTag) -> Vec<u8> {
    [
        vec![0x12, 0, 5],
        var(id(protocol, "block_entity_type", kind)),
        encoded(nbt),
    ]
    .concat()
}

fn sign(protocol: i32) -> NbtTag {
    tag(if protocol == NEWER {
        r#"{ "CustomName": "n", "front_text": { "messages": ["a", "b", "", ""] } }"#
    } else {
        r#"{
            "CustomName": "\"n\"",
            "front_text": { "messages": ["\"a\"", "\"b\"", "\"\"", "\"\""] }
        }"#
    })
}

fn spawner(protocol: i32) -> NbtTag {
    let data = |entity| {
        let mut spawn = NbtCompound::new();
        spawn.put("entity", entity);
        let mut block = NbtCompound::new();
        block.put("SpawnData", NbtTag::Compound(spawn));
        NbtTag::Compound(block)
    };
    if protocol == NEWER {
        return data(tag(r#"{
            "id": "minecraft:pig",
            "CustomName": "p",
            "equipment": {
                "mainhand": { "id": "minecraft:blue_egg", "count": 1 },
                "saddle": { "id": "minecraft:saddle", "count": 1 }
            }
        }"#));
    }
    let mut entity = NbtCompound::new();
    entity.put_string("CustomName", "\"p\"".to_string());
    entity.put_string("id", "minecraft:pig".to_string());
    entity.put(
        "HandItems",
        tag(r#"[{ "id": "minecraft:egg", "count": 1 }, {}]"#),
    );
    entity.put("Saddle", NbtTag::Byte(1));
    data(NbtTag::Compound(entity))
}

fn level_chunk(protocol: i32, block: &str) -> Vec<u8> {
    let data = section(protocol, block);
    [
        vec![0; 8],
        heightmaps(protocol),
        var(i32::try_from(data.len()).unwrap()),
        data,
        var(2),
        block_entity(protocol, "sign", sign(protocol)),
        block_entity(protocol, "mob_spawner", spawner(protocol)),
        vec![1, 2, 3],
    ]
    .concat()
}

fn enter_level(run: &mut Run, height: i32) {
    let dimension = |height| {
        let mut body = NbtCompound::new();
        body.put_int("height", height);
        body
    };
    run.register(
        "dimension_type",
        &[("other", dimension(16)), ("level", dimension(height))],
    );
    let spawn_info = [var(1), encoded("minecraft:level")].concat();
    run.play(newer::RESPAWN, &spawn_info);
}

#[test]
fn a_chunk_gets_the_older_containers_heightmaps_and_block_entities() {
    let mut run = Run::new();
    enter_level(&mut run, 48);
    assert_eq!(
        run.play(
            newer::LEVEL_CHUNK_WITH_LIGHT,
            &level_chunk(NEWER, "cactus_flower")
        ),
        [(
            older::LEVEL_CHUNK_WITH_LIGHT,
            level_chunk(OLDER, "pink_tulip")
        )]
    );
    assert_eq!(run.session.counters.degraded, 0);
}

#[test]
fn a_saddle_in_a_spawner_is_lost_on_a_mob_with_no_saddle_form() {
    let mut run = Run::new();
    let nbt = tag(r#"{ "SpawnData": { "entity": {
        "id": "minecraft:zombie",
        "equipment": { "saddle": { "id": "minecraft:saddle", "count": 1 } }
    } } }"#);
    let kind = var(id(NEWER, "block_entity_type", "mob_spawner"));
    let packet = [vec![0; 8], kind, encoded(nbt)].concat();
    run.play(newer::BLOCK_ENTITY_DATA, &packet);
    assert_eq!(run.session.counters.degraded, 1);
}

#[test]
fn a_block_entity_update_gets_the_json_texts() {
    let packet = |protocol, kind: &str, nbt: NbtTag| {
        [
            vec![0; 8],
            var(id(protocol, "block_entity_type", kind)),
            encoded(nbt),
        ]
        .concat()
    };
    for (kind, body) in [
        ("sign", sign as fn(i32) -> NbtTag),
        ("mob_spawner", spawner),
    ] {
        assert_eq!(
            Run::new().play(newer::BLOCK_ENTITY_DATA, &packet(NEWER, kind, body(NEWER))),
            [(older::BLOCK_ENTITY_DATA, packet(OLDER, kind, body(OLDER)))],
            "{kind}"
        );
    }
}

#[test]
fn a_block_update_of_a_source_only_block_gets_its_substitute() {
    let packet = |protocol, block| [vec![0; 8], var(state(protocol, block))].concat();
    for (block, substitute) in [("cactus_flower", "pink_tulip"), ("bush", "fern")] {
        assert_eq!(
            Run::new().play(newer::BLOCK_UPDATE, &packet(NEWER, block)),
            [(older::BLOCK_UPDATE, packet(OLDER, substitute))],
            "{block}"
        );
    }
}

#[test]
fn the_biomes_of_a_chunk_get_the_long_counts() {
    let packet = |protocol| {
        let biomes = [
            [vec![0], var(1), counted(protocol, 0)].concat(),
            [
                vec![1],
                var(2),
                var(1),
                var(2),
                counted(protocol, 1),
                words(&[5]),
            ]
            .concat(),
            [vec![0], var(3), counted(protocol, 0)].concat(),
        ]
        .concat();
        let size = var(i32::try_from(biomes.len()).unwrap());
        [var(1), vec![0; 8], size, biomes].concat()
    };
    let mut run = Run::new();
    enter_level(&mut run, 48);
    assert_eq!(
        run.play(newer::CHUNKS_BIOMES, &packet(NEWER)),
        [(older::CHUNKS_BIOMES, packet(OLDER))]
    );
}

#[test]
fn a_lock_with_no_older_form_is_dropped_from_the_block_entity() {
    let packet = |protocol, nbt: &str| {
        [
            vec![0; 8],
            var(id(protocol, "block_entity_type", "chest")),
            encoded(tag(nbt)),
        ]
        .concat()
    };
    let mut run = Run::new();
    assert_eq!(
        run.play(
            newer::BLOCK_ENTITY_DATA,
            &packet(NEWER, r#"{"lock": "key", "LootTableSeed": 1}"#)
        ),
        [(
            older::BLOCK_ENTITY_DATA,
            packet(OLDER, r#"{"LootTableSeed": 1}"#)
        )]
    );
    assert_eq!(run.session.counters.degraded, 1);
}
