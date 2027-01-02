# RFD 56: World generation data by capability

- Authors: andreypfau
- State: prediscussion
- Labels: crate, worldgen, data

This RFD covers three crates of world generation. The step 5 audit of RFD 51, issue #1263, gives each one a redesign. These crates are:

- `worldgen_feature`, with 28 entries in `src/`.
- `worldgen_structure`, with the directory `src/hardcoded/`.
- `worldgen_builtin`, with three directories in `src/`, and `worldgen_blueprint` with it.

For each crate, the RFD gives a target. The target is one of three: read the data from the jar, generate it, or cut the code. The RFD also gives the crate map, the reason of RFD 51 for each new crate, the migration and the questions for the maintainer.

The maintainer has made no determination. The author proposes each choice in this text. Names of crates that exist today drop the prefix `mcrs_minecraft_`. New crates have their full names.

## Problem

RFD 51 makes the limit of 15 entries in `src/` a check. It also refuses a subdirectory of `src/` as an evasion. Three worldgen crates break these rules.

1. **`worldgen_feature`** has 28 entries and the subdirectory `placer/`. No glob of `members` in the root `Cargo.toml` names its directory `crates/data/feature/`. Thus the lint does not see it. The audit also found it to be the biggest workspace unit on the critical path of a build.
2. **`worldgen_structure`** has 15 entries. One entry is the subdirectory `hardcoded/` with 12 entries. When `hardcoded/` is flat, the crate has 26 entries.
3. **`worldgen_builtin`** has 13 entries. Three of them are the subdirectories `biome/`, `structure/` and `template_pool/`. The crate writes data in Rust. `AGENTS.md` says: "If it ships as JSON, read it from the asset." `worldgen_blueprint` exists only to write templates for this crate.

## What is known

All numbers below come from the tree at `514b949555`, unless a row says something else. Each `cargo tree` command needs the prefix `CARGO_BUILD_RUSTC_WORKSPACE_WRAPPER= CARGO_BUILD_RUSTC_WRAPPER=`, because the lint driver is not built in this worktree. A "stand-alone tree" is the command of RFD 51, section "The checks":
`cargo tree -p <crate> -e normal --prefix none --config 'resolver.feature-unification="selected"'`.

### Numbers that differ from the audit

The audit ran at `f41f00b1d5`. Since then, 280 commits have landed.

| Audit | Now | Cause |
|---|---|---|
| `worldgen_feature`: 29 entries | 28 | `8c44198201` merged `template_file.rs` into `template.rs` |
| `template.rs`: 1595 lines | 1615 | the same commit |
| 15 generated key files | 16: 15 key files of a registry and `registry_keys.rs` | `ls src/*_keys.rs`; `lib.rs` marks all 16 `#[rustfmt::skip]` |
| `worldgen_feature` waits for the density chain | its stand-alone tree has no crate of the density chain | `1c419eb4a9` (`Either` to `codec`) and `f84b39cd57` (`CaveSurface` to `core`) |
| RFD 48: `hardcoded/` has 16 entries and 4834 lines | 12 entries (11 families and `mod.rs`), 4318 lines | `bbbd02f591` moved four small families into `scattered.rs` |

### `worldgen_feature`

| Fact | Value | Command |
|---|---|---|
| Entries in `src/` | 28: 27 files and `placer/` | `ls src \| wc -l` |
| Files in `placer/` | 5, 1520 lines | `wc -l src/placer/*` |
| Lines in the 27 top-level files | 6170 | `wc -l src/*.rs` |
| Largest files | `template.rs` 1615, `proto.rs` 867, `compile.rs` 709, `template_pool_keys.rs` 674, `feature_keys.rs` 524 | `wc -l src/*.rs \| sort -n` |
| Crates of mcrs in the stand-alone tree | 41, with no `worldgen_density*` and no `worldgen_surface` | the stand-alone tree, filter `^mcrs` |
| `registry_catalog` in the tree of `worldgen_feature` | no | the stand-alone tree |
| `worldgen_feature` in the tree of `registry_catalog` | no | the stand-alone tree of `registry_catalog` |
| Entries of `worldgen_key` | 10 | `ls crates/data/worldgen/mcrs_minecraft_worldgen_key/src \| wc -l` |
| Who lists the static registries of `worldgen_feature` | the crate itself (`OWN_LISTS` in `tools/mcrs_minecraft_keys_generator/src/owners.rs`). `worldgen_builtin/src/add_vanilla_worldgen.rs` reads them. | `grep` |

The edges inside the crate come from the `use crate::` and `use super::` lines.

- `pool.rs` names `PlacedFeature` and `ProcessorList` of `proto.rs`, and `Projection` of `template.rs`.
- `proto.rs` holds the features and also the processor model: `ProcessorList`, `StructureProcessor`, `PosRuleTest` and `RuleBlockEntityModifier`. The features name the processors (fossil) and `RuleTest` (ore).
- `compile.rs` names `Template`, `placer`, `placement`, `proto`, `rule_test` and `sort`.
- `template.rs` names only `template_pool_keys::EMPTY` inside the crate, as the default pool of a jigsaw block.
- `placer/modifier.rs` names `placement`. `column.rs` names `placer`.
- `sort.rs` has one caller, `compile.rs`. No other crate names it.
- `BoxRegion` was in `placer/` behind `cfg(any(test, feature = "test-support"))`. It is now in `worldgen_fixtures`, and the feature does not exist.

The modules that each production crate names (`grep` of `worldgen_feature::` in `src/`):

| User | Modules |
|---|---|
| `worldgen`, `vanilla_worldgen`, `worldgen_blueprint` | `template` |
| `worldgen_vegetation_place`, `worldgen_terrain`, `vanilla_worldgen_noise`, `worldgen_fixtures` | `placer` |
| `worldgen_tree_place` | `placer`, `tree` |
| `worldgen_staging`, `worldgen_seed_map`, `worldgen_preview` | `placer`, `template` |
| `worldgen_feature_place` | `compile`, `placer`, `proto` |
| `worldgen_underground_place` | `column`, `compile`, `placer`, `proto` |
| `worldgen_template_place` | `compile`, `placer`, `proto`, `template` |
| `worldgen_structure_place` | `compile`, `placer`, `proto`, `rule_test`, `template` |
| `worldgen_structure` | `placement`, `placer`, `pool`, `proto`, `template`, `template_pool_keys` |
| `worldgen_generator` | `compile`, `feature_keys`, `placement`, `placer`, `pool`, `proto`, `template`, `tree` |
| `worldgen_builtin` | `biome_domain`, `placement`, `pool`, `processor_list_keys`, `proto`, `registry_keys`, `template` |

`worldgen_structure` names `pool` only in a test module of `lib.rs`. Its production code names `pool::LiquidSettings`, which `structure_piece` defines and `pool.rs` re-exports.

### The prior compile timing

These numbers are prior. They come from the compile report of the audit in issue #1263. They ran at `8d868f7d2a`, before the W1 commits, on a machine with a load of 40 to 155 on 16 cores. The build was a dev build of `-p mcrs`. This RFD did not build again. A build writes `target/`, and this work was read-only.

| Unit | Start (s) | Duration (s) | End (s) |
|---|---|---|---|
| `worldgen_density_router` | 72.1 | 3.3 | 75.4 |
| `worldgen_surface` | 73.1 | 3.1 | 76.2 |
| `worldgen_feature` | 74.7 | 32.8 | 107.5 |
| first dependents of `worldgen_feature` (`worldgen_structure`, `worldgen_tree_place`, `worldgen_blueprint`) | 83.0 to 83.5 | | |
| `worldgen_structure` | 83.0 | 15.7 | 98.8 |
| `worldgen_builtin` | 88.3 | 11.6 | 99.9 |
| `worldgen_generator` | 94.3 | 11.2 | 105.5 |
| `structure_piece`, `block`, `biome` (direct dependencies that stay after W1) | 63.5, 60.5, 62.0 | | 67.8, 68.6, 69.3 |

What the numbers show:

- The dependents of `worldgen_feature` started 8.3 s after it started. Thus its metadata was ready at about 83.0 s. The other 24.5 s were code generation, which nothing else waited for, except the link.
- After W1, the direct dependencies of `worldgen_feature` that end last are `biome` (69.3 s) and `block` (68.6 s). Thus the author estimates that it now starts about 5 s earlier. The audit gave 7.7 s, from `structure_piece` at 67.0 s, but `biome` and `block` end later. This estimate is not measured.
- Its dependents move earlier by about the same time. Thus no one can say from these numbers whether `worldgen_feature` is still the last unit before the link.

### `worldgen_structure`

| Fact | Value | Command |
|---|---|---|
| Entries in `src/` | 15, of which `hardcoded/` is 1 | `ls src \| wc -l` |
| `hardcoded/` | 12 entries: 11 families and `mod.rs`; 4318 lines | `wc -l src/hardcoded/*` |
| `hardcoded/mod.rs` | the `mod` lines and the weight table (`PieceWeight`, `TableEntry`, `WeightTable`), which `fortress` and `stronghold` name | `grep super:: src/hardcoded/*.rs` |
| Flat count | 26: 14 other entries, 11 families and one file for the weight table | |
| Who names `hardcoded::` | `plan.rs` (each `site` and `layout`); `lib.rs` (`end_city::TEMPLATES`, `igloo::TEMPLATES`); `piece_nbt.rs` (one call of `ocean_monument::rebuild`, line 403); one test of `server` | `grep -rn hardcoded::` |
| Who names `plan` and `locate` in production | `worldgen_seed_map/src/structure_index.rs` only | `grep` |
| Who names `piece_nbt::rebuild_monument_rooms` | `vanilla_worldgen/src/saved_monuments.rs` | `grep` |
| Who names `jigsaw` and `scattered` | `plan.rs` only | `grep` |
| `worldgen_structure_place` names an item of a family | no | `grep` of `hardcoded` and of the family names |

The last row matters for RFD 48. Determination 2 of RFD 48 refused a cut of the pair {`mineshaft`, `ruined_portal`}. Its witness was that `worldgen_structure_place` named `decorates_first` and `heightmap`. That witness no longer exists.

The families are algorithms. The game ships no data that gives their layouts. The jar gives the structure files (`worldgen/structure`, 52 files) and the templates (`structure/`, 1511 files). mcrs already reads both from the jar, except the village templates of `worldgen_builtin`. Thus the target for this crate is a cut. No data can be read from the jar here.

### `worldgen_builtin` and `worldgen_blueprint`

| Fact | Value | Command |
|---|---|---|
| Entries of `worldgen_builtin/src` | 13: 10 files and 3 directories | `ls` |
| Rust files and lines | 33 files, 14202 lines | `find src -type f \| xargs wc -l` |
| Lines in the tests | 192 | `wc -l tests/it/*.rs` |
| `worldgen_blueprint` | 8 files, 1788 lines; one user, `worldgen_builtin` | `cargo tree -i mcrs_minecraft_worldgen_blueprint -e normal --depth 1` |
| Built biomes | 68 rows in `BIOMES` | `grep -c 'biome_keys::[A-Z_]*,' src/biome.rs` |
| Built noises | 65 rows in `NOISES` | `grep -c 'rl!(' src/noises.rs` |
| Built noise settings | 7 | `src/settings.rs`, `noise_settings` |
| Built density functions | about 40 `define` calls, which is a subset | `grep -c define src/density.rs` |
| Built template pools | 189 table rows and the abandoned camp pools, which is a subset | `grep -o 'pool(rl!' src/template_pool*.rs \| wc -l` |
| Built templates | 483, the village templates (a test asserts the count) | `tests/it/builtin.rs` |
| Beta entries in Rust (`file/beta`) | 5 noises, 10 `define` calls, 1 noise setting | `src/beta.rs` |

The unpacked jar `4c2bf9e2…`, at `<cache>/mcrs/vanilla/4c2bf9e253762186ec9d85a4583ace96caa2a82e/`, holds these files (`find <dir> -type f | wc -l`):

| Folder | Files |
|---|---|
| `worldgen/biome` | 68 |
| `worldgen/noise` | 65 |
| `worldgen/density_function` | 55 |
| `worldgen/noise_settings` | 7 |
| `worldgen/template_pool` | 245 |
| `structure/village` (`.nbt`) | 483 |

The game ships each vanilla entry that `worldgen_builtin` builds. These facts show it:

- The test `every_built_in_entry_equals_the_file_the_game_ships_for_it` compares each built entry with the shipped file. It fails when one differs. This RFD did not run it.
- `tools/mcrs_minecraft_update/README.md` says the same.
- REG-ENTRY-007 of `docs/spec/registry.md` states that these entries are files of the `vanilla` pack. It allows built entries only as a local rule.
- A built entry replaces the file at its path (`f44fbf39fb`). Thus, today, the code wins over the file that it equals.

Each caller of `add_vanilla_worldgen` also reads the jar:

- `client_local_server` calls `core.data_pack.resolve()` in the next statement. It is a dependency for native targets only.
- `vanilla_worldgen` and `server` take the data pack from `ServerCorePlugin::data_pack`.
- The test fixtures read `vanilla_dir()`.
- The web client fetches the jar in `client_jar/src/web.rs`.

No consumer runs without the data of the jar.

The beta entries are local data. The game does not ship them. The local pack `assets/mcrs/datapacks/beta` already holds the beta biomes, the carver, the feature, the placed feature, the dimension type and the world preset as JSON. Only the noises, the density functions and the noise setting are in Rust.

When the built entries go, these items lose their only user:

- `asset` and `template_paths` of `worldgen_builtin`.
- `ServerCorePlugin::builtin_assets` and `BuiltinAsset` of `assets/src/packs.rs`.
- The call `files.extend(template_paths(..))` in `vanilla_worldgen`.
- `BiomeDraft` and `BiomeGeneration` of `biome_file`: no crate other than `worldgen_builtin` names them.
- `biome_domain::check_feature_domains`, except in the biome declaration.

The declaration part of `add_vanilla_worldgen.rs` is not data. It declares the worldgen registries, about 70 of its 103 lines. Its users are `client_local_server`, `vanilla_worldgen`, `worldgen_preview` and the fixtures of the registry tests. None of them needs Bevy for it.

## Proposal

### Problem 3: read the vanilla entries from the jar

Proposed target: read from the jar. Delete each vanilla built entry. Write the beta entries as JSON files of the beta pack. Delete `worldgen_builtin` and `worldgen_blueprint`.

- The vanilla biomes, noises, density functions, noise settings, template pools and village templates come from the files of the `vanilla` pack. This is the rule of REG-ENTRY-007 without the local rule.
- The beta noises, density functions and noise setting become files under `assets/mcrs/datapacks/beta/minecraft/worldgen/{noise,density_function,noise_settings}/`. They are made one time, with the `Serialize` impls of today. After that, the files are the source.
- The registry declarations and the biome check go to `worldgen`. Its description is "The world generator: the worldgen registries, their loaders and the beardifier". It has 3 entries and no Bevy. The function gets a name without "vanilla", such as `declare_worldgen_registries`, because it then adds no vanilla entry. `biome_domain.rs` goes with its one caller.
- Each item that loses its only user goes in the same commit as the loss (RFD 51, "A move ends each abstraction and each name that loses its reason").

The crates directory `crates/data/worldgen` goes from 12 crates to 10.

Proposed: no generator. The data is in the jar at run time, and each consumer reads the jar.

### Problem 1: `worldgen_feature` in three crates

Proposed target: a cut by capability, with a measured compile gain as the reason.

The generated key files stay with the crate of their domain. They do not go to `worldgen_key`. Proposed row 10 of the table "The determinations of RFD 14" in RFD 51 says that a key crate exists only to break a cycle of `registry_catalog`. No such cycle exists: neither stand-alone tree holds the other crate. Also, `worldgen_key` would have 10 + 16 = 26 entries.

A split in two parts, "templates, pools and processors" and "features, placements and trees", makes a cycle:

- `pool` names `PlacedFeature`.
- `Feature` names `ProcessorList` and `RuleTest`.
- `compile` names `Template`.

The design below makes each edge go one way:

```
structure_template  <-  worldgen_feature  <-  worldgen_decoration  <-  worldgen_structure
```

| Crate | Directory | Files | Entries |
|---|---|---|---|
| `mcrs_minecraft_structure_template` (new) | `crates/data/worldgen` | `lib`, `template`, `processor` (the processor part of `proto.rs`, about 160 lines), `rule_test`, `processor_list_keys`, `structure_processor_keys`, `rule_test_type_keys`, `pos_rule_test_keys`, `rule_block_entity_modifier_keys`, `registry_keys` | 10 |
| `worldgen_feature` (moves from `crates/data/feature`) | `crates/data/worldgen` | `lib`, `placement`, `proto` (features only), `tree`, `feature_keys`, `feature_type_keys`, `feature_size_type_keys`, `foliage_placer_type_keys`, `placement_modifier_type_keys`, `root_placer_type_keys`, `tree_decorator_type_keys`, `trunk_placer_type_keys`, `registry_keys` | 13 |
| `mcrs_minecraft_worldgen_decoration` (new) | `crates/data/worldgen` | `lib`, `volume` (`WorldGenVolume`, `GenerationKinds`, the masks), `decorate` (`place`, `decorate`, `PlacerBuffers`, `set_held`), `modifier`, `predicate`, `states`, `compile` (with `sort` folded in) | 7 |
| `worldgen_structure` | | receives `pool`, `template_pool_keys`, `structure_pool_element_keys`, `registry_keys` | see problem 2 |
| `worldgen_underground_place` | | receives `column` (its one user) | 8 to 9 |
| `worldgen_fixtures` | | receives `BoxRegion` (test code in `src/`) | 9 to 10 |
| `worldgen` | | receives `biome_domain` with the declarations of problem 3 | 3 to about 5 |

All counts are estimates, until the step of each move measures them.

The jigsaw default is the one edge that the map does not allow. `template.rs` names `template_pool_keys::EMPTY`. Proposed: the template decode keeps an absent pool as `None`. The jigsaw assembly, which owns the pools, reads `None` as the empty pool.

`worldgen_decoration` lives in `crates/data/worldgen`, not in `crates/rules/worldgen`. `worldgen_structure` names `WorldStates` and `BiomeMask` of it. A data crate then does not depend on a crate of the rules directory. Both directories are layer 4.

### Problem 2: the families above the structure model

Proposed target: a cut, which needs the decision of step 6. The families stay as code.

1. Step 4 of "The redesign" (move code to the crate that owns its concept):
   - `plan.rs` and `locate.rs` go to `worldgen_seed_map`. Its description is "What a world seed decides before a block exists: … the structure starts". It is the one production caller of both. Entries: 9 to 11.
   - `end_city::TEMPLATES` and `igloo::TEMPLATES` go to `structure_templates.rs`, beside the other lists of templates that `Structure::templates` reads.
   - `rebuild_monument_rooms` changes into two operations. The family builds the piece: `ocean_monument::rebuild`. The model writes a given piece into the saved tag, in `piece_nbt.rs`. `vanilla_worldgen` calls both. Thus `MonumentBuildingTagExt` stays private, and `piece_nbt` names no family.
   - The weight table goes to `piece_weight.rs`, beside its two users.
2. Step 5, a new crate `mcrs_minecraft_worldgen_structure_layout` in `crates/rules/worldgen` (13 to 14 crates). It holds these entries: `lib`, `jigsaw`, `scattered`, `piece_weight` and the 11 families. That is 15 entries. Its users are `worldgen_seed_map` and `vanilla_worldgen`.
3. The model, `worldgen_structure`, keeps these entries: `lib`, `frozen`, `orient`, `piece_box`, `piece_nbt`, `piece`, `placement`, `site`, `spawn_condition`, `structure_templates`, and the four pool entries from problem 1. That is 14 entries.

The cut is not inside the set that one static registry selects. The families and the jigsaw are that set, and they stay together. The cut is between the set and the model below it. But RFD 51 calls the vanilla world generator one set that a user takes whole. A witness inside it gives no reason. Today the model has users without the families: `worldgen_staging`, `worldgen_template_place`, `worldgen_structure_place` and `worldgen`. None of their stand-alone trees holds `worldgen_seed_map`. Under RFD 51 these users are support, not evidence. The reason is the measured compile gain, as for problem 1.

## The reason for each new crate

Each new crate has one reason of the table of RFD 51: **The cut gives a measured gain in compile time.** No other row holds:

- No profile refuses a cost that one part holds and the other part does not. The profile "Minigame server" refuses all of `worldgen*`, except `worldgen_key` and `worldgen_flat`.
- No crate has `unsafe` code, and no crate builds for another target.
- Each crate is layer 4, and none uses Bevy or `tokio`. Thus the layer test gives no reason.
- No cut breaks a `registry_catalog` cycle.

The evidence does not exist yet. Section "Migration" makes it the first step after problem 3. This is the hypothesis:

- Today one unit spends 24.5 s on code generation after its metadata is ready.
- After the cut, the frontends of `structure_template`, `worldgen_feature` and `worldgen_decoration` still run in a chain.
- The code generation of the three crates runs in parallel, and each crate is smaller.
- `worldgen_structure_layout` compiles in parallel with `worldgen_staging`, `worldgen_template_place` and the other dependents of the model.

Problem 3 also removes `worldgen_builtin` (11.6 s in the prior timing) and `worldgen_blueprint` (1.2 s) from the build of `mcrs`. The baseline therefore runs after problem 3, so that the gain of the cuts is measured alone.

Possible secondary reason, not claimed: "Several crates share a contract" can hold for `structure_template`. Twelve crates name `template`. The template decode holds its invariants without them. The author does not claim this row, because the row also needs the maintainer to accept a contract inside a set taken whole.

## Migration

Each step is one commit. Each commit runs the checks of `AGENTS.md`:

- `cargo nextest run` for each crate that it touches.
- `cargo run -p xtask -- commit`.
- `ls <crate>/src | wc -l` for each crate that it touches.
- `cargo run -p xtask -- profiles`.

A commit that moves a public item leaves no re-export, and it edits each import. A commit that adds or removes a crate updates `docs/crates.md`.

### Problem 3

1. **The beta entries become files.**
   - Write the beta noises, density functions and noise setting as JSON files of `assets/mcrs/datapacks/beta`.
   - Make the bytes with the `Serialize` impls of today, in a run that the commit does not keep.
   - Delete `beta.rs` and the three `BETA_PACK` calls.
   - The test of `registry_fixtures` that checks the origin `file/beta` of `minecraft:beta` stays.
   - The body of the commit gives the command that showed that the old values and the files are equal.
2. **The vanilla entries come from the jar.**
   - Delete `biome.rs`, `biome/`, `density.rs`, `terrain.rs`, `noises.rs`, `settings.rs`, `structure.rs`, `structure/`, `template_pool.rs` and `template_pool/`.
   - Delete `asset`, `template_paths` and `templates`, with `tests/it/game_files.rs` and `tests/it/builtin.rs`.
   - Change `worldgen_fixtures` (`built_json.rs`, `templates.rs`, `registry.rs`) and `worldgen_preview` so that they read `vanilla_dir()`.
   - Remove the local rule "entries built in code" from REG-ENTRY-007.
3. **The built asset path goes.** Delete `ServerCorePlugin::builtin_assets`, `BuiltinAsset` and the template listing of the built entries in `vanilla_worldgen`.
4. **The biome draft goes.** Delete `BiomeDraft` and `BiomeGeneration` of `biome_file`.
5. **The declarations move to `worldgen`.**
   - Move the registry declarations and the biome check to `worldgen`, with `biome_domain.rs`.
   - Delete the crate `worldgen_builtin`.
   - Record the stand-alone tree of `worldgen` before and after. The commit adds `registry_load`, `biome_file` and `worldgen_carver` to it.
6. **The blueprint goes.** Delete the crate `worldgen_blueprint`.

### The baseline

7. **The compile baseline.** This commit has no code. It adds this data to section "What is known":
   - The median of three cold builds of `cargo build --timings -p mcrs`, on a machine with no other load, with the start and end of each worldgen unit.
   - One incremental build for each of three edits: a private function in `template.rs`, in `proto.rs` and in one family file. Record the crates that rebuild and the seconds.

### Problem 2

8. **The callers get their code.** Move `plan.rs` and `locate.rs` to `worldgen_seed_map`.
9. **The model loses its family edges.**
   - Move the two `TEMPLATES` constants to `structure_templates.rs`.
   - Split `rebuild_monument_rooms` into the family operation and the model operation.
   - Put the weight table in `hardcoded/piece_weight.rs`.
10. **The layout crate.**
    - Make `mcrs_minecraft_worldgen_structure_layout` with `jigsaw`, `scattered`, `piece_weight` and the 11 families, flat in `src/`.
    - Measure as in step 7.
    - Stop rule: when the gain is not one that the maintainer accepts, revert the commit, and take section "Open questions", question 2.

### Problem 1

11. **Test code out of `src/`.** Move `BoxRegion` to `worldgen_fixtures`. Fold `sort.rs` into `compile.rs`, its one caller.
12. **The pools go to the structure model.**
    - Move `pool.rs` and its two key files to `worldgen_structure`.
    - Change the owner of `minecraft:worldgen/template_pool` and `minecraft:worldgen/structure_pool_element` in `owners.rs`.
    - Run `cargo run -p mcrs_minecraft_keys_generator`.
13. **The template crate.**
    - Make `mcrs_minecraft_structure_template` with `template`, `processor`, `rule_test` and their keys.
    - Move the registries of the processors and rule tests in `owners.rs` and `OWN_LISTS`.
    - Add the new `STATIC_REGISTRIES` to the declarations of step 5.
    - Make the jigsaw default `None`.
    - Measure as in step 7.
14. **The decoration crate.**
    - Make `mcrs_minecraft_worldgen_decoration` from the five files of `placer/` and from `compile.rs`.
    - Move `column.rs` to `worldgen_underground_place`.
    - Measure as in step 7.
15. **The directory.**
    - Move `worldgen_feature` to `crates/data/worldgen`, and delete `crates/data/feature`.
    - The glob `crates/data/worldgen/*` now names it, and the lint now checks it.
16. **The record.** Write the measurements of steps 10, 13 and 14 in this RFD.

Stop rules: the implementer stops and reports when one of these occurs.

- A crate of a step gets a 16th entry.
- A step makes an edge between two crates in both directions.
- A step needs a re-export, a feature that hides a module, or a new `#[allow]` or `#[expect]`.
- A measurement shows no gain.

## Options not chosen

| Option | Why not |
|---|---|
| The generated keys of `worldgen_feature` go to `worldgen_key` | There is no `registry_catalog` cycle. `worldgen_key` would have 26 entries. Proposed row 10 of RFD 51 keeps keys in the crate of their domain. |
| Two crates: "templates, pools and processors" and "features, placements and trees" | The edges make a cycle (section "Problem 1"). |
| One key file for each crate, made by the generator | It is a merge of files that a reader does not follow together. RFD 51 calls that an evasion. |
| `worldgen_feature` stays in `crates/data/feature`, where the lint does not see it | The count of RFD 51 is the count of `ls`. A directory that the lint misses is a finding, not an answer. |
| A generator that writes the vanilla entries in Rust at the update | The jar is present at run time for each consumer. Generated Rust repeats the data, costs compile time, and breaks "read it from the asset". |
| Keep `worldgen_builtin` with its equality test | It repeats the data of the jar, and the code wins over the file that it equals. Flat, it has 33 entries. |
| Keep the beta entries in Rust | The beta pack already holds its other registries as JSON. The beta entries are data. |
| The families as jigsaw data | RFD 48: another random sequence, so a seed gives another world. |
| The two family crates of RFD 48, step 3 (by `TEMPLATES`) | No user takes one part without the other, and the set is taken whole. It is a split by count. |
| The pair {`mineshaft`, `ruined_portal`} | Determination 2 of RFD 48 refused it. Its witness no longer exists. |
| Keep `hardcoded/` and `placer/` as directories | Determination 4 of RFD 51: a subdirectory of `src/` is an evasion. |
| A lower code-generation cost inside one crate, such as fewer generic instances of the `serde` derives | Not measured. It does not answer the 28 entries. |

## Risks

- **The gain can be zero.** W1 already moved `worldgen_feature` about 5 s earlier, by an estimate. A later unit, such as `worldgen_generator`, can now be the last unit. Then the cuts of problems 1 and 2 have no reason, and the crates go to an exception.
- **Templates in another block order.** The equality test compares templates by cells, not by the order of the blocks. Commit `3f6db7318c` ordered the built templates as the game saves them. When the shipped file has another order, a fixture or a golden test of a chunk can change. Step 2 runs the full suite, and each changed golden value is named in the commit body.
- **The float values of the beta files.** The values come from `f32` constants, such as `f64::from(0.025f32)`. `serde_json` writes the shortest form that reads back to the same `f64`. Step 1 checks the equality before it deletes the Rust.
- **Load time.** The jar adds about 440 JSON files and 483 templates to the load, which code built before. Not measured.
- **No slack.** `worldgen_structure_layout` has 15 entries. A new family starts a new redesign.
- **Many imports.** About 20 crates import modules of `worldgen_feature`. Each move edits them, without re-exports.

## Out of scope

- `worldgen_generator` (15 to 16 entries in the audit) and its directory `structures/`.
- The merge of the placer crates that RFD 51 gives to the audit.
- The value path of `PackFiles` (`insert_value`), which can lose its last caller in step 2. See question 6.

## Open questions

Each question has a recommended answer from the author.

1. **What gain does the maintainer accept for a cut by compile time?** Recommended: the median of three cold builds of `mcrs` is shorter by more than the spread of the three runs. Also, the edit of a private function in `template.rs` rebuilds fewer crates or fewer seconds.
2. **What happens when a measurement fails?** Recommended: an exception of RFD 51 for the crate and the lint `wide-directory`, with this RFD as the reason. The exception ends when a user takes one part without the rest. An example is a structure block that reads templates without the features.
3. **The names.** Recommended: `mcrs_minecraft_structure_template`, `mcrs_minecraft_worldgen_decoration` and `mcrs_minecraft_worldgen_structure_layout`.
4. **The home of the registry declarations.** Recommended: `worldgen`. A crate for this one function has no reason of the table, and `vanilla_worldgen` would add Bevy for four users that do not need it.
5. **The default pool of a jigsaw block.** Recommended: `None` in the template, and the empty pool in the jigsaw assembly.
6. **The value path of `PackFiles`.** Recommended: delete it in step 3 when `grep insert_value` finds no production caller. If a caller remains, keep it.
7. **The order.** Recommended: problem 3 first, then the baseline, then problem 2, then problem 1. Problem 3 deletes a user of `pool`, `template` and `proto`, so the later moves are smaller. Problem 2 makes room in `worldgen_structure` for the pools.

## What would reopen this

- A measurement that shows no gain for a cut.
- A user outside world generation that reads templates, such as a structure block. Then "Several crates share a contract" can hold for `structure_template`.
- A consumer that must run without the data of the jar.
- A vanilla entry that the game builds in code and does not ship as a file.

## Objections

The review pass of RFD 1 has not run. A second reader that did not write this RFD reads it before the maintainer decides. Its objections go here.

## References

- RFD 1: Requests for Discussion. `docs/rfd/0001-requests-for-discussion.md`.
- RFD 2: Mission, principles and values, principle "Architecture before metrics".
- RFD 48: The placers and the structure families. `docs/rfd/0048-worldgen-placer-cut.md`.
- RFD 51: Crate boundaries by capability. `docs/rfd/0051-crate-boundaries.md`.
- RFD 53: Network crates by capability. `docs/rfd/0053-network-crates.md`.
- REG-ENTRY-007 of `docs/spec/registry.md`.
- `AGENTS.md`, section "Data-driven, not hardcoded".
- `tools/mcrs_minecraft_update/README.md`, section "Where the data pack lives".
- `tools/mcrs_minecraft_keys_generator/src/owners.rs`.
- The audit of issue #1263.
- Commits `1c419eb4a9`, `f84b39cd57`, `8c44198201`, `bbbd02f591`, `b3892a1168`, `f44fbf39fb`.

## Status

2026-12-13: the author proposes this RFD. The state is prediscussion. The maintainer has made no determination.
