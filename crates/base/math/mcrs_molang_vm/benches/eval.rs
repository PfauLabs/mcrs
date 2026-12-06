use std::hint::black_box;

use anyhow::{anyhow, bail};
use criterion::{Criterion, Throughput};
use mcrs_molang::{
    Arguments, CompileOptions, Expression, Milestone, Program, QueryDeclaration, QueryRegistry,
    QueryScope, Rate, UseContext, ValueType, VariableLayout, compile_text,
};
use mcrs_molang_vm::{QueryValues, ScalarVm, Subject, Variables};

const WALK: &str = "math.cos(q.modified_distance_moved * 38.17) * 80.0 * q.modified_move_speed";

const MIXED: &str = "math.clamp(q.life_time * 2.5 - v.offset, 0, 1) * (q.is_baby ? 0.5 : 1.0) \
    + math.sin(q.anim_time * 90 + v.phase) * 15 \
    - ((v.a > 0.5 && q.is_on_ground) ? v.a * 3 : 0)";

const QUERIES: [&str; 6] = [
    "modified_distance_moved",
    "modified_move_speed",
    "life_time",
    "is_baby",
    "anim_time",
    "is_on_ground",
];

struct Setup {
    program: Program,
    layout: VariableLayout,
    registry: QueryRegistry,
}

fn setup(text: &str) -> anyhow::Result<Setup> {
    let mut registry = QueryRegistry::new(UseContext::Entity);
    for name in QUERIES {
        registry.declare(QueryDeclaration {
            name: name.into(),
            arguments: Arguments::None,
            result: ValueType::Number,
            rate: Rate::EntityFrame,
            scope: QueryScope::Entity,
            milestone: Milestone::One,
        });
    }
    let mut layout = VariableLayout::new();
    let options = CompileOptions {
        milestone: Milestone::Two,
        ..CompileOptions::default()
    };
    let compiled = compile_text(text, &mut layout, &mut registry, &options)
        .map_err(|diagnostics| anyhow!("{text} does not compile: {diagnostics:?}"))?;
    let Expression::Program(program) = compiled.expression else {
        bail!("{text} folds to a constant");
    };
    Ok(Setup {
        program,
        layout,
        registry,
    })
}

fn lane_value(lane: usize, salt: usize) -> f32 {
    ((lane * 7 + salt * 13) % 17) as f32 * 0.37
}

fn bench_expression(c: &mut Criterion, name: &str, text: &str) -> anyhow::Result<()> {
    let setup = setup(text)?;

    let mut variables = Variables::new(&setup.layout);
    for (index, (_, slot, _)) in setup.layout.iter().enumerate() {
        variables.set(slot, Some(u64::from(lane_value(0, index).to_bits())));
    }
    let mut queries = QueryValues::new(setup.registry.slot_count());
    for (slot, _) in setup.registry.slots() {
        queries.set_number(slot, lane_value(1, usize::from(slot.0)));
    }
    let mut vm = ScalarVm::new();
    let mut group = c.benchmark_group(name);
    group.throughput(Throughput::Elements(1));
    group.bench_function("scalar", |b| {
        b.iter(|| {
            let mut subject = Subject {
                variables: &mut variables,
                queries: &queries,
                this: 0.0,
            };
            black_box(vm.run(black_box(&setup.program), &mut subject))
        });
    });
    group.finish();
    Ok(())
}

fn main() -> anyhow::Result<()> {
    let mut criterion = Criterion::default().configure_from_args();
    bench_expression(&mut criterion, "walk", WALK)?;
    bench_expression(&mut criterion, "mixed_30_nodes", MIXED)?;
    criterion.final_summary();
    Ok(())
}
