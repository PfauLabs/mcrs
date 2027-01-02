use std::collections::HashMap;
use std::path::Path;

use crate::fixture::{
    EXTERNAL, Fixture, GZIP, LZ4, NONE, ZLIB, block, block_with, chunk_at, chunk_nbt,
    chunk_nbt_versioned, chunk_with_retrogen, compress, container, deflated, nbt_bytes, pack,
    quart_biomes, read_region_record, retrogen_record, section, section_with_noise_biomes,
    single_slot,
};
use mcrs_minecraft_anvil::{Chunk, ChunkError, PaletteNames, parse_chunk_in_slot, write_chunk};
use mcrs_minecraft_chunk::PalettedContainer;
use mcrs_minecraft_chunk::section::NoiseBiomes;
use mcrs_minecraft_chunk::{SectionKind, VoxelId};
use mcrs_minecraft_core::VERSION;
use mcrs_minecraft_nbt::Compound;
use mcrs_minecraft_nbt::Tag;
use mcrs_minecraft_nbt::TagRef;
use mcrs_minecraft_region_file::{RegionFile, SECTOR_BYTES, SynchronousWrites};
use mcrs_voxel::ColumnPos;

use crate::region_chunks::region_chunks;

pub(crate) struct Named {
    pub(crate) chunk: Chunk,
    pub(crate) blocks: PaletteNames<VoxelId>,
    pub(crate) biomes: PaletteNames<u8>,
}

fn read_named(region: &RegionFile, pos: ColumnPos) -> Named {
    read_region_record(region, pos, |nbt| {
        let (mut blocks, mut biomes) = (PaletteNames::new(), PaletteNames::new());
        let chunk = parse_chunk_in_slot(pos, nbt, &mut blocks, &mut biomes, |_| true)?;
        Ok::<_, ChunkError>(chunk.map(|chunk| Named {
            chunk,
            blocks,
            biomes,
        }))
    })
    .unwrap()
    .unwrap()
    .value
}

fn fixture_region(fixture: &Fixture, chunks: usize) -> RegionFile {
    let slots: Vec<_> = region_chunks()
        .take(chunks)
        .enumerate()
        .map(|(i, nbt)| {
            let nbt = nbt.unwrap();
            let version = [GZIP, ZLIB, NONE, LZ4][i % 4];
            (
                i as i32 % 32,
                i as i32 / 32,
                version,
                compress(version, &nbt),
            )
        })
        .collect();
    RegionFile::open(fixture.region(0, 0, &slots)).unwrap()
}

pub(crate) fn root(nbt: &[u8]) -> Compound {
    let (_, root) = mcrs_minecraft_nbt::EncodedTag::read_file(
        &mut &*nbt,
        &mut mcrs_minecraft_nbt::Budget::unlimited(),
    )
    .unwrap();
    match Tag::from_encoded(root) {
        Ok(mcrs_minecraft_nbt::Tag::Compound(compound)) => compound,
        other => panic!("not a compound: {other:?}"),
    }
}

fn cells<V: Copy + Eq + std::hash::Hash + Default, const DIM: usize>(
    container: &PalettedContainer<V, DIM>,
) -> Vec<V> {
    match container {
        PalettedContainer::Homogeneous(value) => vec![*value; DIM * DIM * DIM],
        PalettedContainer::Heterogeneous(data) => {
            data.cube().as_flattened().as_flattened().to_vec()
        }
    }
}

fn reread(region: &RegionFile, pos: ColumnPos, named: &mut Named) -> Chunk {
    let nbt = read_region_record(region, pos, |nbt| Ok::<_, ChunkError>(Some(nbt.to_vec())))
        .unwrap()
        .unwrap()
        .value;
    parse_chunk_in_slot(pos, &nbt, &mut named.blocks, &mut named.biomes, |_| true)
        .unwrap()
        .unwrap()
}

pub(crate) fn assert_same_chunk(read: &Chunk, original: &Chunk, what: &str) {
    let (a, b) = (read, original);
    assert_eq!(
        (a.pos, &a.status, a.is_light_on),
        (b.pos, &b.status, b.is_light_on),
        "{what}"
    );
    assert_eq!(
        (
            a.inhabited_time,
            a.last_update,
            &a.heightmaps,
            &a.block_entities,
            &a.retrogen,
            &a.structures
        ),
        (
            b.inhabited_time,
            b.last_update,
            &b.heightmaps,
            &b.block_entities,
            &b.retrogen,
            &b.structures
        ),
        "{what}"
    );
    assert_eq!(a.sections.len(), b.sections.len(), "{what}");
    for (sa, sb) in a.sections.iter().zip(&b.sections) {
        assert_eq!(sa.y, sb.y, "{what}");
        assert_eq!(
            sa.block_states.as_ref().map(cells),
            sb.block_states.as_ref().map(cells),
            "{what}, section {}",
            sa.y
        );
        assert_eq!(
            sa.biomes.as_ref().map(cells),
            sb.biomes.as_ref().map(cells),
            "{what}, section {}",
            sa.y
        );
        assert_eq!(
            sa.noise_biomes.as_ref().map(cells),
            sb.noise_biomes.as_ref().map(cells),
            "{what}, section {}, noise biomes",
            sa.y
        );
        assert_eq!(sa.block_light, sb.block_light, "{what}, section {}", sa.y);
        assert_eq!(sa.sky_light, sb.sky_light, "{what}, section {}", sa.y);
    }
}

fn records(bytes: &[u8]) -> HashMap<usize, (&[u8], i32)> {
    (0..1024)
        .filter_map(|slot| {
            let entry = u32::from_be_bytes(bytes[slot * 4..slot * 4 + 4].try_into().unwrap());
            let (sector, count) = ((entry >> 8) as usize, (entry & 0xff) as usize);
            let at = SECTOR_BYTES + slot * 4;
            let timestamp = i32::from_be_bytes(bytes[at..at + 4].try_into().unwrap());
            (entry != 0).then(|| {
                let span = &bytes[sector * SECTOR_BYTES..(sector + count) * SECTOR_BYTES];
                (slot, (span, timestamp))
            })
        })
        .collect()
}

fn rewrite(region: &mut RegionFile, replaced: &[(ColumnPos, Vec<u8>)], dir: &Path) -> RegionFile {
    let out = dir.join(region.path().file_name().unwrap());
    std::fs::copy(region.path(), &out).unwrap();
    let mut copy = RegionFile::open(&out).unwrap();
    for (pos, nbt) in replaced {
        copy.write_record(*pos, &deflated(nbt), SynchronousWrites::Off)
            .unwrap();
    }
    RegionFile::open(out).unwrap()
}

#[test]
fn a_region_read_and_written_back_reads_equal() {
    reads_equal_after_a_round_trip("write", 8);
}

fn reads_equal_after_a_round_trip(name: &str, chunks: usize) {
    let src = Fixture::new(&format!("{name}_src"));
    let dst = Fixture::new(&format!("{name}_dst"));
    let mut region = fixture_region(&src, chunks);
    let mut originals: Vec<(ColumnPos, Named)> = region
        .header()
        .present()
        .map(|pos| (pos, read_named(&region, pos)))
        .collect();
    assert_eq!(originals.len(), chunks);
    let replaced: Vec<(ColumnPos, Vec<u8>)> = originals
        .iter()
        .map(|(pos, n)| {
            (
                *pos,
                write_chunk(&n.chunk, -4, &n.blocks, &n.biomes).unwrap(),
            )
        })
        .collect();

    let mut arrays = 0;
    for (pos, nbt) in &replaced {
        let root = root(nbt);
        for section in root.get_list("sections").unwrap().iter() {
            let TagRef::Compound(section) = section else {
                panic!("chunk {pos:?}: a section is not a compound");
            };
            for field in ["block_states", "biomes"] {
                let container = section.get_compound(field).unwrap();
                if let Some(data) = container.get("data") {
                    assert!(
                        matches!(data, TagRef::LongArray(_)),
                        "{field} data: {data:?}"
                    );
                    arrays += 1;
                }
            }
            for field in ["BlockLight", "SkyLight"] {
                if let Some(light) = section.get(field) {
                    assert!(matches!(light, TagRef::ByteArray(_)), "{field}: {light:?}");
                    arrays += 1;
                }
            }
        }
    }
    assert!(arrays > 0, "no packed data or light was written");

    let written = rewrite(&mut region, &replaced, &dst.dir);
    for (pos, original) in &mut originals {
        let (block, biome) = intern_next(original, "test:before");
        let read = reread(&written, *pos, original);
        assert_same_chunk(&read, &original.chunk, &format!("chunk {pos:?}"));
        assert_eq!(
            intern_next(original, "test:after"),
            (VoxelId(block.0 + 1), biome + 1),
            "chunk {pos:?}: a written palette entry differs in text from every original one"
        );
    }
}

fn intern_next(named: &mut Named, name: &str) -> (VoxelId, u8) {
    (
        named.blocks.intern(name, std::iter::empty()).unwrap(),
        named.biomes.intern(name, std::iter::empty()).unwrap(),
    )
}

fn written_retrogen(record: Compound, dir: &Fixture, name: &str) -> Compound {
    let src = Fixture::new(name);
    let mut region = RegionFile::open(src.region(
        0,
        0,
        &single_slot(ZLIB, &chunk_with_retrogen("minecraft:terrain", record)),
    ))
    .unwrap();
    let pos = ColumnPos::new(0, 0);
    let mut original = read_named(&region, pos);
    let nbt = write_chunk(&original.chunk, -4, &original.blocks, &original.biomes).unwrap();
    let written = rewrite(&mut region, &[(pos, nbt.clone())], &dir.dir);
    let read = reread(&written, pos, &mut original);
    assert_same_chunk(&read, &original.chunk, name);
    root(&nbt).get_compound("retrogen").unwrap().to_compound()
}

#[test]
fn an_empty_missing_bedrock_is_not_written() {
    let dst = Fixture::new("retrogen_empty_dst");
    let mut record = retrogen_record("minecraft:full", &["minecraft:biomes"]);
    record.insert("missing_bedrock", Tag::LongArray(Vec::new().into()));
    let written = written_retrogen(record, &dst, "retrogen_empty_src");
    assert!(written.get("missing_bedrock").is_none());

    let mut record = retrogen_record("minecraft:full", &["minecraft:biomes"]);
    record.insert("missing_bedrock", Tag::from(vec![3_i64, 0, 0]));
    let written = written_retrogen(record, &dst, "retrogen_zero_words_src");
    assert_eq!(
        written.get("missing_bedrock"),
        Some(Tag::from(vec![3_i64]).view())
    );
}

#[test]
fn noise_biomes_are_written_back_only_when_held() {
    let (src, dst) = (Fixture::new("noise_src"), Fixture::new("noise_dst"));
    let mut entries = vec![0u16; NoiseBiomes::ENTRY_COUNT];
    entries[NoiseBiomes::index(2, 1, 3)] = 1;
    let held = section_with_noise_biomes(0, quart_biomes(&entries));
    let bare = section(
        1,
        container(vec![Tag::Compound(block("minecraft:stone"))], None),
    );
    let root_in = chunk_at(
        "minecraft:terrain",
        vec![Tag::Compound(held), Tag::Compound(bare)],
    );
    let mut region = RegionFile::open(src.region(0, 0, &single_slot(ZLIB, &root_in))).unwrap();
    let pos = ColumnPos::new(0, 0);
    let mut original = read_named(&region, pos);
    assert!(original.chunk.sections[0].noise_biomes.is_some());
    assert!(original.chunk.sections[1].noise_biomes.is_none());

    let nbt = write_chunk(&original.chunk, -4, &original.blocks, &original.biomes).unwrap();
    let written = root(&nbt);
    let sections = written.get_list("sections").unwrap();
    let has_key = |index: usize| {
        let Some(section) = sections.get_compound(index) else {
            panic!("a section is not a compound");
        };
        section.get("noise_biomes").is_some()
    };
    assert!(has_key(0));
    assert!(!has_key(1));

    let written = rewrite(&mut region, &[(pos, nbt)], &dst.dir);
    let read = reread(&written, pos, &mut original);
    assert_same_chunk(&read, &original.chunk, "noise biomes");
}

#[test]
fn a_block_set_by_name_reads_back() {
    let (src, dst) = (Fixture::new("set_block_src"), Fixture::new("set_block_dst"));
    let mut region = fixture_region(&src, 1);
    let pos = ColumnPos::new(0, 0);
    let mut original = read_named(&region, pos);
    let torch = original
        .blocks
        .intern("minecraft:torch", std::iter::empty())
        .unwrap();
    let states = original
        .chunk
        .sections
        .iter_mut()
        .find(|section| section.y == 70 >> 4)
        .and_then(|section| section.block_states.as_mut())
        .unwrap();
    assert_ne!(states.set(5, 70 & 15, 9, torch), Some(torch));
    let nbt = write_chunk(&original.chunk, -4, &original.blocks, &original.biomes).unwrap();

    let written = rewrite(&mut region, &[(pos, nbt)], &dst.dir);
    let read = reread(&written, pos, &mut original);
    assert_same_chunk(&read, &original.chunk, "a block set by name");
}

#[test]
fn a_written_chunk_carries_the_current_data_version() {
    let fixture = Fixture::new("version_src");
    let root_in = chunk_nbt_versioned(
        0,
        0,
        vec![Tag::Compound(section(
            0,
            container(vec![Tag::Compound(block("minecraft:stone"))], None),
        ))],
        VERSION.world_version,
    );
    let region = RegionFile::open(fixture.region(0, 0, &single_slot(ZLIB, &root_in))).unwrap();
    let read = read_named(&region, ColumnPos::new(0, 0));
    let nbt = write_chunk(&read.chunk, -4, &read.blocks, &read.biomes).unwrap();

    assert_eq!(
        root(&nbt).get("DataVersion"),
        Some(TagRef::Int(VERSION.world_version))
    );
}

#[test]
fn a_chunk_needing_256_sectors_goes_to_an_external_file() {
    let (src, dst) = (Fixture::new("external_src"), Fixture::new("external_dst"));
    let root_in = chunk_nbt(
        33,
        2,
        vec![Tag::Compound(section(
            1,
            container(vec![Tag::Compound(block("minecraft:deepslate"))], None),
        ))],
    );
    let mut region =
        RegionFile::open(src.region(1, 0, &[(33, 2, ZLIB, compress(ZLIB, &nbt_bytes(&root_in)))]))
            .unwrap();
    let pos = ColumnPos::new(33, 2);
    let mut original = read_named(&region, pos);

    let mut state = 0x9e37_79b9_7f4a_7c15u64;
    let noise: Box<[u8]> = (0..(1 << 20) + (1 << 17))
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state as u8
        })
        .collect();
    let mut chest = Compound::new();
    chest.insert("id", "minecraft:chest".to_string());
    chest.insert("x", 33 * 16);
    chest.insert("y", 20);
    chest.insert("z", 2 * 16);
    chest.insert("noise", Tag::ByteArray(noise));
    original.chunk.block_entities.push(chest);
    let nbt = write_chunk(&original.chunk, -4, &original.blocks, &original.biomes).unwrap();

    let written = rewrite(&mut region, &[(pos, nbt)], &dst.dir);
    let bytes = std::fs::read(written.path()).unwrap();
    let (record, _) = records(&bytes)[&(2 * 32 + 1)];
    assert_eq!(record.len(), SECTOR_BYTES, "the stub takes one sector");
    assert_eq!(&record[..5], &[0, 0, 0, 1, ZLIB | EXTERNAL]);
    assert!(dst.dir.join("c.33.2.mcc").is_file());

    let read = reread(&written, pos, &mut original);
    assert_same_chunk(&read, &original.chunk, "external chunk");
}

#[test]
fn writing_onto_the_file_it_was_read_from_keeps_the_other_chunks() {
    let fixture = Fixture::new("in_place");
    let mut region = fixture_region(&fixture, 2);
    let first = ColumnPos::new(0, 0);
    let second = ColumnPos::new(1, 0);
    let mut before_first = read_named(&region, first);
    let mut before_second = read_named(&region, second);
    let replaced = [(
        first,
        write_chunk(
            &before_first.chunk,
            -4,
            &before_first.blocks,
            &before_first.biomes,
        )
        .unwrap(),
    )];

    for (pos, nbt) in &replaced {
        region
            .write_record(*pos, &deflated(nbt), SynchronousWrites::On)
            .unwrap();
    }

    let reopened = RegionFile::open(region.path()).unwrap();
    assert_same_chunk(
        &reread(&reopened, first, &mut before_first),
        &before_first.chunk,
        "the replaced chunk",
    );
    assert_same_chunk(
        &reread(&reopened, second, &mut before_second),
        &before_second.chunk,
        "the untouched neighbour",
    );
}

#[test]
fn a_second_write_to_a_new_relative_path_keeps_the_first() {
    let fixture = Fixture::new("relative");
    std::env::set_current_dir(&fixture.dir).unwrap();
    let mut region = RegionFile::create(mcrs_voxel::RegionPos::new(0, 0), "r.0.0.mca");
    for x in [0, 1] {
        let nbt = nbt_bytes(&chunk_nbt(x, 0, Vec::new()));
        region
            .write_record(ColumnPos::new(x, 0), &deflated(&nbt), SynchronousWrites::On)
            .unwrap();
    }

    let reopened = RegionFile::open(fixture.dir.join("r.0.0.mca")).unwrap();
    assert_eq!(
        reopened.header().present().collect::<Vec<_>>(),
        [ColumnPos::new(0, 0), ColumnPos::new(1, 0)]
    );
}

#[test]
fn a_state_without_properties_is_written_as_a_bare_name() {
    let fixture = Fixture::new("bare_names");
    let root_in = chunk_nbt(
        0,
        0,
        vec![Tag::Compound(section(
            0,
            container(
                vec![
                    Tag::from("minecraft:stone".to_string()),
                    Tag::Compound(block_with("minecraft:oak_log", "axis", "y")),
                ],
                Some(pack(&[0, 1].repeat(2048), 4)),
            ),
        ))],
    );
    let region = RegionFile::open(fixture.region(0, 0, &single_slot(ZLIB, &root_in))).unwrap();
    let n = read_named(&region, ColumnPos::new(0, 0));
    let root = root(&write_chunk(&n.chunk, -4, &n.blocks, &n.biomes).unwrap());
    let Some(section) = root.get_list("sections").unwrap().get_compound(0) else {
        panic!("a section is not a compound");
    };
    let palette = section
        .get_compound("block_states")
        .unwrap()
        .get_list("palette")
        .unwrap();
    assert_eq!(
        palette.get(0),
        Some(Tag::from("minecraft:stone".to_string()).view())
    );
    assert_eq!(
        palette.get_compound(1),
        Some(block_with("minecraft:oak_log", "axis", "y").view())
    );
}

#[test]
fn a_record_write_keeps_the_sectors_bytes_and_timestamps_of_every_other_slot() {
    let src = Fixture::new("verbatim_src");
    let mut region = fixture_region(&src, 40);
    let pos = ColumnPos::new(5, 0);
    let n = read_named(&region, pos);
    let nbt = write_chunk(&n.chunk, -4, &n.blocks, &n.biomes).unwrap();
    let before = std::fs::read(region.path()).unwrap();

    region
        .write_record(pos, &deflated(&nbt), SynchronousWrites::Off)
        .unwrap();

    let after = std::fs::read(region.path()).unwrap();
    assert!(after.len() >= before.len(), "the file never shrinks");
    let entries = |bytes: &[u8]| -> Vec<u32> {
        (0..1024)
            .map(|slot| u32::from_be_bytes(bytes[slot * 4..slot * 4 + 4].try_into().unwrap()))
            .collect()
    };
    let (entries_before, entries_after) = (entries(&before), entries(&after));
    let (before, after) = (records(&before), records(&after));
    assert_eq!(before.len(), 40);
    assert_eq!(after.len(), 40);
    for (slot, record) in &before {
        if *slot == 5 {
            assert_ne!(
                entries_after[5], entries_before[5],
                "the new record takes new sectors"
            );
            continue;
        }
        assert_eq!(entries_after[*slot], entries_before[*slot], "slot {slot}");
        assert_eq!(after.get(slot), Some(record), "slot {slot}");
    }
}
