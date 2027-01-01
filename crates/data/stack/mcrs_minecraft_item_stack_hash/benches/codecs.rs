use mcrs_minecraft_nbt::Budget;
use mcrs_minecraft_wire::Decode;
use std::error::Error;
use std::fmt;
use std::fmt::Debug;
use std::hint::black_box;

use criterion::Criterion;
use mcrs_minecraft_fixtures::unhex;
use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_shape::shapes::SHAPES;
use mcrs_minecraft_item_shape_codec as shape_codec;
use mcrs_minecraft_item_stack::ItemTemplate;
use mcrs_minecraft_item_stack::PatchEntry;
use mcrs_minecraft_item_stack::UndecodedWireValue;
use mcrs_minecraft_item_stack_fixtures::COMPONENT_TYPES;
use mcrs_minecraft_item_stack_fixtures::GoldenSet;
use mcrs_minecraft_item_stack_fixtures::Names;
use mcrs_minecraft_item_stack_fixtures::golden_cases;
use mcrs_minecraft_item_stack_hash::HashScratch;
use mcrs_minecraft_item_stack_hash::hash_stack;
use mcrs_minecraft_item_stack_saved::read_saved;
use mcrs_minecraft_item_stack_saved::read_saved_bytes;
use mcrs_minecraft_item_stack_saved::write_saved;
use mcrs_minecraft_item_stack_wire::read_wire;
use mcrs_minecraft_item_stack_wire::write_wire;
use mcrs_minecraft_nbt::Compound;
use mcrs_minecraft_nbt::Tag;
use mcrs_minecraft_nbt_serde::from_file;
use mcrs_test_alloc::CountingAllocator;
use mcrs_test_alloc::allocations;

const VALUE_LEVEL: u32 = 3;
const SHAPED_CAPACITY: usize = 4096;

#[global_allocator]
static GLOBAL: CountingAllocator = CountingAllocator;

struct Recorded {
    wire: Vec<u8>,
    file: Vec<u8>,
    saved: Compound,
    value: Tag,
    stack: ItemTemplate,
    shaped: ItemTemplate,
    component: ComponentType,
}

#[derive(Debug)]
struct BenchError(String);

impl fmt::Display for BenchError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl Error for BenchError {}

fn failed(step: &str, error: impl Debug) -> BenchError {
    BenchError(format!("{step}: {error:?}"))
}

fn recorded() -> Result<Vec<Recorded>, BenchError> {
    let mut cases = Vec::new();
    for golden in golden_cases(GoldenSet::All).map_err(|error| failed("golden", error))? {
        let type_id = COMPONENT_TYPES
            .iter()
            .position(|path| *path == golden.kind)
            .and_then(|id| u8::try_from(id).ok())
            .ok_or_else(|| failed("type id", golden.kind))?;
        let wire = [unhex("01 01 01 00"), vec![type_id], unhex(&golden.wire)].concat();
        let nbt = Tag::decode(&mut &*unhex(&golden.nbt)).map_err(|error| failed("nbt", error))?;
        let mut patch = Compound::new();
        patch.insert(format!("minecraft:{}", golden.kind), nbt.clone());
        let mut saved = Compound::new();
        saved.insert("id", Tag::String("minecraft:stone".into()));
        saved.insert("components", Tag::Compound(patch));
        let stack = read_saved(&saved, &Names).map_err(|error| failed("saved read", error))?;
        let component = ComponentType(u16::from(type_id));
        let shaped = shaped(&stack, component)?;
        let mut file = Vec::new();
        saved
            .write_file(&mut file, "")
            .map_err(|error| failed("file write", error))?;
        cases.push(Recorded {
            wire,
            file,
            saved,
            value: nbt,
            stack,
            shaped,
            component,
        });
    }
    Ok(cases)
}

fn shaped(stack: &ItemTemplate, component: ComponentType) -> Result<ItemTemplate, BenchError> {
    let mut frame = Vec::new();
    write_wire(Some(stack), &Names, &mut frame).map_err(|error| failed("wire write", error))?;
    let head = [
        0x01,
        0x01,
        0x01,
        0x00,
        u8::try_from(component.0).unwrap_or(u8::MAX),
    ];
    let mut input = frame
        .strip_prefix(head.as_slice())
        .ok_or_else(|| failed("frame head", component.0))?;
    let mut value = Vec::new();
    shape_codec::read_wire(
        &SHAPES,
        component,
        &mut input,
        VALUE_LEVEL,
        &Names,
        &mut value,
        &mut Budget::default(),
    )
    .map_err(|error| failed("shape read", error))?;
    let mut shaped = ItemTemplate::new(stack.kind, stack.count);
    shaped.put_entry(PatchEntry::Value(UndecodedWireValue::new(component, value)));
    Ok(shaped)
}

fn validate(cases: &[Recorded]) -> Result<(), BenchError> {
    let mut output = Vec::new();
    let mut scratch = HashScratch::default();
    let mut shaped_wire = Vec::new();
    for case in cases {
        let mut input = case.wire.as_slice();
        read_wire(&mut input, &Names, &mut Budget::default())
            .map_err(|error| failed("wire read", error))?;
        output.clear();
        write_wire(Some(&case.stack), &Names, &mut output)
            .map_err(|error| failed("wire write", error))?;
        shaped_wire.clear();
        write_wire(Some(&case.shaped), &Names, &mut shaped_wire)
            .map_err(|error| failed("wire write by shape", error))?;
        if shaped_wire != output {
            return Err(failed("wire write by shape", &case.saved));
        }
        read_saved(&case.saved, &Names).map_err(|error| failed("saved read", error))?;
        if read_file(&case.file).as_ref() != Some(&case.stack) {
            return Err(failed("file read", &case.saved));
        }
        read_saved_bytes(case.component, &case.value, &Names, &mut Vec::new())
            .map_err(|error| failed("saved read by shape", error))?
            .ok_or_else(|| failed("saved read by shape", case.component.0))?;
        write_saved(&case.stack, &Names).map_err(|error| failed("saved write", error))?;
        let typed = hash_stack(Some(&case.stack), &Names, &mut scratch)
            .map_err(|error| failed("hash", error))?;
        let saved =
            write_saved(&case.stack, &Names).map_err(|error| failed("saved write", error))?;
        let walked = write_saved(&case.shaped, &Names)
            .map_err(|error| failed("saved write by shape", error))?;
        if walked != saved {
            return Err(failed("saved write by shape", &case.saved));
        }
        let by_shape = hash_stack(Some(&case.shaped), &Names, &mut scratch)
            .map_err(|error| failed("hash by shape", error))?;
        if by_shape != typed {
            return Err(failed("hash by shape", &case.saved));
        }
    }
    Ok(())
}

fn sink<T, E>(result: Result<T, E>) {
    drop(black_box(result));
}

fn read_file(bytes: &[u8]) -> Option<ItemTemplate> {
    let saved: Compound = from_file(bytes, &mut Budget::unlimited()).ok()?;
    read_saved(&saved, &Names).ok()
}

fn write_file(stack: &ItemTemplate) -> Option<Vec<u8>> {
    let mut file = Vec::new();
    let saved = write_saved(stack, &Names).ok()?;
    saved.write_file(&mut file, "").ok()?;
    Some(file)
}

fn read_by_shape(case: &Recorded, bytes: &mut Vec<u8>) {
    bytes.clear();
    let Ok(Some(value)) = read_saved_bytes(case.component, &case.value, &Names, bytes) else {
        return;
    };
    let mut stack = ItemTemplate::new(case.stack.kind, case.stack.count);
    stack.put_entry(PatchEntry::Value(UndecodedWireValue::new(
        case.component,
        value.to_vec(),
    )));
    black_box(stack);
}

fn read_entry(case: &Recorded) {
    let mut input = case.wire.get(5..).unwrap_or_default();
    let mut value = Vec::new();
    sink(shape_codec::read_wire(
        &SHAPES,
        case.component,
        &mut input,
        VALUE_LEVEL,
        &Names,
        &mut value,
        &mut Budget::default(),
    ));
    let mut stack = ItemTemplate::new(case.stack.kind, case.stack.count);
    stack.put_entry(PatchEntry::Value(UndecodedWireValue::new(
        case.component,
        value,
    )));
    black_box(stack);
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
    let mut bytes = Vec::with_capacity(SHAPED_CAPACITY);
    let rows = [
        ("entry by shape", per_stack(cases, read_entry)),
        (
            "wire read",
            per_stack(cases, |case| {
                let mut input = case.wire.as_slice();
                sink(read_wire(&mut input, &Names, &mut Budget::default()));
            }),
        ),
        (
            "wire write",
            per_stack(cases, |case| {
                output.clear();
                sink(write_wire(Some(&case.stack), &Names, &mut output));
            }),
        ),
        (
            "saved read",
            per_stack(cases, |case| {
                sink(read_saved(&case.saved, &Names));
            }),
        ),
        (
            "file read",
            per_stack(cases, |case| {
                black_box(read_file(&case.file));
            }),
        ),
        (
            "saved write",
            per_stack(cases, |case| {
                sink(write_saved(&case.stack, &Names));
            }),
        ),
        (
            "file write",
            per_stack(cases, |case| {
                black_box(write_file(&case.stack));
            }),
        ),
        (
            "hash",
            per_stack(cases, |case| {
                sink(hash_stack(Some(&case.stack), &Names, &mut scratch));
            }),
        ),
        (
            "wire write by shape",
            per_stack(cases, |case| {
                output.clear();
                sink(write_wire(Some(&case.shaped), &Names, &mut output));
            }),
        ),
        (
            "saved read by shape",
            per_stack(cases, |case| read_by_shape(case, &mut bytes)),
        ),
        (
            "saved value by shape",
            per_stack(cases, |case| {
                bytes.clear();
                sink(read_saved_bytes(
                    case.component,
                    &case.value,
                    &Names,
                    &mut bytes,
                ));
            }),
        ),
        (
            "saved write by shape",
            per_stack(cases, |case| {
                sink(write_saved(&case.shaped, &Names));
            }),
        ),
        (
            "hash by shape",
            per_stack(cases, |case| {
                sink(hash_stack(Some(&case.shaped), &Names, &mut scratch));
            }),
        ),
    ];
    println!("allocations per stack over {} recorded stacks", cases.len());
    for (operation, allocated) in rows {
        println!("{operation:>20}: {allocated:.2}");
    }
}

fn codecs(criterion: &mut Criterion, cases: &[Recorded]) {
    let mut group = criterion.benchmark_group("item_stack");
    group.bench_function("wire_read", |bench| {
        bench.iter(|| {
            for case in cases {
                let mut input = case.wire.as_slice();
                sink(read_wire(&mut input, &Names, &mut Budget::default()));
            }
        });
    });
    group.bench_function("wire_write", |bench| {
        let mut output = Vec::new();
        bench.iter(|| {
            for case in cases {
                output.clear();
                sink(write_wire(Some(&case.stack), &Names, &mut output));
            }
        });
    });
    group.bench_function("saved_read", |bench| {
        bench.iter(|| {
            for case in cases {
                sink(read_saved(&case.saved, &Names));
            }
        });
    });
    group.bench_function("file_read", |bench| {
        bench.iter(|| {
            for case in cases {
                black_box(read_file(&case.file));
            }
        });
    });
    group.bench_function("saved_read_by_shape", |bench| {
        let mut bytes = Vec::with_capacity(SHAPED_CAPACITY);
        bench.iter(|| {
            for case in cases {
                read_by_shape(case, &mut bytes);
            }
        });
    });
    group.bench_function("saved_write", |bench| {
        bench.iter(|| {
            for case in cases {
                sink(write_saved(&case.stack, &Names));
            }
        });
    });
    group.bench_function("file_write", |bench| {
        bench.iter(|| {
            for case in cases {
                black_box(write_file(&case.stack));
            }
        });
    });
    group.bench_function("hash", |bench| {
        let mut scratch = HashScratch::default();
        bench.iter(|| {
            for case in cases {
                sink(hash_stack(Some(&case.stack), &Names, &mut scratch));
            }
        });
    });
    group.bench_function("saved_write_by_shape", |bench| {
        bench.iter(|| {
            for case in cases {
                sink(write_saved(&case.shaped, &Names));
            }
        });
    });
    group.bench_function("hash_by_shape", |bench| {
        let mut scratch = HashScratch::default();
        bench.iter(|| {
            for case in cases {
                sink(hash_stack(Some(&case.shaped), &Names, &mut scratch));
            }
        });
    });
    group.finish();
}

fn main() -> Result<(), BenchError> {
    let cases = recorded()?;
    validate(&cases)?;
    report(&cases);
    let mut criterion = Criterion::default().sample_size(20).configure_from_args();
    codecs(&mut criterion, &cases);
    criterion.final_summary();
    Ok(())
}
