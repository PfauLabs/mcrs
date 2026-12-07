use std::hint::black_box;
use std::io::Cursor;

use criterion::Criterion;
use criterion::criterion_group;
use mcrs_minecraft_item_component::ItemTemplate;
use mcrs_minecraft_item_stack::HashScratch;
use mcrs_minecraft_item_stack::hash_stack;
use mcrs_minecraft_item_stack::read_saved;
use mcrs_minecraft_item_stack::read_wire;
use mcrs_minecraft_item_stack::write_saved;
use mcrs_minecraft_item_stack::write_wire;
use mcrs_minecraft_item_stack_fixtures::COMPONENT_TYPES;
use mcrs_minecraft_item_stack_fixtures::GoldenSet;
use mcrs_minecraft_item_stack_fixtures::Names;
use mcrs_minecraft_item_stack_fixtures::golden_cases;
use mcrs_minecraft_item_stack_fixtures::unhex;
use mcrs_minecraft_nbt::nbt_read_helper::NbtReadHelper;
use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_test_alloc::CountingAllocator;
use mcrs_test_alloc::allocations;

#[global_allocator]
static GLOBAL: CountingAllocator = CountingAllocator;

struct Recorded {
    wire: Vec<u8>,
    saved: NbtCompound,
    stack: ItemTemplate,
}

fn recorded() -> Vec<Recorded> {
    golden_cases(GoldenSet::All)
        .into_iter()
        .map(|golden| {
            let type_id = COMPONENT_TYPES
                .iter()
                .position(|path| *path == golden.kind)
                .and_then(|id| u8::try_from(id).ok())
                .expect("the kind has a type id below 128");
            let wire = [unhex("01 01 01 00"), vec![type_id], unhex(&golden.wire)].concat();
            let nbt = NbtTag::deserialize(&mut NbtReadHelper::new(Cursor::new(unhex(&golden.nbt))))
                .expect("the golden holds one NBT value");
            let mut patch = NbtCompound::new();
            patch.put(&format!("minecraft:{}", golden.kind), nbt);
            let mut saved = NbtCompound::new();
            saved.put("id", NbtTag::String("minecraft:stone".into()));
            saved.put("components", NbtTag::Compound(patch));
            let stack = read_saved(&saved, &Names).expect("the game saved a valid component");
            Recorded { wire, saved, stack }
        })
        .collect()
}

fn per_stack(cases: &[Recorded], mut operation: impl FnMut(&Recorded)) -> f64 {
    for case in cases {
        operation(case);
    }
    let before = allocations();
    for case in cases {
        operation(case);
    }
    (allocations() - before) as f64 / cases.len() as f64
}

fn report(cases: &[Recorded]) {
    let mut output = Vec::new();
    let mut scratch = HashScratch::default();
    let rows = [
        (
            "wire read",
            per_stack(cases, |case| {
                let mut input = case.wire.as_slice();
                black_box(read_wire(&mut input, &Names).expect("the wire reads"));
            }),
        ),
        (
            "wire write",
            per_stack(cases, |case| {
                output.clear();
                write_wire(Some(&case.stack), &Names, &mut output).expect("the stack writes");
            }),
        ),
        (
            "saved read",
            per_stack(cases, |case| {
                black_box(read_saved(&case.saved, &Names).expect("the saved form reads"));
            }),
        ),
        (
            "saved write",
            per_stack(cases, |case| {
                black_box(write_saved(&case.stack, &Names).expect("the stack saves"));
            }),
        ),
        (
            "hash",
            per_stack(cases, |case| {
                black_box(hash_stack(Some(&case.stack), &Names, &mut scratch).expect("it hashes"));
            }),
        ),
    ];
    println!("allocations per stack over {} recorded stacks", cases.len());
    for (operation, allocated) in rows {
        println!("{operation:>12}: {allocated:.2}");
    }
}

fn codecs(criterion: &mut Criterion) {
    let cases = recorded();
    report(&cases);
    let mut group = criterion.benchmark_group("item_stack");
    group.bench_function("wire_read", |bench| {
        bench.iter(|| {
            for case in &cases {
                let mut input = case.wire.as_slice();
                black_box(read_wire(&mut input, &Names).expect("the wire reads"));
            }
        });
    });
    group.bench_function("wire_write", |bench| {
        let mut output = Vec::new();
        bench.iter(|| {
            for case in &cases {
                output.clear();
                write_wire(Some(&case.stack), &Names, &mut output).expect("the stack writes");
            }
        });
    });
    group.bench_function("saved_read", |bench| {
        bench.iter(|| {
            for case in &cases {
                black_box(read_saved(&case.saved, &Names).expect("the saved form reads"));
            }
        });
    });
    group.bench_function("saved_write", |bench| {
        bench.iter(|| {
            for case in &cases {
                black_box(write_saved(&case.stack, &Names).expect("the stack saves"));
            }
        });
    });
    group.bench_function("hash", |bench| {
        let mut scratch = HashScratch::default();
        bench.iter(|| {
            for case in &cases {
                black_box(hash_stack(Some(&case.stack), &Names, &mut scratch).expect("it hashes"));
            }
        });
    });
    group.finish();
}

criterion_group! {
    name = benches;
    config = Criterion::default().sample_size(20);
    targets = codecs
}
criterion::criterion_main!(benches);
