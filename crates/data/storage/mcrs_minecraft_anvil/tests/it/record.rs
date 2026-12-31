use crate::fixture::{
    Fixture, TestRegistry, ZLIB, block, block_with, chunk_nbt, chunk_nbt_versioned,
    chunk_nbt_without_status, chunk_parser, container, nbt_bytes, read_one, read_region_record,
    retrogen_record, section, single_slot,
};
use crate::write;
use mcrs_minecraft_anvil::{
    Chunk, ChunkError, LIGHT_BYTES, PaletteNames, parse_chunk, write_chunk,
};
use mcrs_minecraft_core::VERSION;
use mcrs_minecraft_nbt::NbtCompound;
use mcrs_minecraft_nbt::NbtTag;
use mcrs_minecraft_region_file::{RegionErrorKind, RegionFile};
use mcrs_minecraft_registry_fixtures::sorted;
use mcrs_voxel::ColumnPos;

#[test]
fn a_chunk_of_another_data_version_is_refused_and_the_current_one_loads() {
    let fixture = Fixture::new("data_version");
    let current = VERSION.world_version;
    let versioned = |found| chunk_nbt_versioned(0, 0, Vec::new(), found);
    read_one(&fixture, ZLIB, &versioned(current)).unwrap();

    let mut old_layout = NbtCompound::new();
    old_layout.insert("Level", NbtCompound::new());
    let untagged = old_layout.clone();
    old_layout.insert("DataVersion", 1343);
    let cases = [
        ("one below", versioned(current - 1), Some(current - 1)),
        ("one above", versioned(current + 1), Some(current + 1)),
        ("an older layout", old_layout, Some(1343)),
        ("older than the version tag", untagged, None),
    ];
    for (what, root, found) in cases {
        let err = read_one(&fixture, ZLIB, &root).unwrap_err();
        let (matched, message) = match found {
            Some(found) => (
                matches!(
                    err.kind,
                    RegionErrorKind::Parse(ChunkError::DataVersion { found: f, expected })
                        if f == found && expected == current
                ),
                format!("DataVersion {found}, expected {current}"),
            ),
            None => (
                matches!(
                    err.kind,
                    RegionErrorKind::Parse(ChunkError::MissingDataVersion { expected })
                        if expected == current
                ),
                format!("no DataVersion, expected {current}"),
            ),
        };
        assert!(matched, "{what}: {err}");
        assert!(err.to_string().ends_with(&message), "{what}: {err}");
    }
}

#[test]
fn a_chunk_without_a_status_reads_as_missing() {
    let fixture = Fixture::new("no_status");
    let root = chunk_nbt_without_status(0, 0, Vec::new(), VERSION.world_version);
    let path = fixture.region(0, 0, &single_slot(ZLIB, &root));
    let registry = TestRegistry::default();
    let read = read_region_record(
        &RegionFile::open(&path).unwrap(),
        ColumnPos::new(0, 0),
        chunk_parser(ColumnPos::new(0, 0), &registry),
    )
    .unwrap();
    assert!(read.is_none());
}

fn tick_compound(id: &str, x: i32) -> NbtTag {
    let mut tick = NbtCompound::new();
    tick.insert("i", id.to_string());
    tick.insert("x", x);
    tick.insert("y", 2);
    tick.insert("z", 3);
    tick.insert("t", 5);
    tick.insert("p", -1);
    NbtTag::Compound(tick)
}

#[expect(
    clippy::too_many_lines,
    reason = "one fixture lists every key of the record"
)]
fn chunk_with_every_key() -> NbtCompound {
    let mut data = vec![0i64; 256];
    data[0] = 1 << 4;
    let mut states = NbtCompound::new();
    states.insert(
        "palette",
        vec![
            NbtTag::from("minecraft:stone".to_string()),
            NbtTag::Compound(block_with("minecraft:oak_log", "axis", "x")),
        ],
    );
    states.insert("data", NbtTag::from(data));
    let mut biomes = NbtCompound::new();
    biomes.insert(
        "palette",
        vec![NbtTag::from("minecraft:plains".to_string())],
    );
    let mut section = NbtCompound::new();
    section.insert("Y", 0_i8);
    section.insert("block_states", states);
    section.insert("biomes", biomes.clone());
    section.insert("noise_biomes", biomes);
    section.insert(
        "BlockLight",
        NbtTag::ByteArray(vec![1; LIGHT_BYTES].into_boxed_slice()),
    );
    section.insert(
        "SkyLight",
        NbtTag::ByteArray(vec![2; LIGHT_BYTES].into_boxed_slice()),
    );

    let mut root = NbtCompound::new();
    root.insert("DataVersion", VERSION.world_version);
    root.insert("xPos", 0);
    root.insert("zPos", 0);
    root.insert("yPos", -4);
    root.insert("status", "minecraft:noise_biomes".to_string());
    root.insert("LastUpdate", 1757_i64);
    root.insert("InhabitedTime", 42_i64);
    root.insert("isLightOn", true);
    root.insert("sections", vec![NbtTag::Compound(section)]);
    let mut block_entity = block("minecraft:chest");
    block_entity.insert("x", 1);
    block_entity.insert("y", 2);
    block_entity.insert("z", 3);
    block_entity.insert("keeps", "this".to_string());
    root.insert("block_entities", vec![NbtTag::Compound(block_entity)]);
    root.insert("entities", NbtTag::List(Vec::new().into()));
    let mut heightmaps = NbtCompound::new();
    for name in [
        "WORLD_SURFACE_WG",
        "WORLD_SURFACE",
        "OCEAN_FLOOR_WG",
        "OCEAN_FLOOR",
        "MOTION_BLOCKING",
        "MOTION_BLOCKING_NO_LEAVES",
    ] {
        heightmaps.insert(name, NbtTag::from(vec![7_i64, 8, 9]));
    }
    root.insert("Heightmaps", heightmaps);
    root.insert("block_ticks", vec![tick_compound("minecraft:stone", 1)]);
    root.insert("fluid_ticks", vec![tick_compound("minecraft:water", 2)]);
    root.insert(
        "PostProcessing",
        vec![
            NbtTag::from(vec![NbtTag::Short(17)]),
            NbtTag::List(Vec::new().into()),
        ],
    );
    let mut piece = NbtCompound::new();
    piece.insert("id", "minecraft:btp".to_string());
    piece.insert("BB", NbtTag::from(vec![0, 1, 2, 3, 4, 5]));
    piece.insert("O", -1);
    piece.insert("GD", 0);
    let mut start = NbtCompound::new();
    start.insert("ChunkX", 0);
    start.insert("ChunkZ", 0);
    start.insert("references", 2);
    start.insert("Children", vec![NbtTag::Compound(piece)]);
    let mut starts = NbtCompound::new();
    starts.insert("minecraft:buried_treasure", start);
    let mut references = NbtCompound::new();
    references.insert("minecraft:mineshaft", NbtTag::from(vec![1_i64]));
    let mut structures = NbtCompound::new();
    structures.insert("starts", starts);
    structures.insert("References", references);
    root.insert("structures", structures);
    let mut upgrade = NbtCompound::new();
    let mut indices = NbtCompound::new();
    indices.insert("0", NbtTag::from(vec![1, 2]));
    upgrade.insert("Indices", indices);
    upgrade.insert("Sides", 3_i8);
    upgrade.insert(
        "neighbor_block_ticks",
        vec![tick_compound("minecraft:stone", 4)],
    );
    upgrade.insert(
        "neighbor_fluid_ticks",
        vec![tick_compound("minecraft:water", 5)],
    );
    root.insert("UpgradeData", upgrade);
    let mut blending = NbtCompound::new();
    blending.insert("min_section", -4);
    blending.insert("max_section", 20);
    blending.insert(
        "heights",
        NbtTag::List((0..16).map(|i| NbtTag::Float(i as f32)).collect()),
    );
    root.insert("blending_data", blending);
    root.insert("retrogen", {
        let mut record = retrogen_record("minecraft:full", &["minecraft:biomes"]);
        record.insert("has_below_zero_retrogen", true);
        record.insert("missing_bedrock", NbtTag::from(vec![5_i64, 0, 9]));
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
    assert_eq!(
        sorted(NbtTag::Compound(written)),
        sorted(NbtTag::Compound(root))
    );
}

fn parse_error(root: &NbtCompound) -> String {
    let (mut blocks, mut biomes) = (PaletteNames::new(), PaletteNames::new());
    parse_chunk(&nbt_bytes(root), &mut blocks, &mut biomes, |_| true)
        .unwrap_err()
        .to_string()
}

fn edit_compound(root: &mut NbtCompound, key: &str, edit: impl FnOnce(&mut NbtCompound)) {
    let mut inner = root.get_compound(key).unwrap().to_compound();
    edit(&mut inner);
    root.insert(key, inner);
}

fn with_piece(edit: impl FnOnce(&mut NbtCompound)) -> NbtCompound {
    let mut root = chunk_with_every_key();
    edit_compound(&mut root, "structures", |structures| {
        edit_compound(structures, "starts", |starts| {
            edit_compound(starts, "minecraft:buried_treasure", |start| {
                let mut piece = start
                    .get_list("Children")
                    .unwrap()
                    .get_compound(0)
                    .unwrap()
                    .to_compound();
                edit(&mut piece);
                start.insert("Children", vec![NbtTag::Compound(piece)]);
            });
        });
    });
    root
}

fn column_records_with_something_unknown() -> Vec<(&'static str, NbtCompound, &'static str)> {
    let mut cases = vec![(
        "root",
        {
            let mut root = chunk_with_every_key();
            root.insert("mcrs_unknown_key", 1);
            root
        },
        "mcrs_unknown_key",
    )];
    for key in [
        "Heightmaps",
        "UpgradeData",
        "blending_data",
        "retrogen",
        "structures",
    ] {
        let mut root = chunk_with_every_key();
        edit_compound(&mut root, key, |inner| {
            inner.insert("mcrs_unknown_key", 1);
        });
        cases.push((key, root, "mcrs_unknown_key"));
    }
    let piece_key = with_piece(|piece| {
        piece.insert("mcrs_unknown_key", 1);
    });
    cases.push(("an unlisted piece key", piece_key, "mcrs_unknown_key"));
    let piece_id = with_piece(|piece| {
        piece.insert("id", "minecraft:no_such_piece".to_string());
    });
    cases.push(("an unknown piece id", piece_id, "no_such_piece"));
    cases
}

#[test]
fn a_column_record_with_something_unknown_fails_the_load_by_name() {
    for (what, root, named) in column_records_with_something_unknown() {
        let error = parse_error(&root);
        assert!(error.contains(named), "{what}: {error}");
    }

    let fixture = Fixture::new("unknown_in_record");
    let mut section = section(
        0,
        container(vec![NbtTag::Compound(block("minecraft:stone"))], None),
    );
    section.insert("starlight.skylight_state", 3);
    let root = chunk_nbt(0, 0, vec![NbtTag::Compound(section)]);
    let err = read_one(&fixture, ZLIB, &root).unwrap_err();
    assert!(
        err.to_string().contains("starlight.skylight_state"),
        "a section key: {err}"
    );

    let mut root = chunk_nbt(0, 0, Vec::new());
    root.insert("status", "minecraft:not_a_status".to_string());
    let err = read_one(&fixture, ZLIB, &root).unwrap_err();
    assert!(
        matches!(err.kind, RegionErrorKind::Parse(ChunkError::Nbt(_))),
        "an unregistered status: {err}"
    );
}

fn fluid_tick(id: &str, x: i32, z: NbtTag) -> NbtTag {
    let mut tick = NbtCompound::new();
    tick.insert("i", id.to_string());
    tick.insert("x", NbtTag::Int(x));
    tick.insert("y", NbtTag::Int(2));
    tick.insert("z", z);
    tick.insert("t", NbtTag::Int(5));
    tick.insert("p", NbtTag::Int(-1));
    NbtTag::Compound(tick)
}

fn edited_tick(z: i32, edit: impl FnOnce(&mut NbtCompound)) -> NbtTag {
    let mut tick = NbtCompound::new();
    tick.insert("i", "minecraft:water".to_owned());
    for (key, value) in [("x", 1), ("y", 2), ("z", z), ("t", 5), ("p", -1)] {
        tick.insert(key, NbtTag::Int(value));
    }
    edit(&mut tick);
    NbtTag::Compound(tick)
}

fn read_ticks(list: &str, ticks: Vec<NbtTag>) -> Result<Chunk, String> {
    let mut root = chunk_nbt(0, 0, Vec::new());
    root.insert(list, ticks);
    let (mut blocks, mut biomes) = (PaletteNames::new(), PaletteNames::new());
    parse_chunk(&nbt_bytes(&root), &mut blocks, &mut biomes, |_| true)
        .map_err(|error| error.to_string())
}

#[test]
fn a_scheduled_tick_that_does_not_load_fails_the_column() {
    let extra_key = edited_tick(3, |tick| {
        tick.insert("extra", 1);
    });
    let no_priority = edited_tick(3, |tick| tick.retain(|key, _| key != "p"));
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
    let tick = |priority| {
        edited_tick(4, |tick| {
            tick.insert("p", NbtTag::Int(priority));
        })
    };
    let chunk = read_ticks("fluid_ticks", vec![tick(9), tick(-9), tick(2)]).unwrap();
    let priorities: Vec<i32> = chunk.fluid_ticks.iter().map(|tick| tick.priority).collect();
    assert_eq!(priorities, [3, -3, 2]);
}
