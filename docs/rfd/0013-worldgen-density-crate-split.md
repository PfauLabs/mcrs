# RFD 13: Split the density crate along its hot and cold paths

- Authors: andreypfau
- State: published
- Labels: worldgen, crate, performance
- Status: determination 6 is amended on 2026-12-13. Section "Amendment of determination 6"
  holds the change.
- Superseded in part: `EvalCount`, `Workspace::take_count`, the feature `eval-count` and
  `RouterBuild` do not exist. Only tests read the count, and the tests now read the slots of the
  workspace and the answer of the seeded path and of the kernels. Every caller gave the same
  `RouterBuild`, so the seed of the world is the whole `RouterKey`.

This RFD proposes to split `mcrs_minecraft_worldgen_density` into five crates and to move the
aquifer into a sixth crate of its own. The cut keeps the evaluator of a density program in one crate. Only one
per-element call crosses a crate boundary, and it has `#[inline]`. Read this RFD before you change
the density crate, the noise router, the aquifer or a caller of `NoiseRouter`.

The maintainer approved the crate map, the ownership changes and the order of the commits. The
text marks as "proposed" each detail that the code forced and that the maintainer did not state.
The author read the facts on commit `5cc46dea4`, and the revision after the objections on commit
`9ec946950`. The second review pass read the code on commit `11324a30c`. The author wrote the
answers to the second pass on commit `71028b3fd`. The third review pass read the code on commit
`91f8a0939`. The author wrote the answers to the third pass on commit `0803e7e69`. The fourth
review pass read the code on commit `6398df09c`. The author wrote the new ownership of the router
scratch on the same commit. The fifth review pass read the code on commit `834b6b782`, and the
author wrote the answers on the same commit. The trial of the module cycle of C1 ran on commit
`112527664`. The trials of C3 and of C4 ran on the commits that their sections name.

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
5. Give the aquifer its own crate, `mcrs_minecraft_worldgen_aquifer`, in `crates/rules/worldgen/`.
   It holds six files: `lib`, `aquifer`, `aquifer_cells`, `aquifer_memory`, `fluid_status` and
   `global_fluid`.
6. End the tangle of the data pack model with open recursion. The argument and spline structs
   take the child function as a type parameter, and the recursive type stays one type. Nobody has
   built this shape yet. If C2 cannot clear the tangle, the baseline line stays and the work
   stops for a new determination. Section "Amendment of determination 6" changes this
   determination.
7. For this RFD, a `src/` with more than 15 entries splits into crates. This overrides the rule of
   `rust-style` that a crate splits only when a dependency forces the split. It applies to the
   crates of this RFD only, and does not commit the generator to a split.
8. `CellLattice` fills its rows in bulk through `fill_rows`, pins them through `pin`, and gives
   the hull of one row to the chain bound. The JIT path fills the lattice through
   `CellLattice::fill_jit`, which runs the cell kernel over the values of the lattice. `fill_all`
   with a row check is not used. This answers objection 2 of the third review pass.
9. `ColumnSeeds` comes in C1, in `mcrs_minecraft_worldgen_density`, the crate that holds the
   router at that time. It is the one scratch of the column bound, and it replaces
   `ColumnBoundScratch`. C1 changes the generator and the tests to hold it, and the generator
   does not change its scratch twice. C4 moves `ColumnSeeds` to the router crate with the
   router. This answers objection 3 of the third review pass.

The fifth review pass moved each parameter list and each proposed detail out of determinations
8 and 9. The section "Ownership changes" holds them. The maintainer confirmed the two
determinations in this wording.

These decisions were taken by the coordinating agent under the standing rules of the
maintainer. They are not determinations of the maintainer:

- The evaluator, the JIT and the router stay in the `data` layer. `mcrs_minecraft_worldgen_surface`
  is a `data` crate and uses them, and a `data` crate cannot depend on a `rules` crate.
- `beta.rs` stays in the router crate. Its fixtures move to `tests/fixtures/` of that crate.
- The router type keeps the name `CellLattice`. The generator type gets the name `ChunkLattice`,
  because it is the lattice of one chunk with its choice of rows.
- The six commits are commits on one branch. No pull request comes from this RFD now.
- The interpreter benchmarks run with `--config 'resolver.feature-unification="selected"'`.
- The acceptance of the measurement uses the target `aarch64-apple-darwin`. The maintainer's
  machine has this target, and the measurement runs on it. The lint baseline keeps
  `x86_64-unknown-linux-gnu`, because the lint does not measure speed.
- No method gives the count of the cell inputs or of the wrappers. `CellBounds::input_count`,
  `CellBounds::wrapper_count` and `NoiseRouter::cell_input_count` are not added. The standing
  rule forbids a getter that exposes a field, and a count is such a getter. The router
  `CellLattice` of C4 owns the layout of the lattice, and `CellBounds` gets methods with
  behaviour. A fill method can take a scratch buffer that the caller owns. So C4, not C3,
  removes baseline lines 97–98. This answers open question 1 of the second review pass.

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

The five density crates are in `crates/data/worldgen/`, in the `data` layer. The aquifer crate is
in `crates/rules/worldgen/`, in the `rules` layer. Each crate stays `std`, because
`mcrs_minecraft_noise` is `std`.

| Crate | Path | Files of `src/` | Depends on |
|-|-|-|-|
| `mcrs_minecraft_worldgen_density_function` | cold | 13 | `noise`, `resource`, `registries`, `core`, `block_predicate`, `dimension`, `serde`, `serde_json`; `bevy_asset` and `bevy_reflect` behind `bevy` |
| `mcrs_minecraft_worldgen_density` | hot | 15 | `density_function`, `noise`, `numeric`, `random`, `glam`, `thiserror` |
| `mcrs_minecraft_worldgen_density_jit_emit` | cold | 15 | `density`, `noise`, `glam`, the five Cranelift crates |
| `mcrs_minecraft_worldgen_density_jit` | cold build, hot run | 5 | `density_jit_emit`, `density`, `noise`, `glam`, Cranelift |
| `mcrs_minecraft_worldgen_density_router` | hot, per volume | 15 | `density`, `density_function`, `chunk`, `noise`, `numeric`, `random`, `resource`, `glam`, `tracing`, `thiserror`; `density_jit` and `density_jit_emit` behind `jit` |
| `mcrs_minecraft_worldgen_aquifer` | hot, per point | 6 | `density_router`, `density`, `noise`, `numeric`, `chunk`, `glam` |

The crate names in the column "Depends on" drop the prefix `mcrs_minecraft_` and
`mcrs_minecraft_worldgen_`.

`mcrs_minecraft_worldgen_density_function` holds the data pack model:

- `density_function.rs`, `args.rs`, `build.rs`, `settings.rs` and `spline.rs` from `proto/`;
- `density_function_keys.rs`, `density_function_type_keys.rs` and `registry_keys.rs`;
- `noise_settings.rs`;
- `tiling.rs` with `Tiling` from `node/gradient.rs`, and `distance_metric.rs` with
  `DistanceMetric` from `node/distance.rs`;
- `noise_generator_settings.rs` with `router.rs:30–169`: the root names and indices,
  `RouterFunctions`, `Aquifers`, `DebugFunction`, `SpawnTargetPoint` and
  `NoiseGeneratorSettings`. Proposed: the file takes the name of its primary item;
- `lib.rs`.

The nodes need `Tiling` and `DistanceMetric`, so the hot crate depends on the cold model. It needs
no other item of it. `DistanceMetric::compute` runs for each element and keeps its `#[inline]`.

`mcrs_minecraft_worldgen_density` keeps its name and holds the evaluator in exactly 15 files:
`lib`, `density_node`, `noise_node`, `gradient`, `spline`, `distance`, `end_island`, `bounds`,
`branch`, `cell_interpolation`, `window`, `program_error`, `program`, `lattice` and
`top_surface_inputs`. `node/` becomes flat, and `node/noise.rs` becomes `noise_node.rs`.

`program.rs` splits by owner in three files. A type is in the file of the code that works on
its fields. The two new files are leaves: they name neither `Program` nor `Workspace`, and
`program.rs` calls them.

- `lattice.rs` gets `Lattice`, `is_lattice_volume`, `lattice_volume` and `CELL_CORNERS`
  (`program.rs:24–34`, `110–127`, `1297–1305`, `1318–1337`). The fields of `Lattice` become
  private to this file. `Lattice` gets four methods, and each one is code that reads the
  fields from `program.rs` today:
  - `refill(volume, axes, cell_xz, cell_y, fill)` does nothing when a pinned lattice covers
    the volume. In each other case it resets the lattice and gives its grid and its values to
    the closure `fill`, as `CellLattice::fill_rows` does (`program.rs:669–685`). No caller
    gets the values back.
  - `pin(volume, values)` copies the values of a caller (`program.rs:1503–1507`).
  - `fill(out, ext, cell_xz, cell_y)` is the arm `Interpolated` of `Program::eval`
    (`program.rs:1166–1198`).
  - `corners(min)` gives the eight corners of one cell, or `None` for a lattice without
    interpolation, behind `jit` (`program.rs:627–644`).
- `top_surface_inputs.rs` gets `hoist_top_surface_inputs` and `xz_frontier`
  (`program.rs:1206–1252`). They read nodes and axes only. `Program::assemble` calls
  `hoist_top_surface_inputs`.
- `program.rs` keeps `Program`, `Plan`, `SeededPlan`, `Seed`, `Descent`, `Workspace` and
  `EvalCount`, and `Gather` comes here. The work on the fields of `Plan` and of `Descent`
  moves to these types:
  - `Plan` gets `prepare` from `Workspace::prepare`, and `fill_lattices`, `write_seed` and
    `run_steps` from `Program`. `Plan::run` sets the window of the whole volume and runs each
    step. After the change, only `impl Plan` reads a field of `Plan`.
  - `Descent` gets `fill` from `Program::fill_top_surface` and `find` from
    `Program::find_top_surface`. `Program::eval` makes the `Descent` from the node and calls
    `fill`. After the change, only `Descent::find` reads a field of `Descent`.
  - `Program::descent_of` stays a method of `Program`, because it reads the table
    `descent_of` of `Program`.
  - `seed_origin` stays a private function beside `Program::fill_seeded`, its one caller. It
    compares two grids and reads no field.
  - `fill_gap` and `other_slot` stay private functions. `Program::apply_fallback` calls both,
    and `Program::eval` calls `other_slot`. `apply_fallback` is the work of a guard, not of
    the top surface, so it stays with `run_steps`.

`plan.rs` and `top_surface.rs` of the earlier text do not come. The fill is one recursion:
`fill_node` runs a plan, a plan step evaluates a node, and the nodes `Slice`, `FindTopSurface`
and `Interpolated` call `fill_node` or `fill_seeded` for a nested volume. Each function of
this recursion names `Program` and `Workspace`, and these two types know each other. The
lint places a circle in the home of each member and in the module of each reference
between the members. So one such function in a second file gives a `module-cycle` and a
`tangle`. A trial of the earlier list gave both: a `module-cycle` of `plan`, `program` and
`top_surface`, and a `tangle` of `Program` and `Workspace`.

These shapes were examined and rejected:

- `Plan` in a file of its own, below `Program`. The step loop, the lattice fill and the seed
  write stay in `program.rs`, so `Plan` needs a getter for `steps`, `order`, `lattice` and
  `given`, or fields that are `pub(crate)`. Each of the two hides a read of a field.
- A type for the three slot fields of `Plan`. Its layout method needs `order` and `given` of
  the `Plan` again, so the type only packs fields.
- A callback or a host trait that gives the nested fill to a lower file. The dependency stays
  and only its name goes.

The trial of this split ran on the real crate at `217ea01fc`:

| Command | Result |
|-|-|
| `wc -l src/program.rs src/lattice.rs src/top_surface_inputs.rs` | 1 929, 145 and 50 lines; `program.rs` had 2 080 |
| `deslop-please --lang rust --target x86_64-unknown-linux-gnu --update-allow <file>` at the root, before and after | 174 lines before, 173 after; the one difference is that `long-file` `src/program.rs` goes |
| the same with `--all-features` | 182 lines before, 181 after; the same one difference |
| `cargo check -p mcrs_minecraft_worldgen_density --tests --all-features` | builds |
| the same with `--config 'resolver.feature-unification="selected"'` in place of `--all-features` | builds without `jit` |
| `RUSTC_WORKSPACE_WRAPPER=<driver> cargo check -p mcrs_minecraft_worldgen_density --all-targets --locked --config 'build.warnings="deny"'`, with and without `--all-features` | no diagnostic |
| `cargo nextest run -p mcrs_minecraft_worldgen_density --all-features` | 112 tests, 112 passed |
| `cargo nextest run -p mcrs_minecraft_worldgen_density --config 'resolver.feature-unification="selected"'` | 110 tests, 110 passed |
| control: a method of `Lattice` that gives `&mut` of its values, called in `program.rs` | `field-leak` `Lattice::values`: 1 place in 1 module |
| control: `refill` gives the values back in an `Option`, and the caller changes them | no finding |
| control: the lint driver without the expectation on `Descent::find` | the error "8 parameters that are not system parameters (at most 7)" |

The trial has these limits:

- The lint can judge `Lattice`, and the first control shows it. The second control shows a
  limit: the lint does not see a field that a method gives back inside an `Option`. So
  `refill` gives the values to a closure and gives nothing back.
- The lint cannot judge `Plan` and `Descent`. Each of them names `Program`, and `Program`
  holds or makes each of them, so they are in one circle with `Program` and `Workspace`. By
  the rule of the lint, the members of a circle can read the fields of each other. This
  follows from the rule, not from a run. A search of `program.rs` found no read of a field of
  `Plan` outside `impl Plan`, and none of a field of `Descent` outside `Descent::find`.
  Review keeps this rule.
- `Descent::find` keeps the expectation `mcrs::too_many_arguments` that
  `Program::find_top_surface` has today. It has eight parameters with `self`, before and
  after. The count in `.lint-expectations` does not change.
- `program.rs` has 71 lines below the limit of 2 000. The trial has neither `Gather` nor
  the corner buffer in `Workspace`. C1 counts the lines again after it adds them. If the
  count passes the limit, `Gather` goes to a file of its own: the control of the fifth pass
  gave no finding for that shape.

The split does not depend on the two other changes of C1 in this crate, and they do not
depend on it:

- The node flattening changes three import lines of `program.rs`: line 5 and the two lines
  of its test module that name `node::distance` and `node::gradient`. `lattice.rs` and
  `top_surface_inputs.rs` import no node module.
- `ColumnSeeds` reads `Seed`, `SeededPlan` and `Program::fill_seeded` through
  `crate::program`. They keep their file, their names and their parameters. So
  `column_bound.rs` does not change in the split. In the split, `block_jit.rs` changes one
  import line, for `CELL_CORNERS`.

The split and the node flattening change the import block of `program.rs`, so the second of
the two changes resolves one conflict of one line there.

`mcrs_minecraft_worldgen_density_jit_emit` holds the Cranelift lowering: `cell_emitter`,
`cell_frame`, `cell_geometry`, `cell_group`, `cell_lowering`, `cell_plan`, `jit_code`,
`lane_emitter`, `node_graph`, `noise_plane`, `octave_kernel`, `pointwise`, `skip_guard` and
`y_octave_table`, with `lib`.

`mcrs_minecraft_worldgen_density_jit` holds `block_jit`, `cell_jit`, `cell_kernel` and
`jit_scratch`, with `lib`.

### Public names of each crate

| Crate | Public names |
|-|-|
| `density_function` | `DensityFunctionHolder`, `ProtoDensityFunction` and its argument structs, `ProtoSpline`, `ValueRange`, `Either`, `Df`, `Functions`, `MAX_REASONABLE_NOISE_VALUE`, `NoiseSettings`, `Tiling`, `DistanceMetric`, `RouterFunctions`, `Aquifers`, `DebugFunction`, `NoiseGeneratorSettings`, the root indices, the key modules |
| `density` | `Node`, `NodeId`, `Program`, `Workspace`, `EvalCount`, `ProgramError`, `ScheduleError`, `Bounds`, `node_bounds`, the parameter types of the nodes, `SamplerId`, and the 13 items of the section "Items that become public" |
| `density_jit_emit` | the 14 items of the section "Items that become public" |
| `density_jit` | `CellJit`, `BlockJit`, `JitScratch` |
| `density_router` | `NoiseRouter`, `RouterBuilder`, `RouterBlocks`, `RouterKey`, `RouterBuild`, `CompileError`, `CellBounds`, `CellLattice`, `ColumnSeeds`, `JitKernels`, `NoiseTerrain`, `AquiferConfig`, `BetaTerrainNoises`, `BetaClimateNoises`, `CELL_BOUNDS_SLACK`, `sampled_range` |

`mcrs_minecraft_worldgen_aquifer` has `AquiferCells`, `AquiferMemory`, `FluidStatus`,
`FluidField`, `WAY_BELOW_MIN_Y` and `point_barrier`. `GlobalFluid` is `pub(crate)` there,
because only `FluidField` makes one.

Proposed: each new crate keeps its modules private and re-exports its public names at the root,
so each item has one public path. The key modules are the exception:
`tools/mcrs_minecraft_update/src/keys.rs:378–381` requires `pub mod <name>_keys;` in `lib.rs`.

`mcrs_minecraft_worldgen_density_router` holds `lib`, `router`, `router_builder`,
`noise_terrain`, `compile`, `router_key`, `cell`, `cell_lattice`,
`column_bound`, `column_seeds`, `interval_memo`, `jit_kernels`, `aquifer_config` and `beta`:
14 files. C4 deletes `row_count_error.rs`, because no fill gives a `RowCountError` when the
lattice sizes its own values. `climate_plan.rs` does
not come here, because C1 deletes it. `beta.rs` stays
here, by the decision above. The section "Corrections to the approved map" gives the reason.
`jit_kernels.rs` holds `JitKernels`, the result of `NoiseRouter::compile_jit`, behind `jit`.

### Features

This table gives the state after C6. Each feature is proposed.

| Feature | Today | Owner | Who turns it on |
|-|-|-|-|
| `bevy` | derives on `DensityFunctionHolder` and `NoiseGeneratorSettings` | `density_function` | `mcrs_minecraft_vanilla_worldgen`, as `density_function/bevy`. No other crate forwards it. |
| `fast` | `cfg` in `node/` and `program.rs`; `FAST_PROFILE` | `density` | `mcrs_minecraft_worldgen`, `mcrs_minecraft_worldgen_surface` and `mcrs_minecraft_worldgen_feature`, as today |
| `eval-count` | `EvalCount` in `program.rs` | `density` | the tests of the router crate, through a dev-dependency, as `Cargo.toml:39` does today |
| `jit` | the JIT modules | `density_router`, as an optional dependency on `density_jit` | the generator, as `density_router/jit` in place of `Cargo.toml:69` |

The router, the JIT and the emitter have no `bevy` and no `fast` feature. `block_jit.rs:26` and
`cell_jit.rs:54` read `mcrs_minecraft_worldgen_density::FAST_PROFILE`, and so do the tests that
move with a `cfg(feature = "fast")` (`tests/it/main.rs:12`, `vanilla_parity.rs:19–21`). Thus the
JIT and the interpreter always use the same noise.

`tests/it/jit.rs` stays in the router crate. Its gate becomes `cfg(feature = "jit")` of the
router crate, and the test reads `FAST_PROFILE` in place of `feature = "fast"`. When
`FAST_PROFILE` is false, no kernel compiles (`block_jit.rs:26`, `cell_jit.rs:54`). Then the test
checks that `compile_jit` gives no kernel, and that each fill is still equal to the interpreter.
The test does not return early, so it never passes without a check.

The interim states before the end:

| After | `density/jit` | `density_router/jit` | `density_jit` |
|-|-|-|-|
| C1 to C3 | the JIT modules, as today | does not exist | does not exist |
| C4 | the JIT modules; the JIT items that the router calls (section "Items that become public") and `CellGeometry` become `pub` behind it | turns on `density/jit` | does not exist |
| C5 | the 14 emitter items only, which are `pub` behind it | turns on `dep:density_jit` and `density/jit`, for `CellGeometry` | depends on `density` with `jit` |
| C6 | does not exist | turns on `dep:density_jit` and `dep:density_jit_emit`, for `CellGeometry` | depends on `density_jit_emit` and on `density` without features |

The `bevy` feature moves in C2, with the derives. C2 changes
`mcrs_minecraft_vanilla_worldgen/Cargo.toml:34` to turn on `density_function/bevy`, and `density`
has no `bevy` feature after C2.

The generator changes `Cargo.toml:69` in C4. These evaluator items lose
`#[cfg(feature = "jit")]` in C5 and become public without a condition: `Program::with_roots`
(`program.rs:241`) and `Program::cell_corners` (`608`). `CELL_CORNERS` (`program.rs:24`) moves
to `lattice.rs` in C1. It loses its condition in C5 too and stays private, because only
`Lattice::corners` reads it then.
`Workspace::jit_scratch` (`1449`) is deleted in C4 with the field `Workspace::jit`, because
`CellLattice` owns the `JitScratch` from C4. `seed_of` (`column_bound.rs:227`) becomes
`ColumnBound::copy_row` and `ColumnSeeds::copy_row` in C1 and keeps its condition. Both move to
the router in C4, behind `density_router/jit`.
Only the JIT path uses `Gather::position`, `Gather::iter` and the corner buffer of `Workspace`, so
each of these items keeps `#[cfg(feature = "jit")]` until C5.

### Ownership changes

`NoiseRouter` becomes the sole owner of its `Program`. `NoiseRouter::program`,
`NoiseRouter::aquifer` and `NoiseRouter::beta_noises` go, and so do the fields `aquifer`, `beta`
and `global_fluid`. `lava_state` keeps its accessor. The `AquiferConfig` and the
`BetaTerrainNoises` go to the `NoiseTerrain` that the build gives. No type holds a
`GlobalFluid` between two fills. The section "The router build and the aquifer state of C3"
gives the reasons and the trial.

The names below are the maintainer's, except `ChunkLattice`, which is a decision under the
standing rules. What each type holds is proposed from the code.

- **`RouterBuilder`** replaces `build_router` and `build_router_with`. It holds the `Compiler`,
  the roots, the settings, the seed and the `RouterBuild`. Proposed, under
  the rule "one way to do one thing": `RouterBuilder` is the only way to build a router. In C3,
  `Compiler`, `NoiseRouter::new` and `CellBounds::new` become `pub(crate)`. Its methods:
  - `new(settings, registry, noises, seed, build)` adds the roots of the settings and
    gives a `Result` with the builder. The parameters are those of `build_router` today,
    without the `RouterBlocks`;
  - `add_root(holder)` compiles a function, adds it as a root and gives the index of the root
    as a `Result<usize, CompileError>`. It replaces the pair of `Compiler::compile` and a push
    in the surface crate (`compile.rs:744–746`);
  - `noise_sampler(holder)`, `hashed_random(name)` and `positional_random()` give what the
    surface crate takes from `Compiler` today (`compile.rs:444`, `720`, `734`, `760`);
  - `build(blocks)` takes the builder by value and the `RouterBlocks`. It adds the six roots
    of the aquifer when the settings have one, makes the `Program` and gives a
    `Result<NoiseTerrain, CompileError>`. No step of the compile reads a block, so the builder
    does not hold the `RouterBlocks`. A caller that finds the default block during the compile
    gives it here, and the router gets each block one time.

  The builder gives no `CellBounds`. `CellBounds::new` reads the `Program`, and only `build`
  makes the `Program`, after it removes the nodes that no root reads. So the bounds of a root
  come from the router after the build: `NoiseRouter::root_cell_bounds`.
- **`NoiseTerrain`** is what `RouterBuilder::build` gives. It is a record in
  `noise_terrain.rs`: each field is public, and it has no method.
  - `router: NoiseRouter`;
  - `aquifer: Option<AquiferConfig>`, with no config when the settings have no aquifer;
  - `beta: Option<BetaTerrainNoises>`, with the noises when the settings use the legacy random
    source. The build makes them from the seed, as `NoiseRouter::new` does today.

  A user that needs only the router takes the field `router`. A user that fills fluid or the
  Beta surface keeps the `NoiseTerrain` whole and lends it.
- **`NoiseRouter`** gets three methods in C3, and `NoiseRouter::new` loses the parameter
  `aquifer`:
  - `root_cell_bounds(root: usize) -> CellBounds` gives the cell bounds of a root. An index
    outside the program reads node 0, as `fill_roots` does. It replaces `CellBounds::new` in
    the surface crate (`compile.rs:358`);
  - `cell_bounds_of(bounds, corners, min, max, terms) -> Option<Interval>` is the general
    form of `final_density_cell_bounds`, for bounds that the caller holds;
  - `sampler(sampler: SamplerId) -> Option<&NoiseStack<Octave>>` gives a noise sampler of the
    program.
- **`ColumnBound`** is the plan of the column bound of one router. The router holds it and
  lends it by `&self` to each thread, so it owns no buffer. Proposed: it holds the `RouterKey`
  of its router, the target, the `Gather` of the frontier, the seeded plans and one `Lifetime`
  for each node. The `Gather` owns the frontier, so the field `frontier` goes. The `Lifetime`
  slice replaces the fields `terms` and `fixed`.

  `ColumnBound::new` keeps the enum `Term` as a private type of the build
  (`column_bound.rs:12–19`). The pass that makes the frontier also makes the lifetimes:

  | `Term` | `Lifetime` |
  |-|-|
  | `Fixed` | `Fixed` with the bound of the node |
  | `Exact`, in the frontier | `Seeded(k)`, where `k` is the index of the node in the frontier |
  | `Exact`, outside the frontier | `Fixed(Interval::NAI)` |
  | `Unused` | `Fixed(Interval::NAI)` |
  | `Banded` | `Band` |
  | `Varying` | `Evaluation` |

  So only a frontier node is seeded. A node of the last two `Fixed` rows holds no interval,
  as today: `first_air_row` copies `fixed` into the values, and `fixed` holds
  `Interval::NAI` for such a node (`column_bound.rs:52`, `154–155`). `new` makes the gather
  before the seeded plans, because `Program::seeded_plan` takes the `Gather`. The gather adds
  its nodes above each input, so no plan of an input reads them.

  `ColumnBound` is the only caller of `ColumnSeeds`, and it gives its key to each call. So the
  router gives no key and reads no part of the scratch. Its methods:
  - `first_air_row(program, cells, ws, lattice, hint, seeds)` fills the seeds and runs the
    search over the bands, as today (`column_bound.rs:130–199`);
  - `fill_inputs(program, ws, seeds, lattice)` gives its key and its seeded plans to
    `ColumnSeeds::fill_inputs`. Until C4, the last parameter is `volume` and `out: &mut [f32]`;
  - `copy_row(seeds, node, volume, row)`, behind `jit`, finds the node through
    `Gather::position` and calls `ColumnSeeds::copy_row`. It replaces `seed_of`.

  `fill_inputs` and `copy_row` add only the key, the seeded plans and the frontier index to
  the call. The other shape gives the `ColumnBound` to `ColumnSeeds` as a plan. The fifth
  review pass tried it in a copy of the skeleton, and the lint reports a `module-cycle` and a
  `tangle` of `column_bound` and `column_seeds`. So the two methods stay on `ColumnBound`, and
  each edge between the two modules goes from `column_bound` to `column_seeds`.

  The private method `column` takes the index of the column in the plane and the two corners of
  the band. It has `self` and five parameters, so C1 removes its `expect` of
  `mcrs::too_many_arguments` (`column_bound.rs:293–299`).
- **`ColumnSeeds`** is the scratch of the column bound, and the only public scratch type of the
  router. The caller owns one for each thread. It replaces `ColumnBoundScratch`.

  It holds one chain of state: the key of the router that filled it, the plane, the frontier
  values of each column, the bound of each column in the current band, and the `IntervalMemo`.
  Each link is valid only for the link before it, so one type owns the chain. The
  `IntervalMemo` is a private field. Proposed: these methods are `pub(crate)`, and
  `ColumnBound` reads and writes no field of the type:
  - `fill(key, program, ws, plane, gather)` sets the owner and the plane, and sizes the column
    bounds. It sizes the frontier values through `Gather::reset_rows` and fills them through
    `Program::fill_gathered` (`column_bound.rs:147–153`, `158–159`). `gather` is an `Option<&Gather>`: without one, the
    values are empty and the scratch has no plane. `fill` starts a new band in the memo, so no
    value of an earlier fill is valid after it. `bind` goes;
  - `next_band` clears the column bounds and starts a new band in the memo
    (`column_bound.rs:250–252`);
  - `column(at, target, lifetimes, next_input, bound)` gives the bound of one column
    (`column_bound.rs:311–328`). It gives the bound that it holds for the band. Without one, it
    gives a `SeedColumn` of that column and the walk to `IntervalMemo::evaluate`, and it
    keeps the result. `next_input` and `bound` are closures (`impl Fn`) of `ColumnBound`. The
    method has `self` and five parameters;
  - `fill_inputs(key, program, ws, seeded, lattice)` fills the seeded plans from the plane,
    through `CellLattice::fill_rows` (`column_bound.rs:208–223`). It gives `false` when the key
    is not the owner. Until C4, it takes `volume` and `out: &mut [f32]` in place of the lattice,
    and it checks the row count, as today;
  - `copy_row(key, k, volume, row)`, behind `jit`, copies the frontier row `k` over the columns
    of a volume. It gives `None` when the key is not the owner, when the plane does not cover
    the volume, or for a `NaN`. It replaces the plane arithmetic of `seed_jit_xz`
    (`router.rs:399–433`).

  No method gives out a field. `serves` goes, because each read takes the key and checks the
  owner. A user makes a `ColumnSeeds` only through `Default`, which allocates nothing.
- **`IntervalMemo`** holds `values`, `stamps`, `stack`, `epoch` and `band`: the interval of each
  node, stamped for each band. It is `pub(crate)`, and only `ColumnSeeds` holds one.
  `interval_memo.rs` defines the enum `Lifetime` of a node: `Fixed` with its interval,
  `Seeded` with the index of the node in the frontier, `Band`, or `Evaluation`. It also defines
  `SeedColumn`, a read view of the frontier values of one column. `ColumnSeeds::column` makes
  the view from its values, the count of columns and the index of the column. The view has no
  type parameter, and it is not a `&dyn`. Proposed: the memo has two methods:
  - `next_band` starts a new band;
  - `evaluate(target, lifetimes, seeds, next_input, bound)` gives `None` when the `SeedColumn`
    holds a `NaN`. Then it sizes its buffers for the nodes, starts a new epoch and runs the
    stack walk of `ColumnBound::eval` (`column_bound.rs:338–371`). The memo owns the test that
    a node is done, because that test reads the lifetime of the node, its stamp, and the epoch
    or the band.

  The memo holds no value of a seeded node. The test that a node is done reads the seed of a
  `Seeded(k)` node from the `SeedColumn`, as an exact interval. That read never gives "not
  done": a view without the seed `k` gives `Interval::NAI`. So the loop that copies each seed
  into the values goes (`column_bound.rs:317–323`), and only its `NaN` check stays, as a read
  before the walk.

  `reset`, `column` and `seed` of the earlier revision go. A fixed node carries its interval in
  its `Lifetime`, so the memo copies no fixed intervals. The memo needs no reset between two
  columns or two routers. Each band and each evaluation starts above each earlier stamp, so
  no `Band` or `Evaluation` node reads an old value. A `Fixed` or `Seeded` node reads no slot
  of the memo.

  `next_input` gives the next input of a node that is not done, or `None` when its inputs are
  done. It holds the arm choice of `RangeChoice` and `IntervalSelect`
  (`column_bound.rs:405–452`). `bound` gives the bound of one node.

  Both closures read the intervals of the inputs through `DoneIntervals`, a read view that
  `interval_memo.rs` defines. Its one method gives the interval of a node that is done, or
  `None`. The view borrows the memo, the lifetimes and the `SeedColumn`. It has no type
  parameter, and it is not a `&dyn`.

  `interval_memo.rs` names no item of `column_seeds.rs` or `column_bound.rs`. So each edge goes
  one way: from `column_bound` to `column_seeds`, and from `column_seeds` to `interval_memo`.
- **`CellBounds`** loses `inputs` and `wrappers` in C4. Proposed: these methods move into it.
  Each is in `cell.rs` and names no item of `column_bound.rs`. So the edge from `column_bound`
  to `cell` stays the only edge between the two modules. The methods that take a `Program` are
  `pub(crate)`, so a user fills and pins only through the `NoiseRouter` methods.
  - `seeded_plans(program, frontier)` makes one `SeededPlan` for each input. `frontier` is the
    `Gather` of the frontier. `ColumnBound::new` takes the `CellBounds` in place of the inputs
    and calls it. This replaces `router.rs:212`.
  - `reset_lattice(lattice, volume)` sets the volume and the width of a `CellLattice` and sizes
    its values. It allocates only when the lattice grows. It is the only method that sizes a
    lattice.
  - `fill_inputs(program, ws, lattice)` fills a `CellLattice` with the interpreter, one input
    for each row, through `CellLattice::fill_rows`. It does not reset the lattice: the
    `NoiseRouter` method that takes the volume resets it one time, before the first fill path.
    This replaces `router.rs:329`.
  - `compile_jit(program, geometry)`, behind `jit`, gives its inputs to `CellJit::compile`.
    This replaces `router.rs:343`.
  - `pin(program, ws, lattice)` gives the cell of each wrapper to `CellLattice::pin`. This
    replaces `router.rs:469` and `472`.
  - `chain_bound(program, lattice, at, min, max)` takes a `CellLattice` in place of the values
    and their grid. It reads the hull of the chain row through `CellLattice::row_hull`.
    `NoiseRouter::final_density_chain_bound` (`router.rs:493`) changes the same
    way. Its callers are generator `lib.rs:317` and `tests/it/column_bound.rs:65`.
  - `same_inputs(other)` compares the inputs of two bounds. It is public.
  - `unbounded_corners(corners)`, which is public, clears a buffer of the caller and fills one
    `Interval::INFINITE` for each wrapper.
- **`CellLattice`** is the lattice of the cell inputs of a root: its volume, its width and its
  values. Proposed: behind `jit`, it also owns the `JitScratch` of the cell kernel that fills
  it. Each buffer of the `JitScratch` holds its data for each column of the lattice, so the
  lattice is the owner. A lattice that no kernel fills, such as a vein, keeps an empty
  `JitScratch`. The generator has two lattices that a kernel fills for each thread, and the
  probe has one. Until C4, the `JitScratch` stays in `Workspace::jit`, because the
  `CellLattice` comes in C4. Until then `program.rs` names `jit_scratch.rs`, so the
  `JitScratch` names no item of the evaluator and no kernel. The item `JitScratch` below gives
  its state in C1 to C3.

  The width is a private field that `CellBounds::reset_lattice` sets. Proposed: the router
  pins it by a copy, through `Workspace::pin_lattice` (`program.rs:1496–1508`). That method
  copies into the buffer of the slot and allocates nothing in a steady state. The three callers
  keep their lattice after the pin, so a move needs a second step that gives the buffer back.
  The surface veins, `ProbeLattice` and the generator use this one path. Proposed: these
  methods own the arithmetic of the lattice layout, `k * volume.len() + index`:
  - `lend(x, z, column, stride, rows)` copies the first `rows` rows of each input from a cached
    column with the given stride. This replaces generator `lib.rs:100–115` and `place` of
    `probe_lattice.rs`. `LatticePlanes` keeps the row count of each column beside its values,
    because the generator knows it when it puts the column (`lib.rs:284–295`). So the hint of
    `lib.rs:155–160` and `lend` read that count, and no code divides by the width;
  - `copy_column(x, z, out)` clears a buffer of the caller and copies one column of each input
    into it. This replaces generator `lib.rs:284–295`;
  - `copy_block(block, origin)` copies a smaller lattice into this one at an origin. This
    replaces generator `lib.rs:403–415`;
  - `corner_bounds(at, corners)`, `region_bounds(first, last, corners)` and
    `sampled_bounds(at, cell, corners)` clear a buffer of the caller and fill one bound for each
    input. They replace the free functions of the same names (`cell.rs:49–110`), which take the
    values and their grid. Their callers are generator `lib.rs:322`, `336` and `480`,
    `tests/carving/cell_census.rs:174`, and surface `eval.rs:1336`, `1354` and `1402`. The free
    functions leave the public names of the router crate;
  - `is_empty()` is true when the lattice holds no value. The probe reads it after the reset,
    to stop on a router without cell inputs;
  - `holds_cell_row(cell_y)` is true when the lattice holds the two node rows of a cell row.
    The generator reads it to know that the lattice must grow.

  The last two methods give a `bool` and no part of the layout. The section "The lattice of
  the chunk and the resets of C4" gives their reason.

  These `pub(crate)` methods are the only path of the router to the values of a lattice. This is
  determination 8:
  - `fill_rows(items, fill)` gives the volume and one row of the values to `fill`, for each
    item. `CellBounds::fill_inputs` and `ColumnSeeds::fill_inputs` use it;
  - `pin(ws, cells)` copies each row whose cell is set through `Workspace::pin_lattice`. It is
    the one pin path of second-pass objection 5;
  - `row_hull(row, at)` gives the hull of one row over the cell at a corner, for
    `CellBounds::chain_bound`;
  - `fill_jit(cell, program, ws, seed)`, behind `density_router/jit`, runs the `CellJit` kernel
    over the values. The lattice owns the `JitScratch`, so the method takes no scratch. It
    lends its `JitScratch`, its volume and its values to `CellJit::fill`.
    `seed` is a closure (`impl Fn`) that fills the row of one horizontal input from the seeds,
    or gives `None`. The router makes it from `ColumnBound::copy_row`. The method replaces
    `fill_cell_inputs_jit`, `seed_jit_xz` and `fill_jit_xz` (`router.rs:364–453`).
    `cell_lattice.rs` then names `CellJit` and `JitScratch` of the JIT crate.

    `CellLattice::fill_jit` and `CellJit::fill` are the seam between the router crate and the
    JIT crate. The lattice and its `JitScratch` are on the router side. The kernels and their
    gather are on the JIT side. No other call of the cell kernel crosses that boundary.

  The bodies of these functions and `interpolation_hull` move from `cell.rs` to
  `cell_lattice.rs`. `cell.rs` and `column_bound.rs` name `CellLattice`, and `cell_lattice.rs`
  names no item of either. So each edge between the three modules goes one way.

  The generator sizes the lattice through `NoiseRouter::reset_cell_lattice` before it lends
  the columns of a neighbour, and through `NoiseRouter::fill_cell_inputs` when it lends none.
  Each calls `CellBounds::reset_lattice` on the bounds of the final density. So
  `ChunkLattice` holds no width and no volume. The surface veins hold a `CellLattice` from C4 too. Each name
  above is proposed. Nobody has run the lint on these shapes, and C4 runs it.
- **`ChunkLattice`** is the generator type that has the name `CellLattice` today (generator
  `lib.rs:50–56`). It holds a router `CellLattice` and no other field. It keeps the beard rows
  and the `LatticePlanes` cache. `cell`, `width` and the volume of the nodes come from the
  router `CellLattice`, so the generator does not copy them. The cell grid of the chunk is a
  value of `fill_column`, and `ChunkLattice` takes it as a parameter. The section "The lattice
  of the chunk and the resets of C4" gives the shape.
- **`CellJit`**, **`BlockJit`** and **`JitScratch`** are the public names of the JIT crate.
  Proposed: `DensityJit` and `XzGather` go. The router holds an `Option<CellJit>` and an
  `Option<BlockJit>` behind `jit`, as it holds its `Option<ColumnBound>`. So no getter gives a
  kernel out.
  - `CellJit` holds its kernels, the `Gather` of its horizontal inputs and the geometry. The
    `Gather` replaces `XzGather`. A `CellJit` without horizontal inputs holds no `Gather`.
    `CellJit::compile(program, targets, geometry)` takes `&mut Program`, because it adds that
    gather. It gives no kernel when the gather fails. Today that case gives a kernel that serves
    no volume. `JitKernels::cell_inputs` shows the result. The generator logs it
    (`dimension_plan.rs:230–231`), and `tests/it/jit.rs:47` asserts it for each dimension.
  - `CellJit::fill(program, ws, scratch, volume, seed, out)` checks that the kernel serves the
    volume, places the columns, fills the horizontal inputs, runs each kernel and copies its
    rows into `out`. It does these steps in this order for one volume, so the `JitScratch`
    holds the data of that volume when a kernel runs.
  - `CellKernel` comes in C4. It is one compiled kernel: the lowered code, its vertical inputs
    and the count
    of the horizontal planes that the code reads. It is `pub(crate)` in `cell_kernel.rs`, and
    its fields are private. `cell_jit.rs` and `jit_scratch.rs` both name it, so a file of its
    own keeps each edge one way: from `cell_jit` to `jit_scratch`, and from both to
    `cell_kernel`. Its methods:
    - `holds(rows)` tells whether the padded rows of the kernel cover a row count;
    - `call(xz, column_xz, scratch, out, groups)` sizes the two work buffers, makes the
      `CellFrame`, calls the kernel and gives its padded rows. It takes the count of columns
      from `column_xz`. It gives `None` when `xz` does not hold each plane that the code reads.
      That check is the proof of the `unsafe` call (`cell_jit.rs:154–161`), so it stays beside
      the call. It reads no parameter of a caller;
    - `copy_rows(padded, rows, out)` copies the rows of each column from the padded rows.
  - `BlockJit::fill(program, ws, volume, out)` reads the corners through `Program::cell_corners`.
    It takes no `JitScratch`.
  - From C4, `JitScratch` holds `plane`, `xz`, `scratch`, `out` and `column_xz`. `plane` is the
    horizontal plane of the volume that `place_columns` keeps. Its methods are `pub(crate)` in
    the JIT crate, and `CellJit::fill` is their only caller:
    - `place_columns(volume, geometry)` keeps the plane of the volume, clears the horizontal
      inputs and writes the two positions of each column. So one method sets the count of
      columns for one volume. `fill_xz` reads it from the plane, and `CellKernel::call` reads
      it from the positions;
    - `fill_xz(program, ws, gather, seed)` sizes the horizontal inputs through
      `Gather::reset_rows` and fills one row for each node of the `Gather` through `seed`. When `seed` gives `None` for a row, it fills each row through
      `Program::fill_gathered`. A `CellJit` without a `Gather` does not call it, so no call
      can give nodes without a gather;
    - `run(kernel, groups)` lends its four buffers to `CellKernel::call`. `groups` is a
      `Range<usize>` of row groups.

    `corners_mut` goes in C1. `xz_inputs`, `buffers` and the struct `KernelBuffers` go in C4.

    In C1 to C3, `Workspace` holds the `JitScratch`, so `program.rs` names `jit_scratch.rs`. A
    method of `JitScratch` that names `Program`, `Workspace`, `Gather` or `CellKernel` closes a
    circle of modules. So `jit_scratch.rs` stays a leaf until C4: its one import from this
    crate is `cell_geometry`. C1 deletes the field `corners` and the method `corners_mut` from
    it. C1 adds no field, no method and no parameter to `JitScratch`.

    `xz_inputs`, `buffers` and `KernelBuffers` are items of today. They stay until C4, and
    only `cell_jit.rs` calls them. In C1 to C3, `CellJit` does the work that `fill_xz`, `run`
    and `CellKernel` do from C4:
    - `CellJit` holds its kernels, the count of the horizontal planes that their code reads,
      its `Option<Gather>` and the geometry. The count is the field `xz_count` of today. The
      kernel type stays private in `cell_jit.rs`, as today (`cell_jit.rs:14–17`).
    - `CellJit::fill` checks that the kernel serves the volume and places the columns. Then it
      makes the plane of the volume and takes the horizontal inputs through `xz_inputs`. It
      sizes them with the count that it holds. It fills one row for each node of the `Gather`
      through `seed`. When `seed` gives `None` for a row, it fills each row through
      `Program::fill_gathered`. A `CellJit` without a `Gather` fills no row.
    - `CellJit::fill` then takes the buffers through `buffers`, checks the length of the
      horizontal inputs, calls each kernel and copies its rows, as today
      (`cell_jit.rs:113–173`). The check of the rows and the check of that length stay in
      the function that holds the `unsafe` call.

    C4 moves the `JitScratch` into `CellLattice`. Then no module below the JIT names
    `jit_scratch.rs`, and the same commit adds `plane`, `fill_xz`, `run` and `cell_kernel.rs`.
  - `NoiseRouter::compile_jit` compiles the block kernel first and the cell kernel second. So
    each read of the program comes before the gather, as today (`density_jit.rs:43–52`).
    `JitKernels` moves to `jit_kernels.rs` of the router, because the router makes it from its
    two kernels.
- **`Gather`** is the value that `Program::gather` gives: the root of the gather and its
  nodes, in the order of their rows. It replaces the pair of a `NodeId` and a slice that
  `ColumnBound`, `XzGather` and `ClimatePlan` hold today, and that `fill_gathered` takes.
  Proposed:
  - `Program::gather(nodes)` gives `Option<Gather>`, and `None` for no node, as today
    (`program.rs:295–296`);
  - `Program::fill_gathered(ws, plane, gather, out)` keeps `out: &mut [f32]`, because
    `NoiseRouter::fill_climate` fills a slice of its caller (`router.rs:280`,
    `climate_plan.rs:25`);
  - `Program::seeded_plan(target, given)` takes the `Gather`;
  - `Gather::reset_rows(columns, out)` clears `out: &mut Vec<f32>` and sizes it to one row
    for each node. `ColumnSeeds::fill` uses it, and `JitScratch::fill_xz` uses it from C4. So
    no caller
    multiplies a count, and `Gather` gives no count. This follows the decision on counts
    under the standing rules;
  - `Gather::position(node)` gives the row of a node, and `Gather::iter()` gives each node in
    row order. `Gather` gives no slice of its nodes.

  `ClimatePlan` and `climate_plan.rs` go in C1. With a `Gather` in place of its pair,
  `ClimatePlan` has one field, and its one method only calls `Program::fill_gathered`. So the
  router holds an `Option<Gather>` for the climate roots. `NoiseRouter::new` makes it through
  `Program::gather`, and `NoiseRouter::fill_climate` gives it to `Program::fill_gathered`.
- **The corner buffer** of the block kernel moves into `Workspace`. This is a decision of the
  maintainer. `Program::cell_corners(ws, volume, target, cells)` fills it and gives
  `Option<&[f32]>`: the eight corners of each cell, or `None` (`program.rs:608–647`).
  `JitScratch` loses `corners`. So `NoiseRouter::fill_final_density(ws, volume, out)` keeps its
  signature of today in each feature set.
- **No `RouterScratch`.** The fourth review pass removed it. It held three parts and had no
  method. Each part now has one owner that does the work on it: `ColumnSeeds` owns the
  `IntervalMemo`, and `CellLattice` owns the `JitScratch`. The router methods are:
  - `fill_cell_inputs(ws, volume, seeds: &ColumnSeeds, lattice)`. Until C4, the last parameter
    is `out: &mut [f32]`, as today;
  - `final_density_first_air_row(ws, lattice, hint, seeds: &mut ColumnSeeds)`;
  - `fill_final_density(ws, volume, out)`.

  No parameter has a `cfg`. The other owners that the review named do not fit:
  - `ColumnBound` and the kernels are fields of the router, and each thread reads the router by
    `&self`. A buffer in one of them needs a lock or a cell, which the rules forbid.
  - `Workspace` is in the evaluator, below the JIT crate. After C5 it cannot name `JitScratch`.
    It holds the lattices that a pin writes and that a fill of a root reads, so each router
    method keeps its `ws: &mut Workspace`.
  - `HeightProbe` runs no column bound and needs no part of the scratch. The section "The path
    of the probe" gives its fill.

The aquifer moves to `mcrs_minecraft_worldgen_aquifer`: `aquifer.rs`, `aquifer_cells.rs`,
`aquifer_memory.rs`, `fluid_status.rs` and `global_fluid.rs`. `FluidField` (`aquifer.rs:72`) is
one more public name of that crate. Only the aquifer reads `GlobalFluid`. `FluidField::new`
makes it from `sea_level`, `default_fluid_state` and `lava_state()` of the router, so no
caller makes or keeps one. The users of the aquifer crate are the generator and
`mcrs_minecraft_vanilla_worldgen`, so the `rules` layer is allowed.

The aquifer crate takes the `NoiseTerrain` in place of the router:

- `FluidField::new(terrain, levels, cells, min, max)` keeps the terrain. It reads the
  `AquiferConfig` from the field `aquifer`, and it fills a root through
  `NoiseRouter::fill_roots`. The field `program` goes;
- `AquiferCells::cover(terrain, min, max)`;
- `point_barrier(terrain, ws)`.

The methods of `AquiferMemory` read only the key of the router, so they keep `&NoiseRouter`.

The generator keeps one `NoiseTerrain` for each noise dimension. Each `Arc<NoiseRouter>` of
today becomes an `Arc<NoiseTerrain>`, and its field gets the name `terrain`:
`PlannedGenerator::Noise`, `GeneratorSetup::Noise`, `FillContext` and `StructureIndex`. The
count of `Arc` values does not change. A function that makes a `FluidField`, covers
`AquiferCells`, reads an aquifer root or reads the beta noises takes `terrain: &NoiseTerrain`
in place of its router parameter. A function that calls such a function does the same. Each
other function keeps `&NoiseRouter`, and its caller lends the field `router`. So no function
gets a parameter in C3.

`apply_beta_surface` (generator `lib.rs:1171`) reads the field `beta` of the terrain. The
build makes the noises once, so the generator makes none.

Each use of `NoiseRouter::program` and `NoiseRouter::aquifer` outside the router gets a
replacement. The tests are in the table too, so that C3 does not stop on a test that does not
build:

| Use | Places | Replacement |
|-|-|-|
| fill of a root | `surface` `eval.rs:302`, `1262`, `1484`, `1746`, `1949`; generator `lib.rs:687`, `777`; `aquifer.rs:210`, `560`; surface `compile.rs:1060`; surface `tests/it/cell_bounds.rs:154`; generator `tests/carving/cell_fill.rs:60`, `175` and `tests/carving/cell_census.rs:191`; `tests/it/aquifer.rs:82`, `88`, `227`, `tests/it/density_pins.rs:18`, `tests/it/jit.rs:130` and `tests/it/vanilla_parity.rs:148` of this crate | `NoiseRouter::fill_roots`, which exists |
| a noise sampler | `surface` `compile.rs:1180`, `eval.rs:813`, `1212`, `1235`; generator `surface.rs:147`, `304` | proposed: `NoiseRouter::sampler` |
| cell bounds of a root | `surface` `eval.rs:1345`, `1363`, `1412`, `1796`; surface `tests/it/cell_bounds.rs:111` | `NoiseRouter::cell_bounds_of`, the general form of `NoiseRouter::final_density_cell_bounds` |
| `CellBounds::new` of a root | `surface` `compile.rs:358` | `NoiseRouter::root_cell_bounds`, after the build |
| a root of the aquifer | generator `lib.rs:682` (the barrier root); `tests/it/aquifer.rs:72` and `204` of this crate | the field `aquifer` of the `NoiseTerrain` |
| the beta noises | generator `lib.rs:1180` | the field `beta` of the `NoiseTerrain` |
| the build of a router | each caller of `build_router`, `build_router_with` and `build_router_and_material` | `RouterBuilder`; the section "The router build and the aquifer state of C3" lists the callers |

Five uses of `CellBounds::inputs`, `CellBounds::wrappers` and `NoiseRouter::cell_inputs` are
outside the crate. Each sizes a buffer, fills the cell inputs into it, or compares two bounds.
Proposed: the new names follow the existing pair `pin_cell_lattice` and `pin_lattice_of`. No
replacement gives a count, by the decision under the standing rules.

| Use | Replacement | Commit |
|-|-|-|
| `surface` `eval.rs:1426`: the inputs of a vein, to size the lattice and to fill it | `NoiseRouter::fill_inputs_of(bounds, ws, volume, out)`, which clears and sizes `out: &mut Vec<f32>` and fills it; in C4, `out` becomes a `CellLattice` | C3 |
| `surface` `eval.rs:1432`: a check that a held vein has the same inputs | `CellBounds::same_inputs` | C3 |
| `surface` `eval.rs:1786`: the count of wrappers, to size the corners | `CellBounds::unbounded_corners` | C3 |
| generator `lib.rs:155`: the width of the lattice | `ChunkLattice` holds a router `CellLattice`, and the layout methods of that `CellLattice` use the width | C4 |
| generator `probe_lattice.rs:25`: the inputs of the final density, to size and fill one column | `ProbeLattice` holds a `CellLattice` and fills it through `NoiseRouter::fill_cell_inputs`; see "The path of the probe" below | C4 |

The five uses inside the crate (`router.rs:212`, `329`, `343`, `469` and `472`) move into the
`CellBounds` methods of the list above, in C4. The tests that fill the cell inputs use the same
methods: generator `tests/carving/cell_census.rs:19`, surface `tests/it/cell_bounds.rs:125–126`,
and `tests/it/jit.rs` and `tests/it/column_bound.rs` of this crate. Then C4 deletes
`CellBounds::inputs`, `CellBounds::wrappers` and `NoiseRouter::cell_inputs`. Each caller of
`NoiseRouter::fill_nodes` passes the cell inputs, so C4 deletes `fill_nodes` too. A test that
took its reference from `fill_nodes` takes it from `fill_cell_inputs` on a router without
kernels and with an empty `ColumnSeeds`. That fill is the interpreter. The accessors do not become
`pub(crate)`, because the lint reports the uses inside the crate too. C4 runs `deslop-please` to
check that lines 97–98 go.

#### The path of the probe

Proposed, under the rule "one way to do one thing": the probe fills its column through
`NoiseRouter::fill_cell_inputs`, the one fill of the cell inputs. It no longer calls
`fill_nodes`. `HeightProbe` (generator `height_probe.rs:7`) gets no new field. Its
`ProbeLattice` holds a `CellLattice`, which owns the `JitScratch` behind `jit`. The probe runs
no column bound, so it gives an empty `ColumnSeeds` to the fill. It makes that value for the
call, and `Default` allocates nothing. An empty `ColumnSeeds` serves no router. So the probe
takes the JIT kernel when the kernel serves the column, and else the interpreter.

The probe stops on a router without cell inputs, as it does today. It resets its lattice and
reads `CellLattice::is_empty` before it changes its owner key and its cached columns. So such a
router keeps the cache of the router before it, and the probe caches no empty column.

`CellJit::serves` (`cell_jit.rs:80–101`) checks the step, the bottom row and the count of rows,
and not the width. The author read that code: a column of 1 by `rows` by 1 at the cell step,
with its bottom at `min_y`, passes the check. Nobody has run it.

C4 adds one part to the test `jit_cell_inputs_match_the_interpreter_bit_for_bit`: the column of
the probe, 1 by `rows` by 1 at the corner of the lattice. The reference is the fill of the
router without kernels and with an empty `ColumnSeeds`, which is the interpreter. The test fills
the same column on the router with kernels, with an empty and with a seeded `ColumnSeeds`. It
checks that each value is equal bit for bit. When `FAST_PROFILE` is true, it also checks that
the kernel serves the column: the interpreter evaluates fewer nodes than for the reference. So
one test covers a single column on the interpreter path and on the JIT path.

Second-pass corrections to the first version of this section:

- `NoiseRouter::fill_cell_inputs` exists already (`router.rs:310`). It takes
  `scratch: &ColumnBoundScratch`, and it tries the JIT kernel and the seeded plane before the
  interpreter. The first version named a new method with the same name and no `scratch`. The
  probe calls `fill_nodes` today, so it uses only the interpreter. The section "The path of the
  probe" answers this.
- `pub(crate)` does not remove lines 97–98. The lint reports the uses inside the crate too:
  `router.rs:212`, `329`, `469` and `472` with the default features, and `router.rs:343` with
  `jit`. Second-pass objection 1 gives the details. The text above now deletes the accessors.
- The aquifer reads more router fields than the table shows: `router.program` (`aquifer.rs:99`),
  `router.aquifer` (`aquifer.rs:100`, `113`, `552`; `aquifer_cells.rs:27`) and
  `router.global_fluid` (`aquifer.rs:101`). These fields are `pub(crate)`. So in C3,
  `FluidField::new`, `AquiferCells::cover` and `point_barrier` take the `NoiseTerrain`, which
  holds the `AquiferConfig`. `FluidField::new` makes the `GlobalFluid`, and `FluidField`
  keeps the terrain, not the `Program`.

### How the recursion is expressed

This is determination 6. The shape is not built yet, so each statement in this section is
unverified until C2.

- The argument structs of `args.rs` and the spline types of `spline.rs` take a type parameter `F`
  for the child function. They do not name `DensityFunctionHolder`.
- `ProtoDensityFunction` and `DensityFunctionHolder` close the recursion. They are the only items
  that name the concrete child type.
- The serde code of the argument and spline types is generic over `F`. This includes the
  hand-written `Deserialize` of `ProtoSpline`, `ProtoSpline::points` and
  `ProtoSpline::visit_coordinates`.
- `build.rs` holds inherent methods of `DensityFunctionHolder` that make values of the closed
  type. The experiments in the section "Objections" put `build` inside the cycle. This is the
  known risk of C2. If the lint still counts `build` in the cycle, these methods move into the
  module of `DensityFunctionHolder`.
- C2 runs `deslop-please` on `mcrs_minecraft_worldgen_density_function`. C2 removes the baseline
  line `tangle` only when the lint reports no `tangle` and no new `module-cycle`. If the lint
  still reports either, the line stays and the work stops for a new determination.

Second-pass correction: a skeleton of the model clears the tangle only with three more rules.
The section "Second review pass" gives the skeleton and its limits.

- Each `impl` of `DensityFunctionHolder` that names `ProtoDensityFunction` is in the module of
  `DensityFunctionHolder`. This includes `owned`, the inherent methods of `build.rs`, and the
  `From` and operator impls for `Df`. With `owned` as a free function in `build.rs`, the lint
  reports a tangle of 3 items in 2 modules. With the methods in an `impl` block in `build.rs`, it
  reports a tangle of 2 items in 2 modules. So the fallback of the fourth item above is the plan.
- `NoiseValue` and the constant struct beside it (`proto/mod.rs:26–103`) are in a module of their
  own. The argument structs use them. In the module of `DensityFunctionHolder`, they make a
  `module-cycle` of `args` and that module.
- `default_multiple` and `is_default_multiple` (`args.rs:47–55`) name `DensityFunctionHolder`.
  A small trait in `args.rs` replaces that name: it makes a constant and reads a constant.
  `DensityFunctionHolder` implements it, and the serde bounds of `RoundFunctionArguments<F>` name it.

### Items that become public

The router and JIT crates call 13 items of the evaluator. 12 are `pub(crate)` today, and
`Gather` is new in C1:

- `Node::visit_inputs_mut`;
- `drops_offset`, `SeededPlan`, `Seed` and `Gather`;
- `Program::{with_roots, axes_of, gather, seeded_plan, fill_seeded, fill_gathered, cell_corners}`;
- `Workspace::pin_lattice`.

`CELL_CORNERS` stays private: `Program::cell_corners` owns the corner buffer, so no kernel sizes
it. `Workspace::jit_scratch` goes with the field `Workspace::jit`, in C4.

The JIT crate calls these items of the emitter: `CellFrame`, `CellGeometry`, `CellLowering`,
`InputLayout`, `LoweredCell`, `JitCode`, `OptLevel`, `jit_module`, `GRADIENTS`, `LANES`,
`LaneEmitter`, `NodeGraph`, `Variation` and `resolve`. The router also uses `CellGeometry`
(`router.rs:336`), so after C6 it depends on the emitter behind `jit`.

No public item of the emitter is an `unsafe fn`. `JitCode<F>` has the safe constructor
`new(module, entry: F)` and the method `entry`. The code that declares the signature of a
kernel casts the address of the kernel to its function pointer type. The section "The entry
cast of C5" gives the rule and the reason.

The router calls these items of the JIT crate, which are `pub(crate)` today:
`CellJit::{compile, fill}`, `BlockJit::{compile, fill}`, and `JitScratch`, which `CellLattice`
holds. `DensityJit` and `XzGather` go in C1, so no method of them is in this list.
`JitScratch::xz_inputs` (`router.rs:378`) and `XzGather::gather` (`router.rs:452`) do not become
public: `CellJit::fill` fills its horizontal inputs.

### Inlining across a crate

A function that a hot path calls across a crate gets `#[inline]`. Without it, rustc inlines a
non-generic function across a crate only when the function is very small. The release profile has
no LTO that does more.

- **Per node and cell:** `node_bounds` is generic, so the caller crate makes its body. It does
  not make the bodies of the callees. These callees get `#[inline]`: `affine_bounds`,
  `const_binary_bounds`, `piecewise_affine_bounds`, `interval_select_bounds`, `declared_leaf`,
  `gradient_over`, `round_range`, `unary_bounds`, `binary_bounds`, `range_choice_bounds`,
  `end_island::range`, `NoiseFunctionParams::range` (`node/noise.rs:64`) and
  `CompiledSpline::range` (`node/spline.rs:36`). The last two run for each term node of each
  column: `term_bound` (`column_bound.rs:479–487`) falls back to `Bounds::Declared`, which reaches
  `declared_leaf`. `declared_leaf` also collects a `Vec` for each spline (`bounds.rs:193`). That
  allocation exists today, and the split does not change it.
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
  `opt-level = 0`. The aquifer crate gets one too, because it runs for each point.
- Each new crate gets an entry in `[workspace.dependencies]` with `default-features = false`,
  like `Cargo.toml:272`.
- The release and bench profiles do not change. This RFD adds no LTO setting.
- A `codegen-units = 1` entry for one package comes only in its own commit, with a measurement.

### Caller impact

| Caller | Files | What changes |
|-|-|-|
| `mcrs_minecraft_game_registries`, `mcrs_minecraft_engine_registries` | 1 test each | imports from `density_function` |
| `mcrs_minecraft_worldgen_builtin` | 6 | imports from `density_function` only, and drops the evaluator |
| `mcrs_minecraft_worldgen_feature`, `mcrs_minecraft_worldgen_structure` | 2, 1 | imports from `density_function` only |
| `mcrs_minecraft_worldgen_surface` | 4 | `RouterBuilder`, router methods in place of `Program`; `build_router_and_material` gives the pair of a `NoiseTerrain` and a `MaterialProgram` |
| `mcrs_minecraft_worldgen` | 3 | `build_dimension_router` gives the same pair, imports from the router |
| `mcrs_minecraft_worldgen_generator` | 37 | uses the aquifer crate, holds an `Arc<NoiseTerrain>` in place of each `Arc<NoiseRouter>`, holds a `ColumnSeeds`, renames its `CellLattice` to `ChunkLattice` |
| `mcrs_minecraft_vanilla_worldgen` | 3 | `AquiferCells` from the aquifer crate, the field `terrain` of `FillContext`, turns on `density_function/bevy` |
| `mcrs_minecraft_server` | 1 test | `RouterBuilder`, imports |
| `worldgen_preview` | 2 | imports, the field `terrain` of `FillContext` |

The tools change too:

- `tools/mcrs_minecraft_update/src/owners.rs:7`, `271–272` and `386` name this crate as the owner
  of `minecraft:worldgen/density_function` and its type registry. They move to
  `density_function`. `owners.rs:272` holds the literal `crate::proto::DensityFunctionHolder`,
  and `keys.rs` writes it into the key files. C2 changes the literal, `OWN_LISTS` and the two
  owners, and runs `cargo run -p mcrs_minecraft_update` to write the key files. Nobody edits
  them by hand.
- The macro `resolve_as_is!` in `lib.rs:73` names `crate::router::NoiseGeneratorSettings`. It
  moves with that type in C2.
- `tools/mcrs_minecraft_update/src/fixtures.rs:268`, `346` and `359` write the vanilla fixtures
  into this crate. They move to the router crate with the tests that read them.
- `xtask/src/checks.rs:184` lists this crate in `NO_BEVY_PACKAGES`. Each new crate joins that list.
  The array has a fixed length (`xtask/src/checks.rs:54`), so the length changes too.
- `src/beta/fixtures/` holds two JSON files that `beta.rs:170` and `224` read with
  `include_str!`. They move to `tests/fixtures/` of the router crate in C4.
- Each commit regenerates `.deslop-please.allow` with `cargo run -p xtask -- lint-baseline`,
  because the moved findings change their paths.
- `docs/crates.md:108` and `docs-site/src/content/docs/en/crates/overview.mdx:198`, `447`
  describe this crate. `docs/crates.md` is generated from the `description` of each crate:
  run `cargo run -p xtask -- crate-map`, and do not edit it. The site page gets a line for each
  new crate, and the `ru` page follows.
- `docs/registry-graph.md:79–81` names this crate as the owner of `worldgen/density_function`
  and `worldgen/noise_settings`. The owner becomes `density_function`.
- `docs/structures.md:502` names `src/compile.rs` of this crate. The path changes to the router
  crate.

The tests in `tests/it/` move with their subject. `aquifer.rs` goes to the aquifer crate, and the
others go to the router crate. `jit.rs` stays in the router crate: it calls
`NoiseRouter::compile_jit` and uses the helper `vanilla_parity::dimension_router`, which moves to
the router crate. The JIT crate gets no test that needs the router.

## Migration

The six commits are on one branch. Each commit builds and passes `cargo nextest run` for the
crates that it touches. Each commit message names `mcrs_minecraft_noise` as the dependency that
needs `std`.

1. **C1, the evaluator files and `ColumnSeeds`.** Split `program.rs` into `program`, `lattice`
   and `top_surface_inputs`, by owner. Make `node/` flat. Replace `ColumnBoundScratch` with `ColumnSeeds`, which
   owns an `IntervalMemo`, with the methods of the section "Ownership changes". `ColumnBound`
   holds its `RouterKey` and writes no field of either type. Move the corner buffer into
   `Workspace`. Add `Gather`. Merge `XzGather` into `CellJit`, delete `DensityJit` and add
   `jit_kernels.rs`. Delete `ClimatePlan` and `climate_plan.rs`: the router holds the `Gather`
   of the climate roots. The `JitScratch` stays in `Workspace::jit` in C1: the router takes it
   out for the call of `CellJit::fill` and puts it back, as today (`router.rs:374`, `383`).
   `jit_scratch.rs` stays a leaf: C1 deletes `corners` and `corners_mut` from it and adds
   nothing. `CellJit::fill` fills the horizontal inputs through `xz_inputs` and calls the
   kernels through `buffers`, by the item `JitScratch` of the section "Ownership changes".
   `cell_kernel.rs`, `JitScratch::fill_xz` and `JitScratch::run` come in C4. The commit
   message states that `CellJit::compile` can give no kernel where it gave one that serves no
   volume. Change the generator (`lib.rs:39`, `380`, `439`) to hold a `ColumnSeeds`. No call of
   the generator changes: `fill_cell_inputs` takes `&ColumnSeeds`, and `fill_final_density`
   keeps its signature. No crate outside this one names `JitKernels` or a JIT module. Change
   `tests/it/column_bound.rs` and `tests/it/jit.rs` of this crate.
   Add one test to `tests/it/column_bound.rs`. One `ColumnSeeds` serves a first router and
   then a second router that has another world seed, for the same lattice. The first air row
   and the cell inputs of the second router are equal to its results with a new `ColumnSeeds`.
   No fill resets the memo, so this test is the guard of the stamps of the `IntervalMemo`.
   This part of C1 adds `column_seeds.rs`, `interval_memo.rs` and `jit_kernels.rs`, and it
   deletes `density_jit.rs` and `climate_plan.rs`. So `src/` goes from 53 entries to 54. The
   section "The module cycle of C1 under `jit`" gives the reason and the commit that ends it.
   Add the `#[inline]` of the section "Inlining across a crate". C1 changes no crate other than
   this one and the generator, and one import line each in surface and builtin.
2. **C2, the data pack model.** Move the cold model to `mcrs_minecraft_worldgen_density_function`,
   with the open recursion. Change `owners.rs` and the callers that read only the model.
3. **C3, the aquifer and the router accessors.** Move the aquifer to
   `mcrs_minecraft_worldgen_aquifer`. In C3 the aquifer crate depends on
   `mcrs_minecraft_worldgen_density`, which still holds the router. It gets a dev-dependency on
   `mcrs_minecraft_worldgen_fixtures` for `tests/it/aquifer.rs`. C4 changes the dependency to
   `density_router`. Add `RouterBuilder`, `NoiseTerrain`, `NoiseRouter::sampler`,
   `NoiseRouter::root_cell_bounds`, `NoiseRouter::cell_bounds_of` and the three replacements
   of the surface crate: `fill_inputs_of`, `same_inputs` and `unbounded_corners`. Delete
   `build_router` and `build_router_with`. Change the surface crate, `mcrs_minecraft_worldgen`,
   the generator, `mcrs_minecraft_vanilla_worldgen` and their tests to use them. Remove
   `NoiseRouter::{program, aquifer, beta_noises}` and the fields `aquifer`, `beta` and
   `global_fluid`. Make `Compiler`, `NoiseRouter::new` and `CellBounds::new` `pub(crate)`.
   C3 removes the three baseline lines `field-leak` `NoiseRouter::{aquifer, beta, program}`.
   C3 is one commit: the section "The router build and the aquifer state of C3" gives the
   order of the work and the reason. The accessors
   `CellBounds::{inputs, wrappers}` and `NoiseRouter::cell_inputs` stay public in C3, because the
   generator reads the width of the lattice through `cell_inputs` until C4.
4. **C4, the router.** Move the router files to `mcrs_minecraft_worldgen_density_router`. Add
   `CellLattice` with its layout methods. Move the `JitScratch` from `Workspace::jit` into
   `CellLattice`, and delete `Workspace::jit` and `Workspace::jit_scratch`. In the same
   commit, add `cell_kernel.rs`, give `JitScratch` the field `plane` and the methods
   `fill_xz` and `run`, and delete `xz_inputs`, `buffers` and `KernelBuffers`. Rename the
   generator type to
   `ChunkLattice`, and move the five layout sites of the generator and `ProbeLattice` to
   `CellLattice`. Replace the free functions `corner_bounds`, `region_bounds` and
   `sampled_bounds` with methods of `CellLattice`, and change their callers. Move the five uses of the accessors in `router.rs` into the `CellBounds`
   methods. Delete `CellBounds::{inputs, wrappers}`, `NoiseRouter::cell_inputs`,
   `NoiseRouter::fill_nodes` and `RowCountError`, and remove baseline lines 97–98. Remove the
   fields `volume` and `cell_rows` of the generator type, by the section "The lattice of the
   chunk and the resets of C4". Change the dependency of the
   aquifer crate to `density_router`. Add the column of the probe to
   `jit_cell_inputs_match_the_interpreter_bit_for_bit`. Move the beta fixtures.
5. **C5, the JIT.** Move `block_jit`, `cell_jit`, `cell_kernel` and `jit_scratch` to
   `mcrs_minecraft_worldgen_density_jit`. The field of `CellLattice` that holds the
   `JitScratch` changes its crate path, and no caller changes. Replace `JitCode::finalize`
   with the safe `JitCode::new`, by the section "The entry cast of C5".
6. **C6, the emitter.** Move the Cranelift lowering to `mcrs_minecraft_worldgen_density_jit_emit`.

The section "Features" gives the features of each interim state. With `--all-features`, the
finding `field-leak` `Workspace::jit` stays until C4. C4 removes `Workspace::jit`, and the
finding goes with it.

The target after C6 is zero lines of the density crates in the baseline. If the `tangle` line
stays after C2, the work stops there, by determination 6. Nothing proves yet that the split of
the crates adds no line. The split of `program.rs` adds none: the section "Crate map" gives the
trial. Another crate fills the fields of `Seed`. So each commit runs `deslop-please` on each crate that it touches. The section
"How the recursion is expressed" gives the risk for the tangle.

## Measurement after the split

This is the follow-up work of item 2 of the determination. The "before" build is the parent of
C1. The "after" build is the commit after C6. The measurement runs on `aarch64-apple-darwin`, by
the decision under the standing rules. `.cargo/config.toml` sets `-Zshare-generics=y` for this
target, so the "after" binaries can link to a generic instance of a lower crate. Objection 9
gives the unchecked assumption about `#[inline]` instances.

### Protocol

1. Use an idle machine. Run each "before" bench twice. The two runs agree within 1%.
2. Keep the "before" binaries in `target/bench-before`.
3. Run "before" and "after" in turn, five times each.
4. Do the steps for the JIT path and for the interpreter path.

### Commands

The workspace unifies features (`resolver.feature-unification = "workspace"` in
`.cargo/config.toml`). So each `cargo` command below, the `--no-run` build included, takes
`--config 'resolver.feature-unification="selected"'` in both trees.

Make the "before" binaries in a second worktree at the parent of C1:

```sh
git worktree add ../density-before <C1>^
cd ../density-before && CARGO_TARGET_DIR=<repo>/target/bench-before cargo --config 'resolver.feature-unification="selected"' bench --no-run -p mcrs_minecraft_worldgen_generator -p mcrs_minecraft_server
```

Run each command below once in each tree, with the same `CRITERION_HOME`. In the "before" tree,
`generate_columns` takes `--save-baseline before`. In the "after" tree, it takes `--baseline
before`. The JIT path is the default of the generator.

```sh
cargo --config 'resolver.feature-unification="selected"' bench -p mcrs_minecraft_worldgen_generator --bench overworld_pipeline -- 8 845 0 9
cargo --config 'resolver.feature-unification="selected"' bench -p mcrs_minecraft_worldgen_generator --bench beta_chunks -- 32 1
cargo --config 'resolver.feature-unification="selected"' bench -p mcrs_minecraft_worldgen_generator --bench biome_matrix -- matrix 6 845 -128
cargo --config 'resolver.feature-unification="selected"' bench -p mcrs_minecraft_worldgen_generator --bench generate_columns -- --save-baseline before
cargo --config 'resolver.feature-unification="selected"' bench -p mcrs_minecraft_server --bench worldgen_throughput -- 16 845
```

For the interpreter path, add `--no-default-features --features bevy` to the generator benches.
`worldgen_throughput` gets `jit` through `mcrs_minecraft_vanilla_worldgen`, whose default feature
is `jit`. Run it on the JIT path only.
Check that `jit` is off. In the "after" tree, the command names
`mcrs_minecraft_worldgen_density_router`. In the "before" tree, that crate does not exist, so the
command names `mcrs_minecraft_worldgen_density`:

```sh
cargo --config 'resolver.feature-unification="selected"' tree -p mcrs_minecraft_worldgen_generator --no-default-features --features bevy -e features -i mcrs_minecraft_worldgen_density_router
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
- The count of out-of-line symbols of the density crates and the aquifer crate in a bench binary
  does not grow. `-j` prints the names without addresses. The `sed` step replaces each crate name
  with one token, so a moved item keeps its line:

  ```sh
  nm -C -j --defined-only <binary> \
    | grep -E 'mcrs_minecraft_worldgen_(density|aquifer)' \
    | sed -E 's/mcrs_minecraft_worldgen_(density[a-z_]*|aquifer)/DENSITY/g' \
    | sort -u > <tree>.symbols
  wc -l before.symbols after.symbols
  comm -13 before.symbols after.symbols
  ```

  Compare the two counts. Read each name that `comm -13` prints. On a release build of the
  binary `mcrs` of this repository, the pipeline gave 1690 names and no name with a hash
  suffix, so `comm` compares the names as they are. A module path that the split
  changes, such as `node::noise` to `noise_node`, gives a name with no match too. If a new name
  is a function on a hot path, read its code with `cargo asm`.

### Fallback

First, add `#[inline]` to each function of the density crates that the list of out-of-line
symbols shows on a hot path.

No structural fallback exists inside the determinations of this RFD:

- `bounds.rs` cannot move up to the router crate. The emitter calls `node_bounds` too
  (`cell_lowering.rs:94`), and the emitter is below the router. `program.rs:308` calls it too.
- `cell.rs` and `column_bound.rs` cannot move down to the evaluator alone. `column_bound.rs`
  imports `cell` and `router_key`, so the move takes three files. The evaluator then has 18
  entries, over the limit of determination 7.

A reviewer proposed that the emitter reads the declared ranges that `Program` keeps
(`program.rs:46`) in place of a call to `node_bounds`. Nobody has checked that these ranges are
equal to what `cell_lowering.rs:94` computes. So a regression that `#[inline]` does not remove
goes to the maintainer for a determination.

## Corrections to the approved map

The code differs from the approved map in four points.

1. **The beta noises.** `compile.rs:2` and `compile.rs:1097–1120` read `BetaTerrainNoises` and
   `BetaClimateNoises` to make the noises `mcrs:beta/*`. So `beta.rs` cannot move above the
   crate of the compiler. Decided under the standing rules: `beta.rs` stays in the router crate.
   The field `NoiseRouter::beta` goes. The build makes the `BetaTerrainNoises` and gives them
   in the field `beta` of the `NoiseTerrain`.
2. **The width of the router crate.** With `fluid_status`, `global_fluid` and `aquifer_config`
   in it, the router crate has 17 files. Only the aquifer reads `GlobalFluid`. By determination
   5, `fluid_status` and `global_fluid` move to the aquifer crate. Proposed: `aquifer_config`
   stays beside the compiler that fills it.
3. **The tangle.** The 17 items are one recursive type: a holder holds a function, and a function
   holds holders. The lint reports a tangle when its members are in more than one module, or
   when they are more than 7. So neither flat files nor one file end the tangle (objection 1).
   By determination 6, the recursion becomes open. The section "How the recursion is expressed"
   gives the shape, and C2 checks it.
4. **The files of the JIT crate.** The approved map gives four files to
   `mcrs_minecraft_worldgen_density_jit`. The fifth review pass adds `cell_kernel.rs`, because
   `cell_jit.rs` and `jit_scratch.rs` both name `CellKernel`. The crate has five files.
   `cell_kernel.rs` comes in C4, with the methods of `JitScratch` that name `CellKernel`.

## Options not chosen

- **A cut between the nodes and the program.** It gives one more crate, with the nodes below the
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
- **The aquifer in the generator.** It adds five files to the generator `src/`, which has 37
  entries already. The maintainer chose a crate of its own (determination 5).
- **The tangle in one file, with a stated reason.** The lint keeps the finding (objection 1).
  The maintainer chose the open recursion (determination 6).
- **The kernels in the `rules` layer now.** `mcrs_minecraft_worldgen_surface` is a `data` crate
  and uses them. A move first needs a split of the surface crate. A later move changes only a
  directory and keeps each crate name.
- **One pull request for each commit.** No pull request comes from this RFD now.
- **Thin LTO for the release and bench profiles.** The maintainer turned it down. The author adds
  a reason: it hides the cost of the cut from the bench. A user of the library builds with the
  default profile.

## Open questions

No question is open. The maintainer decided the two choices of the third review pass:
determinations 8 and 9. The answer to its objection 3 left two questions, and the fourth review
pass closed both. The section "Fourth review pass" gives the answers.

Open question 1 of the second review pass asked how the generator gets the width of the
cell lattice without a getter. It has an answer, decided under the standing rules. The router
`CellLattice` of C4 owns the layout, and no count is added. C4 removes lines 97–98. The section
"Determination" records it.

The question of the first revision about the target has an answer: `aarch64-apple-darwin`, a
decision under the standing rules. The earlier questions have answers: `beta.rs` (decision
under the standing rules), the aquifer (determination 5), `CellLattice` (decision under the
standing rules), the tangle (determination 6), the pull requests (decision under the standing
rules), and `Tiling` and `DistanceMetric` (answer 6 of the section "Objections").

## What would reopen this

- The measurement shows a regression above 2% that `#[inline]` does not remove. The section
  "Fallback" gives no other remedy inside this RFD.
- The list of out-of-line symbols grows on a per-element function, and `#[inline]` does not
  remove it.
- A user needs the nodes without the program. That reopens the cut between the nodes and the
  program.

## Objections

A second agent that did not write this RFD read it and checked its claims against the code on
commit `afe6346df`. These are its strongest objections. Each has a proposed answer, or a note
that it stands. The tag **Owner decides** marks a choice that is not the agent's to make.

Each objection now has a paragraph "Answer". The author wrote the answers after the
maintainer's determinations 5 to 7. The revision changes the proposal, so RFD 1 requires a new
review pass before the RFD goes to the maintainer. The section "Second review pass" holds that
pass.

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
findings: the 16 of the baseline and `field-leak Workspace::jit` (4 places), which C4 removes
when `CellLattice` takes the `JitScratch`.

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

   Answer: accepted. The maintainer chose the open recursion (determination 6). The section "How
   the recursion is expressed" gives the shape, and correction 3 no longer proposes one file. The
   shape is unverified. If C2 cannot clear the tangle, the line stays and the work stops.

2. **C1 is not inside the crate.** The fields of `CellBounds` (`cell.rs:121–130`) and of
   `ColumnBoundScratch` (`column_bound.rs:457–467`) are private already. The leaks come
   through the accessors `CellBounds::inputs` and `CellBounds::wrappers` (`cell.rs:205`, `209`)
   and `NoiseRouter::cell_inputs` (`router.rs:484`). Five uses are outside the crate:
   `mcrs_minecraft_worldgen_surface` `eval.rs:1426`, `1432`, `1786`, and the generator
   `lib.rs:155` and `probe_lattice.rs:25`. The RFD names no replacement for them, so baseline
   lines 97–98 have no plan. Proposed answer: name one router method for each use, and let C1
   touch the surface crate and the generator. It stands until the RFD names the methods.

   Answer: accepted. The section "Ownership changes" names a replacement for each of the five
   uses. They land in C3, which changes the surface crate and the generator already, so C1 stays
   inside the crate. Whether the lint then removes lines 97–98 is unverified, and C3 checks it.
   The answers to second-pass objections 1 and 2 replace this answer: C4 deletes the accessors.

3. **The fallback makes a dependency cycle.** The emitter calls `node_bounds` too
   (`cell_lowering.rs:1`, `94`). If `bounds.rs` moves to the router crate, the emitter needs
   the router, and the router needs the emitter through the JIT. Proposed answer: the emitter
   reads the declared ranges that `Program` keeps (`program.rs:46`). Nobody checked that these
   ranges are equal to what `cell_lowering.rs:94` computes. The fallback must say so.

   Answer: accepted. `bounds.rs` stays in the evaluator. The section "Fallback" now says that no
   structural fallback exists inside this RFD, and that the declared ranges are unchecked.

4. **C5 and C6 need interim features.** Before C5, the router crate calls `DensityJit` in
   `density`, so `density` keeps `jit` and the router forwards it. Between C5 and C6, the JIT
   crate calls the 14 emitter items in `density`, so they are `pub` behind `density/jit`. The
   other order is a cycle: the JIT, still in `density`, calls the emitter, which depends on
   `density`. The feature table gives only the end state. Proposed answer: merge C5 and C6 into
   one commit, or add the interim rows to the table.

   Answer: accepted, with interim rows. The section "Features" gives the state after C1 to C3,
   C4, C5 and C6. A merge of C5 and C6 does not remove the interim state after C4.

5. **The evaluator keeps code behind `jit`.** `CELL_CORNERS` (`program.rs:24`), `with_roots`
   (`241`), `cell_corners` (`608`), `Workspace::jit_scratch` (`1449`) and `seed_of`
   (`column_bound.rs:227`) have `#[cfg(feature = "jit")]`. In the end state the evaluator has
   no `jit` feature. Proposed answer: the commit that moves the JIT removes these `cfg`
   attributes, and the items become public without a condition.

   Answer: accepted. C5 removes the `cfg` from `CELL_CORNERS`, `with_roots` and `cell_corners`,
   and deletes `Workspace::jit_scratch`. `seed_of` moves to the router in C4 and keeps its
   condition on `density_router/jit`.

6. **Two `fast` features can disagree.** `block_jit.rs:26` and `cell_jit.rs:54` read
   `crate::FAST_PROFILE`, which is `cfg!(feature = "fast")` of `density` (`lib.rs:71`). If
   `density_jit` gets its own `fast`, the workspace can turn on `density/fast` and leave
   `density_jit/fast` off. Then the JIT and the interpreter use different noise. Proposed
   answer: the JIT and the router read `mcrs_minecraft_worldgen_density::FAST_PROFILE` and have
   no `fast` feature. The tests that move with `cfg(feature = "fast")` (`tests/it/main.rs:12`,
   `vanilla_parity.rs:19–21`) read the same constant.

   Answer: accepted. The JIT and the router read `mcrs_minecraft_worldgen_density::FAST_PROFILE`
   and have no `fast` feature.

7. **The router forwards `bevy` for nothing.** The router has no Bevy derive. Only
   `mcrs_minecraft_vanilla_worldgen` turns `bevy` on (`Cargo.toml:34`). Proposed answer: that
   crate turns on `density_function/bevy`, and the router has no `bevy` feature. The router
   tests turn on `eval-count` through a dev-dependency, as `Cargo.toml:39` does today.

   Answer: accepted. The section "Features" now gives `bevy` no forwarder.

8. **The interpreter path cannot be measured as written.** With
   `resolver.feature-unification = "workspace"` (`.cargo/config.toml`), the command of the
   section "Commands" still turns `jit` on. `cargo tree -p mcrs_minecraft_worldgen_generator
   --no-default-features --features bevy -e features -i mcrs_minecraft_worldgen_density` shows
   `feature "jit"` through `mcrs_minecraft_vanilla_worldgen feature "default"`. The same command
   with `cargo --config 'resolver.feature-unification="selected"'` shows only `feature "fast"`.
   Proposed answer: run each bench of both paths with that `--config`, in both trees. The check
   names `mcrs_minecraft_worldgen_density_router`, which does not exist in the "before" tree,
   so it names `mcrs_minecraft_worldgen_density` there.

   Answer: accepted, as a decision under the standing rules. Each `cargo` command of the section
   "Commands" takes the `--config` in both trees, and the check names the crate of each tree.

9. **The measurement has no target.** `.cargo/config.toml` sets `-Zshare-generics=y` for
   `aarch64-apple-darwin` only, and for each profile. The lint baseline uses
   `x86_64-unknown-linux-gnu`. A crate on darwin can link to a generic instance of a crate below
   it and not inline it. The reviewer assumes that rustc copies each `#[inline]` instance into
   the caller and does not share it, but did not check this. **Owner decides**: the target of
   the acceptance, or both targets.

   Answer: closed by a decision under the standing rules. The acceptance uses
   `aarch64-apple-darwin`, where the measurement runs. The assumption about `#[inline]` instances
   under `-Zshare-generics=y` stays unchecked. The list of out-of-line symbols tests it.

10. **The `#[inline]` list misses a per-column path.** `term_bound` (`column_bound.rs:479–487`)
    falls back to `Bounds::Declared`. It runs for each term node of each column:
    `band_is_air`, `column`, `eval`, `term_bound` (`column_bound.rs:257`, `326`, `366`). That
    path reaches `declared_leaf`, which calls `NoiseFunctionParams::range` (`node/noise.rs:64`)
    and `CompiledSpline::range` (`node/spline.rs:36`). The list has `end_island::range` but not
    these two. Proposed answer: add the two, or state why they are left out. `declared_leaf`
    also collects a `Vec` for each spline (`bounds.rs:193`). This is an allocation on a
    per-column path today, and the split does not change it.

    Answer: accepted. The two functions join the `#[inline]` list, with the reason and the note on
    the allocation.

11. **Kernels in the `data` layer.** `CLAUDE.md` puts kernels in the `rules` crates beside
    `data`. The evaluator, the JIT and the router are kernels. `crates/data/` cannot hold them
    and depend on nothing else: `mcrs_minecraft_worldgen_surface` (data) uses them
    (`compile.rs:15–20`, `eval.rs:17`), and `mcrs_minecraft_worldgen_builtin` and
    `mcrs_minecraft_worldgen_feature` (data) depend on the surface crate. The check in
    `xtask/src/layer_dependencies.rs:46–52` rejects a dependency from `data` on `rules`.
    Proposed answer: keep the four crates in `data` now. A later move changes only a directory
    and keeps each crate name. The split of the surface crate comes first. **Owner decides.**

    Answer: accepted, as a decision under the standing rules. The four crates stay in `data`. The
    aquifer crate goes to `rules`, because no `data` crate uses it. "Options not chosen" lists the
    move to `rules` now.

12. **`rust-style` forbids a split by topic.** `.agents/skills/rust-style/SKILL.md:33–36` splits a
    crate "only when a dependency forces the split". Cranelift forces the JIT out, and the
    data pack users force the model out. Nothing forces the cut between the evaluator and the
    router, the cut between the emitter and the JIT driver, or an aquifer crate. Those cuts come
    from the limit of 15 entries. **Owner decides**: record that limit as a determination of
    this RFD that overrides the rule, as RFD 5 does in its determination 12.

    Answer: accepted. Determination 7 records the limit for the crates of this RFD.

13. **The RFD does not name the public paths.** `rust-style` allows one public path for each
    item and prefers private modules with re-exports at the root. The callers change their
    imports in each commit anyway, so the new crates can take that form at no extra cost. The
    key modules are the exception: `tools/mcrs_minecraft_update/src/keys.rs:378–381` requires
    `pub mod <name>_keys;` in `lib.rs`. `router_functions.rs` holds five primary items, and
    `rust-style` names a file after its primary item. Proposed answer:
    `noise_generator_settings.rs`.

    Answer: accepted. The section "Public names of each crate" now states private modules with
    re-exports, the exception for the key modules, and the file `noise_generator_settings.rs`.

14. **The update tool writes a literal path.** `owners.rs:272` holds
    `crate::proto::DensityFunctionHolder`, and the key files take the path from it. C2 changes
    the literal, `OWN_LISTS` (`owners.rs:7`) and the two owners, and runs
    `cargo run -p mcrs_minecraft_update` to write the key files. Nobody edits them by hand. The
    macro `resolve_as_is!` in `lib.rs:73` names `crate::router::NoiseGeneratorSettings` and
    moves with it.

    Answer: accepted. The list of tool changes in "Caller impact" now includes these steps.

15. **Fixtures in `src/`.** `src/beta/fixtures/` holds two JSON files that `beta.rs:170` and
    `224` read with `include_str!`. The RFD does not move them. Proposed answer: they go to
    `tests/fixtures/` of the crate that keeps `beta.rs`.

    Answer: accepted, as a decision under the standing rules. The fixtures move to
    `tests/fixtures/` of the router crate in C4.

16. **Small items.** Each new crate needs an entry in `[workspace.dependencies]` with
    `default-features = false`, like `Cargo.toml:272`. `NO_BEVY_PACKAGES` is an array with a
    fixed length (`xtask/src/checks.rs:54`). An aquifer crate needs a `[profile.dev.package]`
    entry too, because it runs for each point. Each commit regenerates `.deslop-please.allow`
    with `cargo run -p xtask -- lint-baseline`, because the moved findings change their paths.
    Each commit message names `mcrs_minecraft_noise` as the dependency that needs `std`.

    Answer: accepted. "Build settings", "Caller impact" and "Migration" now include each item.

### Answers to the open questions

The numbers below refer to the six open questions of the first draft. The section "Open
questions" now holds one new question.

1. **`beta.rs`**: it stays in the router crate, as proposed. `compile.rs:1097–1120` builds the
   `mcrs:beta/*` noises from it at compile time. A builder parameter makes each caller of
   `RouterBuilder` carry a Beta concern. `beta.rs` needs only `noise` and `random`. The build
   makes the `BetaTerrainNoises` once for each router and gives them in the `NoiseTerrain`.
   `apply_beta_surface` (generator `lib.rs:1181`), which runs for each chunk, makes none.
   Decided under the standing rules. The first answer gave this work to the generator, and
   the section "The router build and the aquifer state of C3" changes it.
2. **Aquifer**: give it a crate, `mcrs_minecraft_worldgen_aquifer`, in `crates/rules/worldgen/`.
   It holds `lib`, `aquifer`, `aquifer_cells`, `aquifer_memory`, `fluid_status` and
   `global_fluid`, and depends on the router, the evaluator, `noise`, `numeric`, `chunk` and
   `glam`. Its users are the generator and `mcrs_minecraft_vanilla_worldgen`, so `rules` is
   allowed. Five files in the generator take its `src/` from 37 to 42 entries. The experiment
   above found no new finding for this crate. `FluidField` (generator `lib.rs:35`,
   `modern_carvers.rs:19`) is one more public name of it. **Owner decides**, because it is a
   new crate. The maintainer chose this crate (determination 5).
3. **`CellLattice`**: two types with one name for one concept is a defect. The generator type
   has `volume`, `cell`, `cell_rows`, `values` and `width` (`lib.rs:50–56`). `cell` and `width`
   come from the router (`cell_size`, `cell_inputs`). Proposed answer: the router type holds
   the volume and the values, and the router pins it by a move, in place of the copy in
   `Workspace::pin_lattice` (`program.rs:1496–1508`). The generator type holds a router
   `CellLattice` and `cell_rows`, and keeps the beard rows and `LatticePlanes`. It gets a new
   name. **Owner decides** the name. Decided under the standing rules: the generator type gets
   the name `ChunkLattice`. The answer to second-pass objection 5 replaces the move by a copy.
4. **The tangle**: no. See objection 1. The maintainer chose the open recursion (determination 6).
5. **Pull requests**: one pull request for each commit, under one umbrella issue. `CLAUDE.md`
   asks for a split across more than one crate group. Here the lines outside the `worldgen`
   group are imports that the move forces, and a commit without them does not build. Each
   pull request deletes the old path of its move, so no migration stays open. Each body says
   why it touches other groups. **Owner decides**, because the rule says otherwise. Decided under
   the standing rules: the six commits stay on one branch, and no pull request comes now. The
   question returns when the branch goes to review.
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

## Second review pass

A third agent that did not write this RFD or the first objections read the revision on commit
`11324a30c`. It checked each answer against the code, and it ran `deslop-please` 0.2.0 on the
real tree and on a skeleton. It did not run a benchmark. The tag **Owner decides** marks a choice
that is not the agent's to make.

Each objection of this pass now has a paragraph "Answer". The author wrote the answers after the
decision on open question 1. The answers change the proposal, so RFD 1 requires a third review
pass. The section "What blocks implementation" gives the steps.

### Status of the first answers

| Objection | Status |
|-|-|
| 1, the tangle | resolved with three more rules; the section "How the recursion is expressed" now gives them |
| 2, the accessors | not resolved; see second-pass objections 1 and 2 |
| 3, 5, 7, 10 to 16 | resolved |
| 4, interim features | resolved; the section "Features" now says when `bevy` moves |
| 6, `fast` | resolved for `src/`; not for the gate of `tests/it/jit.rs`, see second-pass objection 7 |
| 8, the interpreter path | resolved in the text; nobody ran the commands |
| 9, the target | closed by a decision under the standing rules |

### What the skeleton shows

The skeleton is a workspace of three small crates in a temporary directory. It is not in the
repository. The model rows are variants of one final model crate. Each variant passed
`cargo check`, and then `deslop-please` ran on it.

| Layout | Result |
|-|-|
| argument and spline structs generic over `F`; `PointsForm<F>` with `try_from` and `into`; hand-written `Deserialize` of `ProtoSpline<F>`; `owned` a free function in `build.rs` | `tangle` of 3: `owned`, `DensityFunctionHolder`, `ProtoDensityFunction`, in 2 modules |
| the same, `owned` and the builder methods in an `impl` block in `build.rs` | `tangle` of 2 in 2 modules |
| the same, each `impl` of `DensityFunctionHolder` that names `ProtoDensityFunction` in its module | no finding |
| the same, the constant struct in the module of `DensityFunctionHolder` and read by `ClampArguments<F>` | `module-cycle` of `args` and that module |
| the same, the constant struct in a module of its own; `default_multiple` over a trait bound | no finding |
| `CellBounds::{input_count, wrapper_count}` and `NoiseRouter::cell_input_count` that return the `len()` of a `[NodeId]` field, called from a second crate | no finding |
| control: the same, and `CellBounds::inputs` that returns `&[NodeId]`, passed to a function in a second crate | `field-leak` `CellBounds::inputs`, 1 place; the three counts stay silent |

The skeleton does not hold the `dispatch` attribute of `ProtoDensityFunction`, the `Validate`
impls, the custom `Hash` and `Eq` impls, the generated `impl Registered` of `registry_keys.rs`,
or all 17 items of the real cycle. C2 still runs the lint on the real crate.

Two more facts about the lint come from its source (`src/lint/leaks.rs`). A getter that returns
a value that the caller only reads, such as a `len()`, is no leak to the lint. A struct is no
leak either when it keeps none of its fields to itself, or when it has no method of its own that
uses them. So the lint does not decide whether a method is a getter.

### Objections of the second pass

1. **Lines 97–98 stay after C3.** `deslop-please mcrs_minecraft_worldgen_density` lists the uses
   of `CellBounds::inputs` in the router too: `NoiseRouter::new` (`router.rs:212`, it gives the
   inputs to `ColumnBound::new`) and `NoiseRouter::fill_cell_inputs` (`router.rs:329`, through
   `NoiseRouter::cell_inputs`). With `--all-features` it also lists `NoiseRouter::compile_jit`
   (`router.rs:343`). The uses of `CellBounds::wrappers` are `NoiseRouter::pin_lattice_of`
   (`router.rs:469`, `472`). `pub(crate)` changes none of these. Proposed answer: delete the
   accessors in place of `pub(crate)`. `CellBounds` fills its inputs, pins its wrappers, and gives
   its inputs to `ColumnBound::new` and to `DensityJit::compile` from its own methods. It stands
   until the section "Ownership changes" names these methods.

   Answer: accepted. C4 deletes the three accessors. It does not make them `pub(crate)`. The
   section "Ownership changes" names one `CellBounds` method for each use in the router:
   `seeded_plans` for `router.rs:212`, `fill_inputs` for `329`, `compile_jit` for `343`, and
   `pin` for `469` and `472`. `ColumnBound::new` takes the `CellBounds` and calls
   `seeded_plans`. So `cell.rs` names nothing of `column_bound.rs`, and the two modules make no
   cycle. Nobody has run the lint on this shape. C4 runs it.

2. **Three of the replacements are getters.** `CellBounds::input_count`,
   `CellBounds::wrapper_count` and `NoiseRouter::cell_input_count` return the `len()` of a
   private slice to a caller that sizes a buffer. The maintainer forbids a getter that exposes a
   field, and the lint does not find these (skeleton). `CellBounds::same_inputs` is behaviour:
   the type owns the comparison. `fill_inputs_of` and `fill_cell_inputs` are behaviour when they
   size the buffer. Proposed answer, for the surface crate:
   - `NoiseRouter::fill_inputs_of(bounds, ws, volume, out: &mut Vec<f32>)` clears and sizes
     `out`, then fills it. This removes `input_count` from `eval.rs:1426`.
   - `CellBounds::unbounded_corners(corners: &mut Vec<Interval>)` clears `corners` and fills one
     `Interval::INFINITE` for each wrapper. This removes `wrapper_count` from `eval.rs:1786`.

   The generator has no such small answer. It does the arithmetic of the lattice layout,
   `k * volume.len() + index`, with the width in `lib.rs:100–115`, `229–240`, `286–293`,
   `403–415` and `480`. `probe_lattice.rs` sizes `values` and copies columns in `place` with it.
   Only the type that owns the width can own this layout: the router `CellLattice`. That type
   comes in C4, but C3 removes the accessors. **Owner decides**: the router `CellLattice` and its
   layout methods come in C3, or `NoiseRouter::cell_inputs` stays until C4 and C4 removes
   lines 97–98. This is open question 1.

   Answer: decided under the standing rules. The three counts are not added. The surface crate
   gets `fill_inputs_of`, which sizes the buffer of the caller, and
   `CellBounds::unbounded_corners`, in C3. The router `CellLattice` of C4 owns the five layout
   sites of the generator and the copy of `ProbeLattice`. The section "Ownership changes" names
   its methods. `NoiseRouter::cell_inputs` stays public in C3, and C4 removes lines 97–98.

3. **C1 can pass the lint with two data bags.** Lines 99–106 come from `ColumnBound` methods
   that write the fields of `ColumnBoundScratch`: `first_air_row` (`column_bound.rs:147–159`),
   `band_is_air` (`251–252`) and `eval` (`338`). The lint skips a struct that keeps no field to
   itself. So if `ColumnBound` writes each field of `ColumnSeeds` and `IntervalMemo`, the lines go
   and the leak stays. Proposed answer: the RFD names the methods that move. `IntervalMemo` owns
   the reset of its buffers, the next epoch and the next band. `ColumnSeeds` owns the fill of the
   frontier, its plane, `bind`, `serves`, and the lookup that `seed_of` (`column_bound.rs:227`)
   does today.

   Answer: accepted. The section "Ownership changes" names the methods. `ColumnSeeds` has
   `fill`, `bind`, `serves`, `fill_inputs`, `copy_row` and `seed_memo`. `IntervalMemo` has
   `reset`, `next_band`, `column`, `seed` and `evaluate`. `ColumnBound` keeps its own
   plan: the frontier, the terms, the fixed intervals and the seeded plans. It writes no field of
   the two types. C1 does this.

4. **`Compiler` stays a second way to build a router.** The section "Public names of each crate"
   keeps `Compiler` public beside `RouterBuilder`. `NoiseRouter::new` and `CellBounds::new` are
   public today, and the RFD does not change them. The surface crate calls
   `Compiler::{compile, hashed_random, positional_random}` in the closure of
   `build_router_with` (`compile.rs` of the surface crate). Proposed answer: `RouterBuilder`
   offers these three calls, and `Compiler`, `NoiseRouter::new` and `CellBounds::new` become
   `pub(crate)`. If `Compiler` stays public, the RFD gives the reason.

   Answer: accepted, as proposed. `RouterBuilder` is the only way to build a router. It offers
   `compile`, `hashed_random` and `positional_random`. `Compiler`, `NoiseRouter::new` and
   `CellBounds::new` become `pub(crate)` in C3, and `Compiler` leaves the public names of the
   router crate.

5. **Two ways to pin a lattice.** The section "Ownership changes" says that the router pins its
   `CellLattice` by a move, in place of the copy in `Workspace::pin_lattice`. The section "Items
   that become public" makes `Workspace::pin_lattice` public, because `pin_lattice_of` calls it.
   The surface veins (`eval.rs:1426–1450`) and `ProbeLattice` keep a `Vec` and pin by a copy.
   So both paths stay. Proposed answer: the RFD names one path for the three callers. If the
   move is only for the generator, the copy stays and the move goes.

   Answer: accepted. The copy stays and the move goes. The three callers hold a `CellLattice`
   from C4, and `CellBounds::pin` copies each row through `Workspace::pin_lattice`. That method
   reuses the buffer of the slot. Each caller keeps its lattice after the pin, so a move needs a
   second step that gives the buffer back. `Workspace::pin_lattice` stays in the items that
   become public.

6. **The fill of the probe changes path.** The table sends `probe_lattice.rs:25` to
   `fill_cell_inputs`. The existing method of that name tries the JIT kernel first.
   `CellJit::serves` (`cell_jit.rs:80–101`) accepts a volume with the step of the cell, a bottom
   on a cell row and no more rows than the kernel holds. It does not check the width. So the
   column of the probe, 1 by `rows` by 1 at the cell step, can take the JIT path. Today the probe
   uses only the interpreter, through `fill_nodes`. The test
   `jit_cell_inputs_match_the_interpreter_bit_for_bit` uses lattices of whole chunks. Proposed
   answer: the probe keeps the interpreter, through a fill that sizes its buffer (objection 2),
   or the RFD states that the probe takes the JIT path and a test covers one column.

   Answer: the probe takes the path of `fill_cell_inputs`, which can be the JIT path. The section
   "The path of the probe" gives the reason. C4 adds the column of the probe, 1 by `rows` by 1,
   to the test `jit_cell_inputs_match_the_interpreter_bit_for_bit`. The test compares it bit
   for bit with the interpreter, and checks that the kernel serves it when `FAST_PROFILE` is
   true. That the kernel serves a column comes from a read of `CellJit::serves`. Nobody has run
   it.

7. **`tests/it/jit.rs` is a test of the router.** It calls `NoiseRouter::compile_jit`, it reads
   `Workspace::take_count`, and it uses the helper `vanilla_parity::dimension_router`, which moves
   to the router crate with `vanilla_parity.rs`. In the JIT crate it needs that helper from
   another crate and a dev-dependency on the router. Its gate
   `cfg(all(feature = "jit", feature = "fast"))` (`tests/it/main.rs:12`) names two features that
   the JIT crate does not have. `tests/it/aquifer.rs` has no such fault: it uses no helper of
   another test module. Proposed answer:
   `jit.rs` stays in the router crate behind `density_router/jit`, and it reads
   `FAST_PROFILE` in place of `feature = "fast"`. Then the row `eval-count` of the section
   "Features" holds as written.

   Answer: accepted. `jit.rs` stays in the router crate behind `density_router/jit`, and it reads
   `FAST_PROFILE`. When `FAST_PROFILE` is false, the test checks that no kernel compiles. The
   sections "Features" and "Caller impact" now say so.

8. **The list of symbols does not compare as written.** Apple `nm` 21 (llvm-nm) takes
   `nm -C --defined-only` on darwin. The command ran on a release build of the binary `mcrs` of
   another worktree of the same repository. Each line starts with an address, and the split changes
   each crate path. So a sorted "before" list and a sorted "after" list differ on almost every
   line. Proposed answer: use `nm -C -j --defined-only`, compare the count, and read each name of
   the "after" list that has no match after the change of the crate path.

   Answer: accepted. The section "Acceptance" now gives `nm -C -j --defined-only`, a `sed` step
   that replaces each crate name with one token, a count, and `comm -13`. The `grep` also takes
   `mcrs_minecraft_worldgen_aquifer`, because items of the density crate move into it. Without
   it, the "after" count drops and can hide a new symbol.

### What blocks implementation

The state stays `prediscussion`. Implementation starts only after two steps:

1. The answers above change the proposal, so a third review pass reads this revision (RFD 1).
   It checks each answer against the code. If it can, it runs the lint on a skeleton of the
   methods of `CellBounds`, `CellLattice`, `ColumnSeeds` and `IntervalMemo`.
2. The maintainer reads the RFD after that pass.

The third review pass ran. The section "Third review pass" gives its result.

The first commit that each objection changes:

| Objection | First commit |
|-|-|
| 3 | C1 |
| 4 | C3 |
| 2 | C3 for the surface crate; C4 for the generator and the probe |
| 1, 5, 6, 7 | C4 |
| 8 | the measurement after C6 |

## Third review pass

A fourth agent that did not write this RFD or the earlier objections read the revision on commit
`91f8a0939`. It checked each second-pass answer against the code. It ran `deslop-please` 0.2.0 on
the real crate and on a skeleton of the state after C4. The skeleton does not hold the interim
shape of C3 (`fill_inputs_of` into a `Vec<f32>`). That shape rests on the second-pass skeleton.
It did not run a benchmark. The
tag **Owner decides** marks a choice that is not the agent's to make.

The pass corrected two line references in the section "Ownership changes": `column`
(`column_bound.rs:311–315`, `327`) and `evaluate` (`column_bound.rs:338–371`). The pass changed
no part of the proposal. Each objection below has a "Proposed answer". The author added an
"Answer" to objections 1 to 7 later.

The fourth review pass replaces parts of the answers to objections 2, 3, 4, 5 and 8. This
section keeps them as a record. Where an answer names `RouterScratch`, `fill_jit(cell, jit)`,
`IntervalMemo::seed` or `IntervalMemo::column`, the section "Fourth review pass" gives the
shape that holds now.

### Status of the second-pass answers

| Objection | Status |
|-|-|
| 1, the uses inside the router | resolved for `seeded_plans`, `fill_inputs` and `compile_jit`; `pin` and `chain_bound` need a path to the values of `CellLattice`, see third-pass objection 2 |
| 2, the counts | resolved: no count is added; `same_inputs` and `unbounded_corners` give no field to the caller |
| 3, two data bags | resolved for `IntervalMemo`; not for `ColumnSeeds::bind`, see third-pass objection 1; C1 does not build as written, see third-pass objection 3 |
| 4, `Compiler` | resolved; each direct caller of `Compiler`, `NoiseRouter::new` and `CellBounds::new` outside the crate is in the surface crate (`compile.rs`) |
| 5, two pins | resolved: one copy path |
| 6, the probe | resolved in the text; nobody ran the column of the probe on the JIT |
| 7, `tests/it/jit.rs` | resolved |
| 8, the symbol list | resolved in the text; nobody ran it on two trees |

Other checks of the focus of this pass:

- **One way.** `RouterBuilder` is the only public way to build a router after C3. One copy path
  pins a lattice. `NoiseRouter::fill_nodes` has no caller after C4, see objection 5.
- **C2.** `proto/`, `noise_settings.rs`, the three key files and `router.rs:29–169` name no item of
  the evaluator other than `Tiling` and `DistanceMetric`. A test in `proto/mod.rs:310` names
  `NoiseGeneratorSettings`, which moves in C2 too.
- **Features.** The table of interim states holds for `jit`, `fast`, `bevy` and `eval-count`. The
  aquifer crate is the exception, see objection 7.
- **No reverse edge.** A `grep` of `crate::<module>` in `src/` of the crate looked for a file that
  stays in a commit and names a file that leaves in it. It found only edges that the RFD removes
  already: `router.rs` names `global_fluid` (C3); `lib.rs:75` and `proto/mod.rs:310` name
  `router::NoiseGeneratorSettings` (C2); `program.rs:100` and `1450` name `jit_scratch` (C5).
  No file of the evaluator names a file of the emitter (C6). Nothing compiled the split, so this
  is a read, not a build.

### What the skeleton shows

The skeleton is a workspace of four small crates in a temporary directory. It is not in the
repository. `ev` stands for the evaluator, `rtr` for the router of C4, `gen` for the generator
and `surf` for the surface crate. Each variant passed `cargo check`, and then `deslop-please` ran
on `rtr`, `gen` and `surf`. The `rtr` modules are `cell`, `cell_lattice`, `column_bound`,
`column_seeds`, `interval_memo`, `router`, `router_scratch`, `router_key` and a stub of `CellJit`.

| Variant | Result |
|-|-|
| the methods as the RFD names them; `CellLattice` lends its values through `values_mut` and its volume through `volume`, because the RFD names no other path | `field-leak` `CellLattice::values`, 3 places in 3 modules (`CellBounds::fill_inputs`, `ColumnSeeds::fill_inputs`, the JIT fill of `NoiseRouter::fill_cell_inputs`); `field-leak` `CellLattice::volume` (`CellBounds::pin`); `field-leak` `ColumnSeeds::owner`, "through `ColumnSeeds::bind`" |
| `CellLattice::fill_rows(items, fill)` gives one row and the volume to a closure for each item; `CellLattice::pin(ws, cells)` calls `Workspace::pin_lattice`; `ColumnSeeds::fill` takes the router key; `bind` goes; the JIT fill goes through `fill_all(fill)`, which only gives the whole buffer to a closure | `field-leak` `CellLattice::{values, volume}` "through `CellLattice::fill_all`", 1 place: the lint takes `fill_all` as an accessor |
| the same, and `fill_all` checks the row count before it gives the buffer | no finding |
| the same, and `CellLattice::fill_jit(cell)` runs the kernel over its own values in place of `fill_all` | no finding |

The real crate today gives the same `owner` finding: `ColumnBoundScratch::owner` is known in
`NoiseRouter::final_density_first_air_row` (`router.rs:513`) "through `ColumnBoundScratch::bind`".

Limits of the skeleton:

- The `ev` crate is a stub. Its own findings are not facts about the real evaluator.
- No code is behind a `jit` feature, and `CellJit` is a module of `rtr`, not a crate.
- `IntervalMemo::evaluate` takes three closures: the node of an id, the lifetime class of a node,
  and the bound of a node with a read view of the memo. These are not the three closures of the
  RFD (objection 4). The walk does not hold the arm choice of `RangeChoice` and
  `IntervalSelect`. The read view is a `&dyn Fn`, which the real code cannot use.
- `RouterScratch` has four `pub(crate)` fields and no method. The lint is silent on it for that
  reason only.

These facts about the lint come from its source (`src/lint/leaks.rs`,
`src/treesitter/resolve/wrappers.rs`). An accessor is a method that computes nothing and only
gives out or writes fields of its own type. Its callers are users of those fields. A setter such
as `bind` is an accessor. `fill_all` without the check is an accessor too: it computes nothing,
and it calls a parameter with its fields. A body that computes something (an operator, control
flow, a call that is not a pass-through) is not an accessor. So the check is enough to silence
the lint, and the lint cannot tell a lender with a check from a method with behaviour.
`fill_jit` calls a method of another type with its fields and is not an accessor either. Both
shapes give the whole buffer to the kernel.

### Objections of the third pass

1. **`ColumnSeeds::bind` keeps the `owner` leak.** The section "Ownership changes" moves `bind`
   into `ColumnSeeds` "as on `ColumnBoundScratch` today". `bind` only writes `owner`, so the lint
   takes it as a setter. The router calls it (`router.rs:513`), so baseline line 103 stays under
   the path `ColumnSeeds::owner` (skeleton, first row). The target of zero lines fails.

   Proposed answer: `bind` goes. `ColumnSeeds::fill` takes the `RouterKey` and sets the owner
   when it fills the frontier. `ColumnBound::first_air_row` takes the key from the router. The
   skeleton gives no finding with this shape. This changes one behaviour. Today
   `final_density_first_air_row` binds the scratch also when the router has no column bound.
   With the answer, the scratch then keeps its last owner. The values of the scratch still come
   from that owner, and only that owner reads them. So no fill reads wrong values, but a test
   must show it.

   Answer: accepted, except the test. `bind` goes. `ColumnSeeds::fill` takes the `RouterKey`
   and sets
   the owner with the frontier. The section "Ownership changes" says so. The behaviour change is
   safe for this reason: each read of the seeded plane needs a column bound
   (`router.rs:321–325`, `394`). The seeded plans check that the plane covers the volume
   (`seed_origin`, `program.rs:354`), and so does `copy_row`. A router without a column bound
   writes nothing into the scratch and never reads it. So the owner reads only values that it
   filled itself, for the same plane. The part "a test must show it" is rejected. A case "A
   seeds, a router without a column bound runs, A fills" cannot fail for a reason that the test
   `the_cell_inputs_seeded_by_the_column_bound_match_an_unseeded_fill` does not cover already,
   because the second router changes no state. The change adds no read path.

2. **`CellLattice` has no named path to its values.** `CellBounds::fill_inputs`, `pin` and
   `chain_bound`, `ColumnSeeds::fill_inputs` and the JIT fill of `fill_cell_inputs` read or write
   the values of a `CellLattice`. The section "Ownership changes" says that `cell_lattice.rs`
   names no item of `cell.rs` or `column_bound.rs`. So these callers must call a method of
   `CellLattice`, and the RFD names none. A getter of the values or of the volume gives two new
   lines in C4 (skeleton, first row). C4 then trades lines 97–98 for two new ones.

   Proposed answer: `CellLattice` gets these `pub(crate)` methods:
   - `fill_rows(items, fill)` gives the volume and one row of the values to `fill` for each item.
     `CellBounds::fill_inputs` and `ColumnSeeds::fill_inputs` use it.
   - `pin(ws, cells)` copies each row through `Workspace::pin_lattice`. `CellBounds::pin` gives
     the cell of each wrapper. This keeps one pin path (second-pass objection 5).
   - a hull of one row at a corner, for `CellBounds::chain_bound`.
   - for the JIT fill, one of two shapes. **Owner decides**:
     - `fill_jit(cell)`, behind `density_router/jit`: the lattice runs the kernel over its own
       values. `cell_lattice.rs` then names `CellJit` of the JIT crate. It still names no item of
       `cell.rs` or `column_bound.rs`.
     - `fill_all(fill)`, which checks the row count and gives the whole buffer to a closure. The
       lint is silent only because of the check. This is a lender, not behaviour.

   The skeleton gives no finding with either shape. The lint silence does not choose between
   them. `fill_jit` keeps the call of the kernel in the type that owns the layout, and
   `fill_all` keeps `cell_lattice.rs` free of the JIT crate.

   Answer: accepted. The maintainer chose `fill_rows`, `pin`, `row_hull` and `fill_jit`
   (determination 8). `fill_all` is not used. The real `CellJit::fill` takes the `JitScratch`
   too (`router.rs:382`), so, proposed: the method is `fill_jit(cell, jit)`. The router gives it the
   `JitScratch` of the `RouterScratch`. The section "Ownership changes" names the four methods.
   `cell_lattice.rs` names `CellJit` and `JitScratch` behind `jit`, and still names no item of
   `cell.rs` or `column_bound.rs`. The skeleton ran `fill_jit(cell)` without the `JitScratch`.
   Nobody ran the shape with the second parameter.

3. **C1 does not build as written, and the holder of the two types is a bag.** C1 "changes no
   other crate". But `ColumnBoundScratch` is public, and the generator holds it (generator
   `lib.rs:39`, `380`, `439`). `NoiseRouter::fill_cell_inputs` and
   `NoiseRouter::final_density_first_air_row` take it. The tests `tests/it/column_bound.rs` and
   `tests/it/jit.rs` of this crate make it too. When C1 replaces it with `ColumnSeeds` and
   `IntervalMemo`, the generator does not build. Three shapes exist. **Owner decides**:
   - C1 keeps `ColumnBoundScratch` as a struct that holds a `ColumnSeeds` and an `IntervalMemo`
     and has no method. The router reads its two fields. The lint is silent because the struct
     has no method, not because it has behaviour. This is the bag of second-pass objection 3, one
     level up. C4 replaces it with `RouterScratch`.
   - C1 adds `RouterScratch` and changes the generator and the tests. Then C1 is not inside the
     crate.
   - C1 changes the generator to hold the two types, and C4 changes it again to hold
     `RouterScratch`.

   `RouterScratch` of C4 has the same property in each shape. It holds a `Workspace`, a
   `ColumnSeeds`, an `IntervalMemo` and, from C5, a `JitScratch`. Each `NoiseRouter` method that
   takes it reads its fields. The lint is silent on it only because it has no method. The RFD
   says what `RouterScratch` holds, but not that it is a bag by design. Proposed answer: the RFD
   states that `RouterScratch` is the one scratch bag of the router, that it has no method, and
   that a method on it later gives one `field-leak` for each field.

   Answer: accepted for the build of C1. The maintainer chose the second shape (determination
   9). C1 adds `RouterScratch`, changes the generator and the two tests, and is no longer inside
   the crate. The section "Migration" names the sites. To change the generator once, C1 gives
   `RouterScratch` its final content: the `ColumnSeeds`, the `IntervalMemo` and the `JitScratch`.
   C1 deletes `Workspace::jit`, not C5. The skeleton put the `Workspace` in `RouterScratch`. This
   answer does not, and the section "Ownership changes" gives the reason: the surface crate pins
   and fills with one Workspace. Nobody ran the lint on this shape. C1 runs it.

   Two consequences are not resolved:
   - Without `jit`, `fill_final_density` does not read the `RouterScratch`. An unused parameter
     needs an `expect`, or a `cfg` on the parameter and on each call. The RFD does not take
     either. See the section "Open questions".
   - The second half of the objection stands. `RouterScratch` has fields and no method, and the
     lint is silent only for that reason. `ColumnBound::first_air_row` takes the `ColumnSeeds`
     and the `IntervalMemo` as two parameters, which the router takes from the fields of
     `RouterScratch`. Proposed reason: each part owns its behaviour, and the scratch only groups
     the buffers that the caller owns, one for each thread. A method on `RouterScratch` later
     gives one `field-leak` for each field. The maintainer has not decided if this is a
     composition or a bag. See the section "Open questions".

4. **The closures of `IntervalMemo::evaluate` do not fit the state that the memo owns.** The
   RFD gives three closures: the inputs of a node, the test that a node is done, and the bound of
   one node. The test that a node is done reads the stamp of the node and the epoch or the band.
   The memo owns these. The choice of the next input of `RangeChoice` and `IntervalSelect`
   (`column_bound.rs:405–452`) and the bound of a node read the values of the memo. So
   `ColumnBound` cannot write these closures without a read of the memo. Also, `column(at,
   compute)` runs `seed_memo` and `evaluate` in `compute`, so `compute` takes the memo as `&mut`.

   Proposed answer: the memo owns the test that a node is done. `ColumnBound` gives the lifetime
   class of each node: fixed, one band or one evaluation. The memo defines that enum, and `Term`
   stays in `column_bound.rs`. The closure for the next input and the closure for the bound take
   a read view of the memo that gives the interval of a node that is done. The view is a type or a
   generic parameter, not `&dyn`. `compute` of `column` takes `&mut IntervalMemo`. The skeleton
   gives no finding with this shape, but without the arm choice.

   Answer: accepted, as proposed. The memo owns the test that a node is done. `ColumnBound`
   gives the lifetime class of each node, the next input of a node, and the bound of a node. The
   next input holds the arm choice of `RangeChoice` and `IntervalSelect`. The last two closures
   read the intervals of the inputs through `DoneIntervals`, a read view of `interval_memo.rs`.
   `compute` of `column` takes `&mut IntervalMemo`. The section "Ownership changes" says so.
   Nobody ran the walk with the arm choice. C1 runs the lint on it.

5. **Two public names and one public method have no use after C4.** `ColumnSeeds` and
   `IntervalMemo` are in the public names of the router crate. After C4, `RouterScratch` holds
   them, and no public method takes them. Each caller of `NoiseRouter::fill_nodes` passes the
   cell inputs (generator `probe_lattice.rs:52`, `tests/carving/cell_census.rs:34`; surface
   `eval.rs:1440`, `tests/it/cell_bounds.rs:134`; `tests/it/column_bound.rs:32`, `123`, `165` and
   `tests/it/jit.rs:72` of this crate). C4 deletes the accessor that gives the cell inputs. So
   `fill_nodes` has no caller in the workspace after C4. Proposed answer:
   `ColumnSeeds` and `IntervalMemo` are `pub(crate)`. C4 deletes `fill_nodes`, or the RFD names
   its caller.

   The fourth pass replaces the part of this answer on `ColumnSeeds`: it removed
   `RouterScratch`, so the generator makes and holds the `ColumnSeeds`, and the type is public.
   Its methods and `IntervalMemo` stay `pub(crate)`.

   Answer: accepted. `ColumnSeeds` and `IntervalMemo` are `pub(crate)` from C1 and leave the
   public names of the router crate. A user makes a `RouterScratch` through `Default`. C4 deletes
   `fill_nodes`. Its callers change as follows:
   - `tests/it/column_bound.rs:32`, `123`, `165` and `tests/it/jit.rs:72` of this crate take the
     interpreter reference from `fill_cell_inputs` on a router without kernels and with an empty
     `RouterScratch`;
   - generator `tests/carving/cell_census.rs:34` fills a part of the lattice of the final density.
     It takes `fill_cell_inputs` with an empty `RouterScratch`;
   - surface `tests/it/cell_bounds.rs:134` fills the inputs of the final density or of a vein
     (`check_root`, lines 118–135). It takes `fill_cell_inputs` for the final density and
     `fill_inputs_of` for a vein;
   - surface `eval.rs:1440` and generator `probe_lattice.rs:52` change in C3 and C4, as the
     sections above say.

6. **The table of the uses of `NoiseRouter::program` misses sites.** C3 removes
   `NoiseRouter::{program, aquifer, beta_noises}`. These sites use them, and the RFD does not list
   them:
   - generator `lib.rs:682`: `aquifer()` for the barrier root;
   - surface `tests/it/cell_bounds.rs:111` (`bounds.eval(router.program(), ...)`) and `154`
     (`program().fill`);
   - `tests/it/aquifer.rs:72`, `82` and `204`, and `tests/it/vanilla_parity.rs:148` of this
     crate.

   Each has a replacement that the RFD names already: the `AquiferConfig` from `RouterBuilder`,
   the general cell bound method, and `NoiseRouter::fill_roots`. Proposed answer: the table lists
   them, so that C3 does not stop on a test that does not build.

   Answer: accepted. The table of the section "Ownership changes" lists each site. A `grep` of
   `.program()` and `.aquifer()` outside `src/` of the crate found eight more fills of a root, in
   tests and in surface `compile.rs:1060`. The table lists them too. `aquifer.rs:82`
   is a fill of a root, so it goes to `fill_roots`. Generator `lib.rs:682` and
   `tests/it/aquifer.rs:72` and `204` read a root of the aquifer, so they take the
   `AquiferConfig` that `RouterBuilder` gives.

7. **The aquifer crate depends on the router before the router crate exists.** C3 makes
   `mcrs_minecraft_worldgen_aquifer`. The crate map gives it a dependency on `density_router`,
   but that crate comes in C4. In C3 the aquifer crate depends on `density`, which still holds the
   router. `tests/it/aquifer.rs` moves in C3 and uses `mcrs_minecraft_worldgen_fixtures`.
   Proposed answer: C3 gives the aquifer crate a dependency on `density` and a dev-dependency on
   the fixtures crate. C4 changes the dependency to `density_router`. The section "Features" or
   "Migration" says so.

   Answer: accepted, as proposed. Steps C3 and C4 of the section "Migration" say so. The crate map
   gives the state after C6.

8. **`IntervalMemo::seed` is a setter of one slot.** It writes the exact interval of one node,
   and it gives nothing back. The lint does not see it as a setter, because it makes the
   interval. The values of the frontier and the memo have two owners, so one of them must write
   into the other. This stands as a note. It does not block.

### What blocks implementation after the third pass

The state stays `prediscussion`. Objections 1, 2 and 3 show that a claim of the RFD is false:
the target of zero lines (1, 2) and "C1 changes no other crate" (3). So the RFD is not ready for
the maintainer yet. Each has a proposed answer that the skeleton checked, except the choices
that have the tag **Owner decides**.

1. The author answers objections 1 to 7. Objection 8 needs no change.
2. The maintainer decides the shape of the JIT fill (objection 2) and the shape of C1
   (objection 3).
3. The answers change the proposal, so RFD 1 requires a new pass. That pass can be limited to the
   answers of this pass.

The author answered objections 1 to 7 on commit `0803e7e69`. Each has an "Answer" above. The
maintainer decided the JIT fill (determination 8) and the shape of C1 (determination 9). The
state stays `prediscussion`. A fourth pass reads only the answers of this pass. It checks these
points:

- the content of `RouterScratch` without the `Workspace`, and the sites of C1 in the generator;
- `CellLattice::fill_jit(cell, jit)` and `DoneIntervals` with the arm choice, in the skeleton;
- the two open questions of the section "Open questions".

The fourth review pass ran. The section "Fourth review pass" gives its result.

The first commit that each answer changes:

| Objection | First commit |
|-|-|
| 1, 3, 4 | C1 |
| 5 | C1 for `pub(crate)`; C4 for `fill_nodes` |
| 6, 7 | C3 |
| 2 | C4 |

## Fourth review pass

The fourth review pass read the answers of the third pass on commit `6398df09c`. Its objections
and the decisions of the maintainer are below. The author then wrote a new ownership of the
router scratch and ran it in a skeleton. Nobody ran a benchmark, and nobody compiled the real
crate with the new shape.

### Objections of the fourth pass

1. **`RouterScratch` is a bag.** It holds a `ColumnSeeds`, an `IntervalMemo` and a `JitScratch`
   in `pub(crate)` fields, and it has no method. `ColumnBound::first_air_row` takes two of the
   parts as separate parameters. The lint is silent only because the type has no method. This
   is open question 2 of the third pass. The maintainer decided: no exception. A shape that
   needs an exception shows a fault of the design, so the scratch gets a new design.

   Answer: `RouterScratch` goes, and no type takes its place. Each part has one owner that does
   the work on it.
   - The object that holds the invariant is `ColumnSeeds`. The key of the router gives the
     plane, the plane gives the frontier values, and the values of one column give the
     intervals of the memo. So `ColumnSeeds` owns the `IntervalMemo` as a private field, and it
     seeds and runs the memo in its method `column`.
   - `ColumnBound` cannot own the seeds or the memo. It is a field of the router, and each
     thread reads the router by `&self`. It holds its `RouterKey`, and it is the only caller of
     `ColumnSeeds`.
   - The kernel cannot own the `JitScratch`, for the same reason. `CellLattice` owns it: each
     of its buffers holds its data for each column of the lattice that the kernel fills.
   - `HeightProbe` needs no part. It gives an empty `ColumnSeeds` to the fill.

2. **The scratch parameter of `fill_final_density` without `jit`.** This is open question 1 of
   the third pass. The maintainer decided: the corner buffer moves into `Workspace`, and
   `Program::cell_corners(ws, volume, target, cells)` gives `Option<&[f32]>`.

   Answer: applied. `BlockJit::fill` takes no `JitScratch`, and `JitScratch` loses `corners`.
   `fill_final_density(ws, volume, out)` keeps its signature in each feature set. `CELL_CORNERS`
   stays private, and generator `lib.rs:640` does not change.

3. **Two items of the JIT are missing from the public list.** The router calls
   `JitScratch::xz_inputs` (`router.rs:378`) and `XzGather::gather` (`router.rs:452`). The
   section "Items that become public" does not name them.

   Answer: neither becomes public, because each gives a field out. `CellJit` takes the fields
   of `XzGather`, and `CellJit::fill` fills its horizontal inputs through `JitScratch::fill_xz`.
   The router gives only a closure that fills one row from the seeds. `DensityJit` goes with
   its three getters, and the router holds its two kernels. `KernelBuffers`, a struct of four
   `pub(crate)` fields without a method, goes too. `JitScratch::run` makes the frame of the
   kernel from its own buffers.

4. **`CellLattice::fill_jit` needs the `JitScratch`.** Determination 8 named `fill_jit(cell)`,
   and the answer to third-pass objection 2 added a second parameter from `RouterScratch`.

   Answer: the lattice owns the `JitScratch`, so the method takes none. It is
   `fill_jit(cell, program, ws, seed)`. Determination 8 gives the new parameters.

5. **A proposal: `ColumnBound` stores the lifetime of each node.** In the revision before this
   one, the lifetime comes through a closure, and the closure makes `DoneIntervals` generic.

   Answer: accepted. `ColumnBound` stores one `Lifetime` for each node. A fixed `Lifetime`
   carries its interval, so the fields `terms` and `fixed` become one slice, and
   `IntervalMemo::reset` goes. The seeds come to `IntervalMemo::evaluate` as an iterator, so
   `IntervalMemo::seed` goes. That was the setter of third-pass objection 8.

6. **A proposal: C1 lists `LatticeBlocks::fill` (generator `lib.rs:384`).** With
   `RouterScratch`, that method lends the scratch by `&mut`.

   Answer: not needed. `fill_cell_inputs` takes `&ColumnSeeds`, as it takes
   `&ColumnBoundScratch` today. So `LatticeBlocks::fill` does not change, and C1 changes only
   the type at generator `lib.rs:39`, `380` and `439`.

The author wrote this list from the brief of the pass, not from its own text. Objections 1 to
4 are the faults that the brief names. Items 5 and 6 are the two optional changes that it names.

### What the skeleton shows

The skeleton is a workspace of six small crates in a temporary directory. It is not in the
repository. `ev` stands for the evaluator, `emit` for the emitter, `jit` for the JIT crate,
`rtr` for the router, `gen` for the generator and `surf` for the surface crate. `rtr` has a
feature `jit` with an optional dependency on `jit`. The skeleton holds:

- `ColumnBound` with the parameters of `first_air_row`, `band_is_air` and `column`, and the arm
  choice of `RangeChoice` and `IntervalSelect`;
- `ColumnSeeds` with its five methods, and `IntervalMemo` with `next_band`, `evaluate` and
  `DoneIntervals`;
- `CellLattice` with the `JitScratch` and `fill_jit` behind `jit`;
- `CellJit::{compile, fill}`, `BlockJit::fill` with `Program::cell_corners`, and
  `JitScratch::{fill_xz, place_columns, run}`, each with its full parameter list;
- `ColumnSeeds::fill_inputs` and `ColumnBound::fill_inputs` in both forms: with a `CellLattice`,
  and with `volume` and `out` for C1 to C3;
- the router with its two kernels, and the probe with an empty `ColumnSeeds`.

Six functions have seven parameters with `self`, which is the limit of the lint:
`ColumnSeeds::fill`, `ColumnSeeds::column`, `ColumnSeeds::fill_inputs` in its C1 form,
`CellJit::fill`, `JitScratch::fill_xz` and `JitScratch::run`. A new parameter on one of them
needs a new shape.

No file has an `allow` or an `expect`. Each command ran at the root of the skeleton, with
`deslop-please` 0.2.0 and the lint driver `lints/target/release/mcrs-lint-driver` of this
repository.

| Command | Result |
|-|-|
| `RUSTC_WORKSPACE_WRAPPER=<driver> cargo check --workspace --all-targets --config 'build.warnings="deny"'` | no diagnostic |
| the same with `--features gen/jit` | no diagnostic |
| `deslop-please --lang rust` | no finding in `rtr`, `jit`, `emit`, `gen` and `surf`; one `shallow-module` in the stub `ev` |
| `deslop-please --lang rust --all-features` | the same |
| control: a method that gives `&mut` of the values of `ColumnSeeds`, and one behind `jit` that gives `&mut` of the `JitScratch` of `CellLattice` | `field-leak` `ColumnSeeds::values`; with `--all-features` also `field-leak` `CellLattice::kernel` |
| control: a function with eight parameters, checked with the driver | `mcrs::too_many_arguments` |

Limits of the skeleton:

- The `ev` crate is a stub. Its finding is not a fact about the real evaluator.
- The kernels are safe function pointers, not Cranelift code. The bound of a node is a stub.
- `ColumnBound::fill_inputs`, `CellLattice::fill_jit` and `CellBounds::compile_jit` each make
  one call that lends fields of their type to another type. The lint does not report them, and
  it cannot tell such a call from a forward. In each of them the work needs fields of two
  types, so one type lends its fields to the other. No caller gets a field back.

### Unverified after the fourth pass

- A seeded node outside the frontier keeps an old value in the memo. The section "Ownership
  changes" gives the reason that no walk reads it. The tests of the column bound check it in C1.
- `CellJit::compile` gives no kernel when the gather of its horizontal inputs fails. Today
  `compile_jit` reports a kernel in that case, and each fill takes the interpreter. No fill
  changes its values. C1 states this change in its commit message.
- Each lattice that a kernel fills keeps its own `JitScratch`. Nobody measured the memory. The
  measurement after the split covers it.
- The C1 form of the JIT fill is not in the skeleton. In C1 to C3, the router takes the
  `JitScratch` out of `Workspace::jit` for the call of `CellJit::fill`, as it does today
  (`router.rs:374`, `383`).
- With `--all-features`, the finding `field-leak` `Workspace::jit` stays until C4.

### What blocks implementation after the fourth pass

The state stays `prediscussion`. No question is open. The answers change the sections
"Determination", "Ownership changes", "Items that become public" and "Migration". So RFD 1
requires a new pass. It can be limited to this section and to the types `ColumnBound`,
`ColumnSeeds`, `IntervalMemo`, `CellLattice`, `CellJit`, `BlockJit` and `JitScratch` of the
section "Ownership changes". The maintainer reads the RFD after that pass.

The first commit that each answer changes:

| Objection | First commit |
|-|-|
| 1 | C1 for `ColumnSeeds`; C4 for the `JitScratch` in `CellLattice` |
| 2, 3, 5 | C1 |
| 4 | C4 |

## Fifth review pass

The fifth review pass read the ownership of the fourth pass on commit `834b6b782`. It found two
faults that block the work, and it named smaller changes. The author changed the design and
ran each new shape in the skeleton. Nobody ran a benchmark, and nobody compiled the real crate
with the new shape.

### Objections of the fifth pass

1. **A seeded node outside the frontier reads an old value.** In the skeleton of the fourth
   pass, the test that a node is done gives the memo slot of a seeded node without a stamp
   check, and nothing resets the memo. So such a node reads the value of an earlier column or
   of an earlier router. Today it reads `Interval::NAI`, because each fill copies `fixed` into
   the values. The pass adds: `Term` has five variants, `Lifetime` has four, and the text does
   not say where `Unused` goes.

   Answer: only a frontier node is seeded. `ColumnBound::new` makes the lifetimes in the pass
   that makes the frontier. A frontier node gets `Seeded(k)`. An `Exact` node outside the
   frontier and an `Unused` node get `Fixed(Interval::NAI)`, which is the value of today. The
   table of `ColumnBound` in the section "Ownership changes" gives each `Term`. The test that
   a node is done reads the seed `k` from the `SeedColumn` of the column. So the memo holds no
   value of a seeded node, and the loop that copies the seeds goes. Its `NaN` check stays as
   a read before the walk. `ColumnSeeds::column` loses its parameter `nodes`. The item "a
   seeded node outside the frontier keeps an old value" of the fourth pass is closed: no such
   node exists.

2. **Three functions with seven parameters hide value types.**
   - The gather root and its nodes go together through `ColumnSeeds::fill`,
     `JitScratch::fill_xz`, `CellJit` and `ColumnBound`. A call with nodes and without a
     gather fills the horizontal inputs with zeros.
   - `JitScratch::run` takes two group indices, two counts that its own state holds, and two
     parts of one kernel.
   - `ColumnSeeds::column` takes the frontier only to copy the seeds.

   Answer:
   - `Gather` owns the root and the nodes. `Program::gather` gives `Option<Gather>`, and
     `Program::fill_gathered` takes the `Gather`. `ColumnBound` and `CellJit` hold an
     `Option<Gather>` in place of the pair, and `ClimatePlan` holds a `Gather`. `JitScratch::fill_xz` takes a
     `&Gather`, and a `CellJit` without one does not call it. So no call can give nodes
     without a gather.
   - `JitScratch::run(kernel, groups)` takes a `&CellKernel` and a `Range<usize>`. The count
     of columns comes from the state that `place_columns` writes. The count of horizontal
     planes is a field of the `CellKernel`. `CellKernel` is a type with private fields and
     methods in a file of its own, not only a parameter.
   - `ColumnSeeds::column` has `self` and five parameters, by the answer to objection 1.

   The pass proposed that the length check of the horizontal inputs goes. It stays, in
   `CellKernel::call`. In the real crate the kernel is `unsafe` code that reads one slot of
   each horizontal plane for each column (`cell_jit.rs:154–161`). The check is the proof of
   that call. It now reads the state of the scratch and of the kernel, and no parameter of a
   caller. When it fails, the fill takes the interpreter.

   The pass proposed `Gather::len`. It is not added. `Gather::reset_rows` sizes the buffer
   of a caller, and `SeedColumn` needs no count. So the decision on counts under the standing
   rules holds for `Gather` too.

3. **Smaller changes.** Each is applied.
   - The parameter lists and the proposed details leave determinations 8 and 9. The section
     "Ownership changes" holds them, and the maintainer confirms the two determinations again.
   - `ColumnSeeds::fill` starts a new band itself.
   - `CellLattice::fill_jit` and `CellJit::fill` have the name of the seam between the router
     crate and the JIT crate.
   - The pass asked for a trial of a second shape for `ColumnBound::fill_inputs`, in its two
     forms, and `copy_row`: the router gives the `ColumnBound` to methods of `ColumnSeeds` as
     a plan. The section "What the skeleton shows after the fifth pass" gives the result. The
     two methods stay on `ColumnBound`.
   - C1 states in its commit message that `CellJit::compile` can give no kernel.
     `JitKernels::cell_inputs` shows that result, the generator logs it, and
     `tests/it/jit.rs:47` asserts it.
   - The section "Migration" now says that C4 removes `Workspace::jit` and its finding.
   - The skeleton has a model of the C1 form of the JIT fill.

### What the skeleton shows after the fifth pass

The skeleton is a new copy of the one of the fourth pass, with the same six crates and one
more crate, `c1`. It is not in the repository. It adds:

- `Gather` in `ev`, with `reset_rows`, `position` and `iter`, and `Program::{gather,
  seeded_plan, fill_gathered}` that use it;
- `ColumnBound::new` with the passes of the real one: the reached nodes, the terms, the fixed
  bounds, the needed nodes, and the frontier with the lifetimes;
- `SeedColumn`, `Lifetime::Seeded(k)` and the new `IntervalMemo::evaluate`;
- `CellKernel` in a file of its own, with private fields and the methods `compile`, `holds`,
  `call` and `copy_rows`;
- `JitScratch::{place_columns, fill_xz, run}` with their new parameters;
- `c1`, one crate that holds the evaluator stub and the JIT files together. Its `Workspace`
  holds the `JitScratch`, and its router takes the scratch out for the call of
  `CellJit::fill` and puts it back.

Two tests are in `rtr`:

- `a_node_without_a_seed_holds_no_interval_after_another_plan_wrote_its_slot` runs one memo
  with two plans. The first plan writes slot 0. In the second plan, node 0 is outside the
  frontier. The test checks that node 0 holds `Interval::NAI`, and that each of two columns
  reads its own seed. The same test on the memo of the fourth pass fails: node 0 reads the
  value 7 of the first plan.
- `only_a_frontier_node_is_seeded` checks the lifetimes that `ColumnBound::new` gives for a
  program with an exact node outside the frontier and an unused node.

Four functions have seven parameters with `self`, which is the limit of the lint:
`ColumnBound::first_air_row`, `ColumnBound::band_is_air`, `ColumnSeeds::fill_inputs` in its C1
form, and `CellJit::fill`. The list of the fourth pass did not name the first two.
`ColumnSeeds::fill`, `ColumnSeeds::column`, `IntervalMemo::evaluate` and `CellKernel::call`
have six. `JitScratch::fill_xz` has five, and `JitScratch::run` has three.

No file has an `allow` or an `expect`. Each command ran at the root of the skeleton, with
`deslop-please` 0.2.0 and the lint driver `lints/target/release/mcrs-lint-driver` of this
repository.

| Command | Result |
|-|-|
| `RUSTC_WORKSPACE_WRAPPER=<driver> cargo check --workspace --all-targets --config 'build.warnings="deny"'` | no diagnostic |
| the same with `--features gen/jit,c1/jit` | no diagnostic |
| `cargo nextest run --workspace --features gen/jit,c1/jit` | 2 tests, 2 passed |
| `deslop-please --lang rust` | no finding in `rtr`, `jit`, `emit`, `gen` and `surf`; one `shallow-module` in the stub `ev` |
| `deslop-please --lang rust --all-features` | the same |
| control: `Gather` in a module of its own that keeps its root, with `position` and `iter` only | no `field-leak` |
| the same control with a method `nodes` that gives `&[NodeId]`, read in `rtr` | `field-leak` `Gather::nodes`: 1 place in 1 module |
| the same control with a second method that gives the root, read in the module of `Program` | no finding |
| control: a method of `CellBounds` that gives `&[NodeId]` of its inputs, read in `surf` | `field-leak` `CellBounds::inputs`: 1 place in 1 module |
| control: the same kind of method on the router of `c1`, read in a second module of `c1` | no finding |
| trial: `ColumnSeeds::fill_inputs`, in its two forms, and `copy_row` take `&ColumnBound` as a plan | `module-cycle` of `column_bound` and `column_seeds`, and a `tangle` of `ColumnBound` and `ColumnSeeds` |

The controls show one rule of the lint that the earlier passes did not state. The lint
reports a `field-leak` only for a type that keeps one field or more. When code outside the
`impl` of a type reads each of its fields, the lint gives no finding for that type. That code
can be in the same module. Three results follow:

- The lint cannot judge the `Gather` of the real crate. `Program::gather` and
  `Program::fill_gathered` are in `program.rs` with `Gather`, and they read both of its fields.
  So the rule "`Gather` gives no slice of its nodes" has no guard from the lint, and C1 keeps
  it by review.
- The first shape of `CellKernel` had three `pub(crate)` fields and no method. The lint gave
  no finding, and that result was no evidence. So `CellKernel` got private fields and the
  methods above. The lint can judge that shape, and it gives no finding.
- The stub `Workspace` of `c1` keeps no field, so the lint cannot report `Workspace::jit`
  there. The real crate has that finding with `--all-features` until C4.

The lint also gives no finding for a leak that the author put into `c1` on purpose. The
author did not find the cause. So no result of `deslop-please` is evidence for `c1`. The
evidence for `c1` is the lint driver only.

Limits of the skeleton, beside the limits of the fourth pass:

- `ColumnBound::new` has the passes of the real one over a stub of seven node kinds. It does
  not have the two cases that give no plan (`column_bound.rs:41–43`, `73–82`).
- `c1` shows that the C1 call of `CellJit::fill` compiles and passes the lint driver. It
  takes the JIT files of the skeleton by path, and it has its own copy of the evaluator stub.
- `JitScratch::run` makes one call that lends its four buffers to `CellKernel::call`. The
  work needs the buffers of the scratch and the fields of the kernel, so one type lends to
  the other. No caller gets a field back. The lint cannot tell such a call from a forward.

### Unverified after the fifth pass

- `CellJit::compile` gives no kernel when the gather of its horizontal inputs fails. No fill
  changes its values. C1 states this change in its commit message.
- `ColumnBound::new` makes the gather before the seeded plans. The author read the code: the
  gather adds its nodes above each input, and the plan of an input reads no node above it
  (`program.rs:295–340`). The tests of the column bound check it in C1.
- `ClimatePlan` holds a `Gather`, and the unit test of `fill_gathered` (`program.rs:1975–1978`)
  takes one. The skeleton has no climate plan. Nobody has built that change in the real crate.
- Each lattice that a kernel fills keeps its own `JitScratch`. Nobody measured the memory. The
  measurement after the split covers it.

### What blocks implementation after the fifth pass

The state stays `prediscussion`. No question is open. The maintainer confirms determinations
8 and 9 in their new wording. The answers change the sections "Determination", "Crate map",
"Ownership changes", "Items that become public", "Migration" and "Corrections to the approved
map". So RFD 1 requires a new
pass. It can be limited to this section and to the types `ColumnBound`, `ColumnSeeds`,
`IntervalMemo`, `Gather`, `ClimatePlan`, `CellJit`, `CellKernel` and `JitScratch` of the
section "Ownership changes".

The first commit that each answer changes:

| Objection | First commit |
|-|-|
| 1, 2 | C1 |
| 3 | C1; C4 for the seam of `CellLattice::fill_jit` |

## The module cycle of C1 under `jit`

The fifth review pass put `CellKernel`, `JitScratch::fill_xz` and `JitScratch::run` in C1. A
build of that shape on the real crate gave two new findings with `--all-features`. This
section moves these three items to C4 and changes each section that named them in C1.

### The finding

The trial ran on commit `112527664` with the C1 shape of the fifth pass. With the default
features, the lint gave no new finding. With `--all-features`, it gave these two:

- a `module-cycle` of `cell_kernel`, `cell_lowering`, `cell_plan`, `jit_scratch`, `node_graph`
  and `program`;
- a `tangle` of 13 items of these modules.

The cause is one edge. `Workspace` holds the `JitScratch` until C4, so `program.rs` names
`jit_scratch.rs`. `fill_xz` names `Program`, `Workspace` and `Gather`. `run` names
`CellKernel`, and `cell_kernel.rs` names `Program` and the lowering. Each of the two methods
closes the circle.

### The shape

The two methods need an owner of the `JitScratch` that is above the kernels. That owner is
`CellLattice`, and it comes in C4. So the methods come in C4, in the commit that takes the
`JitScratch` out of `Workspace`. The same commit adds the field `plane`, which only `fill_xz`
reads, and `cell_kernel.rs`, which exists because `jit_scratch.rs` names the kernel.

C1 keeps `jit_scratch.rs` a leaf and only deletes from it. `CellJit::fill` has its C1
parameters, and it does the work over `xz_inputs` and `buffers`, which are items of today.
The section "Ownership changes" gives the steps. C1 adds no method that lends a buffer: it
keeps two, and C4 deletes them. The fifth pass deleted them in C1.

These shapes were examined and rejected:

- The `JitScratch` leaves `Workspace` in C1. No owner exists before `CellLattice`. A new
  parameter of `fill_cell_inputs` has a `cfg`, and the generator changes its scratch twice.
- `Gather` in a file of its own and a closure in `fill_xz` that hides `Program`. The
  dependency stays and only its name goes, and `run` still names the kernel.
- `CellKernel::call` takes the `JitScratch`. Then the kernel reads four fields of another
  type, or the `JitScratch` gets a getter for each.

### The count of files

`src/` of the density crate has 53 entries at `112527664`, and the limit of determination 7
is 15. A commit that adds a file to such a crate removes one too. This part of C1 adds
`column_seeds.rs`, `interval_memo.rs` and `jit_kernels.rs`. It deletes `density_jit.rs`, and
it deletes `climate_plan.rs`, because `ClimatePlan` only forwards one call after it holds a
`Gather`. `cell_kernel.rs` waits for C4. So C1 ends with 54 entries: one more than before.

No design change of C1 makes another file empty, and a merge of two files only to keep the
count is not allowed. A different order of the commits does not help: `ColumnSeeds` and
`IntervalMemo` are router files, and only C4 gives them a crate of their own. Determination
9 puts `ColumnSeeds` in C1. So the one entry stays for C2 and C3, and C4 moves both files
out. This is the one rule that C1 does not meet. Only the maintainer can accept it, or move
`ColumnSeeds` to C4 by a change of determination 9.

### The trial

The trial ran on a copy of the real crate at `112527664` with the whole of C1 and the shape
of this section. The lint commands ran at the root of the workspace.

| Command | Result |
|-|-|
| `deslop-please --lang rust --target x86_64-unknown-linux-gnu --update-allow <file>`, before C1 and after | 171 entries before, 163 after; the one difference is that the eight `field-leak` lines of `ColumnBoundScratch` go |
| the same with `--all-features` | 179 entries before, 171 after; the same one difference |
| control: the same with `--all-features` on the shape of the fifth pass | 173 entries: the eight lines go, and the `module-cycle` and the `tangle` come |
| `cargo check -p mcrs_minecraft_worldgen_density --tests --all-features --config 'build.warnings="deny"'` | builds |
| `cargo check -p mcrs_minecraft_worldgen_density --tests --config 'resolver.feature-unification="selected"'` | builds without `jit`, and the crate gives no warning |
| `RUSTC_WORKSPACE_WRAPPER=<driver> cargo check -p mcrs_minecraft_worldgen_density --all-targets --locked --config 'build.warnings="deny"'`, with and without `--all-features` | no diagnostic |
| `cargo nextest run -p mcrs_minecraft_worldgen_density --all-features` | 112 tests, 112 passed |
| `cargo nextest run -p mcrs_minecraft_worldgen_density --config 'resolver.feature-unification="selected"'` | 110 tests, 110 passed |
| `cargo nextest run -p mcrs_minecraft_worldgen_generator --all-features` | 117 tests, 117 passed |

The trial has these limits:

- With `--all-features`, the finding `field-leak` `Workspace::jit` stays until C4, as before.
- The lint gives no finding for `xz_inputs` and `buffers`, before and after. So the lint does
  not guard the rule that C1 adds no such method. Review keeps it.
- The trial does not hold the new test of `ColumnSeeds` over two routers. C1 adds it.
- Nobody ran a benchmark.

## The router build and the aquifer state of C3

The implementer of C3 stopped on three gaps of the earlier text. This section closes them.
The lint of the finished C3 then gave a fourth finding, and this section closes it too. It
changes the sections "Public names of each crate", "Ownership changes" and "Caller impact".
It also changes "Migration", "Corrections to the approved map" and answer 1 of "Answers to
the open questions". Where a review pass says something else about these items, this section
is the rule.

### The finding

The findings are from commit `afc001d34`, after C1 and C2.

1. The earlier text gave the `CellBounds` of a root to `RouterBuilder`. `CellBounds::new`
   reads a `Program`. `Compiler::into_program` makes the `Program` and removes the nodes that
   no root reads, so the node ids change. The builder has no `Program` before the build, and
   nothing is left of the builder after it.
2. The earlier text said that the build gives the router and the `AquiferConfig`. It did not
   say what `build_router_and_material` and `build_dimension_router` give. With the
   `MaterialProgram`, they give three values, and a tuple of three values is not allowed.
3. The earlier text put the `AquiferConfig`, the `GlobalFluid` and the beta noises "beside
   the plan of the dimension". Four generator types hold an `Arc<NoiseRouter>`:
   `PlannedGenerator`, `GeneratorSetup`, `FillContext` and `StructureIndex`. A second value
   beside the router needs a new `Arc` in each of them, and a new `Arc` is not allowed.
   It also adds a parameter to each function on a fluid path. `apply_beta_surface` has seven
   parameters, which is the limit. `fill_blocks`, `fill_column_dense_any` and `base_height`
   are above the limit already.
4. The first text of this section kept two writes after the build in
   `build_router_and_material`. The first write put the fallback block of the material in
   `default_block_state` of the router. The second write put `vein_bounds` and `vein_grids` in
   the `MaterialProgram`. With that text, the lint baseline of C3 gets three new `field-leak`
   lines: `NoiseRouter::default_block_state`, `MaterialProgram::vein_bounds` and
   `MaterialProgram::vein_grids`. The two writes are older than C3, and the lint did not see
   them. Before C3, `build_router_with` gave a generic pair, and the caller took the router and
   the material from it with a tuple pattern. The lint reads syntax only, and it gives no type
   to a name from such a pattern. In C3 each name comes from a function with a plain result
   type, so the lint sees each write. A small test crate shows the two cases. The
   finding is correct: each write changes a value after its constructor gave it, from a
   function that is not a method of its type.

### The shape

One record is the answer to gaps 2 and 3. `RouterBuilder::build` gives a `NoiseTerrain`: the
router, the `AquiferConfig` and the beta noises. Each of the three is a product of one build
from one settings value and one seed. The record is in `noise_terrain.rs` of the crate that
holds the router. Each field is public, and the record has no method and no invariant of its
own.

Each user keeps the record whole or takes the field `router`:

- The surface crate makes the builder, adds its roots, and calls `build`.
  `build_router_and_material` keeps its seven parameters. It gives the pair of a
  `NoiseTerrain` and a `MaterialProgram`: the pair of today, with the terrain in place of
  the router. It writes no field of the router and no field of the `MaterialProgram`. The
  text after this list gives the order of its steps.
- `build_dimension_router` and the generator function `routers::build_router` give the same
  pair. They keep their parameters.
- The generator puts the terrain in the `Arc` that holds the router today. The section
  "Ownership changes" gives the four types and the rule for a function parameter.
  `dimension_plan.rs` calls `compile_jit` on the field `router` before it makes the `Arc`.
- The aquifer functions take the terrain. `FluidField::new` makes the `GlobalFluid` from
  three values of the router. That is four integers for each `FluidField`, so no type keeps
  the value.
- The builder of the surface crate (`Builder` in `compile.rs`) holds the `RouterBuilder` by
  value, in place of its `Compiler` and its root list.

Gap 1 has its own answer. `NoiseRouter::root_cell_bounds(root)` gives the `CellBounds` of a
root after the build.

Finding 4 has one answer for the two writes: each product gets all of its inputs before its
constructor runs, and no code changes it after that. The two products need each other in a
fixed order, and the builder of the surface crate holds that order:

1. `build_router_and_material` makes the `RouterBuilder` and gives it to the builder of the
   surface crate. That builder compiles the rule to the tape. It adds the roots of each vein
   and the noise samplers to the `RouterBuilder`.
2. When the settings name no default block, the builder of the surface crate reads the
   fallback block from its tape. It puts that block in the `RouterBlocks` of the caller.
3. Its method `finish` takes the builder by value. It calls `RouterBuilder::build` with the
   `RouterBlocks`. So the router gets its default block in its constructor.
4. `finish` then reads the `CellBounds` of each vein from the router and makes the vein grids.
   It makes the `MaterialProgram` one time, with each field.

So the `RouterBlocks` go to `build`, and `RouterBuilder::new` does not take them. The fallback
scan reads a tape, so it is a private function of `compile.rs`. `MaterialProgram` loses its
public method `fallback_block`, which had no other caller. No `MaterialProgram` exists
before the router does, and no code holds a `MaterialProgram` without its vein tables.

These are the public items that C3 adds or changes:

| Item | Signature |
|-|-|
| `RouterBuilder::new` | `(settings, registry, noises, seed: u64, build: RouterBuild) -> Result<RouterBuilder<'a>, CompileError>` |
| `RouterBuilder::add_root` | `(&mut self, holder: &DensityFunctionHolder) -> Result<usize, CompileError>` |
| `RouterBuilder::noise_sampler` | `(&mut self, holder: &NoiseHolder) -> Result<SamplerId, CompileError>` |
| `RouterBuilder::hashed_random` | `(&self, name: &str) -> RandomSource` |
| `RouterBuilder::positional_random` | `(&self) -> RandomSource` |
| `RouterBuilder::build` | `(self, blocks: RouterBlocks) -> Result<NoiseTerrain, CompileError>` |
| `NoiseTerrain` | `{ pub router: NoiseRouter, pub aquifer: Option<AquiferConfig>, pub beta: Option<BetaTerrainNoises> }` |
| `NoiseRouter::root_cell_bounds` | `(&self, root: usize) -> CellBounds` |
| `NoiseRouter::cell_bounds_of` | `(&self, bounds: &CellBounds, corners: &[Interval], min: IVec3, max: IVec3, terms: &mut Vec<Interval>) -> Option<Interval>` |
| `NoiseRouter::sampler` | `(&self, sampler: SamplerId) -> Option<&NoiseStack<Octave>>` |
| `FluidField::new` | `(terrain: &'a NoiseTerrain, levels: &mut AquiferMemory, cells: &'a mut AquiferCells, min: IVec3, max: IVec3) -> FluidField<'a>` |
| `AquiferCells::cover` | `(&mut self, terrain: &NoiseTerrain, min: IVec3, max: IVec3)` |
| `point_barrier` | `(terrain: &'a NoiseTerrain, ws: &'a mut Workspace) -> impl FnMut(i32, i32, i32) -> f64 + 'a` |
| `MaterialProgram::noise`, `MaterialProgram::surface_noise_sampler` | `router: &'p NoiseRouter` in place of `density: &'p Program`; the other parameters and the result of today |
| `build_router_and_material`, `build_dimension_router` | the parameters of today; `Result<(NoiseTerrain, MaterialProgram), CompileError>` |
| `MaterialProgram::fallback_block` | removed |

These generator functions take the terrain in place of the router: `base_column`,
`base_height`, `generate_column`, `fill_column_dense_any`, `column_fluid_field`,
`cover_fill_group`, `volume_barrier`, `apply_beta_surface` and `TerrainCarving::new`. Each
caller of one of them follows the rule of the section "Ownership changes". `fill_blocks` is
such a caller.

The private functions `eroded_badlands`, `frozen_ocean` and `noise_2d` of generator
`surface.rs` take `&NoiseRouter` in place of `&Program`.

These callers call `build_router` or `build_router_with` today. Each changes to
`RouterBuilder::new` and `build`, and gives its `RouterBlocks` to `build`:

- `tests/it/aquifer.rs:31` and `tests/it/vanilla_parity.rs:123` of the density crate;
- surface `compile.rs:342` and `tests/it/cell_bounds.rs:34`;
- generator `tests/support.rs:56` and `tests/biome/multi_noise_biomes.rs:543`;
- `tests/it/world/worldgen_y_range_clamp.rs:35` of `mcrs_minecraft_server`.

These callers call a function that keeps its name and its parameters. Each keeps its call
and takes the `NoiseTerrain` in place of the router:

- `build_router_and_material`: surface `compile.rs:903`, `1133`, `1208`, `eval.rs:1865` and
  `tests/it/cell_bounds.rs:53`; `mcrs_minecraft_worldgen` `router.rs:72`; generator
  `tests/support.rs:97` and `136`;
- `build_dimension_router`: generator `routers.rs:23` and `tests/it/dimension_router_set.rs:24`
  of `mcrs_minecraft_worldgen`;
- `routers::build_router` of the generator: `dimension_plan.rs:220`.

A test helper that gives a router to a fluid path gives the `NoiseTerrain`. A test that needs
only the router takes the field `router` from the result of `build`.

### What other code no longer knows

A record with public fields can hide a getter under a new name. This list shows that the
record does not:

- No code outside the router names `Program`. Each read goes through a router method.
- No type holds a `GlobalFluid`. `FluidField` makes it and is its only reader.
- `NoiseRouter` has no field for the aquifer and none for the Beta surface. Its public fields
  are values of the settings, the seed and the blocks of the `RouterBlocks`. Other code reads
  them and does not write them.
- No code writes a field of a `NoiseRouter` or of a `MaterialProgram` after its constructor.
- The `AquiferConfig` has two readers: the aquifer crate, and `volume_barrier` of the
  generator for the barrier root. The beta noises have one reader, `apply_beta_surface`.
- `NoiseTerrain` has no private state, so it has no state that a field can leak.

### Rejected shapes

- **A tuple from the build.** A pair from `RouterBuilder::build` makes a triple in the two
  functions that add the `MaterialProgram`. The rule for a returned tuple forbids the triple.
- **One value in the generator, beside the router.** It needs a new `Arc` in four types. It
  adds a parameter to nine functions and to their callers. Finding 3 names the function at
  the limit of seven and the three functions above it.
- **A generator record of the router and the two values.** The build still gives two
  values, so it needs a record too. Then one product has two record types.
- **Public fields `aquifer` and `beta` on `NoiseRouter`.** The router then holds state that
  no method of it reads. The trial below shows that the lint reports such a field too.
- **A wrapper with `Deref` to the router.** It gives a second public path to each router
  method.
- **Bounds from the builder, asked before the build.** The builder then keeps a list of
  the roots that need bounds, and `build` gives one more value.
- **A write after the build.** This is the first text of this section. Finding 4 gives the
  result.
- **A method that sets the default block or the vein tables.** It is the same write under a
  name. The value still has a state before the call and a state after it, and the lint counts
  a setter as a use of the field.
- **A method of `RouterBuilder` that sets the default block before the build.** The builder
  then holds the `RouterBlocks` only to give them to the router, and a second path changes
  one of them. The parameter of `build` has no such state.
- **A second record of the material without its vein tables.** It copies twelve fields of
  the `MaterialProgram` to move them one time. The builder of the surface crate holds those
  fields already.
- **Vein tables outside the `MaterialProgram`.** `build_router_and_material` then gives three
  values, and each reader of a vein gets one more parameter.
- **The compile of the aquifer roots in the aquifer crate.** The surface crate builds the
  router, and it is a `data` crate. It cannot call a `rules` crate.
- **A `GlobalFluid` that the generator makes and keeps.** It is a derived value, and its
  three inputs are fields of the router.
- **Beta noises that the generator makes.** Each place that makes a terrain then needs the
  settings and the seed, and the test fixtures are such places. The build has both. The
  build takes no parameter for them, so no caller of `RouterBuilder` gets a Beta concern.
- **`root_cell_bounds` with an `Option`.** The surface crate has no error for a root that
  it added itself. `fill_roots` and `Program::root_node` read node 0 for an index outside
  the program, and the new method follows them. So the evaluator gets no new public item.

### The commit

C3 stays one commit, and it does not split in C3a and C3b.

- The aquifer files read `pub(crate)` fields of the router. So the change of the router must
  come before the move of the files.
- The change of the router adds `router_builder.rs` and `noise_terrain.rs`. `src/` of the
  density crate has 50 entries at `afc001d34`. A commit that adds a file to such a crate
  removes one too. A commit with only the change of the router adds two files and removes
  none.
- The whole of C3 adds these two files and moves five out: `aquifer.rs`,
  `aquifer_cells.rs`, `aquifer_memory.rs`, `fluid_status.rs` and `global_fluid.rs`. It ends
  with 47 entries.
- The rule that splits a pull request across crate groups does not apply. The commits of
  this RFD are commits on one branch, and no pull request comes from this RFD now.

The implementer does the work in this order and builds after each step:

1. Add `RouterBuilder`, `NoiseTerrain` and the router methods. Change the aquifer files in
   place. Remove the fields and the accessors.
2. Change the surface crate, `mcrs_minecraft_worldgen`, the generator,
   `mcrs_minecraft_vanilla_worldgen`, `worldgen_preview` and the tests.
3. Move the five aquifer files and `tests/it/aquifer.rs` to the new crate. This step changes
   imports only, and it makes `GlobalFluid` `pub(crate)`.

### The trial

The trial ran on the real crates at `afc001d34`, with step 1 of the list above in the density
crate. The lint commands ran at the root of the workspace.

| Command | Result |
|-|-|
| `deslop-please --lang rust --target x86_64-unknown-linux-gnu --update-allow <file>`, before and after | 162 entries before, 159 after; the one difference is that the three `field-leak` lines of `NoiseRouter` go |
| the same with `--all-features` | 170 entries before, 167 after; the same one difference |
| `cargo check -p mcrs_minecraft_worldgen_density --lib`, with the lint driver, with and without `--all-features` | builds, and no diagnostic |
| control: the field `aquifer` of `NoiseRouter` becomes `pub`, and nothing else changes | the three `field-leak` lines stay |

A second trial ran on the whole of C3, with each crate and each test changed. Its base is
commit `f1f7a0ffc`.

| Command | Result |
|-|-|
| the first command of the table above, at the base | 162 entries |
| the same, on C3 with the two writes after the build | 162 entries: the three lines of `NoiseRouter` go, and the three lines of finding 4 come |
| the same, on C3 with the shape of this section | 159 entries; the one difference from the base is that the three lines of `NoiseRouter` go |
| the three commands with `--all-features` | 170, 170 and 167 entries, with the same differences |
| a test crate with one guarded type: a write through a field of a record, and a write through a name from a tuple pattern over a generic result | the lint reports the first write and not the second |

The trial has these limits:

- The first trial built only the library of the density crate. Nobody built the surface crate,
  the generator or the tests. So it did not see finding 4. In the generator, the trial gave the terrain to `volume_barrier`
  and `apply_beta_surface`, so the lint saw a read of each public field from a second crate.
  The trial removed each call of `NoiseRouter::program` outside the density crate as text.
- The readers of the `AquiferConfig` and of the beta noises are the same before and after.
  The lint gives no finding because the record has no private field. Only the absence of a
  finding shows this, and the lint has no message for it.
- The trial kept the aquifer files in the density crate. Nobody ran the lint on the new
  crate with this shape. The earlier experiment on that crate gave no finding, and this
  shape adds no file and no type to it.
- The trial ran `deslop-please` with the flags of `cargo run -p xtask -- lint-baseline`, and
  not that command. Nobody counted `.lint-expectations`. The shape adds no `expect`.
- `deslop-please` does not count parameters. The driver does, and it ran on the density crate
  only. By count, the largest new function is `RouterBuilder::new` with five parameters, and
  no function of another crate gets a parameter.
- In the trial, `root_cell_bounds` gave an `Option`. The shape above gives the `CellBounds`.
- In the first trial, nobody ran a test. Nobody ran a benchmark in either trial.
- The lint does not see a write through a name from a tuple pattern. So the absence of a
  finding does not show that no such write exists. A search of the surface crate and of the
  density crate for an assignment to a field of the router or of the material finds none
  outside a constructor.

## The lattice of the chunk and the resets of C4

The lint of the finished C4 gave one new finding, and the implementer of C4 named four gaps
of the earlier text. This section closes them. It changes the sections "Public names of each
crate", "Ownership changes", "The path of the probe" and "Migration". Where a review pass
says something else about these items, this section is the rule.

### The finding

The findings are from the work tree of C4 on commit `f4c1644ba`, after C3.

1. The lint gave `field-leak` `ChunkLattice::volume`: 5 places in `fill_column`. The earlier
   text gave `ChunkLattice` a router `CellLattice` and `cell_rows`, and the implementer kept
   the field `volume` of the type of today. `fill_column` read the size and the block
   positions of that volume to walk the cells. The finding is correct, and it shows a second
   defect: after each reset, the field was a copy of the volume that the router `CellLattice`
   holds.
2. `RowCountError` has no producer. `CellLattice` sizes its own values, so no fill can get a
   buffer of the wrong length. `fill_cell_inputs` gives no result.
3. The answer to third-pass objection 5 says that `ColumnSeeds` is `pub(crate)`. The section
   "Ownership changes" says that it is the only public scratch type. The generator makes and
   holds one.
4. The probe lost its stop on a router without cell inputs. With a lattice of width 0, the
   fill and the pin do nothing, but the probe changed its owner key, cleared its cached
   columns and cached one empty column for each node.
5. `NoiseRouter::fill_cell_inputs` reset the lattice, and `CellBounds::fill_inputs` reset it
   again on the interpreter path. The generator also reset the lattice before it called
   `fill_cell_inputs`. So the path without a lent column cleared the values three times. At
   `f4c1644ba` that path clears them one time.

### The shape

Finding 1 has one cause: one field held two different things.

- **The cell grid of the chunk** is fixed for one `fill_column`. It has one sample for each
  cell: the count of cells on each axis, the block position of the first cell, and the cell
  size as its step. It depends only on the router settings and on the chunk position. Nothing
  changes it during the fill.
- **The node lattice** is the part of the nodes that the generator holds now. It starts with
  the rows up to the first air row and grows to each row when a cell above needs it. The
  router `CellLattice` owns its volume, its width and its values.

So the cell grid is a local value of `fill_column`, and `ChunkLattice` holds only the router
`CellLattice`. No type holds the grid as a field, so no field can leak. These are the
generator items, each private to the crate:

| Item | Signature |
|-|-|
| `chunk_cells` | `(noise_router: &NoiseRouter, block_x: i32, block_z: i32) -> Option<SampleGrid>` |
| `cell_nodes` | `(cells: &SampleGrid, rows: i32) -> SampleGrid` |
| `ChunkLattice` | `{ inputs: CellLattice }` |
| `ChunkLattice::fill` | `(noise_router, cells: &SampleGrid, beard, fill, planes) -> ChunkLattice` |
| `ChunkLattice::extend` | `(&mut self, noise_router, cells: &SampleGrid, fill, planes)` |
| `ChunkLattice::compute` | `(&mut self, noise_router, volume: SampleGrid, fill, planes)` |
| `ChunkLattice::holds` | `(&self, cell_y: i32) -> bool` |
| `ChunkLattice::classify` | `(&self, noise_router, at: IVec3, cell: &SampleGrid, fluid, fill) -> CellFill` |

- `chunk_cells` gives `None` for a router without one cell size, or with a cell size or a
  height that does not divide a section. `fill_column` then takes the dense fill, as today.
  `ChunkLattice::fill` gives no `Option`.
- `cell_nodes` gives the node volume over the cell grid with a count of rows. `fill` and
  `extend` make the volume with it and give it to `compute`.
- `fill_column` walks the cell grid. For each cell it makes the dense block grid of the cell,
  which it needs for the beard test and for the block fill. `classify` takes that grid and
  reads the block box of the cell from it. So `classify` reads no volume of the lattice.
- `holds` asks `CellLattice::holds_cell_row`. The owner of the node volume gives the answer.
- `verdict` and `settle` read no lattice. They are private functions that take the block grid
  of the cell and the fluid field.

Finding 2: C4 deletes `RowCountError` and `row_count_error.rs`. A public type without a
producer is a second way to say that a fill cannot fail.

Finding 3: `ColumnSeeds` is a public type. Its methods and `IntervalMemo` are `pub(crate)`,
and a user makes one only through `Default`. The fourth pass removed `RouterScratch`, which
was the reason for `pub(crate)`. The answer to third-pass objection 5 now says so.

Finding 4: `CellLattice::is_empty` is a public method. The probe makes its node volume,
resets its lattice through `NoiseRouter::reset_cell_lattice`, and stops when the lattice is
empty. This is before it reads or writes its owner key. The observable results are those of
`f4c1644ba`: no pin, the same owner key and the same cached columns.

Finding 5: one method sizes a lattice, and each fill path runs it one time.

- `CellBounds::reset_lattice` is the only code that calls `CellLattice::reset`.
- A `NoiseRouter` method that takes a volume resets the lattice: `reset_cell_lattice`,
  `fill_cell_inputs` and `fill_inputs_of`. A `pub(crate)` fill takes a lattice that has its
  size and does not reset it: `CellBounds::fill_inputs`, `ColumnBound::fill_inputs` and
  `CellLattice::fill_jit`.
- `LatticePlanes` gets the method `held(volume, borrowed)`, which gives the count of rows that
  the cache holds for a set of columns and copies nothing. `ChunkLattice::compute` calls it
  before the reset. With a held edge, `compute` resets the lattice, lends the columns through
  `LatticePlanes::lend` and fills the other parts. Without one, it calls only
  `fill_cell_inputs`.

The table gives the count of clears of the values of the chunk lattice in one `compute`:

| Path | `f4c1644ba` | first C4 work tree | this shape |
|-|-|-|-|
| no lent column, JIT or seeded fill | 1 | 2 | 1 |
| no lent column, interpreter fill | 1 | 3 | 1 |
| lent columns | 1 | 1 | 1 |
| each smaller lattice of the lent path, interpreter fill | 1 | 2 | 1 |

### Rejected shapes

- **A method of `ChunkLattice` that gives the volume or the cell counts.** It is a getter. The
  lint counts it as a use of the field, and the copy of the volume stays.
- **A method of `ChunkLattice` that walks the cells and calls a closure.** `classify` and the
  block fill both take the fluid field and the fill buffers by `&mut`. So the closure gets
  each of them as a parameter, and the walk itself reads no value of the lattice.
- **The cell grid as a field of `ChunkLattice`.** `fill_column` then reads it for the walk,
  which is the finding again.
- **`RowCountError` kept for a later use.** No code makes one.
- **`reset_cell_lattice` with a `bool` result for the probe.** A reset then gives a result
  that each other caller must ignore.
- **A reset that keeps the old values.** Each path writes each value after the reset, so the
  clear is work without a reader. But a path that fails then leaves old values in place of
  zeros. That is a change of behaviour, and C4 changes none.

### The trial

The trial ran on the real crates, on the work tree of C4 with this shape. Its base is commit
`f4c1644ba`. The lint commands ran at the root of the workspace.

| Command | Result |
|-|-|
| `deslop-please --lang rust --target x86_64-unknown-linux-gnu --update-allow <file>`, at the base | 159 entries |
| the same, on the first C4 work tree | 157 entries: the three lines below go, and `field-leak` `ChunkLattice::volume` comes |
| the same, on C4 with this shape | 156 entries; the one difference from the base is that `field-leak` `CellBounds::inputs`, `field-leak` `CellBounds::wrappers` and `wide-directory` of `mcrs_minecraft_worldgen_density/src/` go |
| the same with `--all-features`, at the base and on C4 with this shape | 167 and 164 entries; the two `CellBounds` lines and `field-leak` `Workspace::jit` go |
| `cargo run -p xtask -- lint-baseline` on C4 with this shape | 439 lint expectations, as at the base, and 156 findings |

The trial has these limits:

- With `--all-features`, the `wide-directory` line of the density crate stays. The JIT files
  are in that crate until C5.
- Nobody ran a benchmark. The table of clears is a count from the code. The section
  "Measurement after the split" measures the fill after C6.
- The lint does not see a read through a name from a tuple pattern over a generic result.
  This shape does not depend on that: the generator has no field for the cell grid, and
  `chunk_cells` gives a plain `Option<SampleGrid>`.
- The tests of the generator read the field `inputs` of `ChunkLattice` to compare values. The
  lint does not read test code.

## The entry cast of C5

The finished move of C5 did not pass the lint, and one line of the C4 trial was wrong. This
section closes both. It changes the sections "Items that become public" and "Migration".

### The finding

The findings are from the work tree of C5 on commit `bc4709c55`, after C4.

1. `JitCode::finalize` was an `unsafe fn`. It took a module and the id of a function, and it
   cast the address of that function to the type parameter `F`. The caller promised that `F`
   was the function pointer type of the signature. `BlockJit::compile` calls it from the JIT
   crate, so it became public. The lint `clippy::missing_safety_doc` rejects a public
   `unsafe fn` without a documentation section, and this repository has no documentation
   comments. The cause is not the missing text. The function made a promise for a signature
   that it did not declare, so the proof of the cast was in a different function, and after
   C5 in a different crate.
2. The limits of the C4 trial say that the `wide-directory` line of the density crate stays
   with `--all-features` until C5. It stays until C6. After C5 the density crate has 29 files
   with `jit`, because the 14 emitter files are there until C6.

### The shape

One rule decides where a cast is: the function that declares the Cranelift signature of a
kernel names the function pointer type and casts the address. The declaration and the cast
are in one function body, and one `// SAFETY:` line there gives the full proof.

| Item | Crate | Shape |
|-|-|-|
| `JitCode<F>` | emitter | `{ module, entry: F }`; it owns the memory of the module and frees it on drop |
| `JitCode::new` | emitter | `(module: JITModule, entry: F) -> Self`, safe |
| `JitCode::entry` | emitter | `(&self) -> F`, as before |
| `ColumnFn` | emitter, private | `unsafe extern "C" fn(*const CellFrame)` |
| `BlockFn` | JIT crate, private | `unsafe extern "C" fn(*const f32, *mut f32)` |

- `CellLowering::compile` declares the signature of the column kernel with one pointer
  parameter. It finalizes the module, reads the address and casts it to `ColumnFn`.
- `BlockJit::compile` declares the signature of the block kernel with two pointer
  parameters. It finalizes the module, reads the address and casts it to `BlockFn`.
- `JitCode::new` is safe, because it does no cast and gives no access to the code. Safe code
  gets the code of a module only as a raw address. A call of the code needs an unsafe cast
  and a call of an unsafe function pointer. The author of that unsafe code keeps the
  `JitCode` alive for the call.
- `LoweredCell`, `CellKernel::call` and `BlockJit::fill` do not change. Each call site keeps
  its `// SAFETY:` line for the buffers that it gives to the kernel.
- `JitCode<F>` keeps `Send` from its fields and keeps its one `unsafe impl Sync`.

The set of the public names does not change. The emitter has the same 14 items, and the JIT
crate has `CellJit`, `BlockJit` and `JitScratch`. `JitCode::new` replaces `JitCode::finalize`.

### Rejected shapes

- **A `# Safety` section, an `#[allow]` or an `#[expect]` on `finalize`.** Each one keeps a
  promise between two crates and hides the lint that found it.
- **A typed block handle in the emitter.** The emitter then names `BlockFn` and casts to it,
  but `block_jit.rs` declares the block signature and emits the body. The emitter cannot
  prove a signature that a different crate declares.
- **A safe function of the emitter that takes the count of the pointer parameters and gives a
  typed handle.** Each kernel shape then needs one function pointer type in the emitter. The
  emitter must change for each new kernel of a different crate.
- **A `JitCode` without a type parameter that gives a raw address.** A raw pointer field
  removes `Send`, so the type needs a second `unsafe impl`. For the column kernel, the cast
  then goes to `cell_kernel.rs` in the JIT crate, away from the declaration of the signature.
- **`finalize` that gives the `JitCode` and the address as a tuple.** The pair is not a pair
  by nature.
- **The call of the column kernel in the emitter.** The emitter is cold, and the call is on
  the hot path. The hot code stays in the JIT crate.

### The trial

The trial ran on the real crates, on the work tree of C5 with this shape. Its base is commit
`bc4709c55`. The four crates are the density crate, the JIT crate, the router crate and the
generator crate.

| Command | Result |
|-|-|
| `cargo clippy --all-targets -- -D warnings` on the four crates, with and without `--all-features` | no diagnostic |
| `cargo nextest run` on the four crates | 209 tests, 209 passed |
| `cargo nextest run` on the density crate and the router crate with `--config 'resolver.feature-unification="selected"'` | builds without `jit`; 90 tests, 90 passed |
| `deslop-please --lang rust --target x86_64-unknown-linux-gnu --update-allow <file>`, at the base and on C5 with this shape | 156 entries and 156 entries, with no difference |
| the same with `--all-features`, at the base and on C5 with this shape | 164 entries and 164 entries, with no difference |
| `cargo run -p xtask -- lint-baseline` on C5 with this shape | 439 lint expectations and 156 findings, as at the base |

The trial has these limits:

- The lint gives no `field-leak` for the public fields of `LoweredCell` and of `CellFrame`,
  which the JIT crate reads. The trial does not show whether the lint follows a read into a
  second crate. C6 does not change these fields.
- With `--all-features`, the `wide-directory` line of the density crate stays until C6.
- Nobody ran a benchmark. The shape changes no call on the hot path: each cast runs one time,
  in a compile. The section "Measurement after the split" measures the fill after C6.

## Amendment of determination 6

2026-12-13: the maintainer amended determination 6. The open recursion is built: the argument
structs and the spline types take the type parameter `F`. `F` and the trait `ConstantHolder`
exist only to cut the cycle of the recursive type.
RFD 52 gives the precedent: the text model has natural recursion. The text of determination 6
and of section "How the recursion is expressed" stays as a record. This section replaces both.

Nobody built or measured the model below. The count of the tangle is a prediction from a read of
the code. Each commit of the model runs `deslop-please` on
`mcrs_minecraft_worldgen_density_function`.

### The model

1. The recursion is natural. The argument types and the spline types name
   `DensityFunctionHolder`. The type parameter `F` and the trait `ConstantHolder` are deleted.
2. An argument struct that has no invariant across its fields becomes the fields of its variant
   of `ProtoDensityFunction`. An example is `Abs { input }`. The structs are
   `SingleArgumentFunction`, `TwoArgumentFunction`, `PowFunctionArguments`,
   `RoundFunctionArguments`, `FindTopSurfaceArguments` and `UpscaleArguments`. The default of
   the field `multiple` is a serde default on the field, as the variant `Noise` does for its
   shifts. The data form does not change. Struct variants exist already, and the
   `deny_unknown_fields` of the enum applies to them.
3. `ClampArguments` and `IntervalSelectArguments` stay structs under the macro `validated!`. Each
   one holds an invariant across its fields. For a clamp, `min` is not more than `max`. For an
   interval select, the lengths of the two lists and the order of the thresholds agree.
4. The derive `dispatch` gets no flag `validate`. Such a flag is a second mechanism of validation
   with one user, and "One way to do one thing" of RFD 2 refuses it.
5. The lower bound of the surface search becomes a leaf newtype for its range, under
   `validated!`. The newtype holds no density function, so it is not in the tangle.
   `UpscaleAxis` gets the same form: it checks its own cell size. The variants `FindTopSurface`
   and `Upscale` then hold only fields.
6. The spline has one codec shape. `ProtoSpline` is `Constant(f32)` or
   `Multipoint { coordinate, points }`. The points are a boxed slice of
   `SplinePoint { location, value, derivative }`, one to one with the data form. The read of
   `points` refuses an empty list. `ProtoMultipoint`, `PointsForm` and `PointForm` are deleted.
   The equality by bits stays in hand-written impls.
7. The builder of the points is the constructor `SplinePoints::new`, with its type. The builder
   is not part of the grammar.
8. The grammar types are in one file, `density_function.rs`, because they are mutually
   recursive. `spline.rs` keeps only the builder.
9. The free function `owned` becomes `impl From<ProtoDensityFunction> for
   DensityFunctionHolder`. The holder has other `From` impls already, and sites in other crates
   box the value by hand. Those sites use the impl. The reason is the meaning of a
   conversion, not a lint.
10. The tangle of the grammar has 7 members or fewer. The prediction is 7:
    `DensityFunctionHolder`, `ProtoDensityFunction`, `ClampArguments`,
    `IntervalSelectArguments`, `ProtoSpline`, `SplinePoint` and the visitor of the spline. With
    8 members or more, step 6 of "The redesign" of RFD 51 applies.

### The order of the commits

1. This amendment.
2. The argument structs become the fields of their variants, with items 2 to 5 and item 9, and
   item 1 for the argument types. The tests of the argument types still show that the read of
   the enum refuses bad data.
3. The spline, with item 1 for the spline types, items 6 to 8, the call sites of the vanilla
   terrain, and the tests of the spline.

### The note for step 6

This note is written before the work, for one known case. `.agents/rules/codec.md` asks for a
hand-written `Deserialize` for a value that is a bare scalar or a full object. The holder is such
a value, and it reads untagged today. A visitor of the holder joins the tangle, and the tangle
then has 8 members. That is above the limit of item 10.

- The capability: the model of a density function of the data pack, which the router compiles.
- The entries: the 7 members of item 10 and the visitor of the holder.
- The steps that do not give a correct design:
  - A spline without its visitor, read untagged. It breaks the codec rule, and it saves one
    member only for the count.
  - One visitor for the holder and the spline. The count shapes it.
  - Children as ids into an arena. The indirection only cuts the cycle.
  - A raise of the limit or an entry of an allow file. RFD 2 forbids both.
- The options: keep the holder untagged and record the gap against the codec rule, or accept
  the 8 members with an exception that only the maintainer grants. This note gives no recommendation.
  The maintainer chooses when the case occurs.

## References

- `docs/rfd/0001-requests-for-discussion.md`: the process.
- `.deslop-please.allow`: the lint baseline.
- `docs/crates.md`: the list of crates.
