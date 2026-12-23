use crate::fixture::{
    Fixture, TestRegistry, ZLIB, block, block_with, chunk_nbt, chunk_nbt_versioned,
    chunk_nbt_without_status, chunk_parser, container, nbt_bytes, read_one, retrogen_record,
    section, single_slot,
};
use crate::write;
use mcrs_minecraft_anvil::{
    Chunk, ChunkError, LIGHT_BYTES, PaletteNames, parse_chunk, write_chunk,
};
use mcrs_minecraft_core::VERSION;
use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_region_file::{RegionErrorKind, RegionFile};
use mcrs_voxel::ColumnPos;

#[test]
fn a_chunk_one_data_version_off_either_way_is_refused_and_the_current_one_loads() {
    let fixture = Fixture::new("data_version_adjacent");
    let current = VERSION.world_version;
    read_one(
        &fixture,
        ZLIB,
        &chunk_nbt_versioned(0, 0, Vec::new(), current),
    )
    .unwrap();
    for found in [current - 1, current + 1] {
        let err = read_one(
            &fixture,
            ZLIB,
            &chunk_nbt_versioned(0, 0, Vec::new(), found),
        )
        .unwrap_err();
        assert!(
            matches!(
                err.kind,
                RegionErrorKind::Parse(ChunkError::DataVersion { found: f, expected }) if f == found && expected == current
            ),
            "{err}"
        );
        assert!(
            err.to_string()
                .ends_with(&format!("DataVersion {found}, expected {current}")),
            "{err}"
        );
    }
}

#[test]
fn an_unknown_key_in_a_section_fails_the_load_by_name() {
    let fixture = Fixture::new("unknown_key");
    let mut section = section(
        0,
        container(vec![NbtTag::Compound(block("minecraft:stone"))], None),
    );
    section.put_int("starlight.skylight_state", 3);
    let root = chunk_nbt(0, 0, vec![NbtTag::Compound(section)]);
    let err = read_one(&fixture, ZLIB, &root).unwrap_err();
    assert!(
        err.to_string().contains("starlight.skylight_state"),
        "{err}"
    );
}

#[test]
fn a_chunk_older_than_the_version_tag_says_so() {
    let fixture = Fixture::new("no_version");
    let mut root = NbtCompound::new();
    root.put_component("Level", NbtCompound::new());
    let err = read_one(&fixture, ZLIB, &root).unwrap_err();
    assert!(
        matches!(
            err.kind,
            RegionErrorKind::Parse(ChunkError::MissingDataVersion { expected }) if expected == VERSION.world_version
        ),
        "{err}"
    );
    assert!(
        err.to_string().ends_with(&format!(
            "no DataVersion, expected {}",
            VERSION.world_version
        )),
        "{err}"
    );
}

#[test]
fn an_older_layout_reports_its_version_not_its_first_odd_field() {
    let fixture = Fixture::new("old_layout");
    let mut root = NbtCompound::new();
    root.put_int("DataVersion", 1343);
    root.put_component("Level", NbtCompound::new());
    let err = read_one(&fixture, ZLIB, &root).unwrap_err();
    assert!(
        matches!(
            err.kind,
            RegionErrorKind::Parse(ChunkError::DataVersion {
                found: 1343,
                expected
            }) if expected == VERSION.world_version
        ),
        "{err}"
    );
}

#[test]
fn a_chunk_with_an_unregistered_status_is_a_load_error() {
    let fixture = Fixture::new("unregistered_status");
    let mut root = chunk_nbt(0, 0, Vec::new());
    root.put_string("status", "minecraft:not_a_status".to_string());
    let err = read_one(&fixture, ZLIB, &root).unwrap_err();
    assert!(
        matches!(err.kind, RegionErrorKind::Parse(ChunkError::Nbt(_))),
        "{err}"
    );
}

#[test]
fn a_chunk_without_a_status_reads_as_missing() {
    let fixture = Fixture::new("no_status");
    let root = chunk_nbt_without_status(0, 0, Vec::new(), VERSION.world_version);
    let path = fixture.region(0, 0, &single_slot(ZLIB, &root));
    let registry = TestRegistry::default();
    let read = RegionFile::open(&path)
        .unwrap()
        .read_record(
            ColumnPos::new(0, 0),
            chunk_parser(ColumnPos::new(0, 0), &registry),
        )
        .unwrap();
    assert!(read.is_none());
}

fn tick_compound(id: &str, x: i32) -> NbtTag {
    let mut tick = NbtCompound::new();
    tick.put_string("i", id.to_string());
    tick.put_int("x", x);
    tick.put_int("y", 2);
    tick.put_int("z", 3);
    tick.put_int("t", 5);
    tick.put_int("p", -1);
    NbtTag::Compound(tick)
}

fn sorted(tag: &NbtTag) -> NbtTag {
    match tag {
        NbtTag::Compound(compound) => NbtTag::Compound(sorted_compound(compound)),
        NbtTag::List(items) => NbtTag::List(items.iter().map(sorted).collect()),
        other => other.clone(),
    }
}

fn sorted_compound(compound: &NbtCompound) -> NbtCompound {
    let mut entries: Vec<(String, NbtTag)> = compound
        .child_tags
        .iter()
        .map(|(key, value)| (key.clone(), sorted(value)))
        .collect();
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    NbtCompound {
        child_tags: entries,
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "one fixture lists every key of the record"
)]
fn chunk_with_every_key() -> NbtCompound {
    let mut data = vec![0i64; 256];
    data[0] = 1 << 4;
    let mut states = NbtCompound::new();
    states.put_list(
        "palette",
        vec![
            NbtTag::String("minecraft:stone".to_string()),
            NbtTag::Compound(block_with("minecraft:oak_log", "axis", "x")),
        ],
    );
    states.put("data", NbtTag::LongArray(data));
    let mut biomes = NbtCompound::new();
    biomes.put_list(
        "palette",
        vec![NbtTag::String("minecraft:plains".to_string())],
    );
    let mut section = NbtCompound::new();
    section.put_byte("Y", 0);
    section.put_component("block_states", states);
    section.put_component("biomes", biomes.clone());
    section.put_component("noise_biomes", biomes);
    section.put(
        "BlockLight",
        NbtTag::ByteArray(vec![1; LIGHT_BYTES].into_boxed_slice()),
    );
    section.put(
        "SkyLight",
        NbtTag::ByteArray(vec![2; LIGHT_BYTES].into_boxed_slice()),
    );

    let mut root = NbtCompound::new();
    root.put_int("DataVersion", VERSION.world_version);
    root.put_int("xPos", 0);
    root.put_int("zPos", 0);
    root.put_int("yPos", -4);
    root.put_string("status", "minecraft:noise_biomes".to_string());
    root.put_long("LastUpdate", 1757);
    root.put_long("InhabitedTime", 42);
    root.put_bool("isLightOn", true);
    root.put_list("sections", vec![NbtTag::Compound(section)]);
    let mut block_entity = block("minecraft:chest");
    block_entity.put_int("x", 1);
    block_entity.put_int("y", 2);
    block_entity.put_int("z", 3);
    block_entity.put_string("keeps", "this".to_string());
    root.put_list("block_entities", vec![NbtTag::Compound(block_entity)]);
    root.put_list("entities", Vec::new());
    let mut heightmaps = NbtCompound::new();
    for name in [
        "WORLD_SURFACE_WG",
        "WORLD_SURFACE",
        "OCEAN_FLOOR_WG",
        "OCEAN_FLOOR",
        "MOTION_BLOCKING",
        "MOTION_BLOCKING_NO_LEAVES",
    ] {
        heightmaps.put(name, NbtTag::LongArray(vec![7, 8, 9]));
    }
    root.put_component("Heightmaps", heightmaps);
    root.put_list("block_ticks", vec![tick_compound("minecraft:stone", 1)]);
    root.put_list("fluid_ticks", vec![tick_compound("minecraft:water", 2)]);
    root.put_list(
        "PostProcessing",
        vec![
            NbtTag::List(vec![NbtTag::Short(17)]),
            NbtTag::List(Vec::new()),
        ],
    );
    let mut piece = NbtCompound::new();
    piece.put_string("id", "minecraft:btp".to_string());
    piece.put("BB", NbtTag::IntArray(vec![0, 1, 2, 3, 4, 5]));
    piece.put_int("O", -1);
    piece.put_int("GD", 0);
    let mut start = NbtCompound::new();
    start.put_int("ChunkX", 0);
    start.put_int("ChunkZ", 0);
    start.put_int("references", 2);
    start.put_list("Children", vec![NbtTag::Compound(piece)]);
    let mut starts = NbtCompound::new();
    starts.put_component("minecraft:buried_treasure", start);
    let mut references = NbtCompound::new();
    references.put("minecraft:mineshaft", NbtTag::LongArray(vec![1]));
    let mut structures = NbtCompound::new();
    structures.put_component("starts", starts);
    structures.put_component("References", references);
    root.put_component("structures", structures);
    let mut upgrade = NbtCompound::new();
    let mut indices = NbtCompound::new();
    indices.put("0", NbtTag::IntArray(vec![1, 2]));
    upgrade.put_component("Indices", indices);
    upgrade.put_byte("Sides", 3);
    upgrade.put_list(
        "neighbor_block_ticks",
        vec![tick_compound("minecraft:stone", 4)],
    );
    upgrade.put_list(
        "neighbor_fluid_ticks",
        vec![tick_compound("minecraft:water", 5)],
    );
    root.put_component("UpgradeData", upgrade);
    let mut blending = NbtCompound::new();
    blending.put_int("min_section", -4);
    blending.put_int("max_section", 20);
    blending.put_list(
        "heights",
        (0..16).map(|i| NbtTag::Float(i as f32)).collect(),
    );
    root.put_component("blending_data", blending);
    root.put_component("retrogen", {
        let mut record = retrogen_record("minecraft:full", &["minecraft:biomes"]);
        record.put_bool("has_below_zero_retrogen", true);
        record.put("missing_bedrock", NbtTag::LongArray(vec![5, 0, 9]));
        record
    });
    root
}

#[test]
fn a_column_record_with_every_key_loads_and_writes_the_same_compound() {
    let root = chunk_with_every_key();
    let (mut blocks, mut biomes) = (PaletteNames::new(), PaletteNames::new());
    let chunk = parse_chunk(&nbt_bytes(&root), &mut blocks, &mut biomes, |_| true).unwrap();
    assert!(chunk.decode_report.is_clean());
    let written = write_chunk(&chunk, -4, &blocks, &biomes).unwrap();
    let written = write::root(&written);
    assert_eq!(sorted_compound(&written), sorted_compound(&root));
}

fn parse_error(root: &NbtCompound) -> String {
    let (mut blocks, mut biomes) = (PaletteNames::new(), PaletteNames::new());
    parse_chunk(&nbt_bytes(root), &mut blocks, &mut biomes, |_| true)
        .unwrap_err()
        .to_string()
}

fn edit_compound(root: &mut NbtCompound, key: &str, edit: impl FnOnce(&mut NbtCompound)) {
    let mut inner = root.get_compound(key).unwrap().clone();
    edit(&mut inner);
    root.put_component(key, inner);
}

#[test]
fn an_unknown_key_in_a_column_record_fails_the_load_by_name() {
    let mut cases = vec![("root", {
        let mut root = chunk_with_every_key();
        root.put_int("mcrs_unknown_key", 1);
        root
    })];
    for key in [
        "Heightmaps",
        "UpgradeData",
        "blending_data",
        "retrogen",
        "structures",
    ] {
        let mut root = chunk_with_every_key();
        edit_compound(&mut root, key, |inner| inner.put_int("mcrs_unknown_key", 1));
        cases.push((key, root));
    }
    for (what, root) in cases {
        let error = parse_error(&root);
        assert!(error.contains("mcrs_unknown_key"), "{what}: {error}");
    }
}

fn with_piece(edit: impl FnOnce(&mut NbtCompound)) -> NbtCompound {
    let mut root = chunk_with_every_key();
    edit_compound(&mut root, "structures", |structures| {
        edit_compound(structures, "starts", |starts| {
            edit_compound(starts, "minecraft:buried_treasure", |start| {
                let mut piece = start.get_list("Children").unwrap()[0]
                    .extract_compound()
                    .unwrap()
                    .clone();
                edit(&mut piece);
                start.put_list("Children", vec![NbtTag::Compound(piece)]);
            });
        });
    });
    root
}

#[test]
fn an_unknown_piece_id_or_an_unlisted_piece_key_fails_the_load_by_name() {
    let error = parse_error(&with_piece(|piece| piece.put_int("mcrs_unknown_key", 1)));
    assert!(error.contains("mcrs_unknown_key"), "{error}");
    let error = parse_error(&with_piece(|piece| {
        piece.put_string("id", "minecraft:no_such_piece".to_string());
    }));
    assert!(error.contains("no_such_piece"), "{error}");
}

fn fluid_tick(id: &str, x: i32, z: NbtTag) -> NbtTag {
    let mut tick = NbtCompound::new();
    tick.put_string("i", id.to_string());
    tick.put("x", NbtTag::Int(x));
    tick.put("y", NbtTag::Int(2));
    tick.put("z", z);
    tick.put("t", NbtTag::Int(5));
    tick.put("p", NbtTag::Int(-1));
    NbtTag::Compound(tick)
}

fn edited_tick(z: i32, edit: impl FnOnce(&mut NbtCompound)) -> NbtTag {
    let mut tick = NbtCompound::new();
    tick.put_string("i", "minecraft:water".to_owned());
    for (key, value) in [("x", 1), ("y", 2), ("z", z), ("t", 5), ("p", -1)] {
        tick.put(key, NbtTag::Int(value));
    }
    edit(&mut tick);
    NbtTag::Compound(tick)
}

fn read_ticks(list: &str, ticks: Vec<NbtTag>) -> Result<Chunk, String> {
    let mut root = chunk_nbt(0, 0, Vec::new());
    root.put_list(list, ticks);
    let (mut blocks, mut biomes) = (PaletteNames::new(), PaletteNames::new());
    parse_chunk(&nbt_bytes(&root), &mut blocks, &mut biomes, |_| true)
        .map_err(|error| error.to_string())
}

#[test]
fn a_scheduled_tick_that_does_not_load_fails_the_column() {
    let extra_key = edited_tick(3, |tick| tick.put_int("extra", 1));
    let no_priority = edited_tick(3, |tick| tick.child_tags.retain(|(key, _)| key != "p"));
    let bad = [
        (
            "an unknown fluid",
            fluid_tick("minecraft:flowing_water", 1, NbtTag::Int(3)),
        ),
        (
            "a key of the wrong type",
            fluid_tick("minecraft:water", 1, NbtTag::String("4".into())),
        ),
        ("an entry that is no compound", NbtTag::Int(7)),
        ("an unlisted key", extra_key),
        ("a missing key", no_priority),
    ];
    for (what, entry) in bad {
        let kept = fluid_tick("minecraft:lava", 17, NbtTag::Int(4));
        assert!(
            read_ticks("fluid_ticks", vec![kept, entry]).is_err(),
            "{what} loaded"
        );
    }
    let unknown_block = fluid_tick("minecraft:no_such_block", 1, NbtTag::Int(3));
    assert!(read_ticks("block_ticks", vec![unknown_block]).is_err());
    assert!(read_ticks("fluid_ticks", vec![NbtTag::Int(7)]).is_err());
}

#[test]
fn a_tick_urgency_outside_the_range_reads_as_the_nearest_end() {
    let tick = |priority| edited_tick(4, |tick| tick.put("p", NbtTag::Int(priority)));
    let chunk = read_ticks("fluid_ticks", vec![tick(9), tick(-9), tick(2)]).unwrap();
    let priorities: Vec<i32> = chunk.fluid_ticks.iter().map(|tick| tick.priority).collect();
    assert_eq!(priorities, [3, -3, 2]);
}
