# RFD 13: Split the density crate along its hot and cold paths

- Authors: andreypfau
- State: prediscussion
- Labels: worldgen, crate, performance

This RFD proposes to split `mcrs_minecraft_worldgen_density` into five crates and to move the
aquifer into the generator. The cut keeps the evaluator of a density program in one crate. Only one
per-element call crosses a crate boundary, and it has `#[inline]`. Read this RFD before you change
the density crate, the noise router, the aquifer or a caller of `NoiseRouter`.

The maintainer approved the crate map, the ownership changes and the order of the commits. The
text marks as "proposed" each detail that the code forced and that the maintainer did not state.
The author read the facts on commit `5cc46dea4`.

## Problem

The crate holds five jobs: the data pack model of a density function, the evaluator, the
Cranelift JIT, the noise router and the aquifer. A user who reads a data pack builds the
evaluator and the router. The generator reads the private
state of the router through accessors, so the router has no API of its own.

The lint baseline `.deslop-please.allow` holds 16 lines for this crate:

| Line | Finding |
|-|-|
| 97–98 | `field-leak` `cell::CellBounds::{inputs, wrappers}` |
| 99–106 | `field-leak` `column_bound::ColumnBoundScratch::{band, columns, epoch, frontier, owner, plane, stamps, values}` |
| 107–109 | `field-leak` `router::NoiseRouter::{aquifer, beta, program}` |
| 142 | `long-file` `src/program.rs` |
| 238 | `tangle` of 17 items in `proto`, `proto::args`, `proto::build` and `proto::spline` |
| 261 | `wide-directory` `src/` |

The tool gives these details:

- `NoiseRouter::program` is known in 17 places in 4 modules. 11 places are in
  `mcrs_minecraft_worldgen_surface::eval`, 2 in the aquifer of this crate, and 4 in the generator.
- `NoiseRouter::aquifer` is known in 5 places, and `NoiseRouter::beta` in 1 place.
- `CellBounds::inputs` is known in 6 places in 4 modules, and `CellBounds::wrappers` in 3 places.
- Each `ColumnBoundScratch` leak is in `column_bound` or `router`, between 1 and 5 places.
- `src/program.rs` has 2080 lines. The limit is 2000.
- `src/` holds 28 entries with the default features, and 46 with all features. The limit is 15.

## What is known

Each number comes from the command in its row, run at the root of the repository.

| Fact | Value | Command |
|-|-|-|
| findings of this crate in the baseline | 16 | `grep -c worldgen_density .deslop-please.allow` |
| findings on the host target with the default features | 16, the same list as the baseline | `deslop-please mcrs_minecraft_worldgen_density`; the baseline itself uses `--target x86_64-unknown-linux-gnu` (`xtask/src/debt.rs`) |
| entries of `src/` with all features | 46: 44 files, `node/`, `proto/` | `deslop-please mcrs_minecraft_worldgen_density --all-features` |
| lines of `src/program.rs` | 2080: production code 1–1521, tests 1523–2080 | `wc -l`, `grep -n 'mod tests'` |
| packages that depend on the crate | 11: 10 crates and the example `worldgen_preview` | the `Cargo.toml` files under `crates/` and `examples/` |
| files of the generator that name the crate | 37: 36 Rust files and `Cargo.toml` | `grep -rl mcrs_minecraft_worldgen_density crates/rules/worldgen/mcrs_minecraft_worldgen_generator` |
| files outside the crate that import `program::Workspace` | 24 | `grep -rl 'program::Workspace' crates \| grep -v worldgen_density/`; without the filter the command gives 31 |
| entries of the generator `src/` | 37, already in the baseline as `wide-directory` | `ls crates/rules/worldgen/mcrs_minecraft_worldgen_generator/src` |

These facts come from reading the code on the same commit:

- The release profile has no LTO, and the bench profile inherits it. Only `[profile.dist]` sets
  `lto = "fat"` and `codegen-units = 1`.
- Each workspace member that needs speed in a dev build has a `[profile.dev.package]` entry with
  `opt-level = 3`. The entry of this crate is at `Cargo.toml:428`.
- `.cargo/config.toml` sets `-Zshare-generics=y` for `aarch64-apple-darwin`. With it, a crate can
  link to a generic instance that a crate below it made, in place of its own copy. Each caller of
  `node_bounds` passes its own closure, so that instance is new in the caller crate.
- `.cargo/config.toml` unifies features over the workspace. So `--no-default-features` on one
  package does not prove that the JIT is off.
- The JIT code calls no Rust function. `block_jit.rs` and `cell_lowering.rs` declare only their
  own functions, and `jit_module` gives Cranelift only its default libcalls.
- `mcrs_minecraft_noise` is a `std` crate, and each proposed crate depends on it.
- Nobody has measured the cost of a crate boundary on this code.

## Determination

The maintainer decided the following.

1. Split the crate now, without a benchmark gate on each commit.
2. Measure the performance afterwards, in separate work. The section "Measurement after the
   split" gives the protocol.
3. Optimise only if the measurement shows a regression.
4. Keep the evaluator, that is the nodes and the program, in one crate. The section "Options not
   chosen" gives the reason.

## Proposal

### Hot and cold paths

A hot path runs for each element of a volume, or for each node of a program for each cell or
column. A cold path runs once for each data load, router build or JIT compile.

| Path | Where it runs | Kind |
|-|-|-|
| node fills: noise, spline, gradient, distance, end island | `node/`, `density_node.rs` | hot, per element |
| plan steps, windows, branch coverage, cell interpolation | `program.rs`, `branch.rs`, `window.rs`, `cell_interpolation.rs` | hot, per element |
| interval bound of a node | `bounds.rs`, from `cell.rs` and `column_bound.rs` | hot, per node and cell |
| first air row of a column, cell bounds of the final density | `column_bound.rs`, `cell.rs` | hot, per column and cell |
| aquifer point sample | `aquifer.rs:210`, `aquifer.rs:560` | hot, one `Program::fill` per point |
| JIT kernel run | a function pointer from `block_jit.rs:105` and `cell_jit.rs:161` | hot, but already an indirect call |
| JIT driver: `BlockJit::fill`, `CellJit::fill`, `CellFrame`, `CellGeometry` | `block_jit.rs`, `cell_jit.rs`, `cell_frame.rs`, `cell_geometry.rs` | once for each volume or kernel, never for each element |
| data pack model and its serde | `proto/`, the key files, `router.rs:52–169` | cold |
| compile of a program, prune, plans | `compile.rs`, `Program::new`, `Plan::new` | cold |
| Cranelift lowering and emit | `cell_lowering.rs` and the other emitter files | cold |

The cut puts each per-element loop and its callees in one crate. The exception is
`DistanceMetric::compute`. Each other call that crosses a crate runs once for each volume, or once
for each node and cell.

### Crate map

All crates are in `crates/data/worldgen/`, in the `data` layer. Each crate stays `std`, because
`mcrs_minecraft_noise` is `std`.

| Crate | Path | Files of `src/` | Depends on |
|-|-|-|-|
| `mcrs_minecraft_worldgen_density_function` | cold | 13 | `noise`, `resource`, `registries`, `core`, `block_predicate`, `dimension`, `serde`, `serde_json`; `bevy_asset` and `bevy_reflect` behind `bevy` |
| `mcrs_minecraft_worldgen_density` | hot | 15 | `density_function`, `noise`, `numeric`, `random`, `glam`, `thiserror` |
| `mcrs_minecraft_worldgen_density_jit_emit` | cold | 15 | `density`, `noise`, `glam`, the five Cranelift crates |
| `mcrs_minecraft_worldgen_density_jit` | cold build, hot run | 5 | `density_jit_emit`, `density`, `noise`, `glam`, Cranelift |
| `mcrs_minecraft_worldgen_density_router` | hot, per volume | 15 | `density`, `density_function`, `chunk`, `noise`, `numeric`, `random`, `resource`, `glam`, `tracing`, `thiserror`; `density_jit` behind `jit` |

The crate names in the column "Depends on" drop the prefix `mcrs_minecraft_` and
`mcrs_minecraft_worldgen_`.

`mcrs_minecraft_worldgen_density_function` holds the data pack model:

- `density_function.rs`, `args.rs`, `build.rs`, `settings.rs` and `spline.rs` from `proto/`;
- `density_function_keys.rs`, `density_function_type_keys.rs` and `registry_keys.rs`;
- `noise_settings.rs`;
- `tiling.rs` with `Tiling` from `node/gradient.rs`, and `distance_metric.rs` with
  `DistanceMetric` from `node/distance.rs`;
- `router_functions.rs` with `router.rs:30–169`: the root names and indices, `RouterFunctions`,
  `Aquifers`, `DebugFunction`, `SpawnTargetPoint` and `NoiseGeneratorSettings`;
- `lib.rs`.

The nodes need `Tiling` and `DistanceMetric`, so the hot crate depends on the cold model. It needs
no other item of it. `DistanceMetric::compute` runs for each element and keeps its `#[inline]`.

`mcrs_minecraft_worldgen_density` keeps its name and holds the evaluator in exactly 15 files:
`lib`, `density_node`, `noise_node`, `gradient`, `spline`, `distance`, `end_island`, `bounds`,
`branch`, `cell_interpolation`, `window`, `program_shape_error`, `program`, `plan` and
`top_surface`. `node/` becomes flat, and `node/noise.rs` becomes `noise_node.rs`.

`program.rs` splits in three files:

- `plan.rs` gets `Plan`, `SeededPlan`, `Seed`, `Program::{gather, seeded_plan, fill_seeded,
  fill_gathered}` and `write_seed` (`program.rs:295–424`), and `impl Plan`
  (`program.rs:1339–1442`).
- `top_surface.rs` gets `Descent` and `Program::{fill_top_surface, find_top_surface,
  apply_fallback}` (`program.rs:722–914`).
- `program.rs` keeps the rest. The estimate is 1 650 lines, under the limit.

`mcrs_minecraft_worldgen_density_jit_emit` holds the Cranelift lowering: `cell_emitter`,
`cell_frame`, `cell_geometry`, `cell_group`, `cell_lowering`, `cell_plan`, `jit_code`,
`lane_emitter`, `node_graph`, `noise_plane`, `octave_kernel`, `pointwise`, `skip_guard` and
`y_octave_table`, with `lib`.

`mcrs_minecraft_worldgen_density_jit` holds `density_jit`, `block_jit`, `cell_jit` and
`jit_scratch`, with `lib`.

### Public names of each crate

| Crate | Public names |
|-|-|
| `density_function` | `DensityFunctionHolder`, `ProtoDensityFunction` and its argument structs, `ProtoSpline`, `ValueRange`, `Either`, `Df`, `Functions`, `MAX_REASONABLE_NOISE_VALUE`, `NoiseSettings`, `Tiling`, `DistanceMetric`, `RouterFunctions`, `Aquifers`, `DebugFunction`, `NoiseGeneratorSettings`, the root indices, the key modules |
| `density` | `Node`, `NodeId`, `Program`, `Workspace`, `EvalCount`, `ProgramShapeError`, `Bounds`, `node_bounds`, the parameter types of the nodes, `SamplerId`, and the 13 items of the section "Items that become public" |
| `density_jit_emit` | the 14 items of the section "Items that become public" |
| `density_jit` | `DensityJit`, `JitKernels`, `BlockJit`, `CellJit`, `XzGather`, `JitScratch` |
| `density_router` | `NoiseRouter`, `RouterBuilder`, `RouterBlocks`, `RouterKey`, `RouterBuild`, `RowCountError`, `CompileError`, `Compiler`, `CellBounds`, `CellLattice`, `ColumnSeeds`, `IntervalMemo`, `RouterScratch`, `AquiferConfig`, `BetaTerrainNoises`, `BetaClimateNoises`, `CELL_BOUNDS_SLACK`, `corner_bounds`, `region_bounds`, `sampled_bounds`, `sampled_range` |

The generator gets `AquiferCells`, `AquiferMemory`, `FluidStatus`, `GlobalFluid`,
`WAY_BELOW_MIN_Y` and `point_barrier` from the aquifer files.

`mcrs_minecraft_worldgen_density_router` holds `lib`, `router`, `router_builder`, `compile`,
`router_key`, `row_count_error`, `cell`, `cell_lattice`, `column_bound`, `column_seeds`,
`interval_memo`, `climate_plan`, `router_scratch`, `aquifer_config` and `beta`. Proposed:
`beta.rs` stays here. The section "Corrections to the approved map" gives the reason.

### Features

| Feature | Today | Proposed owner | Forwarded by |
|-|-|-|-|
| `bevy` | derives on `DensityFunctionHolder` and `NoiseGeneratorSettings` | `density_function` | `density_router` |
| `fast` | `cfg` in `node/` and `program.rs`; `FAST_PROFILE` | `density` | `density_jit`, `density_router` |
| `eval-count` | `EvalCount` in `program.rs` | `density` | `density_router` |
| `jit` | the JIT modules | `density_router`, as an optional dependency on `density_jit` | the generator, as today |

### Ownership changes

`NoiseRouter` becomes the sole owner of its `Program`. `NoiseRouter::program`,
`NoiseRouter::aquifer` and `NoiseRouter::beta_noises` go, and so do the fields `aquifer`, `beta`
and `global_fluid`. `lava_state` keeps its accessor.

The names below are the maintainer's. What each type holds is proposed from the code.

- **`RouterBuilder`** replaces `build_router` and `build_router_with`. It wraps `Compiler`. A
  caller adds a root and gets its index, and gets the `CellBounds` of a root. The build gives the
  router and the `AquiferConfig`, or no config when the settings have no aquifer.
- **`ColumnSeeds`** holds `frontier`, `plane` and `owner` of `ColumnBoundScratch`: the seeded
  plane of a column bound and the router that filled it.
- **`IntervalMemo`** holds `values`, `stamps`, `stack`, `epoch`, `band` and `columns`: the interval
  of each node, stamped for each band.
- **`CellLattice`** is the lattice of the cell inputs of the final density: its volume, its width
  and its values. The router fills and pins it. The generator keeps its own choice of rows for
  the beard and its `LatticePlanes` cache, and uses this type.
- **`RouterScratch`** holds the `Workspace` of the program, the `ColumnSeeds`, the `IntervalMemo`,
  and the `JitScratch` behind `jit`. It replaces the field `Workspace::jit`.

The aquifer moves to `mcrs_minecraft_worldgen_generator`: `aquifer.rs`, `aquifer_cells.rs`,
`aquifer_memory.rs`, `fluid_status.rs` and `global_fluid.rs`. Only the aquifer reads
`GlobalFluid`. The generator makes it from `sea_level`, `default_fluid_state` and `lava_state`.

The generator makes its own `BetaTerrainNoises` from the world seed when the settings use the
legacy random source.

Each use of `NoiseRouter::program` outside the router gets a router method:

| Use | Places | Replacement |
|-|-|-|
| fill of a root | `surface` `eval.rs:302`, `1262`, `1484`, `1746`, `1949`; generator `lib.rs:687`, `777`; `aquifer.rs:210`, `560` | `NoiseRouter::fill_roots`, which exists |
| a noise sampler | `surface` `compile.rs:1180`, `eval.rs:813`, `1212`, `1235`; generator `surface.rs:147`, `304` | proposed: `NoiseRouter::sampler` |
| cell bounds of a root | `surface` `eval.rs:1345`, `1363`, `1412`, `1796` | proposed: the general form of `NoiseRouter::final_density_cell_bounds` |
| `CellBounds::new` of a root | `surface` `compile.rs:358` | `RouterBuilder` |

### Items that become public

The router and JIT crates call 13 items of the evaluator that are `pub(crate)` today:

- `Node::visit_inputs_mut`;
- `CELL_CORNERS`, `drops_offset`, `SeededPlan` and `Seed`;
- `Program::{with_roots, axes_of, gather, seeded_plan, fill_seeded, fill_gathered, cell_corners}`;
- `Workspace::pin_lattice`.

`Workspace::jit_scratch` goes with the field `Workspace::jit`.

The JIT crate calls these items of the emitter: `CellFrame`, `CellGeometry`, `CellLowering`,
`InputLayout`, `LoweredCell`, `JitCode`, `OptLevel`, `jit_module`, `GRADIENTS`, `LANES`,
`LaneEmitter`, `NodeGraph`, `Variation` and `resolve`. The router also uses `CellGeometry`.

The router calls these items of the JIT crate, which are `pub(crate)` today: `DensityJit` and its
methods `compile`, `kernels`, `block`, `cell` and `xz`; `BlockJit::fill`; `CellJit::{serves,
fill}`; `XzGather::nodes`; and `JitScratch`, which `RouterScratch` holds.

### Inlining across a crate

A function that a hot path calls across a crate gets `#[inline]`. Without it, rustc inlines a
non-generic function across a crate only when the function is very small. The release profile has
no LTO that does more.

- **Per node and cell:** `node_bounds` is generic, so the caller crate makes its body. It does
  not make the bodies of the callees. These callees get `#[inline]`: `affine_bounds`,
  `const_binary_bounds`, `piecewise_affine_bounds`, `interval_select_bounds`, `declared_leaf`,
  `gradient_over`, `round_range`, `unary_bounds`, `binary_bounds`, `range_choice_bounds` and
  `end_island::range`.
- **Per node and cell:** `GradientParams::eval_coordinates` gets `#[inline]`. `Program::node` and
  `Program::root_node` have it already.
- **Per element:** `DistanceMetric::compute` keeps `#[inline]` after its move.
- **Per column:** `NoiseRouter::sampler` gets `#[inline]`.
- **Per volume or cell of the JIT driver:** `CellGeometry::step` and `CellGeometry::row_y` get
  `#[inline]`. `Program::cell_corners` runs once for each block fill and does not get it.

A call for each volume, such as `Program::fill`, does not get `#[inline]`. The aquifer calls
`Program::fill` for one point (`aquifer.rs:210`, `560`). The author assumes that the plan of that
fill costs more than the call. The measurement tests this assumption.

### Build settings

- Each new crate gets a `[profile.dev.package]` entry with `opt-level = 3` and the `llvm`
  backend, like the entry at `Cargo.toml:428`. Without it, a dev build runs the evaluator at
  `opt-level = 0`.
- The release and bench profiles do not change. This RFD adds no LTO setting.
- A `codegen-units = 1` entry for one package comes only in its own commit, with a measurement.

### Caller impact

| Caller | Files | What changes |
|-|-|-|
| `mcrs_minecraft_game_registries`, `mcrs_minecraft_engine_registries` | 1 test each | imports from `density_function` |
| `mcrs_minecraft_worldgen_builtin` | 6 | imports from `density_function` only, and drops the evaluator |
| `mcrs_minecraft_worldgen_feature`, `mcrs_minecraft_worldgen_structure` | 2, 1 | imports from `density_function` only |
| `mcrs_minecraft_worldgen_surface` | 4 | `RouterBuilder`, router methods in place of `Program` |
| `mcrs_minecraft_worldgen` | 3 | `RouterBuilder`, imports from the router |
| `mcrs_minecraft_worldgen_generator` | 37 | gets the aquifer and the beta noises, uses `RouterScratch` and `CellLattice` |
| `mcrs_minecraft_vanilla_worldgen` | 3 | `AquiferCells` from the generator, `RouterScratch` |
| `mcrs_minecraft_server` | 1 test | `RouterBuilder`, imports |
| `worldgen_preview` | 2 | `RouterScratch`, imports |

The tools change too:

- `tools/mcrs_minecraft_update/src/owners.rs:7`, `271–272` and `386` name this crate as the owner
  of `minecraft:worldgen/density_function` and its type registry. They move to
  `density_function`. `keys.rs` writes `crate::proto::DensityFunctionHolder` from that entry, so
  the path changes with the move.
- `tools/mcrs_minecraft_update/src/fixtures.rs:268`, `346` and `359` write the vanilla fixtures
  into this crate. They move to the router crate with the tests that read them.
- `xtask/src/checks.rs:184` lists this crate in `NO_BEVY_PACKAGES`. Each new crate joins that list.
- `docs/crates.md:108` and `docs-site/src/content/docs/en/crates/overview.mdx:198`, `447`
  describe this crate. `docs/crates.md` is generated from the `description` of each crate:
  run `cargo run -p xtask -- crate-map`, and do not edit it. The site page gets a line for each
  new crate, and the `ru` page follows.
- `docs/registry-graph.md:79–81` names this crate as the owner of `worldgen/density_function`
  and `worldgen/noise_settings`. The owner becomes `density_function`.
- `docs/structures.md:502` names `src/compile.rs` of this crate. The path changes to the router
  crate.

The tests in `tests/it/` move with their subject. `aquifer.rs` goes to the generator, `jit.rs` to
the JIT crate, and the others to the router crate.

## Migration

Each commit builds and passes `cargo nextest run` for the crates that it touches.

1. **C1, inside the crate.** Split `program.rs` into `program`, `plan` and `top_surface`. Make
   `node/` flat. Make the fields of `ColumnBoundScratch` and `CellBounds` private, with
   `ColumnSeeds` and `IntervalMemo`. Add the `#[inline]` of the section "Inlining across a crate".
2. **C2, the data pack model.** Move the cold model to `mcrs_minecraft_worldgen_density_function`.
   Change `owners.rs` and the callers that read only the model.
3. **C3, the aquifer and the router accessors.** Move the aquifer to the generator. Add
   `RouterBuilder`, `NoiseRouter::sampler` and the general cell bound method. Remove
   `NoiseRouter::{program, aquifer, beta_noises}`.
4. **C4, the router.** Move the router files to `mcrs_minecraft_worldgen_density_router`. Add
   `RouterScratch` and `CellLattice`.
5. **C5, the JIT.** Move `density_jit`, `block_jit`, `cell_jit` and `jit_scratch` to
   `mcrs_minecraft_worldgen_density_jit`. `RouterScratch` takes the `JitScratch`.
6. **C6, the emitter.** Move the Cranelift lowering to `mcrs_minecraft_worldgen_density_jit_emit`.

The target after C6 is zero lines of this crate in the baseline. Nothing proves yet that the
split adds no line. `plan.rs` and `top_surface.rs` read the fields of `Program`, and another crate
fills the fields of `Seed`. So each commit runs `deslop-please` on each crate that it touches. The
section "Corrections to the approved map" gives the risk for the tangle.

## Measurement after the split

This is the follow-up work of item 2 of the determination. The "before" build is the parent of
C1. The "after" build is the commit after C6.

### Protocol

1. Use an idle machine. Run each "before" bench twice. The two runs agree within 1%.
2. Keep the "before" binaries in `target/bench-before`.
3. Run "before" and "after" in turn, five times each.
4. Do the steps for the JIT path and for the interpreter path.

### Commands

Make the "before" binaries in a second worktree at the parent of C1:

```sh
git worktree add ../density-before <C1>^
cd ../density-before && CARGO_TARGET_DIR=<repo>/target/bench-before cargo bench --no-run -p mcrs_minecraft_worldgen_generator -p mcrs_minecraft_server
```

Run each command below once in each tree, with the same `CRITERION_HOME`. In the "before" tree,
`generate_columns` takes `--save-baseline before`. In the "after" tree, it takes `--baseline
before`. The JIT path is the default of the generator.

```sh
cargo bench -p mcrs_minecraft_worldgen_generator --bench overworld_pipeline -- 8 845 0 9
cargo bench -p mcrs_minecraft_worldgen_generator --bench beta_chunks -- 32 1
cargo bench -p mcrs_minecraft_worldgen_generator --bench biome_matrix -- matrix 6 845 -128
cargo bench -p mcrs_minecraft_worldgen_generator --bench generate_columns -- --save-baseline before
cargo bench -p mcrs_minecraft_server --bench worldgen_throughput -- 16 845
```

For the interpreter path, add `--no-default-features --features bevy` to the generator benches.
`worldgen_throughput` gets `jit` through `mcrs_minecraft_vanilla_worldgen`, whose default feature
is `jit`. Run it on the JIT path only.
The workspace unifies features, so check that `jit` is off:

```sh
cargo tree -p mcrs_minecraft_worldgen_generator --no-default-features --features bevy -e features -i mcrs_minecraft_worldgen_density_router
```

### Acceptance

The split passes when each of these holds on both paths:

- No stage minimum of `overworld_pipeline` (`fill`, `biomes`, `surface`, `carve`, `pack`) is more
  than 2% worse.
- No `p50` or stage mean of `beta_chunks` is more than 2% worse.
- The `median` of `biome_matrix` is not more than 2% worse.
- The criterion estimate of `generate_columns` is not more than 2% worse.
- The `ms/column` of `worldgen_throughput` is not more than 2% worse.
- The lines `CHECK` and `BIOME_CHECK` of `overworld_pipeline` and the `checksum` lines of
  `generate_columns` are equal.

These checks do not depend on the load of the machine:

- `cargo nextest run` passes for the density crates, and the totals of `EvalCount` are equal.
- The list of out-of-line symbols of the density crates in a bench binary does not grow. Make it
  with `nm -C --defined-only <binary> | grep 'mcrs_minecraft_worldgen_density' | sort`. If it
  grows, read the code of the new symbol with `cargo asm`.

### Fallback

If the router crate causes the regression, `bounds.rs` moves up beside `cell.rs` and
`column_bound.rs`. `Program::gather` then takes the range of its sum node from its caller, which
is the only use of `node_bounds` in `program.rs` (`program.rs:308`). The evaluator then has 14
files, and the router crate has 16. The router crate then needs one more cut, which this RFD does
not choose.

## Corrections to the approved map

The code differs from the approved map in three points. Each resolution is proposed.

1. **The beta noises.** `compile.rs:2` and `compile.rs:1097–1120` read `BetaTerrainNoises` and
   `BetaClimateNoises` to make the noises `mcrs:beta/*`. So `beta.rs` cannot move above the
   crate of the compiler. Proposed: `beta.rs` stays in the router crate. Only the field
   `NoiseRouter::beta` goes, and the generator makes its own `BetaTerrainNoises`.
2. **The width of the router crate.** With `fluid_status`, `global_fluid` and `aquifer_config`
   in it, the router crate has 16 files. Only the aquifer reads `GlobalFluid`. Proposed:
   `fluid_status` and `global_fluid` move to the generator with the aquifer, and `aquifer_config`
   stays beside the compiler that fills it.
3. **The tangle.** The 17 items are one recursive type: a holder holds a function, and a function
   holds holders. Four flat files are still four modules, so a flat layout does not end the
   tangle by itself. Proposed: C2 runs `deslop-please` on the new crate. If the tangle stays, the
   items of the cycle go into `density_function.rs`, which then has about 1 360 lines.

## Options not chosen

- **A cut between the nodes and the program.** It gives seven crates, with the nodes below the
  program. The maintainer turned it down. The code gives two reasons:
  - Under a guard, the program calls a node fill once for each kept window (`program.rs:546–605`).
    A kept window can be one run of one column (`Window::column`, `window.rs:24`). The top
    surface fills its upper bound at one point for each column (`program.rs:791–792`). So a node
    fill can run for a few elements, and each such call crosses the crate.
  - `Spline::eval` is generic, so the program crate makes its instance. That instance calls the
    private helpers `find_interval_start` and `linear_extend` of `node/spline.rs` for each
    element. `#[inline]` on the two helpers removes this reason, but not the first.
- **No split.** It keeps the 16 findings, and each user builds the router and the evaluator to
  read a data pack.
- **A benchmark gate on each commit.** The maintainer turned it down in favour of one measurement
  after the split.
- **Thin LTO for the release and bench profiles.** The maintainer turned it down. The author adds
  a reason: it hides the cost of the cut from the bench. A user of the library builds with the
  default profile.

## Open questions

1. Does `beta.rs` stay in the router crate, or does `RouterBuilder` take the legacy noises from
   its caller? The second moves `beta.rs` to the generator and adds a parameter to the builder.
2. The aquifer adds five files to the generator `src/`, which has 37 entries and is already wide.
   Does the aquifer get its own crate between the router and the generator instead?
3. `CellLattice` exists in the generator today (`lib.rs:50`), with the beard and the
   `LatticePlanes` cache. Which part moves to the router crate, and does the generator type keep
   its name?
4. Does C2 end the tangle? The answer decides the file layout of `density_function`.
5. Are the six commits six pull requests? C3 and C4 change imports outside the `worldgen` group:
   in `mcrs_minecraft_vanilla_worldgen`, `mcrs_minecraft_server` and the registries crates.
6. The evaluator depends on `density_function` only for `Tiling` and `DistanceMetric`. That
   brings `mcrs_minecraft_block_predicate` and `mcrs_minecraft_dimension` into each build of the
   evaluator. `mcrs_minecraft_noise` already brings `serde`, `serde_json` and the registry crates.
   Do the two enums stay in the evaluator instead, with their serde derives?

## What would reopen this

- The measurement shows a regression above 2% that the fallback does not remove.
- The list of out-of-line symbols grows on a per-element function, and `#[inline]` does not
  remove it.
- A user needs the nodes without the program. That reopens the cut between the nodes and the
  program.

## Objections

A second agent that did not write this RFD read it and checked its claims against the code on
commit `afe6346df`. These are its strongest objections. Each has a proposed answer, or a note
that it stands. The tag **Owner decides** marks a choice that is not the agent's to make.

### What the experiments show

The reviewer applied parts of the split to a throwaway worktree and ran `deslop-please` 0.2.0
on it. Nothing in it compiled. Each run used the default features. These results are facts
about the lint, not about the build:

| Layout | Result |
|-|-|
| `proto/` as four sibling modules | the tangle stays, and a new `module-cycle` of `args`, `build`, `proto` and `spline` appears |
| `proto/`, `args` and `spline` in one module, `build` apart | the tangle stays, with 16 members in 2 modules |
| `proto/`, `args`, `spline` and `build` in one module of 1 329 lines | the tangle stays, with 16 members "all in" that module |
| evaluator, router, aquifer crate, JIT driver and emitter as separate crates, `program.rs` split in three | no new finding in any crate; the 13 field leaks keep their count under the new paths; `long-file` goes |

The last run with `--allow .deslop-please.allow` on the whole workspace gave 13 errors. Each was
a baseline leak under a new crate path, and 14 baseline lines were fixed. The run does not cover
the code of the router behind `jit`, or `density_function` as a crate of its own.
`deslop-please mcrs_minecraft_worldgen_density --all-features` on the real tree gives 17
findings: the 16 of the baseline and `field-leak Workspace::jit` (4 places), which
`RouterScratch` removes.

### Objections to the proposal

1. **The tangle does not end in one file.** `src/lint/tangles.rs` of `deslop-please` reports a
   tangle when its members are in more than one module, or when there are more than 7 of them
   (`HELD_IN_MIND`). The cycle has 16 or 17 members, so one file keeps the finding. Flat
   sibling files add a `module-cycle`. `xtask/src/debt.rs:266` (`growth`) counts findings per
   kind, so that commit fails the debt check. Item 3 of "Corrections to the approved map" does
   not hold. Proposed answer: put the cycle in one module, `density_function.rs`, about 1 330
   lines. The baseline line then changes its path and keeps its count. An end to the tangle
   needs a change of the types: the argument and spline structs become generic over the
   function type, so that they do not know `DensityFunctionHolder`. Nobody tested this. The
   recursion comes from the data pack format. **Owner decides**: keep the tangle with a stated
   reason, or make the generic change in its own item.
2. **C1 is not inside the crate.** The fields of `CellBounds` (`cell.rs:121–130`) and of
   `ColumnBoundScratch` (`column_bound.rs:457–467`) are private already. The leaks come
   through the accessors `CellBounds::inputs` and `CellBounds::wrappers` (`cell.rs:205`, `209`)
   and `NoiseRouter::cell_inputs` (`router.rs:484`). Five uses are outside the crate:
   `mcrs_minecraft_worldgen_surface` `eval.rs:1426`, `1432`, `1786`, and the generator
   `lib.rs:155` and `probe_lattice.rs:25`. The RFD names no replacement for them, so baseline
   lines 97–98 have no plan. Proposed answer: name one router method for each use, and let C1
   touch the surface crate and the generator. It stands until the RFD names the methods.
3. **The fallback makes a dependency cycle.** The emitter calls `node_bounds` too
   (`cell_lowering.rs:1`, `94`). If `bounds.rs` moves to the router crate, the emitter needs
   the router, and the router needs the emitter through the JIT. Proposed answer: the emitter
   reads the declared ranges that `Program` keeps (`program.rs:46`). Nobody checked that these
   ranges are equal to what `cell_lowering.rs:94` computes. The fallback must say so.
4. **C5 and C6 need interim features.** Before C5, the router crate calls `DensityJit` in
   `density`, so `density` keeps `jit` and the router forwards it. Between C5 and C6, the JIT
   crate calls the 14 emitter items in `density`, so they are `pub` behind `density/jit`. The
   other order is a cycle: the JIT, still in `density`, calls the emitter, which depends on
   `density`. The feature table gives only the end state. Proposed answer: merge C5 and C6 into
   one commit, or add the interim rows to the table.
5. **The evaluator keeps code behind `jit`.** `CELL_CORNERS` (`program.rs:24`), `with_roots`
   (`241`), `cell_corners` (`608`), `Workspace::jit_scratch` (`1449`) and `seed_of`
   (`column_bound.rs:227`) have `#[cfg(feature = "jit")]`. In the end state the evaluator has
   no `jit` feature. Proposed answer: the commit that moves the JIT removes these `cfg`
   attributes, and the items become public without a condition.
6. **Two `fast` features can disagree.** `block_jit.rs:26` and `cell_jit.rs:54` read
   `crate::FAST_PROFILE`, which is `cfg!(feature = "fast")` of `density` (`lib.rs:71`). If
   `density_jit` gets its own `fast`, the workspace can turn on `density/fast` and leave
   `density_jit/fast` off. Then the JIT and the interpreter use different noise. Proposed
   answer: the JIT and the router read `mcrs_minecraft_worldgen_density::FAST_PROFILE` and have
   no `fast` feature. The tests that move with `cfg(feature = "fast")` (`tests/it/main.rs:12`,
   `vanilla_parity.rs:19–21`) read the same constant.
7. **The router forwards `bevy` for nothing.** The router has no Bevy derive. Only
   `mcrs_minecraft_vanilla_worldgen` turns `bevy` on (`Cargo.toml:34`). Proposed answer: that
   crate turns on `density_function/bevy`, and the router has no `bevy` feature. The router
   tests turn on `eval-count` through a dev-dependency, as `Cargo.toml:39` does today.
8. **The interpreter path cannot be measured as written.** With
   `resolver.feature-unification = "workspace"` (`.cargo/config.toml`), the command of the
   section "Commands" still turns `jit` on. `cargo tree -p mcrs_minecraft_worldgen_generator
   --no-default-features --features bevy -e features -i mcrs_minecraft_worldgen_density` shows
   `feature "jit"` through `mcrs_minecraft_vanilla_worldgen feature "default"`. The same command
   with `cargo --config 'resolver.feature-unification="selected"'` shows only `feature "fast"`.
   Proposed answer: run each bench of both paths with that `--config`, in both trees. The check
   names `mcrs_minecraft_worldgen_density_router`, which does not exist in the "before" tree,
   so it names `mcrs_minecraft_worldgen_density` there.
9. **The measurement has no target.** `.cargo/config.toml` sets `-Zshare-generics=y` for
   `aarch64-apple-darwin` only, and for each profile. The lint baseline uses
   `x86_64-unknown-linux-gnu`. A crate on darwin can link to a generic instance of a crate below
   it and not inline it. The reviewer assumes that rustc copies each `#[inline]` instance into
   the caller and does not share it, but did not check this. **Owner decides**: the target of
   the acceptance, or both targets.
10. **The `#[inline]` list misses a per-column path.** `term_bound` (`column_bound.rs:479–487`)
    falls back to `Bounds::Declared`. It runs for each term node of each column:
    `band_is_air`, `column`, `eval`, `term_bound` (`column_bound.rs:257`, `326`, `366`). That
    path reaches `declared_leaf`, which calls `NoiseFunctionParams::range` (`node/noise.rs:64`)
    and `CompiledSpline::range` (`node/spline.rs:36`). The list has `end_island::range` but not
    these two. Proposed answer: add the two, or state why they are left out. `declared_leaf`
    also collects a `Vec` for each spline (`bounds.rs:193`). This is an allocation on a
    per-column path today, and the split does not change it.
11. **Kernels in the `data` layer.** `CLAUDE.md` puts kernels in the `rules` crates beside
    `data`. The evaluator, the JIT and the router are kernels. `crates/data/` cannot hold them
    and depend on nothing else: `mcrs_minecraft_worldgen_surface` (data) uses them
    (`compile.rs:15–20`, `eval.rs:17`), and `mcrs_minecraft_worldgen_builtin` and
    `mcrs_minecraft_worldgen_feature` (data) depend on the surface crate. The check in
    `xtask/src/layer_dependencies.rs:46–52` rejects a dependency from `data` on `rules`.
    Proposed answer: keep the four crates in `data` now. A later move changes only a directory
    and keeps each crate name. The split of the surface crate comes first. **Owner decides.**
12. **`rust-style` forbids a split by topic.** `.agents/skills/rust-style/SKILL.md:33–36` splits a
    crate "only when a dependency forces the split". Cranelift forces the JIT out, and the
    data pack users force the model out. Nothing forces the cut between the evaluator and the
    router, the cut between the emitter and the JIT driver, or an aquifer crate. Those cuts come
    from the limit of 15 entries. **Owner decides**: record that limit as a determination of
    this RFD that overrides the rule, as RFD 5 does in its determination 12.
13. **The RFD does not name the public paths.** `rust-style` allows one public path for each
    item and prefers private modules with re-exports at the root. The callers change their
    imports in each commit anyway, so the new crates can take that form at no extra cost. The
    key modules are the exception: `tools/mcrs_minecraft_update/src/keys.rs:378–381` requires
    `pub mod <name>_keys;` in `lib.rs`. `router_functions.rs` holds five primary items, and
    `rust-style` names a file after its primary item. Proposed answer:
    `noise_generator_settings.rs`.
14. **The update tool writes a literal path.** `owners.rs:272` holds
    `crate::proto::DensityFunctionHolder`, and the key files take the path from it. C2 changes
    the literal, `OWN_LISTS` (`owners.rs:7`) and the two owners, and runs
    `cargo run -p mcrs_minecraft_update` to write the key files. Nobody edits them by hand. The
    macro `resolve_as_is!` in `lib.rs:73` names `crate::router::NoiseGeneratorSettings` and
    moves with it.
15. **Fixtures in `src/`.** `src/beta/fixtures/` holds two JSON files that `beta.rs:170` and
    `224` read with `include_str!`. The RFD does not move them. Proposed answer: they go to
    `tests/fixtures/` of the crate that keeps `beta.rs`.
16. **Small items.** Each new crate needs an entry in `[workspace.dependencies]` with
    `default-features = false`, like `Cargo.toml:272`. `NO_BEVY_PACKAGES` is an array with a
    fixed length (`xtask/src/checks.rs:54`). An aquifer crate needs a `[profile.dev.package]`
    entry too, because it runs for each point. Each commit regenerates `.deslop-please.allow`
    with `cargo run -p xtask -- lint-baseline`, because the moved findings change their paths.
    Each commit message names `mcrs_minecraft_noise` as the dependency that needs `std`.

### Answers to the open questions

1. **`beta.rs`**: it stays in the router crate, as proposed. `compile.rs:1097–1120` builds the
   `mcrs:beta/*` noises from it at compile time. A builder parameter makes each caller of
   `RouterBuilder` carry a Beta concern. `beta.rs` needs only `noise` and `random`. The generator
   makes its `BetaTerrainNoises` once for each router, beside its plan of the dimension, and
   not in `apply_beta_surface` (generator `lib.rs:1181`), which runs for each chunk.
2. **Aquifer**: give it a crate, `mcrs_minecraft_worldgen_aquifer`, in `crates/rules/worldgen/`.
   It holds `lib`, `aquifer`, `aquifer_cells`, `aquifer_memory`, `fluid_status` and
   `global_fluid`, and depends on the router, the evaluator, `noise`, `numeric`, `chunk` and
   `glam`. Its users are the generator and `mcrs_minecraft_vanilla_worldgen`, so `rules` is
   allowed. Five files in the generator take its `src/` from 37 to 42 entries. The experiment
   above found no new finding for this crate. `FluidField` (generator `lib.rs:35`,
   `modern_carvers.rs:19`) is one more public name of it. **Owner decides**, because it is a
   new crate.
3. **`CellLattice`**: two types with one name for one concept is a defect. The generator type
   has `volume`, `cell`, `cell_rows`, `values` and `width` (`lib.rs:50–56`). `cell` and `width`
   come from the router (`cell_size`, `cell_inputs`). Proposed answer: the router type holds
   the volume and the values, and the router pins it by a move, in place of the copy in
   `Workspace::pin_lattice` (`program.rs:1496–1508`). The generator type holds a router
   `CellLattice` and `cell_rows`, and keeps the beard rows and `LatticePlanes`. It gets a new
   name. **Owner decides** the name.
4. **The tangle**: no. See objection 1.
5. **Pull requests**: one pull request for each commit, under one umbrella issue. `CLAUDE.md`
   asks for a split across more than one crate group. Here the lines outside the `worldgen`
   group are imports that the move forces, and a commit without them does not build. Each
   pull request deletes the old path of its move, so no migration stays open. Each body says
   why it touches other groups. **Owner decides**, because the rule says otherwise.
6. **`Tiling` and `DistanceMetric`**: they go to `density_function`, as proposed. The premise
   was wrong, and the text above is corrected. With
   `cargo --config 'resolver.feature-unification="selected"' tree -e normal --prefix none`,
   `mcrs_minecraft_noise` has 73 packages. `mcrs_minecraft_block_predicate` and
   `mcrs_minecraft_dimension` add 11: `mcrs_minecraft_biome`, `mcrs_minecraft_block`,
   `mcrs_minecraft_sound`, `mcrs_minecraft_value_provider`, `mcrs_molang`, the two crates
   themselves, `bitflags`, `cpufeatures`, `libc`, `rustc-hash` and `sha2`. Only
   `NoiseGeneratorSettings` needs them (`router.rs:20`, `144`). This cost does not reach a real
   user. A program comes only from the compiler, which reads the model, so each user of the
   evaluator has the model. The other way round, each data pack user builds the evaluator.
   `DistanceMetric::compute` and `length_squared` have `#[inline]` (`node/distance.rs:15`,
   `20`), so the move costs no call on the hot path.

## References

- `docs/rfd/0001-requests-for-discussion.md`: the process.
- `.deslop-please.allow`: the lint baseline.
- `docs/crates.md`: the list of crates.
