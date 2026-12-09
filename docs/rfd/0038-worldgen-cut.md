# RFD 38: Cut the world generation crates

- Authors: andreypfau
- State: prediscussion
- Labels: crate, worldgen, structure

This RFD gives the design that closes five `wide-directory` findings of the world generation
crates. It has two stages. Stage A holds the moves and the cuts that have a production witness
today. Stage B holds the parts that have no witness, the cause, and the change of architecture
that removes the cause. Stage B is a direction and not a closed file map. Read this RFD before you
move a file of one of the four crates, or change the key generator for a structure registry.

Names in this RFD drop the prefix `mcrs_minecraft_`.

## Problem

The baseline `.deslop-please.allow` holds five lines for world generation.

| Directory | Entries | Layer |
|---|---|---|
| `crates/rules/worldgen/worldgen_feature_place/src/` | 41 | 4, rules |
| `crates/rules/worldgen/worldgen_generator/src/` | 41 | 4, rules |
| `crates/rules/worldgen/worldgen_structure_place/src/` | 16 | 4, rules |
| `crates/data/worldgen/worldgen_structure/src/` | 19 | 4, data |
| `crates/data/worldgen/worldgen_structure/src/hardcoded/` | 16 | 4, data |

RFD 2 says that a developer takes the world generator whole or replaces it whole. Thus few
crates take one part of it. RFD 14 allows a cut only with a user that takes one part. RFD 26,
determination 5, says that `worldgen_structure_place` waits for the cut of `worldgen_generator`.
This RFD measures which witnesses exist, and it uses only those.

## What is known

The author read the facts at commit `a8f72dfd5`. Each `cargo tree` command ran with
`CARGO_BUILD_RUSTC_WORKSPACE_WRAPPER=` in the environment. The unified command is
`cargo tree -i <crate> -e normal --prefix none --workspace`. The stand-alone command is that of
RFD 26.

### The users

| Crate | Crates with a normal dependency in the manifest | Crates that name an item in `src/` |
|---|---|---|
| `worldgen_feature_place` | `worldgen_generator`, `worldgen_structure_place` | the same two |
| `worldgen_structure_place` | `worldgen_generator` | `worldgen_generator` |
| `worldgen_generator` | `vanilla_worldgen`, `vanilla_command` (feature `locate`), the example `worldgen_preview` | the same three |
| `worldgen_structure` | the three crates above, `worldgen`, `worldgen_builtin`, `vanilla_worldgen`, `vanilla_command` | the same seven |

`server` and `engine_registries` name these crates only as dev-dependencies. `server` gets them
as normal dependencies through `vanilla_worldgen`.

### The stand-alone trees are flat

| Crate | Crates in the tree | `bevy*` | `tokio*` |
|---|---|---|---|
| `worldgen_feature` (data) | 120 | 0 | 0 |
| `worldgen_structure` | 121 | 0 | 0 |
| `worldgen_feature_place` | 123 | 0 | 0 |
| `worldgen_structure_place` | 124 | 0 | 0 |
| `worldgen_generator` | 185 | 0 | 0 |

`worldgen_feature_place` adds `trig`, `worldgen_structure` and itself to the tree of
`worldgen_feature`. Thus no part of the four crates has a dependency of its own, except the
generator against the other three. No row of the closed profile table of RFD 26 refuses a cost
that one part holds and another part does not hold. The only possible witness is a production
crate that builds with one part and without the other part.

### The production witnesses

The author read the `use` lines of each user outside test code.

| Witness | It names | It does not name |
|---|---|---|
| `worldgen_structure_place` | `entity`, `template` and `room::reorient` of `worldgen_feature_place` | the other 36 placer modules and `tree/` |
| `worldgen_feature_place` | `spawn_condition` of `worldgen_structure` | each other module |
| `worldgen` | `TerrainAdaptation` of `worldgen_structure` | each module |
| `worldgen_builtin` | `blueprint`, `registry_keys`, `Structure`, `StructureSet` | `jigsaw`, `plan`, `site`, `piece`, `piece_nbt`, `hardcoded` |
| `vanilla_command`, `locate.rs` | `stages::FillContext` (only the field `structures`), `structures::nearest_biome`, `frozen::StructureId` | each other module of the generator |

No production crate takes one group of feature placers without the others. The file
`feature_compile.rs` of the generator names each placer. No production crate takes the layout of
one structure family without the others: `plan.rs` names each of the 15 families. No production
crate takes the placement of one family without the others: `structures/place.rs` of the
generator names each of the 14 modules of `worldgen_structure_place`.

### The edges inside each crate

The author made the module graph of each `src/` from the `crate::` paths outside test modules.

**`worldgen_feature_place`.**

- `template.rs` (1712 lines) names `entity.rs` and two functions of `tree/trunk.rs`:
  `dist_manhattan` and `random_horizontal`. `entity.rs` (1032 lines) names no sibling.
- 20 placer files name `tree/provider.rs`. No file names `template.rs` or `entity.rs`.
- `lib.rs` holds three functions. 17 files call `holds`. Two files call `random_direction`, and
  two files call `face_bit`.
- `terrain_skin.rs` holds `BiomeClimate`, `RAIN_TEMPERATURE` and `temperature`. The file
  `structures/index.rs` of the generator names only these three items of the crate. The three
  items read two numbers, one flag and a block position. They name no item of world generation.
  `index.rs` also names the module `climate` of the crate `biome`.
- `tree/` is a directory of 8 files with 5730 lines.

**`worldgen_structure`.**

- The generator writes four files: `pool_alias_binding_keys.rs`, `structure_placement_keys.rs`,
  `structure_type_keys.rs` and `registry_keys.rs`. The crate is in `OWN_LISTS` of
  `tools/mcrs_minecraft_update/src/owners.rs`, with four rows of `OWNERS`.
- `blueprint.rs` and `blueprint/` (6 files, 1783 lines together) name no sibling, and no sibling
  names them. They name `core` and `worldgen_feature`.
- `lib.rs` holds 400 lines of file shapes: `StructureSet`, `StructurePlacement`, `Structure`,
  `JigsawConfig`, `PoolAlias` and their parts.
- `site`, `plan`, `jigsaw`, `hardcoded/` and `piece_nbt` are the layout. `piece_nbt.rs` names
  `hardcoded`. `frozen`, `piece`, `piece_box`, `orient`, `placement`, `locate` and
  `spawn_condition` name no file of the layout.
- `hardcoded/` holds `mod.rs` (195 lines of shared site functions) and 15 family files. Each
  family shows `site` and `layout`. Only `plan.rs` calls them. They are `pub`, so each is the
  primary item of its file, as RFD 27 reads determination 22 of RFD 14.

**`worldgen_structure_place`.** `canvas.rs` is below 8 files. `template_piece.rs` is below
`end_city.rs`. `lib.rs` holds 127 lines: `Oriented`, `ignore_blocks` and `place_positional`.
`portal.rs` and `mineshaft.rs` each name one function of the layout family in
`worldgen_structure::hardcoded`.

**`worldgen_generator`.**

- `lib.rs` holds 1280 lines of items: the chunk lattice and the column fill, the base height, the
  column biomes, and the legacy surface.
- `src/tests/` holds 63 files behind the feature `test-support`. The same feature gates 10 items
  outside `src/tests/`, in `stages.rs`, `generator.rs`, `modern_carvers.rs` and
  `structures/index.rs`. `vanilla_worldgen` names `tests::corpus`, `tests::ladder`,
  `tests::surface`, `tests::bare_fill_context`, `tests::build_beta_router` and
  `tests::parameter_list_id`, and the gated `plan_alone` and `starts_alone`. The tests of
  `server` name none of them; only its manifest names the feature. `worldgen_fixtures` is below
  the generator, so it cannot hold them.
- `structures/` holds `mod.rs` (the freeze of the structure tables), `index.rs`,
  `nearest_biome.rs` and `place.rs`.
- `structures/index.rs` names `end_biome_grid`, `multi_noise_biomes`, `probe_lattice`,
  `HeightProbe`, `base_height`, `base_column`, `heightmap_kind`, `first_free_kind`,
  `routers::extent` and `modern_carvers::climate_target_at`. `base_height` and `base_column` read
  the noise router and the aquifer cells. They do not read the chunk lattice.
- `structures/mod.rs` names `template_names`. `multi_noise_biomes` names `ids`, and `ids` names
  `end_biome_grid`. `end_biome_grid` names `biome_grid`, and `biome_grid` names `biome_window`.
- `structures/place.rs` names `feature_program` and `generator`. No other file of `structures/`
  names them.
- `stages.rs` names 18 sibling modules. `dimension_plan.rs` names 13. The enum `ColumnGenerator`
  of `stages.rs` has the variants `Beta`, `Modern` and `Flat`.
- `modern_carvers.rs` names `generation_planner` only in its test module. The two files make no
  cycle.

### Other facts

- No open pull request changes a file of the four crates
  (`gh pr list --state open --json files`).
- RFD 17 made the crate `structure_piece` and kept it in `OWN_LISTS`. No RFD gives a ruling that
  a type enum stays with the crate that names it in a `dispatch` attribute.
- `registry_catalog` depends on `worldgen_key` today. `worldgen_key` holds one static registry,
  `biome_source_keys`, and `biome` names it in a `dispatch` attribute by its full path.
- `worldgen_key` has 7 entries. `worldgen_builtin` has 13 entries. `tools/` has 14 directories
  with a Rust file. `crates/data/worldgen` has 11 crates and `crates/rules/worldgen` has 5.
- These pages of `docs-site` name a file of the generator in `sources`: `index.mdx`
  (`src/tests/biome/biome_parity.rs`), `crates/use-as-library.mdx`, `server/data-packs.mdx`,
  `concepts/layers.mdx` (`world_tables.rs`, `dimension_plan.rs`, `generate_area.rs`,
  `plan_error.rs`). `crates/overview.mdx` names the four manifests.
- `tools/fixtures.json`, `xtask/src/checks.rs`, `docs/crates.md`, `docs/structures.md`,
  `docs/scattering.md` and `docs/spec/persistence.md` name one of the four crates.
  `tools/mcrs_minecraft_update/src/fixtures.rs` holds the path of `structure_cells.bin` in
  `worldgen_structure/tests/fixtures`.
- The only specification of the domain is `docs/spec/command-locate.md`.

## Proposal

### Stage A: the moves and the cuts with a production witness

**A1. The structure keys move to `worldgen_key`.** Determination 10 of RFD 14 puts generated key
files in a key crate. This is a change of the generator, not a move of files.

- In `owners.rs`, the rows `worldgen/structure_set`, `worldgen/structure_type`,
  `worldgen/structure_placement` and `worldgen/pool_alias_binding` name `worldgen_key`.
  `worldgen_structure` leaves `OWN_LISTS`.
- The generator then writes the three enum files into `worldgen_key`, and the catalog lists the
  three static registries. `worldgen_structure` loses four files.
- The three `dispatch` attributes of `worldgen_structure` name the enums by the path
  `worldgen_key::...`, as `biome` does today.
- `worldgen_builtin/src/add_vanilla_worldgen.rs` reads `STATIC_REGISTRIES` of
  `worldgen_structure`. The step removes that reader when the catalog holds the three lists.
- Counts: `worldgen_structure` 19 to 15. `worldgen_key` 7 to 10.

**A2. `mcrs_minecraft_worldgen_blueprint`, a new data crate.** It holds the notation that writes
a structure template in code.

- Files: `canvas`, `data`, `machines`, `parts`, `rules`, `turn`, and `cell` for the items of
  `blueprint.rs`. 8 entries with `lib.rs`.
- Dependencies: `core`, `worldgen_feature`.
- The two parts have no edge. Determination 14 of RFD 14 asks for one witness: `worldgen` builds
  with `worldgen_structure` and without the new crate.
- It does not go into `worldgen_builtin`, its one user: that crate then has 21 entries.
- Counts: `worldgen_structure` 15 to 13. `crates/data/worldgen` 11 to 12.

**A3. `mcrs_minecraft_worldgen_template_place`, a new rules crate.** It holds the placement of a
structure template and the entities that a template makes.

- Files: `template`, `entity` and `reorient` (the function of `room.rs`). 4 entries with
  `lib.rs`. The modules are private, and the crate root re-exports their items.
- `holds`, `dist_manhattan` and `random_horizontal` are callees of both parts. Each call site
  holds the expression of the function, and the three functions are removed.
- The cause: no type that owns the concept takes the functions. A method on `Direction` adds a
  `shallow-module` finding to `mcrs_minecraft_core`. The `Random` trait has no uniform pick from
  a slice.
- `random_direction` and `face_bit` have callers only in the upper part, and they stay.
- A search for `feature_place::{` in `worldgen_structure_place/src` finds nothing. Thus the list
  of the three modules is complete.
- Witness: `worldgen_structure_place` builds with this crate and without
  `worldgen_feature_place`. This is the only pair.
- Counts: `worldgen_feature_place` 41 to 39. `crates/rules/worldgen` 5 to 6.

**A4. The tests of the generator leave `src/`.** Determination 19 of RFD 14 applies. The
first text of this step did not fit the rules. The section "Why the first plan of A4 did not fit"
gives the cause. This text replaces it.

*The classes.* The crate has 160 cases with 543 asserts. A case is in one of two classes.

- **A public case** reads only public items of the generator. It goes to `tests/it`, and it
  takes its inputs from the fixtures crate.
- **A unit case** reads a private item. It goes into the test module of the file that holds the
  item. It names the fixtures crate only for a value whose type is of a crate below the
  generator. `collision_table` does the same with `physics_fixtures`.

A unit case cannot take a generator type from the fixtures crate:
the fixtures crate links the generator as a library, and the unit case is in a second build of
the generator, so the two types differ (`E0308`).

*The fixtures crate.* `tools/fixtures/mcrs_minecraft_worldgen_generator_fixtures` holds each
helper that more than one test file names, and each helper that `vanilla_worldgen` names. It
has 12 entries: the 11 files that hold the helpers of `src/tests/` today, and `column_plans.rs`
for `plan_alone` and `starts_alone`. Each helper has one copy. No file of `src/` and no file of `tests/it` holds a
copy of a helper.

- A helper that only wraps one call of a public constructor is removed. Each call site holds
  the call. `overworld_table` is such a helper: its sites call `MultiNoiseBiomeTable::of_preset`.
  Its two inputs, `preset_ids` and `registry_numbered_as`, have no generator type, and they go
  to the fixtures crate.
- A helper that takes or returns a generator type, and that a unit case needs, is cut at that
  type. The part below the type goes to the fixtures crate, and the call site holds the call
  of the generator. `fluid_resolver_test` and `corpus_state` of `modern_features` are such
  helpers: the fixtures crate gives the block state, and the case calls `Resolver::new` and
  `resolve`.
- `fill` of the surface fixtures is a copy of `ColumnBlocks::fill_strip`. It is deleted, and
  its callers call the method.
- `Corpus::structures` of the fixtures crate becomes a public field. A fixtures crate is test
  code, so this is not a change of a library.

*The items that become public.* The rulings are not equally strong. They are in three tiers.

Tier 1 has a production caller in this step. Tier 2 completes a public item that a caller
outside the crate can name today and cannot use. The table holds the two tiers.

| Item | The public item that it completes | A user outside the tests |
|---|---|---|
| `resolver::world_states` (tier 1) | `FeatureProgram::build` takes `&WorldStates`, and no public function makes the value | A tool that builds a feature program for one dimension |
| `generator::decoration_seed` (tier 2) | `Generator::place` takes a random source, and the seed of a chunk has no public function | A minigame world that runs one generator on the seed chain of the game |
| `modern_carvers::carve_sources` (tier 2) | `PlanCarving::Windows` gives `ColumnCarving::Window`, and only the legacy carver can read the window | A map that draws the caves of a column |
| `ColumnRegion::set_entities` (new, tier 1) | The region takes blocks, block entities and ticks through public traits. It takes entities only through a private field | A decoration of a server that places a mob |

`ColumnRegion::run` calls `set_entities` in place of the write to the field, so production
code is the first caller. The method replaces the list, as the write does today, so the step
changes no behaviour. `dimension_plan.rs` calls `world_states` today. The library builds with
the four items public and the six gates removed; the author ran `cargo check` for that.

Tier 3 is the six items that lose their gate, in the next table. Only tests call them, and
their user is a kind of program, not a crate of this repository. Open question 6 holds them. Steps 5 and 6 of RFD 43 put the region and the run into two crates,
and they need the same method then.

*The feature `test-support`.* The first text kept the feature for 10 items. A feature that
hides code is not allowed, and the fixtures crate cannot stand on it. This step deletes the
feature.

| Gated item | Ruling |
|---|---|
| `pub mod tests` | It is deleted with `src/tests/`. |
| `plan_alone`, `starts_alone` | They move to the fixtures crate. Their bodies name only public items. |
| `ColumnProgram::modern` | It is deleted. One function of the fixtures crate holds the struct literal. |
| `ModernCarverBlockIds::for_test` | It is deleted. The callers call `ModernCarverBlockIds::resolve`. An empty list gives the same value. The other callers give the default state of bedrock. The implementer checks that `resolve` with the block gives the same list. If it does not, the step stops. |
| `starts_reaching`, `starts_reaching_each`, `gated_chunks`, `GatedChunk` | The gate is removed. They are the query "which structure starts reach these columns" of the structure index. A world map with structures is its user. Step A5 moves them to `worldgen_seed_map`. |
| `Generator::places_something`, `Nested::places_something` | The gate is removed. It is a property of a public enum. A tool that checks a data pack is its user. |

The three items of `modern_carvers.rs` behind `cfg(test)` stay. Their cases are unit cases in
the same file.

*The cases that the rulings move to `tests/it`.* The author found 12 cases that read a private
item and also a generator type from a helper. Each has a ruling, and no case is weaker.

| Cases | Private item | Ruling |
|---|---|---|
| 5 of `carving_regions` | the field `column` of `GenerationScratch`; `carve_sources` | The case makes the column with `ColumnBlocks::from_sections` from the snapshot that `fill_pooled` returns. `carve_sources` is public. |
| 1 of `corpus_ores` | `decoration_seed` | The item is public. |
| 1 of `stages.rs` | the field `entities` of `ColumnRegion` | The case calls `set_entities`. |
| 1 of `end_columns` | `require_id` | The case gives `EndBiomes::from_lookup` a lookup in the registry. The diagnostics were only the text of a panic. |
| 4 of `surface` | `descend_strip`, `Visit`, `Descent`, `set_block` | They stay unit cases in `surface.rs`. Their one helper was `fill`, and they call `fill_strip`. |

One more case leaves the unit class: the case of `ids` that reads `require_id` calls
`SurfaceIds::resolve`, which is the same call chain. The implementer checks one time that the
column from `from_sections` has the same cells as the scratch column, and does not commit that
check.

*The unit cases.* 31 cases are unit cases that come from `src/tests/`.

| File of `src/` | Cases | From |
|---|---|---|
| `lib.rs` | 4 | `cell_census` (3), `end_columns` (1) |
| `end_biome_grid.rs` | 1 | `end_columns` |
| `biome_upscale.rs` | 4 | `biome_upscale` |
| `stored_biomes.rs` | 5 | `stored_biomes` |
| `multi_noise_biomes.rs` | 3 | `multi_noise_biomes` |
| `modern_carvers.rs` | 4 | `modern_carvers` |
| `surface.rs` | 4 | `surface` |
| `trees.rs` | 3 | `corpus_generators` (2), `modern_features` (1) |
| `resolver.rs` | 1 | `modern_features` |
| `block_state.rs` | 2 | `template_manifest`, the full file: its two cases share the reader of the dump |

One case of `corpus_generators` is a list of five checks. Four checks take a feature program
from a helper, and the check of the state providers reads the private `compile_provider`. That
check becomes a case of its own in `trees.rs`, with the same asserts. The other four stay one
case in `tests/it`. Thus the crate has 161 cases after the step, and the count of asserts does
not change.

13 unit cases are in `src/` today and stay. The 8 cases of the test module of `stages.rs` go
to `tests/it/stages.rs`: 7 read only public items, and the last calls `set_entities`. Thus
`src/` holds 44 cases and `tests/it` holds 117. The private reads come from the compiler. The
use of a helper with a generator type comes from a search, and that search missed the list of
five checks one time. The implementer closes the counts against the list of 160 cases and 543
asserts.

*The layout.* `tests/it` has 12 entries: `main.rs`, `stages.rs`, `surface.rs`,
`corpus_generators.rs`, `corpus_ores.rs`, `support.rs`, and the six directories that
`src/tests/` has today. No directory has more than 9 files. The step adds no directory. The
data files go to `tests/fixtures`. The longest file is `lib.rs` with about 1600 lines; the
lint gives no `long-file` finding at 1630 lines.

*The count.* `src/` goes from 41 to 40. This step has no cut, and no cut with a witness exists
inside the tests. `src/` reaches 15 through step A5 (32), step 4 of RFD 43 (29) and step 5 of
RFD 43 (about 14, an estimate of RFD 43). The unit cases move with their files in those steps.

**A5. `mcrs_minecraft_worldgen_seed_map`, a new rules crate.** It holds what a seed decides
before a block exists: the biome at a position, the base height, and the structure starts.

- Files from the generator: `biome_window`, `biome_grid`, `end_biome_grid`, `multi_noise_biomes`,
  `ids`, `probe_lattice`, `height_probe`, `template_names`, and the three files of `structures/`
  as `freeze`, `index` and `nearest_biome`.
- New file: `base_height` for `base_height`, `base_column`, `heightmap_kind`, `first_free_kind`,
  `extent` and `climate_target_at`. 13 entries with `lib.rs`.
- `BiomeClimate`, `RAIN_TEMPERATURE` and `temperature` go down to the module `climate` of the
  crate `biome`, which owns the concept. `worldgen_feature_place` and the new crate name them
  there. Thus `worldgen_feature_place` gets no dependency on the new crate.
- The change of architecture: the structure index and the biome source become a resource of
  their own. `worldgen_seed_map` defines the type, with the derive behind its feature `bevy`.
  `locate.rs` reads that resource and names no item of the generator. `vanilla_worldgen` inserts
  the resource.
- `FillContext` holds the index in an `Arc` today. This step adds no new shared owner: the
  resource holds the same `Arc` value. Its removal belongs to the direction of #566 and to
  stage B.
- The author did not close `climate_target_at` at the level of items. It reads the noise router
  and a workspace of the density crate.
- Witness: `vanilla_command` with the feature `locate` builds with this crate and without
  `worldgen_generator`, `worldgen_feature_place` and `worldgen_structure_place`. The check is the
  stand-alone tree of `vanilla_command` with `--features locate`.
- `structures/place.rs` stays in the generator as `structure_stage.rs`.
- Counts: `worldgen_generator` 40 to 32. `crates/rules/worldgen` 6 to 7. `terrain_skin.rs` stays
  in `worldgen_feature_place`.

**The result of stage A.**

| Directory | Today | After stage A | Line in the baseline |
|---|---|---|---|
| `worldgen_structure/src/` | 19 | 13 | removed in A2 |
| `worldgen_structure/src/hardcoded/` | 16 | 16 | stays |
| `worldgen_feature_place/src/` | 41 | 39 | stays |
| `worldgen_structure_place/src/` | 16 | 16 | stays |
| `worldgen_generator/src/` | 41 | 32 | stays |

Stage A removes one of the five lines. The items of each `lib.rs` are not counted here. They
become files in stage B, when a change touches them.

### Why the first plan of A4 did not fit

The implementer of the first text stopped. The causes are five.

1. **Two rules of the text met in one case.** The text sent a case that reads a private item
   into `src/`, and it sent each shared helper to a fixtures crate above the generator. A case
   that needs both cannot be built: the helper gives a type of the library build, and the case
   is in the test build. The text did not count those cases. The count is 12 cases, and more
   cases through a helper that two test files share.
2. **The two ways out are not allowed.** A copy of the helper in `src/` is a second copy. An
   item that becomes public only for the case is an interface for a test.
3. **The text kept the feature `test-support` of the generator for 10 items.** The fixtures
   crate then needs that feature, and a new crate stands on a gate that hides code. The
   features with the same name in `game_registries` and `worldgen_feature` are not in the scope
   of this step.
4. **The text did not test each helper.** One helper is a copy of a public method. Some
   helpers wrap one constructor. Four private items complete a public item that no outside
   caller can use without them. With these facts, no case is in both classes.
5. **The list of users was wrong.** `mcrs_minecraft_server` names no item of `tests::` and no
   gated item. Only its manifest names the feature.

The count of the first text was correct: the step takes one entry. It gave no way to 15, and
this text names the steps that give it.

### Stage B: the parts that have no witness

Four sets stay above 15, and no production crate takes a part of one of them.

| Set | Entries after stage A | The one file that names each member |
|---|---|---|
| The feature placers | 39, and 8 files of `tree/` | `feature_compile.rs` of the generator |
| The layout of the families | 16 | `plan.rs` of `worldgen_structure` |
| The placement of the families | 16 | `structures/place.rs` of the generator |
| The fill of the generator | 32 | `stages.rs`, for `vanilla_worldgen` |

**The cause.** Each set is a closed dispatch with one caller. The top of the chain is one plugin
crate, `vanilla_worldgen`, and one enum, `ColumnGenerator`, that holds three generators: the
legacy one, the noise one and the flat one. A server that needs only flat worlds builds the
density compiler, the aquifer, each carver, each placer and each structure family. So no crate
below the top can show a user that stops paying.

**The change.** Step 5 of RFD 26 gives the order: a crate with one user waits for the cut of
that user, from the top to the bottom. The top is `vanilla_worldgen`. `AGENTS.md` calls the
crates of layer 6 removable plugins.

1. `vanilla_worldgen` becomes one plugin crate for each generator and for each stage that a
   server can remove: the flat generator, the legacy generator, the noise generator, the
   structures, the features. Each plugin adds its stage through a plugin point of the engine.
   No sibling plugin crate depends on another, as the plugin rule of RFD 26 says.
2. The enum `ColumnGenerator` leaves the kernel. Each generator is a rules crate with one entry
   function. The crate that takes them all holds the choice.
3. The witness of each plugin crate is a row of the profile "Minigame server": a lobby names
   the flat plugin and refuses the others. This is a change of RFD 26. Its table says that the
   profile refuses the worldgen crates, and the row of `crates/profiles.json` refuses
   `mcrs_minecraft_worldgen*`. The reason for the change is RFD 2: a developer takes the
   generator whole or writes another one, and the flat generator is another one. The witness of
   each rules crate is the plugin crate that takes it, by RFD 14 without a change.
4. The placers follow the same order. The feature program (`feature_compile`, `feature_program`,
   `trees`, `resolver`, `features`, `generator`, `block_state`) leaves the generator as one rules
   crate. A set of placers is a crate only when one of the new crates takes it alone. The
   second RFD measures which placers each new crate names.
5. The layout and the placement of one family stop being two files in two crates. The files of
   a family meet in the rules layer, and `worldgen_structure` keeps the file shapes, the frozen
   tables, the pieces and their save format. The witnesses of that cut exist today: `worldgen`,
   `worldgen_builtin` and `worldgen_feature_place` take the shapes without the layout.

Stage B has no file map in this RFD. The author did not close the parts at the level of items:
`stages.rs`, `dimension_plan.rs`, `world_tables.rs` and the 1280 lines of `lib.rs` hold items of
more than one part. A second RFD gives the map, after the determination of the points below.

### What a user gets from stage A

- A tool that draws a seed map, or the command `locate`, takes `worldgen_seed_map` and builds no
  placer and no block fill.
- A crate that places a structure template takes `worldgen_template_place` and builds no feature
  placer.
- A crate that reads the structure files takes `worldgen_structure` without the notation of the
  built-in templates.

## Migration

Each step is one pull request of the type `refactor`, and one job for one implementer. A step
leaves no re-export of a moved item. Each step changes the root `Cargo.toml` and `docs/crates.md`,
so two steps do not run at the same time.

1. **A1, the keys.** Crates: `tools/mcrs_minecraft_update`, `worldgen_key`, `worldgen_structure`,
   `registry_catalog`, `worldgen_builtin`. Run `cargo run -p mcrs_minecraft_update` and commit
   what it writes. Entries: `worldgen_structure` 19 to 15, `worldgen_key` 7 to 10. Check: the
   test of the update tool that writes the sources again; `cargo nextest run` for the five
   crates. Conflict: `owners.rs` is a file that each cut RFD of a generator-owned crate changes.
   This step goes first and alone.
2. **A2, the blueprint crate.** Crates: `worldgen_structure`, `worldgen_blueprint` (new),
   `worldgen_builtin`. Files moved: `blueprint.rs` and the 6 files of `blueprint/`. Entries:
   `worldgen_structure` 15 to 13, new crate 8. Witness pair: `worldgen` is above
   `worldgen_structure` and not above `worldgen_blueprint`. Remove the line of
   `worldgen_structure/src/` from the baseline. Conflict: step 1, by `worldgen_structure`.
3. **A3, the template placement.** Crates: `worldgen_feature_place`,
   `worldgen_template_place` (new), `worldgen_structure_place`, `worldgen_generator`. Files
   moved: `template.rs`, `entity.rs`; `reorient` out of `room.rs`. Three functions of `lib.rs`
   and `tree/trunk.rs` go inline at their call sites. Entries: 41 to 39, new crate 4. Witness pair:
   `worldgen_structure_place` is above the new crate and not above `worldgen_feature_place`.
   Change `tools/fixtures.json` and the template fixtures path if they name the moved tests.
   Conflict: step 5, by the `use` lines of the generator.
4. **A4, the tests of the generator.** Crates: `worldgen_generator`,
   `worldgen_generator_fixtures` (new, in `tools/fixtures/`), `vanilla_worldgen`, and the
   manifest of `mcrs_minecraft_server`. Files moved: the 63 files of `src/tests/`. Entries: 41
   to 40; the fixtures crate 12; `tests/it` 12. The order of the work:
   1. Make the four items of the table public, and remove the gate of the six items.
   2. Move the helpers to the fixtures crate. Delete `fill`, `overworld_table`,
      `ColumnProgram::modern` and `for_test`.
   3. Move each case to its class. Delete the feature `test-support` from the manifest of the
      generator, and its name from the manifests of `vanilla_worldgen` and
      `mcrs_minecraft_server`. The feature also turned on `bevy_app`, `block/bevy` and the
      features `test-support` of `game_registries` and `worldgen_feature`. Each crate that
      needs one of them names it in its own manifest. The dependency of the generator on
      itself for tests keeps only the feature `bevy`.
   4. Compare the list of cases and the count of asserts with the list before the step.
   Stop rule: a case that needs a private item and a helper with a generator type, and that
   the tables of A4 do not hold, stops the step. The implementer reports the case and makes no
   copy and no public item for it.
   Change the `sources` line of `docs-site/src/content/docs/en/index.mdx` and the capture
   procedure files that name `src/tests/fixtures`. Checks: `cargo nextest run` for the
   generator, the fixtures crate, `vanilla_worldgen` and `mcrs_minecraft_server`; the lint gives no new finding.
   Conflict: step 5, by `lib.rs` of the generator.
5. **A5, the seed map.** Crates: `worldgen_generator`, `worldgen_seed_map` (new),
   `worldgen_feature_place` and `biome` (three items of `terrain_skin.rs` go down to `biome`),
   `vanilla_worldgen`, `vanilla_command`. Files moved: 11, and one new file. Entries: generator
   40 to 32, new crate 13. Witness pair: the stand-alone tree of `vanilla_command` with `--features locate`
   holds `worldgen_seed_map` and does not hold `worldgen_generator`. Add a row to
   `crates/profiles.json` only if the determination asks for it. Change the `sources` lines of
   the four pages of `docs-site`. Conflict: steps 3 and 4; RFD 29, by `locate.rs` and the
   manifest of `vanilla_command`.
6. **The RFD of stage B.** It waits for the determination.

The order is 1, 2, 3, 4, 5. Steps 2 and 3 touch different crates and can follow each other
without a wait.

The checks of each step: `cargo nextest run -p <crate>` for each crate that the step touches;
`cargo run -p xtask -- commit`; `ls <crate>/src | wc -l` for each new crate; the command of the
witness pair; `grep -c '^wide-directory' .deslop-please.allow` does not go up.

## Options not chosen

- **Cut the placers into groups by kind: ores, vegetation, caves, the End.** No production crate
  takes one group. It is a split by topic, which RFD 14 ends.
- **Cut by an own dependency.** The stand-alone trees differ by three crates. No part has a
  dependency that the other part does not have.
- **A profile row for a feature placer, a structure viewer or the example `worldgen_preview`.**
  The table of RFD 26 is closed, an example is not a witness, and no row refuses a part of world
  generation. A new row for a user that no crate proves is a user that the author invents.
- **Move `site` and `layout` of each small family into `plan.rs`.** They are `pub` primary items.
  The move is a merge of files.
- **Keep `tree/`, `hardcoded/` and `blueprint/` as directories.** A directory under `src/` lowers
  a count and changes no build.
- **`spawn_condition.rs` as a crate.** It is one file. `worldgen_structure` is small after the
  layout leaves, and `worldgen_feature_place` takes it whole.
- **The blueprint files in `worldgen_builtin`.** That crate then has 21 entries.
- **The seed map as two crates, the biome field below the structure index.** No production
  crate takes the biome field without the index.
- **The layout crate in stage A.** It has 21 entries, so it adds a line to the baseline.
- **The generator tests in `worldgen_fixtures`.** That crate is below the generator.
- **A test file in `src/` of the generator for the helpers of the unit cases.** It is a fixture
  in `src/`, which determination 19 of RFD 14 ends, and it is a second copy of each helper.
- **The helpers without a generator type in a second fixtures crate below the generator.** They
  need the density router, the surface rules and the placers, so the crate is not below those
  crates, and `worldgen_fixtures` cannot take them. A unit case can name the fixtures crate of
  this step for such a value. No second crate is necessary.
- **Step A4 after step 5 of RFD 43.** The cut puts most private items and their inputs into
  different crates. But `vanilla_worldgen` needs the fixtures crate before that step, and the
  rulings of this text leave no case that must wait.
- **`column_blocks.rs` moves to `chunk` in this step.** Step 4 of RFD 43 does it. This step
  does not need it, because `fill` is deleted.
- **A cut of the generator in this step, to reach 15.** The tests have no user that takes one
  part. Steps A5 and RFD 43 have the witnesses.

## Open questions

1. **Does the maintainer accept the direction of stage B?** It cuts `vanilla_worldgen` into
   removable plugins first, and it uses rows of the profile "Minigame server" as the witnesses
   of the plugin crates. That changes the table of RFD 26 and the row of `crates/profiles.json`,
   which refuse each worldgen crate today. Without it, four sets have no cut that the rules
   allow.
2. **Which generators and stages can a server remove?** The proposal names five: flat, legacy,
   noise, structures, features. The plugin point of a stage is a design of layer 5, and it needs
   its own RFD.
3. **Where does the fixtures crate of A4 go?** Settled: `tools/fixtures/`, as RFD 43 says.
4. **The marker of `worldgen/structure_set` in A1.** The generator writes an empty enum
   `StructureSet` into `registry_keys.rs`, and `lib.rs` has a struct with the same name. The
   implementer checks that `worldgen_key` can hold the marker and that the struct binds to it.
5. **Does A1 change the practice of RFD 17?** RFD 17 kept `structure_piece` in `OWN_LISTS`. A1
   takes `worldgen_structure` out of that list by determination 10 of RFD 14. Without A1,
   `worldgen_structure` ends stage A with 17 entries, and no line leaves the baseline. The
   author did not read the code path of `own_lists` in the generator.
6. **Does the maintainer accept tier 3 of step A4?** `starts_reaching`, `starts_reaching_each`,
   `gated_chunks`, `GatedChunk` and the two `places_something` lose their gate, and only tests
   call them. Their users are a world map and a data pack check, and no crate proves those
   users. This RFD refuses such a user for a crate cut. The author accepts it for a public
   method, because a gate that hides code is the other choice. If the answer is no, the cases
   of `structure_index` and `cell_fill`, the fixture `ladder` and one case of
   `corpus_generators` have no place that the rules allow, and step A4 needs a new design for
   them.

## What would reopen this

- A production crate that takes one group of placers or one structure family. Then RFD 14 gives
  a cut without stage B.
- A dependency from `worldgen_structure_place` to a placer. The pair of A3 then has no witness.
- A use of `FillContext` or of a fill item in `locate.rs`. The pair of A5 then has no witness.
- An item of `base_height` or of `index.rs` that needs the chunk lattice. The crate of A5 then
  passes 15 entries.
- A static registry that the catalog cannot read from `worldgen_key`. A1 then needs a key crate
  of its own.

## Objections

The review pass of RFD 1 did not run. No objection is recorded.

## References

- RFD 2: Mission, principles and values. `docs/rfd/0002-mission-principles-values.md`.
- RFD 13: Split the density crate. `docs/rfd/0013-worldgen-density-crate-split.md`.
- RFD 14: The crate rule. `docs/rfd/0014-crate-rule-and-layer-groups.md`.
- RFD 25: A box type for the pieces of a structure. `docs/rfd/0025-structure-piece-box.md`.
- RFD 26: The cut criteria. `docs/rfd/0026-crate-cut-criteria.md`.
- RFD 27 and RFD 29: two finished cut RFDs.
- `tools/mcrs_minecraft_update/README.md`, the sections on `KEY_CRATES` and `OWN_LISTS`.
- `docs/spec/command-locate.md`.

## Status

2026-12-09: first text. The author measured the facts at commit `a8f72dfd5`. No determination
exists. Stage A has five steps with a production witness or a rule of RFD 14 for each. It
removes one of the five lines. Stage B is a direction without a file map, and it needs a second
design pass. Five questions are open.

2026-12-09, note from RFD 43: RFD 43 is the second design pass of stage B. Three points of this
text change. The legacy generator is not a plugin: the biome source of a noise generator selects
it, so the plugins are four. The fixtures crate of step A4 goes to `tools/fixtures/`, which
answers question 3. Questions 1 and 2 have the determination of the coordinator in RFD 43. The
placers and the two family sets get no cut from the plugin crates; question 2 of RFD 43 holds
them.

2026-12-09, step A4 written again: the implementer of the first text stopped, and the maintainer
delegated the rulings to the author of this change. Four items become public: two have a production caller in the step, and two complete a
public item. Six items lose their gate, and open question 6 holds them. The feature `test-support` of the generator is deleted. Each of the 160
cases has one class and one place, and each helper has one copy. The step still takes one entry
of `src/`; steps A5 and 4 and 5 of RFD 43 take the others. The author measured the private reads
with the compiler in the work tree of the implementer, at commit `5d4515045`.
