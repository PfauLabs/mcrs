use std::error::Error;
use std::fmt;
use std::fmt::Debug;
use std::hint::black_box;
use std::io::Cursor;

use criterion::Criterion;
use mcrs_minecraft_item_component::ItemTemplate;
use mcrs_minecraft_item_component::PatchEntry;
use mcrs_minecraft_item_component::UndecodedWireValue;
use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_shape as item_shape;
use mcrs_minecraft_item_shape::shapes::SHAPES;
use mcrs_minecraft_item_stack::HashScratch;
use mcrs_minecraft_item_stack::hash_stack;
use mcrs_minecraft_item_stack::read_saved;
use mcrs_minecraft_item_stack::read_saved_bytes;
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

const VALUE_LEVEL: u32 = 3;
const SHAPED_CAPACITY: usize = 4096;

#[global_allocator]
static GLOBAL: CountingAllocator = CountingAllocator;

struct Recorded {
    wire: Vec<u8>,
    saved: NbtCompound,
    value: NbtTag,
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
        let digits = |text: &str| unhex(text).ok_or_else(|| failed("hex", golden.case));
        let wire = [digits("01 01 01 00")?, vec![type_id], digits(&golden.wire)?].concat();
        let nbt = NbtTag::deserialize(&mut NbtReadHelper::new(Cursor::new(digits(&golden.nbt)?)))
            .map_err(|error| failed("nbt", error))?;
        let mut patch = NbtCompound::new();
        patch.put(&format!("minecraft:{}", golden.kind), nbt.clone());
        let mut saved = NbtCompound::new();
        saved.put("id", NbtTag::String("minecraft:stone".into()));
        saved.put("components", NbtTag::Compound(patch));
        let stack = read_saved(&saved, &Names).map_err(|error| failed("saved read", error))?;
        let component = ComponentType(u16::from(type_id));
        let shaped = shaped(&stack, component)?;
        cases.push(Recorded {
            wire,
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
    item_shape::read_wire(
        &SHAPES,
        component,
        &mut input,
        VALUE_LEVEL,
        &Names,
        &mut value,
    )
    .map_err(|error| failed("shape read", error))?;
    let mut shaped = ItemTemplate::new(stack.kind, stack.count);
    shaped.put_entry(PatchEntry::UndecodedWire(UndecodedWireValue::new(
        component, None, value,
    )));
    Ok(shaped)
}

fn validate(cases: &[Recorded]) -> Result<(), BenchError> {
    let mut output = Vec::new();
    let mut scratch = HashScratch::default();
    let mut shaped_wire = Vec::new();
    for case in cases {
        let mut input = case.wire.as_slice();
        read_wire(&mut input, &Names).map_err(|error| failed("wire read", error))?;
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

fn read_by_shape(case: &Recorded, bytes: &mut Vec<u8>) {
    bytes.clear();
    let Ok(Some(value)) = read_saved_bytes(case.component, &case.value, &Names, bytes) else {
        return;
    };
    let mut stack = ItemTemplate::new(case.stack.kind, case.stack.count);
    stack.put_entry(PatchEntry::UndecodedWire(UndecodedWireValue::new(
        case.component,
        None,
        value.to_vec(),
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
        (
            "entry by shape",
            per_stack(cases, |case| {
                let mut input = case.wire.get(5..).unwrap_or_default();
                let mut value = Vec::new();
                sink(item_shape::read_wire(
                    &SHAPES,
                    case.component,
                    &mut input,
                    VALUE_LEVEL,
                    &Names,
                    &mut value,
                ));
                let mut stack = ItemTemplate::new(case.stack.kind, case.stack.count);
                stack.put_entry(PatchEntry::UndecodedWire(UndecodedWireValue::new(
                    case.component,
                    None,
                    value,
                )));
                black_box(stack);
            }),
        ),
        (
            "wire read",
            per_stack(cases, |case| {
                let mut input = case.wire.as_slice();
                sink(read_wire(&mut input, &Names));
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
            "saved write",
            per_stack(cases, |case| {
                sink(write_saved(&case.stack, &Names));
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
                sink(read_wire(&mut input, &Names));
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
