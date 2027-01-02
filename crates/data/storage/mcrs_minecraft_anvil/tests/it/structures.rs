use crate::fixture::{chunk_nbt, nbt_bytes};
use crate::write;
use mcrs_minecraft_anvil::{DroppedStructure, PaletteNames, parse_chunk_in_slot, write_chunk};
use mcrs_minecraft_nbt::Compound;
use mcrs_minecraft_nbt::Tag;
use mcrs_minecraft_nbt::{ListRef, TagRef};
use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_voxel::ColumnPos;

#[test]
fn a_start_with_only_its_pieces_reads_zero_counts_and_writes_every_key() {
    let mut root = chunk_nbt(3, -2, Vec::new());
    let mut start = Compound::new();
    start.insert("Children", vec![structure_piece("minecraft:btp")]);
    let mut starts = Compound::new();
    starts.insert("minecraft:shipwreck", start);
    let mut structures = Compound::new();
    structures.insert("starts", starts);
    root.insert("structures", structures);
    let (mut blocks, mut biomes) = (PaletteNames::new(), PaletteNames::new());
    let chunk = parse_chunk_in_slot(
        ColumnPos::new(3, -2),
        &nbt_bytes(&root),
        &mut blocks,
        &mut biomes,
        |_| true,
    )
    .unwrap()
    .unwrap();
    let kept = chunk.structures.starts.values().next().unwrap();
    assert_eq!(kept.references, 0);

    let written = write_chunk(&chunk, -4, &blocks, &biomes).unwrap();
    let saved: Compound =
        mcrs_minecraft_nbt_serde::from_file(&written, &mut mcrs_minecraft_nbt::Budget::unlimited())
            .unwrap();
    let start = saved
        .get_compound("structures")
        .and_then(|structures| structures.get_compound("starts"))
        .and_then(|starts| starts.get_compound("minecraft:shipwreck"))
        .unwrap();
    assert_eq!(start.get("ChunkX"), Some(TagRef::Int(3)));
    assert_eq!(start.get("ChunkZ"), Some(TagRef::Int(-2)));
    assert_eq!(start.get("references"), Some(TagRef::Int(0)));
    assert_eq!(start.get_list("Children").map(ListRef::len), Some(1));
}

fn structure_start(chunk: ColumnPos, children: Option<Vec<Tag>>) -> Tag {
    let mut start = Compound::new();
    start.insert("ChunkX", chunk.x);
    start.insert("ChunkZ", chunk.z);
    start.insert("references", 3);
    if let Some(children) = children {
        start.insert("Children", children);
    }
    Tag::Compound(start)
}

fn structure_piece(id: &str) -> Tag {
    let mut piece = Compound::new();
    piece.insert("id", id.to_string());
    piece.insert("BB", Tag::from(vec![0, 1, 2, 3, 4, 5]));
    piece.insert("O", -1);
    piece.insert("GD", 1);
    Tag::Compound(piece)
}

fn packed_chunk(x: i32, z: i32) -> i64 {
    (i64::from(x) & 0xFFFF_FFFF) | (i64::from(z) << 32)
}

struct StructureCase {
    what: &'static str,
    starts: Vec<(&'static str, Tag)>,
    references: Vec<(&'static str, Tag)>,
    kept_starts: &'static [&'static str],
    kept_references: &'static [(&'static str, &'static [(i32, i32)])],
    dropped: Vec<DroppedStructure>,
    written_as_read: bool,
}

const STRUCTURE_CHUNK: ColumnPos = ColumnPos::new(2, -3);

fn structure_cases() -> [StructureCase; 6] {
    use DroppedStructure;
    use StructureCase as Case;

    let pos = STRUCTURE_CHUNK;
    let packed = |x, z| Tag::from(vec![packed_chunk(x, z)]);
    let rl = |id: &str| ResourceLocationBuf::read(id).unwrap();
    let piece = || Some(vec![structure_piece("minecraft:btp")]);
    let mut unreadable = Compound::new();
    unreadable.insert("id", "minecraft:btp".to_string());
    let unreadable = Tag::Compound(unreadable);
    [
        Case {
            what: "a start and a reference the game wrote",
            starts: vec![("minecraft:shipwreck", structure_start(pos, piece()))],
            references: vec![(
                "minecraft:shipwreck",
                Tag::from(vec![packed_chunk(-6, 5), packed_chunk(2, -3)]),
            )],
            kept_starts: &["minecraft:shipwreck"],
            kept_references: &[("minecraft:shipwreck", &[(-6, 5), (2, -3)])],
            dropped: Vec::new(),
            written_as_read: true,
        },
        Case {
            what: "starts with no pieces",
            starts: vec![
                ("minecraft:igloo", structure_start(pos, Some(Vec::new()))),
                ("minecraft:mineshaft", structure_start(pos, None)),
            ],
            references: Vec::new(),
            kept_starts: &[],
            kept_references: &[],
            dropped: ["minecraft:igloo", "minecraft:mineshaft"]
                .map(|id| DroppedStructure::StartWithoutPieces(rl(id)))
                .into(),
            written_as_read: false,
        },
        Case {
            what: "odd keys",
            starts: vec![
                ("Not An Id", structure_start(pos, Some(vec![unreadable]))),
                ("mymod:tower", structure_start(pos, piece())),
                ("desert_pyramid", structure_start(pos, piece())),
            ],
            references: vec![
                ("Not An Id", packed(2, -3)),
                (
                    "minecraft:jungle_pyramid",
                    Tag::LongArray(Vec::new().into()),
                ),
            ],
            kept_starts: &["minecraft:desert_pyramid", "mymod:tower"],
            kept_references: &[("minecraft:jungle_pyramid", &[])],
            dropped: vec![
                DroppedStructure::StartId("Not An Id".into()),
                DroppedStructure::ReferenceId("Not An Id".into()),
            ],
            written_as_read: false,
        },
        Case {
            what: "a reference from more than eight chunks away",
            starts: Vec::new(),
            references: vec![(
                "minecraft:ocean_ruin_cold",
                Tag::from(vec![packed_chunk(11, -3), packed_chunk(10, 5)]),
            )],
            kept_starts: &[],
            kept_references: &[("minecraft:ocean_ruin_cold", &[(10, 5)])],
            dropped: vec![DroppedStructure::FarReference {
                structure: rl("minecraft:ocean_ruin_cold"),
                chunk: ColumnPos::new(11, -3),
            }],
            written_as_read: false,
        },
        Case {
            what: "a reference to a structure the registry lacks",
            starts: Vec::new(),
            references: ["mymod:ghost", "minecraft:shipwreck"]
                .map(|id| (id, packed(2, -3)))
                .into(),
            kept_starts: &[],
            kept_references: &[("minecraft:shipwreck", &[(2, -3)])],
            dropped: vec![DroppedStructure::UnknownReference(rl("mymod:ghost"))],
            written_as_read: false,
        },
        Case {
            what: "a start of a structure the registry lacks, far from its column",
            starts: vec![
                ("mymod:ghost", structure_start(pos, piece())),
                (
                    "minecraft:shipwreck",
                    structure_start(ColumnPos::new(40, 40), piece()),
                ),
            ],
            references: Vec::new(),
            kept_starts: &["minecraft:shipwreck"],
            kept_references: &[],
            dropped: vec![DroppedStructure::UnknownStart(rl("mymod:ghost"))],
            written_as_read: false,
        },
    ]
}

#[test]
fn structure_starts_load_keyed_by_structure_and_write_back_unchanged() {
    let pos = STRUCTURE_CHUNK;
    for case in structure_cases() {
        let what = case.what;
        let mut structures = Compound::new();
        structures.insert(
            "starts",
            case.starts
                .into_iter()
                .map(|(k, v)| (k.to_string(), v))
                .collect::<Compound>(),
        );
        structures.insert(
            "References",
            case.references
                .into_iter()
                .map(|(k, v)| (k.to_string(), v))
                .collect::<Compound>(),
        );
        let mut root = chunk_nbt(pos.x, pos.z, Vec::new());
        root.insert("structures", structures.clone());
        let (mut blocks, mut biomes) = (PaletteNames::new(), PaletteNames::new());
        let chunk = parse_chunk_in_slot(pos, &nbt_bytes(&root), &mut blocks, &mut biomes, |id| {
            id != "mymod:ghost"
        })
        .unwrap()
        .unwrap();

        let starts: Vec<&str> = chunk
            .structures
            .starts
            .keys()
            .map(mcrs_minecraft_resource::ResourceLocationBuf::as_str)
            .collect();
        assert_eq!(starts, case.kept_starts, "{what}");
        for start in chunk.structures.starts.values() {
            assert_eq!((start.references, start.pieces.len()), (3, 1), "{what}");
        }
        let references: Vec<(&str, Vec<(i32, i32)>)> = chunk
            .structures
            .references
            .iter()
            .map(|(id, chunks)| (id.as_str(), chunks.iter().map(|c| (c.x, c.z)).collect()))
            .collect();
        let expected: Vec<(&str, Vec<(i32, i32)>)> = case
            .kept_references
            .iter()
            .map(|&(id, chunks)| (id, chunks.to_vec()))
            .collect();
        assert_eq!(references, expected, "{what}");
        assert_eq!(
            chunk.decode_report.dropped_structures, case.dropped,
            "{what}"
        );

        let written = write_chunk(&chunk, -4, &blocks, &biomes).unwrap();
        if case.written_as_read {
            assert_eq!(
                write::root(&written).get_compound("structures"),
                Some(structures.view()),
                "{what}"
            );
        }
        let read = parse_chunk_in_slot(pos, &written, &mut blocks, &mut biomes, |_| true)
            .unwrap()
            .unwrap();
        let mut written_structures = chunk.structures.clone();
        written_structures
            .references
            .retain(|_, chunks| !chunks.is_empty());
        assert_eq!(read.structures, written_structures, "{what}");
        assert!(read.decode_report.is_clean(), "{what}");
    }
}
