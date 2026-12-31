use std::collections::BTreeMap;

use mcrs_minecraft_anvil::{Chunk, PaletteLookup, Properties, parse_chunk};
use mcrs_minecraft_core::VERSION;
use mcrs_minecraft_mob_effect::ActiveEffects;
use mcrs_minecraft_nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_nbt_serde::{from_tag, write_file};
use mcrs_minecraft_snbt::parse_tag;
use mcrs_minecraft_structure_piece::piece::SavedPiece;
use mcrs_minecraft_worldgen_template_place::{GeneratedEntity, GeneratedKind};
use serde::Deserialize;

const FIXTURE: &str = include_str!("../../../../../../docs/spec/fixtures/nbt-narrow-fields.json");

#[derive(Deserialize)]
struct Row {
    key: String,
    tag: String,
    result: String,
}

#[derive(Debug, PartialEq)]
enum Read {
    Number(i64),
    Absent,
}

struct NoBlocks;

impl<V> PaletteLookup<V> for NoBlocks {
    fn resolve(&mut self, _: &str, _: Properties<'_>) -> Option<V> {
        None
    }
}

fn compound(entries: impl IntoIterator<Item = (&'static str, NbtTag)>) -> NbtCompound {
    entries
        .into_iter()
        .map(|(key, value)| (key.to_owned(), value))
        .collect()
}

fn list(entry: NbtCompound) -> NbtTag {
    NbtTag::List(vec![NbtTag::Compound(entry)])
}

fn column(key: &'static str, entry: NbtCompound) -> Chunk {
    let column = compound([
        ("DataVersion", NbtTag::Int(VERSION.world_version)),
        ("status", NbtTag::String("minecraft:full".into())),
        (key, list(entry)),
    ]);
    let mut bytes = Vec::new();
    write_file(&column, &mut bytes).unwrap();
    parse_chunk(&bytes, &mut NoBlocks, &mut NoBlocks, |_| true).unwrap()
}

fn section(tag: NbtTag) -> Read {
    let y = column("sections", compound([("Y", tag)])).sections[0].y;
    if (4..=6).contains(&y) {
        Read::Number(y.into())
    } else {
        Read::Absent
    }
}

fn block_tick(key: &str, tag: NbtTag) -> Read {
    let mut tick = compound([
        ("i", NbtTag::String("minecraft:stone".into())),
        ("x", NbtTag::Int(0)),
        ("y", NbtTag::Int(0)),
        ("z", NbtTag::Int(0)),
        ("t", NbtTag::Int(0)),
        ("p", NbtTag::Int(0)),
    ]);
    tick.child_tags.retain(|(name, _)| name != key);
    tick.put(key, tag);
    let tick = &column("block_ticks", tick).block_ticks[0];
    Read::Number(match key {
        "p" => tick.priority.into(),
        "t" => tick.delay.into(),
        "x" => tick.pos.x.into(),
        _ => panic!("a tick has no checked key {key}"),
    })
}

fn effect(key: &str, tag: NbtTag) -> Read {
    let mut saved = compound([("id", NbtTag::String("minecraft:speed".into()))]);
    saved.put(key, tag);
    let effects: ActiveEffects = from_tag(list(saved)).unwrap();
    let level = &effects.iter().next().unwrap().level;
    Read::Number(match key {
        "amplifier" => i64::from(level.amplifier.cast_signed()),
        "duration" => level.duration.to_raw().into(),
        _ => panic!("an effect has no checked key {key}"),
    })
}

fn facing(tag: NbtTag) -> Read {
    let item = compound([("id", NbtTag::String("minecraft:elytra".into()))]);
    let frame = compound([
        ("id", NbtTag::String("minecraft:item_frame".into())),
        ("Pos", NbtTag::List(vec![NbtTag::Double(0.0); 3])),
        ("Rotation", NbtTag::List(vec![NbtTag::Float(0.0); 2])),
        ("UUID", NbtTag::IntArray(vec![0; 4])),
        ("Item", NbtTag::Compound(item)),
        ("Facing", tag),
    ]);
    match GeneratedEntity::from_compound(&frame).unwrap().kind {
        GeneratedKind::ItemFrame { facing, .. } => Read::Number(facing as i64),
        kind => panic!("not an item frame: {kind:?}"),
    }
}

fn direction(tag: NbtTag) -> Read {
    let piece = compound([
        ("id", NbtTag::String("minecraft:mscrossing".into())),
        ("BB", NbtTag::IntArray(vec![0, 1, 2, 3, 4, 5])),
        ("D", tag),
    ]);
    match from_tag(NbtTag::Compound(piece)).unwrap() {
        SavedPiece::MineshaftCrossing { direction, .. } => Read::Number(direction.into()),
        piece => panic!("not a crossing: {piece:?}"),
    }
}

fn expected(result: &str) -> Read {
    if result == "absent" {
        return Read::Absent;
    }
    let number = parse_tag(result.trim_start_matches("section ")).unwrap();
    Read::Number(number.as_number().unwrap().to_i64())
}

#[test]
fn a_saved_number_narrower_than_its_tag_reads_as_the_fixture_says() {
    let groups: BTreeMap<String, Vec<Row>> = serde_json::from_str(FIXTURE).unwrap();
    for group in [
        "section",
        "block_tick",
        "effect",
        "template_entity",
        "structure_piece",
    ] {
        for Row { key, tag, result } in &groups[group] {
            let held = parse_tag(tag).unwrap();
            let read = match group {
                "section" => section(held),
                "block_tick" => block_tick(key, held),
                "effect" => effect(key, held),
                "template_entity" => facing(held),
                "structure_piece" => direction(held),
                _ => panic!("no reader for the group {group}"),
            };
            assert_eq!(read, expected(result), "{group} {key} {tag}");
        }
    }
}
