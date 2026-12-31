use std::hint::black_box;
use std::io::Cursor;
use std::time::Duration;

use criterion::measurement::WallTime;
use criterion::{BenchmarkGroup, Criterion, Throughput, criterion_group, criterion_main};
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_nbt::split_wire;
use mcrs_minecraft_nbt_serde::{
    encode_wire_bytes, from_bytes_unnamed, nbt_byte_array, nbt_long_array, to_nbt_tag,
};
use mcrs_minecraft_wire::Decode;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
struct State {
    #[serde(rename = "Name")]
    name: String,
    #[serde(rename = "Properties")]
    properties: Properties,
}

#[derive(Serialize, Deserialize)]
struct Properties {
    axis: String,
    waterlogged: String,
}

#[derive(Serialize, Deserialize)]
struct BlockStates {
    palette: Vec<State>,
    #[serde(serialize_with = "nbt_long_array")]
    data: Vec<i64>,
}

#[derive(Serialize, Deserialize)]
struct Biomes {
    palette: Vec<String>,
    #[serde(serialize_with = "nbt_long_array")]
    data: Vec<i64>,
}

#[derive(Serialize, Deserialize)]
struct Section {
    #[serde(rename = "Y")]
    y: i8,
    block_states: BlockStates,
    biomes: Biomes,
    #[serde(serialize_with = "nbt_byte_array")]
    block_light: Vec<i8>,
    #[serde(serialize_with = "nbt_byte_array")]
    sky_light: Vec<i8>,
}

#[derive(Serialize, Deserialize)]
struct Heightmaps {
    #[serde(rename = "MOTION_BLOCKING", serialize_with = "nbt_long_array")]
    motion_blocking: Vec<i64>,
    #[serde(rename = "WORLD_SURFACE", serialize_with = "nbt_long_array")]
    world_surface: Vec<i64>,
}

#[derive(Serialize, Deserialize)]
struct Chunk {
    #[serde(rename = "DataVersion")]
    data_version: i32,
    #[serde(rename = "xPos")]
    x: i32,
    #[serde(rename = "zPos")]
    z: i32,
    sections: Vec<Section>,
    #[serde(rename = "Heightmaps")]
    heightmaps: Heightmaps,
    #[serde(rename = "Status")]
    status: String,
}

#[derive(Serialize, Deserialize)]
struct Enchantments {
    #[serde(rename = "minecraft:sharpness")]
    sharpness: i32,
    #[serde(rename = "minecraft:unbreaking")]
    unbreaking: i32,
}

#[derive(Serialize, Deserialize)]
struct Line {
    text: String,
    color: String,
    italic: bool,
}

#[derive(Serialize, Deserialize)]
struct Components {
    #[serde(rename = "minecraft:custom_name")]
    name: Line,
    #[serde(rename = "minecraft:lore")]
    lore: Vec<Line>,
    #[serde(rename = "minecraft:enchantments")]
    enchantments: Enchantments,
    #[serde(rename = "minecraft:damage")]
    damage: i32,
}

#[derive(Serialize, Deserialize)]
struct Stack {
    action: String,
    id: String,
    count: i32,
    components: Components,
}

#[derive(Serialize, Deserialize)]
struct Hover {
    text: String,
    hover_event: Stack,
}

#[derive(Serialize, Deserialize)]
struct Nest(Vec<Nest>);

#[derive(Deserialize)]
struct ChunkKey {
    #[serde(rename = "Status")]
    _status: String,
}

#[derive(Deserialize)]
struct HoverKey {
    #[serde(rename = "hover_event")]
    _hover_event: HoverId,
}

#[derive(Deserialize)]
struct HoverId {
    #[serde(rename = "id")]
    _id: String,
}

fn words(count: usize) -> Vec<i64> {
    (0..count as i64)
        .map(|word| word.wrapping_mul(0x0123_4567_89ab_cdef))
        .collect()
}

fn state(index: usize) -> State {
    State {
        name: format!("minecraft:block_{index}"),
        properties: Properties {
            axis: "y".to_owned(),
            waterlogged: "false".to_owned(),
        },
    }
}

fn chunk() -> Chunk {
    Chunk {
        data_version: 4000,
        x: 12,
        z: -7,
        sections: (-4..20)
            .map(|y| Section {
                y,
                block_states: BlockStates {
                    palette: (0..24).map(state).collect(),
                    data: words(342),
                },
                biomes: Biomes {
                    palette: vec!["minecraft:plains".to_owned(), "minecraft:river".to_owned()],
                    data: words(1),
                },
                block_light: vec![0; 2048],
                sky_light: vec![-1; 2048],
            })
            .collect(),
        heightmaps: Heightmaps {
            motion_blocking: words(37),
            world_surface: words(37),
        },
        status: "minecraft:full".to_owned(),
    }
}

fn line(text: &str) -> Line {
    Line {
        text: text.to_owned(),
        color: "gold".to_owned(),
        italic: false,
    }
}

fn hover() -> Hover {
    Hover {
        text: "[Blade of the north]".to_owned(),
        hover_event: Stack {
            action: "show_item".to_owned(),
            id: "minecraft:netherite_sword".to_owned(),
            count: 1,
            components: Components {
                name: line("Blade of the north"),
                lore: (0..4).map(|_| line("Forged where no sun sets")).collect(),
                enchantments: Enchantments {
                    sharpness: 5,
                    unbreaking: 3,
                },
                damage: 12,
            },
        },
    }
}

fn nest() -> Nest {
    (1..512).fold(Nest(Vec::new()), |inner, _| Nest(vec![inner]))
}

fn written(value: &impl Serialize) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    encode_wire_bytes(value, &mut bytes).ok()?;
    Some(bytes)
}

fn split(bytes: &[u8]) -> Option<usize> {
    let mut rest = bytes;
    Some(split_wire(&mut rest).ok()?.len())
}

fn tree(mut bytes: &[u8]) -> Option<NbtTag> {
    NbtTag::decode(&mut bytes).ok()
}

fn serde_read<T: DeserializeOwned>(bytes: &[u8]) -> Option<T> {
    from_bytes_unnamed(Cursor::new(bytes)).ok()
}

fn bench_input<T, K>(group: &mut BenchmarkGroup<'_, WallTime>, value: T)
where
    T: Serialize + DeserializeOwned,
    K: DeserializeOwned,
{
    let bytes = written(&value).unwrap_or_default();
    assert!(to_nbt_tag(&value).is_ok_and(|tag| Some(tag) == tree(&bytes)));
    assert!(split(&bytes) == Some(bytes.len()));
    assert!(serde_read::<T>(&bytes).is_some() && serde_read::<K>(&bytes).is_some());
    group.throughput(Throughput::Bytes(bytes.len() as u64));
    group.bench_function("split", |b| b.iter(|| split(black_box(&bytes))));
    group.bench_function("read_one_key", |b| {
        b.iter(|| serde_read::<K>(black_box(&bytes)));
    });
    group.bench_function("tree", |b| b.iter(|| tree(black_box(&bytes))));
    group.bench_function("serde_read", |b| {
        b.iter(|| serde_read::<T>(black_box(&bytes)));
    });
    let mut output = Vec::with_capacity(bytes.len());
    group.bench_function("serde_write", |b| {
        b.iter(|| {
            output.clear();
            let written = encode_wire_bytes(black_box(&value), &mut output).is_ok();
            (written, output.len())
        });
    });
}

fn inputs(c: &mut Criterion) {
    let mut group = c.benchmark_group("chunk");
    bench_input::<_, ChunkKey>(&mut group, chunk());
    group.finish();

    let mut group = c.benchmark_group("hover_stack");
    bench_input::<_, HoverKey>(&mut group, hover());
    group.finish();

    let mut group = c.benchmark_group("list_512_levels");
    bench_input::<_, Vec<serde::de::IgnoredAny>>(&mut group, nest());
    group.finish();
}

criterion_group! {
    name = benches;
    config = Criterion::default()
        .sample_size(20)
        .warm_up_time(Duration::from_secs(1))
        .measurement_time(Duration::from_secs(3));
    targets = inputs
}
criterion_main!(benches);
