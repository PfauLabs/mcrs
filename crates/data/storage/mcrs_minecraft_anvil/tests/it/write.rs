use std::collections::HashMap;
use std::path::Path;

use crate::fixture::{
    EXTERNAL, Fixture, GZIP, LZ4, NONE, ZLIB, block, block_with, chunk_at, chunk_nbt,
    chunk_nbt_versioned, chunk_with_retrogen, compress, container, deflated, nbt_bytes, pack,
    quart_biomes, read_region_record, retrogen_record, section, section_with_noise_biomes,
    single_slot,
};
use mcrs_minecraft_anvil::{
    Chunk, ChunkError, PaletteId, PaletteNames, Section, parse_chunk_in_slot, write_chunk,
};
use mcrs_minecraft_chunk::PalettedContainer;
use mcrs_minecraft_chunk::section::{Blocks, NoiseBiomes};
use mcrs_minecraft_chunk::{SectionKind, VoxelId};
use mcrs_minecraft_core::VERSION;
use mcrs_minecraft_nbt::NbtCompound;
use mcrs_minecraft_nbt::NbtTag;
use mcrs_minecraft_nbt::{CompoundRef, TagRef};
use mcrs_minecraft_region_file::{RegionFile, SECTOR_BYTES, SynchronousWrites};
use mcrs_voxel::{BlockPos, ColumnPos};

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

pub(crate) fn root(nbt: &[u8]) -> NbtCompound {
    let (_, root) = mcrs_minecraft_nbt::EncodedTag::read_file(
        &mut &*nbt,
        &mut mcrs_minecraft_nbt::Budget::unlimited(),
    )
    .unwrap();
    match root.to_tag() {
        Ok(mcrs_minecraft_nbt::NbtTag::Compound(compound)) => compound,
        other => panic!("not a compound: {other:?}"),
    }
}

fn translation<V: PaletteId>(from: &PaletteNames<V>, into: &mut PaletteNames<V>) -> Vec<V> {
    (0..from.len())
        .map(|index| {
            let (name, properties) = from.entry(V::from_index(index).unwrap()).unwrap();
            let properties = properties.iter().map(|(k, v)| (k.as_str(), v.as_str()));
            into.intern(&name, properties).unwrap()
        })
        .collect()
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

fn biome_cells_of(
    container: &Option<PalettedContainer<u8, { NoiseBiomes::SIZE }>>,
    table: Option<&[u8]>,
) -> Option<Vec<u8>> {
    container.as_ref().map(|c| {
        cells(c)
            .into_iter()
            .map(|v| table.map_or(v, |t| t[v.index()]))
            .collect()
    })
}

pub(crate) fn assert_same_chunk(read: &Named, original: &mut Named, what: &str) {
    let blocks = translation(&read.blocks, &mut original.blocks);
    let biomes = translation(&read.biomes, &mut original.biomes);
    let (a, b) = (&read.chunk, &original.chunk);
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
        let block_cells = |s: &Section, table: Option<&[VoxelId]>| {
            s.block_states.as_ref().map(|c| {
                cells(c)
                    .into_iter()
                    .map(|v| table.map_or(v, |t| t[v.index()]))
                    .collect::<Vec<_>>()
            })
        };
        assert_eq!(
            block_cells(sa, Some(&blocks)),
            block_cells(sb, None),
            "{what}, section {}",
            sa.y
        );
        let biome_cells = |s: &Section, table: Option<&[u8]>| {
            s.biomes.as_ref().map(|c| {
                cells(c)
                    .into_iter()
                    .map(|v| table.map_or(v, |t| t[v.index()]))
                    .collect::<Vec<_>>()
            })
        };
        assert_eq!(
            biome_cells(sa, Some(&biomes)),
            biome_cells(sb, None),
            "{what}, section {}",
            sa.y
        );
        assert_eq!(
            biome_cells_of(&sa.noise_biomes, Some(&biomes)),
            biome_cells_of(&sb.noise_biomes, None),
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
        let entries_before = (original.blocks.len(), original.biomes.len());
        let read = read_named(&written, *pos);
        assert_same_chunk(&read, original, &format!("chunk {pos:?}"));
        assert_eq!(
            (original.blocks.len(), original.biomes.len()),
            entries_before,
            "chunk {pos:?}: a written palette entry differs in text from every original one"
        );
    }
}

fn written_retrogen(record: NbtCompound, dir: &Fixture, name: &str) -> NbtCompound {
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
    let read = read_named(&rewrite(&mut region, &[(pos, nbt.clone())], &dir.dir), pos);
    assert_same_chunk(&read, &mut original, name);
    root(&nbt).get_compound("retrogen").unwrap().to_compound()
}

#[test]
fn an_empty_missing_bedrock_is_not_written() {
    let dst = Fixture::new("retrogen_empty_dst");
    let mut record = retrogen_record("minecraft:full", &["minecraft:biomes"]);
    record.insert("missing_bedrock", NbtTag::LongArray(Vec::new().into()));
    let written = written_retrogen(record, &dst, "retrogen_empty_src");
    assert!(written.get("missing_bedrock").is_none());

    let mut record = retrogen_record("minecraft:full", &["minecraft:biomes"]);
    record.insert("missing_bedrock", NbtTag::from(vec![3_i64, 0, 0]));
    let written = written_retrogen(record, &dst, "retrogen_zero_words_src");
    assert_eq!(
        written.get("missing_bedrock"),
        Some(NbtTag::from(vec![3_i64]).view())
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
        container(vec![NbtTag::Compound(block("minecraft:stone"))], None),
    );
    let root_in = chunk_at(
        "minecraft:terrain",
        vec![NbtTag::Compound(held), NbtTag::Compound(bare)],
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

    let read = read_named(&rewrite(&mut region, &[(pos, nbt)], &dst.dir), pos);
    assert_same_chunk(&read, &mut original, "noise biomes");
}

#[test]
fn a_block_set_by_name_reads_back() {
    let (src, dst) = (Fixture::new("set_block_src"), Fixture::new("set_block_dst"));
    let mut region = fixture_region(&src, 1);
    let pos = ColumnPos::new(0, 0);
    let mut original = read_named(&region, pos);
    let mut untouched = read_named(&region, pos);
    let torch = original
        .blocks
        .intern("minecraft:torch", std::iter::empty())
        .unwrap();
    let at = BlockPos::new(5, 70, 9);
    original.chunk.set_block(at, torch).unwrap();
    let nbt = write_chunk(&original.chunk, -4, &original.blocks, &original.biomes).unwrap();

    let read = read_named(&rewrite(&mut region, &[(pos, nbt)], &dst.dir), pos);
    let section = read.chunk.sections.iter().find(|s| s.y == 70 >> 4).unwrap();
    let id = section
        .block_states
        .as_ref()
        .unwrap()
        .get(5, 70 & 15, 9)
        .unwrap();
    assert_eq!(
        read.blocks.entry(id),
        Some(("minecraft:torch".to_string(), vec![]))
    );

    let table = translation(&read.blocks, &mut untouched.blocks);
    let torch_in_untouched = untouched
        .blocks
        .intern("minecraft:torch", std::iter::empty())
        .unwrap();
    for (sa, sb) in read.chunk.sections.iter().zip(&untouched.chunk.sections) {
        let a: Vec<VoxelId> = cells(sa.block_states.as_ref().unwrap())
            .into_iter()
            .map(|v| table[v.index()])
            .collect();
        let mut b = cells(sb.block_states.as_ref().unwrap());
        if sb.y == 70 >> 4 {
            b[Blocks::index(5, 70 & 15, 9)] = torch_in_untouched;
        }
        assert_eq!(a, b, "section {}", sa.y);
    }
}

#[test]
fn a_written_chunk_carries_the_current_data_version_and_asks_for_light() {
    let (src, dst) = (Fixture::new("version_src"), Fixture::new("version_dst"));
    let root_in = chunk_nbt_versioned(
        0,
        0,
        vec![NbtTag::Compound(section(
            0,
            container(vec![NbtTag::Compound(block("minecraft:stone"))], None),
        ))],
        VERSION.world_version,
    );
    let mut region = RegionFile::open(src.region(0, 0, &single_slot(ZLIB, &root_in))).unwrap();
    let pos = ColumnPos::new(0, 0);
    let mut edited = read_named(&region, pos);
    assert!(edited.chunk.is_light_on);
    let glowstone = edited
        .blocks
        .intern("minecraft:glowstone", std::iter::empty())
        .unwrap();
    edited
        .chunk
        .set_block(BlockPos::new(1, 2, 3), glowstone)
        .unwrap();
    let nbt = write_chunk(&edited.chunk, -4, &edited.blocks, &edited.biomes).unwrap();

    assert_eq!(
        root(&nbt).get("DataVersion"),
        Some(TagRef::Int(VERSION.world_version))
    );
    let read = read_named(&rewrite(&mut region, &[(pos, nbt)], &dst.dir), pos);
    assert!(!read.chunk.is_light_on);
}

#[test]
fn an_edited_chunk_drops_its_saved_light_and_heightmaps() {
    let (src, dst) = (Fixture::new("stale_src"), Fixture::new("stale_dst"));
    let mut region = fixture_region(&src, 8);
    let lit = region
        .present()
        .find(|&pos| {
            let n = read_named(&region, pos);
            !n.chunk.heightmaps.is_empty()
                && n.chunk.sections.iter().any(|s| s.block_light.is_some())
        })
        .expect("a fixture chunk carries light and heightmaps");
    let mut edited = read_named(&region, lit);
    let torch = edited
        .blocks
        .intern("minecraft:torch", std::iter::empty())
        .unwrap();
    let at = BlockPos::new(lit.x * 16 + 3, 64, lit.z * 16 + 4);
    edited.chunk.set_block(at, torch).unwrap();
    let nbt = write_chunk(&edited.chunk, -4, &edited.blocks, &edited.biomes).unwrap();
    assert!(
        root(&nbt)
            .get_compound("Heightmaps")
            .is_some_and(CompoundRef::is_empty)
    );

    let read = read_named(&rewrite(&mut region, &[(lit, nbt)], &dst.dir), lit);
    assert!(read.chunk.heightmaps.is_empty());
    for section in &read.chunk.sections {
        assert!(section.block_light.is_none(), "section {}", section.y);
        assert!(section.sky_light.is_none(), "section {}", section.y);
    }
}

#[test]
fn a_chunk_needing_256_sectors_goes_to_an_external_file() {
    let (src, dst) = (Fixture::new("external_src"), Fixture::new("external_dst"));
    let root_in = chunk_nbt(
        33,
        2,
        vec![NbtTag::Compound(section(
            1,
            container(vec![NbtTag::Compound(block("minecraft:deepslate"))], None),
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
    let mut chest = NbtCompound::new();
    chest.insert("id", "minecraft:chest".to_string());
    chest.insert("x", 33 * 16);
    chest.insert("y", 20);
    chest.insert("z", 2 * 16);
    chest.insert("noise", NbtTag::ByteArray(noise));
    original.chunk.block_entities.push(chest);
    let nbt = write_chunk(&original.chunk, -4, &original.blocks, &original.biomes).unwrap();

    let written = rewrite(&mut region, &[(pos, nbt)], &dst.dir);
    let bytes = std::fs::read(written.path()).unwrap();
    let (record, _) = records(&bytes)[&(2 * 32 + 1)];
    assert_eq!(record.len(), SECTOR_BYTES, "the stub takes one sector");
    assert_eq!(&record[..5], &[0, 0, 0, 1, ZLIB | EXTERNAL]);
    assert!(dst.dir.join("c.33.2.mcc").is_file());

    let read = read_named(&written, pos);
    assert_same_chunk(&read, &mut original, "external chunk");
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
        &read_named(&reopened, first),
        &mut before_first,
        "the replaced chunk",
    );
    assert_same_chunk(
        &read_named(&reopened, second),
        &mut before_second,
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
        reopened.present().collect::<Vec<_>>(),
        [ColumnPos::new(0, 0), ColumnPos::new(1, 0)]
    );
}

#[test]
fn a_state_without_properties_is_written_as_a_bare_name() {
    let fixture = Fixture::new("bare_names");
    let root_in = chunk_nbt(
        0,
        0,
        vec![NbtTag::Compound(section(
            0,
            container(
                vec![
                    NbtTag::from("minecraft:stone".to_string()),
                    NbtTag::Compound(block_with("minecraft:oak_log", "axis", "y")),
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
        Some(NbtTag::from("minecraft:stone".to_string()).view())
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
