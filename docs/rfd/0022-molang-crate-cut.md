# RFD 22: Cut the Molang crate into the compiler, the evaluators and the GPU part

- Authors: andreypfau
- State: published
- Labels: crate, molang

This RFD gives the design that closes the `wide-directory` finding of `mcrs_molang`. The crate
becomes three crates: the compiler, the evaluators and the GPU part. File placement then closes
five more entries of the compiler. `src/` of the compiler goes from 27 files to 14. No lint
exception is necessary. Read this RFD before you split `mcrs_molang`, move one of its files, or
change the types `Program` and `Instr`.

The author read the code on the branch `deslop-rfd-molang` at commit `5e24bee82`. The author read
RFD 14 with determinations 1 to 24. A scratch copy of that commit holds the design of this RFD. The three crates of the
scratch copy and its fixtures crate pass `cargo check`. The scratch copy gave each lint result and
each inverse tree "after the cut" of this RFD. The scratch copy does not hold the changed call
sites of the six user crates. It is not in the repository. No test and no bench ran.

## Problem

`src/` of `mcrs_molang` holds 27 Rust files. The crate rule of RFD 14 allows 15. The lint counts
26 with the default features and 27 with `-F wgsl`: `wgsl.rs` is behind the feature `wgsl`. The
baseline
`.deslop-please.allow` holds the line `wide-directory crates/base/math/mcrs_molang/src/`, and
RFD 14 allows no such line.

The crate holds three things. The compiler makes a program from text. The evaluators run a
program. The GPU part converts a program into a pure program and writes its WGSL text. Each user
pays for all three:

- `mcrs_minecraft_pack_file` compiles and never evaluates. It builds two evaluators.
- `mcrs_minecraft_block` compiles and evaluates. 109 crates are above it, and the server is one
  of them. Each of them builds the pure program and the classifier.
- The feature `wgsl` is the one guard of the WGSL writer. `.cargo/config.toml` sets
  `feature-unification = "workspace"`, so a build in the workspace turns the feature on for each
  user. A feature is not a boundary that the layer rule or the lint can check.

## What is known

Each count is a measurement at commit `5e24bee82`. `<inverse X>` is this command:

```sh
CARGO_BUILD_RUSTC_WORKSPACE_WRAPPER= \
  cargo tree -i X -e normal --prefix none | cut -d' ' -f1 | sort -u
```

### The users

| Crate | Layer | What it names outside test code |
|-|-|-|
| `mcrs_minecraft_pack_file` | data | `compile`, `CompileOptions`, `Source`, `Expression`, `Accesses`, `QueryRegistry`, `ResourceSet`, `VariableLayout`. No evaluator. |
| `mcrs_minecraft_block` | data | `compile_text`, `QueryHost`, `Expression`, `ScalarVm`, `Subject`, `Variables`, `QueryValues` |
| `mcrs_minecraft_entity_animation` | render | `Expression`, `QueryRegistry`, `ScalarVm`, `Subject`, `Variables`, `QueryValues` |
| `mcrs_minecraft_render_controller` | render | `Expression`, `QueryRegistry`, `ResourceSet`, `ScalarVm`, `Subject` |
| `mcrs_minecraft_model` | render | `ScalarVm` |
| `mcrs_minecraft_entity_render` | render | `ScalarVm`, `Value`, `string_hash`, `ChannelClass`, `InputRange`, `PureInput`, `wgsl::LIBRARY`, `wgsl::lower` |
| `mcrs_molang_corpus` | `tools/` | `parse` and the syntax types |

- `<inverse mcrs_molang>` gives 115 crates, less the crate itself.
- `mcrs_minecraft_pack_file` is not in `<inverse X>` of `block`, `entity_animation`,
  `render_controller`, `model` or `entity_render`. Those five crates are the crates that name
  an evaluator.
- `mcrs_minecraft_block` is not in `<inverse mcrs_minecraft_entity_render>`. `entity_render` is
  the one crate that names an item of the GPU part.
- `mcrs_minecraft_model` and `mcrs_minecraft_entity_animation` are in
  `<inverse mcrs_minecraft_pack_file>`. `mcrs_minecraft_model` is also in
  `<inverse mcrs_minecraft_block>`.
- `BatchVm` has no production user. `benches/eval.rs` and `tests/it/differential.rs` name it.

### The cuts that have no witness

- **The front end.** Only `mcrs_molang_corpus` takes `parse` without the compiler. It is a crate
  of `tools/`. Determination 1 says that such a crate is not a witness.
- **The bytecode alone.** A crate with `Program` and the evaluators, and without the compiler,
  needs a user that evaluates and never compiles. Each crate that names an evaluator holds
  `block` or `pack_file` in its normal tree, and both compile. So the compiler is the lower
  part, and it owns the bytecode.
- **The scalar evaluator without the batch evaluator.** No production crate names `BatchVm`, so
  no production crate shows a difference.

### The files and their edges

The edges come from the `use` lines and from the signatures of each file.

| Fact | Files |
|-|-|
| The evaluators name `Program`, `Instr`, `math`, `layout`, `query`, `value`. No other file names them, except `compile.rs` in `Expression::evaluate`. | `scalar`, `subject`, `batch`, `batch_subject` |
| The GPU part names `Program`, `Instr`, `Expression`, `math`, `layout`, `query`. No file outside it names one of its items. | `channel_class`, `input_range`, `pure_program`, `wgsl` |
| Only `parse.rs` names `Token`, `Punct`, `TokenKind` and calls `lex`. | `lexer` |
| Only `channel_class.rs` names `InputRange`. | `input_range` |
| Only `lower.rs` names `ResourceSet` in a signature. `lowering.rs` and `compile.rs` hold it in a field. No file names `ResourceArray`. | `resource` |
| The file holds an `impl` block of `Lowering` and two helper types that no other file names in a signature. | `lower_call` |
| After the two cuts, only `emit.rs` names `Program`, `Instr` and `Reg` in a signature. | `bytecode` |
| `bytecode.rs`, `compile.rs` and `emit.rs` name `Accesses` in a result. | `accesses` |

### The lint and the profiles

- `deslop-please mcrs_molang` reports 1 error at the commit: the `wide-directory` finding.
- `tools/` holds 21 entries, and 10 of them are crates of the workspace. The baseline holds no
  line for `tools/`.
- The lint has six checks. `long-file` allows 2000 lines.
- The release profile and the bench profile have no `lto`. Only the profile `dist` has it. So a
  call across two crates is inlined only when the function has `#[inline]` or is generic.
- `truthy`, `number`, `divide`, `min` and `max` of `math.rs` have `#[inline]`. `table_element`
  and the three `apply` methods do not.

## Determination

The maintainer delegated the design decisions of this work to the coordinator. The coordinator
decided each point of this section.

1. **A crate of `tools/` is not a witness.** The crates of `tools/` are outside the layers. A
   tool does not give a meaning to a cut of a library. This settles open question 9 of RFD 14
   for `tools/`. RFD 14 records it as determination 25. The question stays open for `examples/`.

2. **Three crates in layer 1.** `mcrs_molang` is the compiler and owns the compiled form.
   `mcrs_molang_vm` holds the evaluator. `mcrs_molang_gpu` holds the pure program, the
   classifier and the WGSL writer. The two new crates depend on `mcrs_molang` and not on each
   other.
3. **The compiler owns the bytecode, and the interface is read-only.** `Instr` and `Reg` are
   public. `Program` keeps each field private and gives getters. No public function makes a
   `Program` or changes one. The emitter is the one constructor, and it is in the same file.
4. **`Instr` is exhaustive.** It has no `#[non_exhaustive]`. An evaluator matches each
   instruction and has no fallback arm. A new instruction changes the three crates in one pull
   request. The instruction set is a public commitment of layer 1: a new instruction breaks a
   user outside the repository who matches `Instr`. The coordinator accepts this.
5. **`Expression` lives with `Program`.** It is the compiled form that the two upper crates
   read. `compile.rs` keeps the options, the sources and the two compile functions.
6. **`Accesses` lives in `program.rs`.** After determination 5 and the placement rule, no other
   file names it in a signature. The placement rule does not give this move, because it runs one
   pass (RFD 14, determination 17). This determination gives it. `Accesses::normalize` becomes
   private.
7. **The evaluator takes the expression.** `Expression::evaluate` ends, and
   `ScalarVm::evaluate(&mut self, &Expression, &mut Subject) -> Value` replaces it.
   `Expression::classify` and `Program::classify` end, and `ChannelClass::of(&Expression, ..)`
   replaces them.
8. **The feature `wgsl` ends.** The crate boundary replaces it.
9. **The fixtures of the tests get a crate.** `tests/entity_queries` and `tests/generator` serve
   the tests of the three crates. They move to `mcrs_molang_fixtures` in `tools/` (RFD 14,
   determination 19).
10. **The placement rule moves a file, not a single type of a file that stays.** RFD 17 and
    RFD 21 apply the rule in this way. Two files stay and hold a type that one other file
    names in a signature. `subject.rs` holds `Subject`, and `scalar.rs` names it.
    `pure_program.rs` holds `PureProgram` and `PureInstr`, and `wgsl.rs` names them. Each of the
    two files also holds a type that no other file names, so the file does not end.
11. **`BatchVm` ends.** No production crate names it. `batch.rs` and `batch_subject.rs` end
    with `BatchSubjects`, `BatchOutput`, `BatchQueries` and `BatchVariables`. The bench cases
    and the part of the differential test that name them end too. `mcrs_molang_vm` holds the scalar
    evaluator alone.

## Proposal

### The crates

| Crate | Path | Files of `src/` | Count | Witness |
|-|-|-|-|-|
| `mcrs_molang` | `crates/base/math/` | `lib`, `compile`, `diagnostic`, `ir`, `layout`, `lower`, `lowering`, `math`, `parse`, `pass`, `program`, `query`, `syntax`, `value` | 14 | Lower part. `pack_file` builds with it, without `mcrs_molang_vm` and without `mcrs_molang_gpu`. |
| `mcrs_molang_vm` | `crates/base/math/` | `lib`, `scalar`, `subject` | 3 | Upper part (RFD 14, determination 13). Witness of the lower part alone: `pack_file`. Users: `block`, `entity_animation`, `render_controller`, `model`, `entity_render`. |
| `mcrs_molang_gpu` | `crates/base/math/` | `lib`, `channel_class`, `pure_program`, `wgsl`, and `library.wgsl` | 4 | Upper part. Witnesses of the lower part alone: `pack_file` and `block`. User: `entity_render`. |
| `mcrs_molang_fixtures` | `tools/` | `lib`, `entity_queries`, `environment`, `generator` | 4 | A fixtures crate, a dev-dependency of the three crates. |

Names in the tables drop the prefix `mcrs_minecraft_`. `library.wgsl` is not a member for the
lint.

The cut has three parts, so each pair needs a witness (RFD 14, determination 15).

| Pair | Edge | Witness | After the cut, in the scratch copy |
|-|-|-|-|
| compiler, evaluators | the evaluators depend on the compiler | `pack_file` | `pack_file` and `entity_model` are in `<inverse mcrs_molang>` and not in `<inverse mcrs_molang_vm>` |
| compiler, GPU part | the GPU part depends on the compiler | `pack_file`, `block` | `<inverse mcrs_molang_gpu>` holds `entity_render`, `gui_render`, `client_gui`, `client` and no other crate |
| evaluators, GPU part | no edge | `block` (RFD 14, determination 14) | 108 crates are in `<inverse mcrs_molang_vm>` and not in `<inverse mcrs_molang_gpu>`. `block` is one of them. |

- Neither upper part has a dependency of its own. `mcrs_molang_gpu` needs `libm`, and the
  compiler needs it too.
- Each new crate is `#![no_std]` with `alloc`.
- Layer: the GPU part has no dependency on a GPU library. It writes text. It stays in layer 1,
  where it is today. `.agents/rules/rendering.md` continues to cover `wgsl.rs` at its new path.
- Directory: `crates/base/math` goes from 3 crates to 5.

### The file moves

| File that ends | Goes into | Basis |
|-|-|-|
| `lexer` | `parse` | Determination 9 of RFD 14. |
| `input_range` | `channel_class` | Determination 9 of RFD 14. |
| `resource` | `lowering` | Determination 9 of RFD 14, with reading A. |
| `lower_call` | `lowering` | Reading C. |
| `bytecode`, `emit` | `program` | Determination 9 of RFD 14, after the two cuts. Determinations 3 and 5 of this RFD. |
| `accesses` | `program` | Determination 6 of this RFD. |

- **`resource`.** Determination 9 puts `ResourceSet` into `lower.rs`. But `lowering.rs` holds the
  set in a field, and `lower.rs` names `Lowering`. So that move makes a `module-cycle`. Reading A
  then puts the type into the file that holds it in a field. Two files hold it. `compile.rs`
  makes the same cycle through `lower.rs`. `lowering.rs` makes none.
- **`lower_call`.** The file holds the call rules as an `impl` block of `Lowering`. Reading C
  puts an `impl` into the file of its type. `PureQuery` and `ArrayElements` go with it. The
  layers of commit `5e24bee82` stay: `lowering.rs` names no syntax type, and `lower.rs` owns the
  walk of the syntax.
- **`lower` stays.** It holds a primary item, the function `lower`, and the walk that the
  function starts.
- **`program`.** Determination 9 puts `Program`, `Instr` and `Reg` into the one file that names
  them, `emit.rs`. The file takes the name of its primary item, `Program` (`rust-style`). The
  move also gives the interface of determination 3: the fields of `Program` and the three
  constructors of `Instr` become private, because their one user is in the same file.
- **The scope of the placement rule.** Determination 10 gives it.
- **Sizes.** In the scratch copy, `parse.rs` has 860 lines, `lowering.rs` 800, `program.rs` 741
  and `lower.rs` 637. The lint allows 2000.

### The public interface

New public items of `mcrs_molang`:

| Item | Before | Reason |
|-|-|-|
| `Instr`, `Reg` | `pub(crate)` | The evaluators and the classifier match each instruction. |
| `Program::code`, `tables`, `number_registers`, `bits_registers`, `span` | `pub(crate)` fields | Five getters replace the fields. `Program::classify` ends. |
| `Value::from_raw` | `pub(crate)` | The scalar evaluator makes the result from the raw bits. |
| the module `math`, with `table_element` | private module, `pub(crate)` function | The evaluators call the kernels. `truthy`, `number`, `divide`, `min` and `max` are `pub` today and become reachable. `sin_degrees` and `cos_degrees` have no caller outside the file and become private. The root of the crate no longer re-exports `BinaryFn`, `UnaryFn`, `TernaryFn`, `Easing`, `EaseShape`, `EaseDirection` and `math_arity`: each item has one public path, through `math` (`rust-style`). |
| `ScalarVm::evaluate`, `ChannelClass::of` | methods of `Expression` | Determination 7. They are items of the upper crates. |

- Items that become private: the eight fields of `Program`, the three constructors of `Instr`,
  `Accesses::normalize`.
- `PureProgram` and `Register` keep their `pub(crate)` fields. The classifier is in the same
  crate.
- `wgsl::LIBRARY`, `wgsl::lower` and `wgsl::write_function` are items of the root of
  `mcrs_molang_gpu`. The public module `wgsl` ends.
- `lib.rs` of each crate holds only `mod` lines and re-exports.

### The hot path

Evaluation must not get slower. The cut adds no indirection and no allocation. It changes which
calls cross a crate.

- Add `#[inline]` to `UnaryFn::apply`, `BinaryFn::apply`, `TernaryFn::apply` and
  `math::table_element`. An evaluator calls them for each instruction.
- Add `#[inline]` to the five getters of `Program`. An evaluator calls them one time for each
  run, not for each instruction.
- `ScalarVm::evaluate` holds the same `match` as `Expression::evaluate` today. It is in the
  crate of `ScalarVm::run`, as it is today.
- Add the profile `[profile.dev.package."mcrs_molang_vm"]` with the values of the profile of
  `mcrs_molang`.
- **The gate.** Run `cargo bench -p mcrs_molang --bench eval` before step 3 of section
  "Migration". Run the same bench in `mcrs_molang_vm` after step 4. Put the two results in the
  pull request body of step 4. A result that is slower than the noise of the bench stops the
  step.

### The tests and the benches

| Item | Goes to |
|-|-|
| `tests/it/corpus.rs` | `mcrs_molang`. It parses and compiles. |
| `tests/it/spec.rs`, `tests/it/differential.rs`, `benches/eval.rs` | `mcrs_molang_vm`. The batch cases of the bench and the batch comparison of the differential test end (determination 11). The comparison of the passes and the comparison with the second implementation stay. |
| `tests/it/channel_class.rs`, `tests/it/wgsl.rs`, `tests/it/wgsl/`, `benches/gpu.rs` | `mcrs_molang_gpu`. `gpu_fuzz.rs` names `ScalarVm`, so `mcrs_molang_vm` is a dev-dependency. |
| `tests/entity_queries/`, `tests/generator/` | `mcrs_molang_fixtures`, as `pub` items |
| dev-dependencies `naga`, `wgpu`, `bytemuck`, `futures-lite` | `mcrs_molang_gpu` |
| the dev-dependency of `mcrs_molang` on itself with `wgsl` | It ends. |

Each crate keeps one integration-test binary, `tests/it/main.rs`. Each test file moves without a
change of its cases, except `differential.rs`: its batch comparison ends, and the comparison of
the passes runs each of the 64 lanes.

The three test binaries read the environment for the corpus path and the case counts. One
`#[expect(clippy::disallowed_methods)]` covers these reads today. The reads move to the module
`environment` of `mcrs_molang_fixtures`, which holds that one `#[expect]`. The count of the
baseline `.lint-expectations` does not change.

### What a user gets

- `pack_file`, and each crate above it that does not evaluate, builds no evaluator and no GPU
  part.
- `block` and the server above it build no pure program, no classifier and no WGSL writer.
- `model` names only `ScalarVm`. Its manifest names `mcrs_molang_vm` and not `mcrs_molang`.
- A bot or a tool that evaluates Molang takes `mcrs_molang` and `mcrs_molang_vm`.

## Migration

Each step is one pull request with one commit. Steps 2 to 6 are `refactor` pull requests: they
change no behaviour. Each commit builds and passes `cargo nextest run` for the crates that it
touches. A step that touches `entity_render`, `model` or `render_controller` needs a run of the
skill `run-client`.

1. **This RFD.** It records determination 1 in RFD 14 as determination 25.
2. **The placement in `mcrs_molang`.** Move `lexer` into `parse`, and `lower_call` and
   `resource` into `lowering`. No public path changes. `src/` holds 24 files.
3. **The interface.** Make `Instr` and `Reg` public. Add the five getters of `Program`, and
   replace each read of a field outside `emit.rs`. Move `Expression` into `bytecode.rs`. Apply
   determination 7 and change each call site. Make the module `math` public and add the
   `#[inline]` attributes. No file ends. Run the bench before this step.
4. **`mcrs_molang_vm` and `mcrs_molang_fixtures`.** Move the two files of the scalar evaluator,
   their tests and `benches/eval.rs`. Delete the two files of the batch evaluator. Make the
   fixtures crate. Change the manifests of `block`, `entity_animation`, `render_controller`,
   `model` and `entity_render`. Add the profile. Run the bench after this step. `src/` of the
   compiler holds 20 files.
5. **`mcrs_molang_gpu`.** Move `channel_class`, `pure_program`, `wgsl` and `library.wgsl`, with
   `input_range` inside `channel_class`. Move their tests and `benches/gpu.rs`. Remove the
   feature `wgsl`. Change the manifest of `entity_render`. Change the path of `wgsl.rs` in
   `.agents/rules/rendering.md` and the row of that rule in `AGENTS.md`. `src/` of the compiler
   holds 16 files.
6. **The compiled form.** Make `program.rs` from `bytecode`, `emit` and `accesses`. Make the
   fields of `Program`, the constructors of `Instr` and `Accesses::normalize` private. `src/` of
   the compiler holds 14 files, and the baseline line goes. This step comes after steps 4 and 5:
   before them, three more files name `Program` in a signature, and the placement rule keeps
   `bytecode.rs`.

Steps 4 and 5 can change order.

The check of step 6:

- `ls crates/base/math/mcrs_molang/src | wc -l` gives 14;
- `deslop-please mcrs_molang`, `deslop-please mcrs_molang_vm` and `deslop-please mcrs_molang_gpu`
  each report "ok";
- `<inverse mcrs_molang_vm>` and `<inverse mcrs_molang_gpu>` do not hold
  `mcrs_minecraft_pack_file`, and `<inverse mcrs_molang_gpu>` does not hold `mcrs_minecraft_block`;
- `cargo run -p xtask -- crate-map` writes the new crates into `docs/crates.md`;
- `cargo nextest run --workspace` passes.

**Expected changes of the baseline.**

- `.deslop-please.allow` loses the line `wide-directory crates/base/math/mcrs_molang/src/` in
  step 6. `grep -c '^wide-directory' .deslop-please.allow` goes from 68 to 67 at this commit.
- The baseline gets no new line. No step adds an `allow` entry or an `#[expect]`.
- Measured in the scratch copy, which holds the state after step 6: the command of the debt check,
  `deslop-please --lang rust --target x86_64-unknown-linux-gnu --update-allow <file>`, writes the
  baseline less that one line. So `tools/` with the fixtures crate and `crates/base/math` with 5
  crates make no finding.
- Not measured: the states after steps 2 to 5, and the changed call sites of the six user
  crates. Each step runs `cargo run -p xtask -- commit` and stops on a new finding.

Steps 2 to 6 are one migration. `AGENTS.md` allows three open migrations.

## Options not chosen

- **A front-end crate with `lexer`, `parse` and `syntax`.** Its one witness is a tool.
  Determination 1 refuses it.
- **A bytecode crate below the compiler.** No production crate evaluates without a compiler in
  its tree. The cut spares no build.
- **Public fields of `Program`.** A user could then make a program that the emitter did not
  make. The evaluators read registers and tables by index with a fallback, so such a program
  gives wrong values without an error.
- **An opaque `Instr` with a visitor.** It keeps the instruction set private. It adds a call for
  each instruction, and the hot path forbids that.
- **`#[non_exhaustive]` on `Instr`.** Each evaluator then needs a fallback arm. A new instruction
  then compiles without an evaluator for it.
- **Keep the feature `wgsl`.** The pure program and the classifier stay in the build of `block`.
  The lint does not read a file behind a feature, so the count is wrong by one.
- **One file for the three lowering files.** A second pass of the placement rule gives it:
  after reading C only `lower.rs` names `Lowering`. RFD 14, determination 17, runs one pass.
  The file would have 1437 lines. The layers of commit `5e24bee82` would end.
- **`ResourceSet` in `value.rs`, beside `Resource`.** No rule gives that move.
- **The GPU part in the layer `render`.** It has no GPU dependency, and it is in layer 1 today.
  The move changes its layer for no build.
- **`#[path]` from one crate into the `tests/` of another, for the fixtures.** RFD 14,
  determination 19, names a fixtures crate for a fixture with two users.

## Open questions

None. Determination 11 settles the question of `BatchVm`. Determination 4 settles the question
of the instruction set.

## What would reopen this

- A production crate evaluates a program and holds no compiler in its normal tree. Then a
  bytecode crate below the compiler has a witness.
- A production crate parses Molang and never compiles. Then the front-end crate has a witness.
- The bench `eval` is slower after step 4 with the `#[inline]` attributes in place. Stop and
  report to the maintainer.
- The compiler gets a sixteenth entry. It has 14, so two files can come first. Then test again
  which file a rule ends before you look for a cut.
- `deslop-please` reports a finding after a step. Stop and report it. Do not add an allow line.
- A new version of the lint reads a file behind a feature, or changes what a member is.

## Objections

The review pass of RFD 1 has not run. A second agent that did not write this RFD reads it before
the maintainer makes the determination. Its objections go here.

## References

- RFD 1: Requests for Discussion. `docs/rfd/0001-requests-for-discussion.md`.
- RFD 14: The crate rule and the sub-group directories of a layer, determinations 8, 9, 13 to 17,
  19 and 25, and open question 9. `docs/rfd/0014-crate-rule-and-layer-groups.md`.
- RFD 17: The first batch of strict crate cuts. `docs/rfd/0017-strict-cuts-batch-one.md`.
- RFD 21: Close the text crate with file placement, without a cut.
  It gives the readings A to D, which RFD 14 records as determinations 20 to 23.
- `docs/spec/molang.md` and `docs/spec/molang-queries.md`: the behaviour of the three crates.
  This RFD changes none of it.
- `.agents/rules/rendering.md`: the rule that covers the WGSL writer.
- `.deslop-please.allow`: the baseline of `wide-directory`.

## Status

2026-12-06: the author proposes this RFD. The coordinator decided determination 1 for the
maintainer, who delegated the design decisions. Determinations 2 to 10 are proposed. The state is
discussion.

2026-12-06: the coordinator made determinations 2 to 11 for the maintainer. `BatchVm` ends, and
the exhaustive public `Instr` is accepted. `Accesses` moves into `program.rs` by determination 6.
The state is published.
