use std::hint::black_box;

use criterion::{Criterion, Throughput, criterion_group, criterion_main};
use mcrs_minecraft_anvil::{
    PaletteLookup, PaletteNames, Properties, parse_chunk_in_slot, write_chunk,
};
use mcrs_minecraft_block_entity::{JigsawFront, SavedBlockEntity};
use mcrs_minecraft_block_key::block_entity_type_keys::BlockEntityType;
use mcrs_minecraft_chunk::VoxelId;
use mcrs_minecraft_fixtures::fixture;
use mcrs_voxel::ColumnPos;

#[path = "../tests/it/region_chunks.rs"]
mod region_chunks;

struct Names;

impl Names {
    fn id(name: &str, properties: Properties<'_>) -> u32 {
        let mut id = name.len() as u32;
        for (key, value) in properties.iter() {
            id = id
                .wrapping_mul(31)
                .wrapping_add((key.len() + value.len()) as u32);
        }
        id
    }
}

impl PaletteLookup<VoxelId> for Names {
    fn resolve(&mut self, name: &str, properties: Properties<'_>) -> Option<VoxelId> {
        Some(VoxelId(Self::id(name, properties) as u16))
    }
}

impl PaletteLookup<u8> for Names {
    fn resolve(&mut self, name: &str, properties: Properties<'_>) -> Option<u8> {
        Some(Self::id(name, properties) as u8)
    }
}

const MIN_SECTION_Y: i32 = -4;
const BLOCK_ENTITIES: i32 = 4;
const FULL_POS: ColumnPos = ColumnPos::new(3, -2);

fn items(count: usize) -> String {
    let item = |slot| {
        format!(
            r#"{{Slot:{slot}b,id:"minecraft:diamond_sword",count:1,components:{{"minecraft:damage":12,"minecraft:custom_name":"Excalibur","minecraft:enchantments":{{"minecraft:sharpness":5}}}}}}"#
        )
    };
    let items: Vec<_> = (0..count).map(item).collect();
    format!("Items:[{}]", items.join(","))
}

fn column_bytes(kind: BlockEntityType, body: &str) -> Option<Vec<u8>> {
    let full = fixture("vanilla_chunk").file("chunk_full.nbt").bytes();
    let (mut blocks, mut biomes) = (PaletteNames::<VoxelId>::new(), PaletteNames::<u8>::new());
    let mut chunk =
        parse_chunk_in_slot(FULL_POS, &full, &mut blocks, &mut biomes, |_| true).ok()??;
    let id = kind.as_static_str();
    let (west, north) = (chunk.pos.x * 16, chunk.pos.z * 16);
    chunk.block_entities = (0..BLOCK_ENTITIES)
        .map(|index| {
            let text = format!("{{id:\"{id}\",x:{},y:64,z:{north},{body}}}", west + index);
            mcrs_minecraft_snbt::parse_compound(&text).ok()
        })
        .collect::<Option<_>>()?;
    write_chunk(&chunk, MIN_SECTION_Y, &blocks, &biomes).ok()
}

fn load_column(bytes: &[u8], kind: BlockEntityType) -> Option<Vec<SavedBlockEntity>> {
    let chunk = parse_chunk_in_slot(FULL_POS, bytes, &mut Names, &mut Names, |_| true).ok()??;
    let pos = chunk.pos;
    let loaded = chunk
        .block_entities
        .into_iter()
        .map(|saved| {
            SavedBlockEntity::read_in_column(saved, pos, |_| Some((kind, JigsawFront::default())))
                .loaded
                .entity
        })
        .collect();
    Some(loaded)
}

#[expect(
    clippy::expect_used,
    reason = "the workspace fixture must parse; a broken fixture invalidates every measurement"
)]
fn bench_decode(c: &mut Criterion) {
    let chunks: Result<Vec<_>, _> = region_chunks::region_chunks().collect();
    let chunks = chunks.expect("the workspace fixture must encode");

    let mut group = c.benchmark_group("anvil_decode");
    group.throughput(Throughput::Elements(
        (region_chunks::CHUNKS * region_chunks::SECTIONS_PER_CHUNK * 4096) as u64,
    ));
    group.sample_size(20);

    group.bench_function("parse_region", |b| {
        b.iter(|| {
            for (i, nbt) in chunks.iter().enumerate() {
                let slot = ColumnPos::new(i as i32 % 32, i as i32 / 32);
                black_box(
                    parse_chunk_in_slot(slot, nbt, &mut Names, &mut Names, |_| true)
                        .expect("fixture parses"),
                );
            }
        });
    });

    let full = fixture("vanilla_chunk").file("chunk_full.nbt").bytes();
    group.throughput(Throughput::Elements(1));
    group.bench_function("parse_full_chunk", |b| {
        b.iter(|| {
            parse_chunk_in_slot(FULL_POS, black_box(&full), &mut Names, &mut Names, |_| true)
                .expect("the full chunk parses")
        });
    });

    group.finish();

    let mut group = c.benchmark_group("column_load");
    let messages = r#"front_text:{messages:["first line","second line","",""]}"#;
    for (name, kind, body) in [
        ("chests", BlockEntityType::Chest, items(27)),
        ("hoppers", BlockEntityType::Hopper, items(5)),
        ("campfires", BlockEntityType::Campfire, items(4)),
        ("signs", BlockEntityType::Sign, messages.to_owned()),
    ] {
        let bytes = column_bytes(kind, &body).expect("the column writes");
        let loaded = load_column(&bytes, kind).expect("the written column loads");
        assert!(loaded.iter().all(|entity| entity.modelled().is_some()));
        group.bench_function(name, |b| b.iter(|| load_column(black_box(&bytes), kind)));
    }
    group.finish();
}

criterion_group!(benches, bench_decode);
criterion_main!(benches);
