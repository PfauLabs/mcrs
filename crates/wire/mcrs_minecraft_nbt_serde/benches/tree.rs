use std::hint::black_box;
use std::time::Duration;

use criterion::{BatchSize, Criterion, criterion_group, criterion_main};
use mcrs_minecraft_nbt::{Budget, Content, Index, Kind, Tag, TagRef, TagView};

const EDITS: [&str; 10] = [
    "new",
    "minecraft:damage",
    "minecraft:custom_name",
    "b",
    "c",
    "new",
    "a",
    "b",
    "c",
    "minecraft:custom_name",
];

#[derive(Default)]
struct Input(Vec<u8>);

impl Input {
    fn network(fill: impl FnOnce(&mut Self)) -> Vec<u8> {
        let mut input = Self(vec![Kind::Compound.id()]);
        fill(&mut input);
        input.end();
        input.0
    }

    fn text(&mut self, text: &str) {
        let length = u16::try_from(text.len()).unwrap_or_default();
        self.0.extend(length.to_be_bytes());
        self.0.extend_from_slice(text.as_bytes());
    }

    fn entry(&mut self, kind: Kind, key: &str) {
        self.0.push(kind.id());
        self.text(key);
    }

    fn int(&mut self, key: &str, value: i32) {
        self.entry(Kind::Int, key);
        self.0.extend(value.to_be_bytes());
    }

    fn string(&mut self, key: &str, value: &str) {
        self.entry(Kind::String, key);
        self.text(value);
    }

    fn list(&mut self, key: &str, kind: Kind, length: u32) {
        self.entry(Kind::List, key);
        self.0.push(kind.id());
        self.0.extend(length.to_be_bytes());
    }

    fn array(&mut self, key: &str, kind: Kind, length: u32, size: usize) {
        self.entry(kind, key);
        self.0.extend(length.to_be_bytes());
        let bytes = 0..length as usize * size;
        self.0.extend(bytes.map(|at| (at * 167 + 13) as u8));
    }

    fn end(&mut self) {
        self.0.push(0);
    }

    fn section(&mut self, index: u32) {
        self.entry(Kind::Byte, "Y");
        self.0.push(index as u8);
        self.entry(Kind::Compound, "block_states");
        let palette = 4 + index % 21;
        self.list("palette", Kind::String, palette);
        for state in 0..palette {
            self.text(&format!("minecraft:block_state_{state}"));
        }
        self.array("data", Kind::LongArray, 256 + 64 * (palette / 8), 8);
        self.end();
        self.entry(Kind::Compound, "biomes");
        self.list("palette", Kind::String, 2);
        self.text("minecraft:plains");
        self.text("minecraft:dripstone_caves");
        self.array("data", Kind::LongArray, 1, 8);
        self.end();
        self.array("BlockLight", Kind::ByteArray, 2048, 1);
        self.array("SkyLight", Kind::ByteArray, 2048, 1);
        self.end();
    }
}

fn terrain() -> Vec<u8> {
    Input::network(|input| {
        input.int("DataVersion", 4700);
        input.string("status", "minecraft:full");
        input.list("sections", Kind::Compound, 24);
        (0..24).for_each(|index| input.section(index));
        input.list("block_entities", Kind::Compound, 4);
        for x in 0..4 {
            input.string("id", "minecraft:chest");
            input.int("x", x);
            input.list("Items", Kind::Compound, 3);
            for _ in 0..3 {
                input.string("id", "minecraft:bread");
                input.int("count", 3);
                input.end();
            }
            input.end();
        }
    })
}

fn compounds() -> Vec<u8> {
    Input::network(|input| {
        input.list("entries", Kind::Compound, 4096);
        for count in 0..4096 {
            input.string("id", "minecraft:stone");
            input.int("count", count % 64);
            input.int("damage", count % 100);
            input.end();
        }
    })
}

fn item() -> Vec<u8> {
    Input::network(|input| {
        input.string("id", "minecraft:diamond_sword");
        input.int("count", 1);
        input.entry(Kind::Compound, "components");
        input.int("minecraft:damage", 12);
        input.entry(Kind::Compound, "minecraft:enchantments");
        input.int("minecraft:sharpness", 5);
        input.int("minecraft:unbreaking", 3);
        input.end();
        input.string("minecraft:custom_name", "Excalibur");
        input.end();
    })
}

struct Path {
    outer: &'static str,
    index: Option<usize>,
    inner: &'static str,
}

fn read(mut bytes: &[u8], index: &mut Index) -> Tag {
    let tag = Tag::read(&mut bytes, &mut Budget::unlimited(), index);
    tag.unwrap_or(Tag::Byte(0))
}

fn write(tag: &Tag, output: &mut Vec<u8>) -> usize {
    output.clear();
    tag.write(output).map_or(0, |()| output.len())
}

fn lookup(tag: &Tag, path: &Path) -> Option<usize> {
    let outer = tag.as_compound()?.get(path.outer)?;
    let inner = match path.index {
        Some(index) => outer.as_list()?.get(index)?.as_compound()?,
        None => outer.as_compound()?,
    };
    Some(match inner.get(path.inner)? {
        TagRef::Int(value) => value as usize,
        value => value.kind() as usize,
    })
}

fn typed_lookup(tag: &Tag, path: &Path) -> Option<usize> {
    let root = tag.as_compound()?;
    let inner = match path.index {
        Some(index) => root.get_list(path.outer)?.get_compound(index)?,
        None => root.get_compound(path.outer)?,
    };
    Some(inner.get(path.inner)?.kind() as usize)
}

fn walk(tag: TagRef<'_>) -> usize {
    1 + match tag {
        TagRef::List(list) => list.iter().map(walk).sum(),
        TagRef::Compound(compound) => compound.iter().map(|(_, tag)| walk(tag)).sum::<usize>(),
        _ => 0,
    }
}

fn view_walk(tag: TagView<'_, '_>) -> usize {
    1 + match tag.content() {
        Content::List(list) => list.iter().map(view_walk).sum(),
        Content::Compound(compound) => compound
            .entries()
            .map(|entry| view_walk(entry.value()))
            .sum::<usize>(),
        _ => 0,
    }
}

fn step(tag: TagRef<'_>) -> usize {
    let mut tags = 1;
    match tag {
        TagRef::List(list) => {
            for tag in list.iter() {
                tags += step(tag);
            }
        }
        TagRef::Compound(compound) => {
            for (_, tag) in compound.iter() {
                tags += step(tag);
            }
        }
        _ => {}
    }
    tags
}

fn edit(tag: &mut Tag, path: &Path) -> Option<()> {
    let outer = tag.as_compound_mut()?.get_mut(path.outer)?;
    if let Some(index) = path.index {
        let list = outer.as_list_mut()?;
        for place in 0..5 {
            let compound = list.get_mut(index / 4 * place)?.as_compound_mut()?;
            compound.insert("new", 7);
            compound.insert(path.inner, 7);
        }
    } else {
        let compound = outer.as_compound_mut()?;
        for key in EDITS {
            compound.insert(key, 7);
        }
    }
    Some(())
}

fn bench_tree(c: &mut Criterion, name: &str, bytes: &[u8], path: &Path) {
    let mut index = Index::default();
    let mut output = Vec::with_capacity(bytes.len() * 2);
    let tag = read(bytes, &mut index);
    let mut edited = tag.clone();
    assert!(write(&tag, &mut output) == bytes.len() && output == bytes);
    assert!(lookup(&tag, path).is_some() && typed_lookup(&tag, path).is_some());
    assert!(edit(&mut edited, path).is_some() && lookup(&edited, path) == Some(7));
    let mut group = c.benchmark_group(name);
    group.bench_function("read_drop", |b| {
        b.iter(|| read(black_box(bytes), &mut index));
    });
    group.bench_function("write", |b| {
        b.iter(|| write(black_box(&tag), &mut output));
    });
    group.bench_function("lookup", |b| b.iter(|| lookup(black_box(&tag), path)));
    group.bench_function("typed_lookup", |b| {
        b.iter(|| typed_lookup(black_box(&tag), path));
    });
    group.bench_function("walk", |b| b.iter(|| walk(black_box(&tag).view())));
    group.bench_function("edited_walk", |b| {
        b.iter(|| walk(black_box(&edited).view()));
    });
    group.bench_function("steps", |b| b.iter(|| step(black_box(&tag).view())));
    group.bench_function("read_walk_drop", |b| {
        b.iter(|| walk(read(black_box(bytes), &mut index).view()));
    });
    let mut view_index = Index::default();
    let view = TagView::read(&mut &*bytes, &mut Budget::unlimited(), &mut view_index);
    group.bench_function("view_walk", |b| {
        b.iter(|| {
            black_box(&view)
                .as_ref()
                .map_or(0, |(_, view)| view_walk(*view))
        });
    });
    group.bench_function("clone_drop", |b| b.iter(|| black_box(&tag).clone()));
    group.bench_function("edit_write", |b| {
        b.iter_batched_ref(
            || tag.clone(),
            |tag| edit(tag, path).map(|()| write(tag, &mut output)),
            BatchSize::NumIterations(16),
        );
    });
    group.finish();
}

fn trees(c: &mut Criterion) {
    let at = |outer, index, inner| Path {
        outer,
        index,
        inner,
    };
    let terrain_path = at("sections", Some(12), "biomes");
    bench_tree(c, "terrain", &terrain(), &terrain_path);
    let compounds_path = at("entries", Some(2048), "count");
    bench_tree(c, "compounds", &compounds(), &compounds_path);
    let item_path = at("components", None, "minecraft:custom_name");
    bench_tree(c, "item", &item(), &item_path);
}

criterion_group! {
    name = benches;
    config = Criterion::default()
        .warm_up_time(Duration::from_millis(100))
        .measurement_time(Duration::from_millis(300));
    targets = trees
}
criterion_main!(benches);
