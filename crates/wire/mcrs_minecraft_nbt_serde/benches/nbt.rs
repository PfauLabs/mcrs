use std::collections::BTreeMap;
use std::hint::black_box;
use std::time::Duration;

use criterion::measurement::WallTime;
use criterion::{BenchmarkGroup, Criterion, Throughput, criterion_group, criterion_main};
use mcrs_minecraft_nbt::Tag;
use mcrs_minecraft_nbt::{
    Budget, COMPONENT_QUOTA, Compare, Content, Index, NetworkTag, TagRef, TagView, same_value,
};
use mcrs_minecraft_nbt_serde::{
    ArrayKind, ArrayVisitor, from_file, from_file_in_place, from_network, from_network_in_place,
    nbt_array, nbt_byte_array, nbt_long_array, overwrite_file, overwrite_network, to_nbt_tag,
    write_file, write_network,
};
use mcrs_minecraft_wire::{Decode, Encode};
use serde::de::{DeserializeOwned, IgnoredAny};
use serde::{Deserialize, Deserializer, Serialize};

#[derive(Clone, Default, Serialize, Deserialize)]
struct State {
    #[serde(rename = "Name")]
    name: String,
    #[serde(rename = "Properties")]
    properties: Properties,
}

#[derive(Clone, Default, Serialize, Deserialize)]
struct Properties {
    axis: String,
    waterlogged: String,
}

#[derive(Clone, Default, Serialize, Deserialize)]
struct BlockStates {
    palette: Vec<State>,
    #[serde(serialize_with = "nbt_long_array")]
    data: Vec<i64>,
}

#[derive(Clone, Default, Serialize, Deserialize)]
struct Biomes {
    palette: Vec<String>,
    #[serde(serialize_with = "nbt_long_array")]
    data: Vec<i64>,
}

#[derive(Clone, Default, Serialize, Deserialize)]
struct Section {
    #[serde(rename = "Y")]
    y: i8,
    block_states: BlockStates,
    biomes: Biomes,
    #[serde(
        default,
        serialize_with = "nbt_byte_array",
        skip_serializing_if = "Vec::is_empty"
    )]
    block_light: Vec<i8>,
    #[serde(
        default,
        serialize_with = "nbt_byte_array",
        skip_serializing_if = "Vec::is_empty"
    )]
    sky_light: Vec<i8>,
}

#[derive(Clone, Default, Serialize, Deserialize)]
struct Heightmaps {
    #[serde(rename = "MOTION_BLOCKING", serialize_with = "nbt_long_array")]
    motion_blocking: Vec<i64>,
    #[serde(rename = "WORLD_SURFACE", serialize_with = "nbt_long_array")]
    world_surface: Vec<i64>,
}

#[derive(Clone, Default, Serialize, Deserialize)]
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

#[derive(Clone, Default, Serialize, Deserialize)]
struct Entry {
    name: String,
    id: i32,
    weight: f32,
}

#[derive(Serialize, Deserialize)]
struct Longs {
    #[serde(serialize_with = "nbt_long_array")]
    data: Vec<i64>,
}

#[derive(Deserialize)]
struct ChunkField {
    #[serde(rename = "Heightmaps")]
    _heightmaps: SurfaceField,
}

#[derive(Deserialize)]
struct SurfaceField {
    #[serde(rename = "WORLD_SURFACE")]
    _surface: IgnoredAny,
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

fn words_field<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<i64>, D::Error> {
    struct Words;

    impl<'de> ArrayVisitor<'de> for Words {
        type Value = Vec<i64>;

        fn visit_array<E>(self, _: ArrayKind, payload: &[u8]) -> Result<Vec<i64>, E> {
            Ok(payload
                .as_chunks::<8>()
                .0
                .iter()
                .map(|&word| i64::from_be_bytes(word))
                .collect())
        }

        fn visit_other<D: Deserializer<'de>>(self, value: D) -> Result<Vec<i64>, D::Error> {
            Vec::deserialize(value)
        }
    }

    nbt_array(deserializer, Words)
}

#[derive(Serialize, Deserialize)]
struct StateRef<'a> {
    #[serde(rename = "Name")]
    name: &'a str,
    #[serde(borrow, rename = "Properties")]
    properties: PropertiesRef<'a>,
}

#[derive(Serialize, Deserialize)]
struct PropertiesRef<'a> {
    axis: &'a str,
    waterlogged: &'a str,
}

#[derive(Serialize, Deserialize)]
struct BlockStatesRef<'a> {
    #[serde(borrow)]
    palette: Vec<StateRef<'a>>,
    #[serde(serialize_with = "nbt_long_array", deserialize_with = "words_field")]
    data: Vec<i64>,
}

#[derive(Serialize, Deserialize)]
struct BiomesRef<'a> {
    #[serde(borrow)]
    palette: Vec<&'a str>,
    #[serde(serialize_with = "nbt_long_array", deserialize_with = "words_field")]
    data: Vec<i64>,
}

#[derive(Serialize, Deserialize)]
struct SectionRef<'a> {
    #[serde(rename = "Y")]
    y: i8,
    #[serde(borrow)]
    block_states: BlockStatesRef<'a>,
    #[serde(borrow)]
    biomes: BiomesRef<'a>,
    #[serde(
        default,
        serialize_with = "nbt_byte_array",
        skip_serializing_if = "<[u8]>::is_empty"
    )]
    block_light: &'a [u8],
    #[serde(
        default,
        serialize_with = "nbt_byte_array",
        skip_serializing_if = "<[u8]>::is_empty"
    )]
    sky_light: &'a [u8],
}

#[derive(Serialize, Deserialize)]
struct HeightmapsRef {
    #[serde(
        rename = "MOTION_BLOCKING",
        serialize_with = "nbt_long_array",
        deserialize_with = "words_field"
    )]
    motion_blocking: Vec<i64>,
    #[serde(
        rename = "WORLD_SURFACE",
        serialize_with = "nbt_long_array",
        deserialize_with = "words_field"
    )]
    world_surface: Vec<i64>,
}

#[derive(Serialize, Deserialize)]
struct ChunkRef<'a> {
    #[serde(rename = "DataVersion")]
    data_version: i32,
    #[serde(rename = "xPos")]
    x: i32,
    #[serde(rename = "zPos")]
    z: i32,
    #[serde(borrow)]
    sections: Vec<SectionRef<'a>>,
    #[serde(rename = "Heightmaps")]
    heightmaps: HeightmapsRef,
    #[serde(rename = "Status")]
    status: &'a str,
}

#[derive(Serialize, Deserialize)]
struct EntryRef<'a> {
    name: &'a str,
    id: i32,
    weight: f32,
}

#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum Part {
    Plain(String),
    Styled(Styled),
}

#[derive(Serialize, Deserialize)]
struct Styled {
    text: String,
    color: String,
}

#[derive(Serialize, Deserialize)]
struct Message {
    text: String,
    extra: Vec<Part>,
}

#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum Word {
    Number(i32),
    Text(String),
}

#[derive(Serialize, Deserialize)]
struct Mixed {
    messages: Vec<Message>,
    words: Vec<Word>,
}

fn mixed() -> Mixed {
    Mixed {
        messages: (0..1024)
            .map(|index| Message {
                text: format!("message {index:04}"),
                extra: vec![
                    Part::Plain(" from ".to_owned()),
                    Part::Styled(Styled {
                        text: "the north".to_owned(),
                        color: "gold".to_owned(),
                    }),
                ],
            })
            .collect(),
        words: (0..4096)
            .map(Word::Number)
            .chain([Word::Text("end".to_owned())])
            .collect(),
    }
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

fn chunk(palette: usize, data: usize, block_lit: i8, sky_lit: i8) -> Chunk {
    Chunk {
        data_version: 4000,
        x: 12,
        z: -7,
        sections: (-4..20)
            .map(|y: i8| Section {
                y,
                block_states: BlockStates {
                    palette: (0..palette).map(state).collect(),
                    data: words(data),
                },
                biomes: Biomes {
                    palette: vec!["minecraft:plains".to_owned(), "minecraft:river".to_owned()],
                    data: words(1),
                },
                block_light: light(y < block_lit - 4, 0),
                sky_light: light(y >= 20 - sky_lit, -1),
            })
            .collect(),
        heightmaps: Heightmaps {
            motion_blocking: words(37),
            world_surface: words(37),
        },
        status: "minecraft:full".to_owned(),
    }
}

fn light(lit: bool, level: i8) -> Vec<i8> {
    vec![level; if lit { 2048 } else { 0 }]
}

fn compounds() -> Vec<Entry> {
    (0..4096)
        .map(|index| Entry {
            name: format!("minecraft:b{index:04}"),
            id: index,
            weight: 0.5,
        })
        .collect()
}

fn longs() -> Longs {
    Longs { data: words(65536) }
}

fn unicode() -> BTreeMap<String, String> {
    const SYMBOL: char = '\u{1F5E1}';
    (0..427)
        .map(|index| {
            (
                format!("ключ_{index:03}"),
                format!("значение 値 {SYMBOL} {index:03}"),
            )
        })
        .collect()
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
    write_network(value, &mut bytes).ok()?;
    Some(bytes)
}

fn split(bytes: &[u8]) -> Option<usize> {
    let mut rest = bytes;
    Some(
        NetworkTag::read(&mut rest, &mut Budget::unlimited())
            .ok()?
            .as_bytes()
            .len(),
    )
}

fn tree(mut bytes: &[u8]) -> Option<Tag> {
    Tag::decode(&mut bytes).ok()
}

fn text_bytes(tag: TagRef<'_>) -> usize {
    match tag {
        TagRef::String(text) => text.as_str().len(),
        TagRef::List(items) => items.iter().map(text_bytes).sum(),
        TagRef::Compound(compound) => compound
            .iter()
            .map(|(name, value)| name.as_str().len() + text_bytes(value))
            .sum(),
        _ => 0,
    }
}

fn walk(bytes: &[u8]) -> Option<usize> {
    Some(text_bytes(tree(bytes)?.view()))
}

fn write_tree(tag: &Tag, output: &mut Vec<u8>) -> Option<usize> {
    output.clear();
    tag.encode(output).ok()?;
    Some(output.len())
}

fn check(mut bytes: &[u8]) -> Option<usize> {
    let tag = NetworkTag::read(&mut bytes, &mut Budget::unlimited()).ok()?;
    Some(tag.as_bytes().len())
}

fn view<'i, 'a>(mut bytes: &'a [u8], index: &'i mut Index) -> Option<TagView<'i, 'a>> {
    let (_, view) = TagView::read(&mut bytes, &mut Budget::unlimited(), index).ok()?;
    Some(view)
}

fn view_text_bytes(view: TagView<'_, '_>) -> usize {
    let text_len =
        |text: mcrs_minecraft_nbt::StrRef<'_>| text.to_str().map_or(0, |text| text.len());
    match view.content() {
        Content::String(text) => text_len(text),
        Content::List(list) => list.iter().map(view_text_bytes).sum(),
        Content::Compound(compound) => compound
            .entries()
            .map(|entry| text_len(entry.key()) + view_text_bytes(entry.value()))
            .sum(),
        _ => 0,
    }
}

fn view_field(bytes: &[u8], index: &mut Index, path: [&str; 2]) -> Option<usize> {
    let [outer, inner] = path;
    let outer = view(bytes, index)?.as_compound()?.get(outer)?;
    let value = outer.as_compound()?.get(inner)?;
    Some(value.encoded().kind().id().into())
}

fn write_borrowed(bytes: &[u8], output: &mut Vec<u8>) -> Option<usize> {
    let mut rest = bytes;
    let tag = NetworkTag::read(&mut rest, &mut Budget::unlimited()).ok()?;
    output.clear();
    tag.tag().write(output);
    Some(output.len())
}

fn hop(bytes: &[u8], path: [&str; 2], output: &mut Vec<u8>) -> Option<usize> {
    let [outer, inner] = path;
    let mut rest = bytes;
    let tag = NetworkTag::read(&mut rest, &mut Budget::unlimited()).ok()?;
    let mut marked = false;
    tag.tag()
        .visit_strings(|_, string| marked = marked || string.as_bytes() == inner.as_bytes());
    if !marked {
        return None;
    }
    let Tag::Compound(mut root) = Tag::from_encoded(tag.tag()).ok()? else {
        return None;
    };
    root.get_mut(outer)?.as_compound_mut()?.insert(inner, 0);
    write_tree(&Tag::Compound(root), output)
}

fn bench_borrowed(group: &mut BenchmarkGroup<'_, WallTime>, bytes: &[u8]) {
    let mut index = Index::default();
    let mut output = Vec::with_capacity(bytes.len());
    assert!(check(bytes) == Some(bytes.len()));
    assert!(view(bytes, &mut index).is_some());
    assert!(write_borrowed(bytes, &mut output).is_some() && output == bytes);
    group.bench_function("check", |b| b.iter(|| check(black_box(bytes))));
    group.bench_function("index", |b| {
        b.iter(|| view(black_box(bytes), &mut index).is_some());
    });
    group.bench_function("view_walk", |b| {
        b.iter(|| view(black_box(bytes), &mut index).map(view_text_bytes));
    });
    group.bench_function("write_borrowed", |b| {
        b.iter(|| write_borrowed(black_box(bytes), &mut output));
    });
}

fn bench_path(group: &mut BenchmarkGroup<'_, WallTime>, value: &impl Serialize, path: [&str; 2]) {
    let bytes = written(value).unwrap_or_default();
    let mut index = Index::default();
    let mut output = Vec::with_capacity(bytes.len());
    assert!(view_field(&bytes, &mut index, path).is_some());
    assert!(hop(&bytes, path, &mut output).is_some() && output != bytes);
    group.bench_function("view_field", |b| {
        b.iter(|| view_field(black_box(&bytes), &mut index, path));
    });
    group.bench_function("hop_one_entry", |b| {
        b.iter(|| hop(black_box(&bytes), path, &mut output));
    });
}

const DEEP_WALK_TAGS: i32 = 262_000;
const DEEP_WALK_LEVELS: usize = 510;

fn deep_walk(element: u8, payload: &[u8]) -> Vec<u8> {
    let mut bytes = vec![9];
    for _ in 1..DEEP_WALK_LEVELS {
        bytes.extend([9, 0, 0, 0, 1]);
    }
    bytes.push(element);
    bytes.extend(DEEP_WALK_TAGS.to_be_bytes());
    for _ in 0..DEEP_WALK_TAGS {
        bytes.extend_from_slice(payload);
    }
    bytes
}

fn bench_input<T>(group: &mut BenchmarkGroup<'_, WallTime>, value: &T)
where
    T: Serialize + DeserializeOwned,
{
    let bytes = written(value).unwrap_or_default();
    let tag = tree(&bytes).unwrap_or(Tag::Byte(0));
    let mut output = Vec::with_capacity(bytes.len());
    assert!(to_nbt_tag(value).is_ok_and(|held| held == tag));
    assert!(split(&bytes) == Some(bytes.len()));
    assert!(serde_read::<T>(&bytes).is_some());
    assert!(write_tree(&tag, &mut output).is_some() && output == bytes);
    group.throughput(Throughput::Bytes(bytes.len() as u64));
    bench_borrowed(group, &bytes);
    group.bench_function("split", |b| b.iter(|| split(black_box(&bytes))));
    group.bench_function("walk", |b| b.iter(|| walk(black_box(&bytes))));
    group.bench_function("tree", |b| b.iter(|| tree(black_box(&bytes))));
    group.bench_function("write_tree", |b| {
        b.iter(|| write_tree(black_box(&tag), &mut output));
    });
    group.bench_function("read_write", |b| {
        b.iter(|| write_tree(&tree(black_box(&bytes))?, &mut output));
    });
    group.bench_function("serde_read", |b| {
        b.iter(|| serde_read::<T>(black_box(&bytes)));
    });
    group.bench_function("serde_write", |b| {
        b.iter(|| {
            output.clear();
            let written = write_network(black_box(value), &mut output).is_ok();
            (written, output.len())
        });
    });
    let mut lent = Vec::new();
    for _ in 0..2 {
        assert!(overwrite_network(value, &mut lent).is_ok_and(|written| written == bytes));
    }
    group.bench_function("serde_write_lent", |b| {
        b.iter(|| overwrite_network(black_box(value), &mut lent).map_or(0, <[u8]>::len));
    });
}

fn bench_clone<T: Clone + DeserializeOwned>(
    group: &mut BenchmarkGroup<'_, WallTime>,
    value: &impl Serialize,
) {
    let read = serde_read::<T>(&written(value).unwrap_or_default());
    assert!(read.is_some());
    group.bench_function("clone_drop", |b| b.iter(|| black_box(&read).clone()));
}

fn serde_read<'a, T: Deserialize<'a>>(mut bytes: &'a [u8]) -> Option<T> {
    from_network(&mut bytes, &mut Budget::default()).ok()
}

fn bench_typed<'a, T, B>(group: &mut BenchmarkGroup<'_, WallTime>, bytes: &'a [u8])
where
    T: Serialize + DeserializeOwned + Default,
    B: Serialize + Deserialize<'a>,
{
    let owned = serde_read::<T>(bytes).and_then(|value| written(&value));
    assert!(owned.as_deref() == Some(bytes));
    assert!(serde_read::<B>(bytes).and_then(|value| written(&value)) == owned);
    group.bench_function("serde_read_borrowed", |b| {
        b.iter(|| serde_read::<B>(black_box(bytes)));
    });
    let mut place = T::default();
    for _ in 0..2 {
        assert!(from_network_in_place(&mut &*bytes, &mut Budget::default(), &mut place).is_ok());
        assert!(written(&place) == owned);
    }
    group.bench_function("serde_read_in_place", |b| {
        b.iter(|| {
            let mut budget = Budget::default();
            from_network_in_place(&mut black_box(bytes), &mut budget, black_box(&mut place)).is_ok()
        });
    });
}

fn bench_file(group: &mut BenchmarkGroup<'_, WallTime>, bytes: &[u8]) {
    let Some((id, body)) = bytes.split_first() else {
        return;
    };
    let file = [&[*id, 0, 0], body].concat();
    let mut place = Chunk::default();
    assert!(from_file_in_place(&file, &mut Budget::unlimited(), &mut place).is_ok());
    assert!(written(&place).as_deref() == Some(bytes));
    group.bench_function("serde_read_file", |b| {
        b.iter(|| from_file::<Chunk>(black_box(&file), &mut Budget::unlimited()).ok());
    });
    group.bench_function("serde_read_file_in_place", |b| {
        b.iter(|| {
            let mut budget = Budget::unlimited();
            from_file_in_place(black_box(&file), &mut budget, black_box(&mut place)).is_ok()
        });
    });
    let mut output = Vec::new();
    let mut lent = Vec::new();
    for _ in 0..2 {
        output.clear();
        assert!(write_file(&place, &mut output).is_ok() && output == file);
        assert!(overwrite_file(&place, &mut lent).is_ok_and(|written| written == file));
    }
    group.bench_function("serde_write_file", |b| {
        b.iter(|| {
            output.clear();
            write_file(black_box(&place), &mut output).is_ok()
        });
    });
    group.bench_function("serde_write_file_lent", |b| {
        b.iter(|| overwrite_file(black_box(&place), &mut lent).map_or(0, <[u8]>::len));
    });
}

fn bench_field<K: DeserializeOwned>(
    group: &mut BenchmarkGroup<'_, WallTime>,
    value: &impl Serialize,
) {
    let bytes = written(value).unwrap_or_default();
    assert!(serde_read::<K>(&bytes).is_some());
    group.bench_function("read_field", |b| {
        b.iter(|| serde_read::<K>(black_box(&bytes)));
    });
}

const KEYS_AT_QUOTA: usize = 24_671;
const COMPARED_KEYS: usize = 4096;

fn bytes_by_key(keys: impl Iterator<Item = usize>) -> Vec<u8> {
    let mut bytes = vec![10];
    for key in keys {
        bytes.extend([1, 0, 6]);
        bytes.extend(format!("k{key:05}").as_bytes());
        bytes.push(1);
    }
    bytes.push(0);
    bytes
}

fn charge_fits(mut bytes: &[u8], quota: u64) -> Option<bool> {
    let tag = NetworkTag::read(&mut bytes, &mut Budget::unlimited()).ok()?;
    tag.tag().component_charge_fits(quota).ok()
}

fn same(mut left: &[u8], mut right: &[u8], compare: &mut Compare) -> Option<bool> {
    let left = NetworkTag::read(&mut left, &mut Budget::unlimited()).ok()?;
    let right = NetworkTag::read(&mut right, &mut Budget::unlimited()).ok()?;
    Some(same_value(left.tag(), right.tag(), compare))
}

fn bench_component(c: &mut Criterion) {
    let bytes = bytes_by_key((0..KEYS_AT_QUOTA).chain([0]));
    assert!(charge_fits(&bytes, COMPONENT_QUOTA) == Some(true));
    assert!(charge_fits(&bytes, COMPONENT_QUOTA - 21) == Some(false));
    let mut group = c.benchmark_group("component");
    group.bench_function("check", |b| b.iter(|| check(black_box(&bytes))));
    group.bench_function("charge_below_quota", |b| {
        b.iter(|| charge_fits(black_box(&bytes), 2 * COMPONENT_QUOTA));
    });
    group.bench_function("charge_with_repeated_key", |b| {
        b.iter(|| charge_fits(black_box(&bytes), COMPONENT_QUOTA));
    });

    let forward = bytes_by_key(0..COMPARED_KEYS);
    let backward = bytes_by_key((0..COMPARED_KEYS).rev());
    let mut compare = Compare::default();
    assert!(same(&forward, &backward, &mut compare) == Some(true));
    group.bench_function("same_value_reversed", |b| {
        b.iter(|| same(black_box(&forward), black_box(&backward), &mut compare));
    });
    group.finish();
}

fn inputs(c: &mut Criterion) {
    let terrain = chunk(12, 256, 24, 24);
    let mut group = c.benchmark_group("terrain");
    bench_input(&mut group, &terrain);
    bench_clone::<Chunk>(&mut group, &terrain);
    let terrain_bytes = written(&terrain).unwrap_or_default();
    bench_typed::<Chunk, ChunkRef<'_>>(&mut group, &terrain_bytes);
    bench_file(&mut group, &terrain_bytes);
    bench_field::<ChunkField>(&mut group, &terrain);
    bench_path(&mut group, &terrain, ["Heightmaps", "WORLD_SURFACE"]);
    group.finish();

    let small = chunk(1, 3, 0, 3);
    let mut group = c.benchmark_group("chunk");
    bench_input(&mut group, &small);
    bench_clone::<Chunk>(&mut group, &small);
    let small_bytes = written(&small).unwrap_or_default();
    bench_typed::<Chunk, ChunkRef<'_>>(&mut group, &small_bytes);
    bench_file(&mut group, &small_bytes);
    bench_field::<ChunkField>(&mut group, &small);
    bench_path(&mut group, &small, ["Heightmaps", "WORLD_SURFACE"]);
    group.finish();

    let mut group = c.benchmark_group("compounds");
    bench_input(&mut group, &compounds());
    bench_clone::<Vec<Entry>>(&mut group, &compounds());
    let compound_bytes = written(&compounds()).unwrap_or_default();
    bench_typed::<Vec<Entry>, Vec<EntryRef<'_>>>(&mut group, &compound_bytes);
    group.finish();

    let mut group = c.benchmark_group("mixed");
    bench_input(&mut group, &mixed());
    group.finish();

    let mut group = c.benchmark_group("deep");
    bench_input(&mut group, &nest());
    group.finish();

    let mut group = c.benchmark_group("longs");
    bench_input(&mut group, &longs());
    group.finish();

    let mut group = c.benchmark_group("unicode");
    bench_input(&mut group, &unicode());
    group.finish();

    let hover = hover();
    let mut group = c.benchmark_group("hover_stack");
    bench_input(&mut group, &hover);
    bench_field::<HoverKey>(&mut group, &hover);
    bench_path(&mut group, &hover, ["hover_event", "id"]);
    group.finish();

    for (name, element, payload) in [
        ("deep_walk_strings", 8, &[0, 0][..]),
        ("deep_walk_compounds", 10, &[1, 0, 1, b'a', 0, 0][..]),
    ] {
        let mut group = c.benchmark_group(name);
        bench_borrowed(&mut group, &deep_walk(element, payload));
        group.finish();
    }
}

criterion_group! {
    name = benches;
    config = Criterion::default()
        .sample_size(20)
        .warm_up_time(Duration::from_secs(1))
        .measurement_time(Duration::from_secs(3));
    targets = inputs, bench_component
}
criterion_main!(benches);
