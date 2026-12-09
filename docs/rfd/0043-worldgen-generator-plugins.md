# RFD 43: Cut the world generation plugin into generator plugins

- Authors: andreypfau
- State: prediscussion
- Labels: crate, worldgen, engine, plugin

This RFD is stage B of RFD 38. It gives the plugin point of the engine for a column generator,
the cut of `vanilla_worldgen` into generator plugins, and the cut of `worldgen_generator` that
those plugins make possible. It also states which sets get no cut from this design, with the
measurement. Read this RFD before you change `vanilla_worldgen`, `worldgen_generator`, or the
generation items of `engine_columns` and `engine_host`.

Names in this RFD drop the prefix `mcrs_minecraft_`.

## Problem

RFD 38, stage A, leaves four sets above 15 entries.

| Set | Entries after stage A |
|---|---|
| `worldgen_feature_place/src/` | 39, and 8 files of `tree/` |
| `worldgen_structure/src/hardcoded/` | 16 |
| `worldgen_structure_place/src/` | 16 |
| `worldgen_generator/src/` | 40 (the first text gave 32) |

RFD 38 names the cause. One plugin crate, `vanilla_worldgen`, takes the whole chain, and one
enum, `ColumnGenerator`, holds each generator. Thus no crate below the top has a user that
stops paying.

The coordinator gave three determinations for this RFD.

1. The direction is step 5 of RFD 26. `vanilla_worldgen` becomes removable generator plugins
   behind a plugin point of layer 5. The kernels get their witnesses from the plugin crates.
2. The row "Minigame server" of RFD 26 is wrong where it refuses each worldgen crate. A
   minigame server takes the flat generator. It refuses noise world generation, structures and
   features.
3. The fixtures crate of step A4 goes into a new sub-group `tools/fixtures/`. That sub-group
   holds each crate `*_fixtures`.

## What is known

The author read the facts at commit `f406832b5`. The tree commands are those of RFD 38.

### The plugin crate

`vanilla_worldgen/src/` has 14 entries and 3524 lines. Its users are `mcrs_minecraft_server`,
`client` (feature `singleplayer`) and the binary `mcrs`. Other crates name five of its items:
`WorldGenPlugin`, `WorldgenRegistriesPlugin`, `WorldGeneration`, `TemplateAsset` and
`template_handle`. `generation_tests.rs` is a test module of 1396 lines with 42 cases in `src/`.

| Stand-alone tree | Crates | `bevy*` | `worldgen*` |
|---|---|---|---|
| `vanilla_worldgen` | 412 | 19 | 16 |
| `worldgen_generator` | 185 | 0 | 15 |
| `vanilla_command_set` | 385 | 19 | 1, `worldgen_key` |
| `engine_columns` | 351 | 17 | 1, `worldgen_key` |
| `game_registries` | 135 | 0 | 1, `worldgen_key` |

### How a dimension gets its generator today

- A dimension file holds the field `generator` with a type id. `game_registries` decodes it into
  the enum `ChunkGenerator` with the variants `Noise`, `Flat` and `Debug`. The `dispatch`
  attribute names the static registry `ChunkGeneratorType` of `dimension_key`. The update tool
  writes that registry.
- `engine_server` writes the resource `DimensionGenerators` of `engine_shared`: one
  `ChunkGenerator` for each dimension. RFD 36 moves that file to `engine_dimensions`.
- `vanilla_worldgen` reads the resource one time, when the state `Playing` starts. It builds one
  `DimensionPlan` for each dimension. `DimensionPlan::build` holds the `match` on the variant.
- `DimensionBuilders` of `engine_world` holds two lists of `fn` pointers. `vanilla_worldgen` adds
  one builder for the cell world and one for the host.
- The cell builder inserts the resource `FillContext` and calls
  `ColumnStoreLink::generate_through_world`. It has no condition on the generator type.
- The host builder makes one `Link<GenerationStage>` for the label entity of the dimension.
- `ask_world_columns` calls `DimCells::take_generation_asks`. That call drains the asks of each
  dimension. `deliver_world_columns` calls `DimCells::deliver_generated`.

Thus the engine has a generation seam today: `GenerationAsk` and `GenerationAnswer` of
`engine_columns`. The seam has one consumer by its shape. A second plugin gets no ask, because
the first one drains them all.

`world_generation.rs` holds three functions that do not depend on the generator: the set of
cells that ask for one column, the delivery of one answer to each of those cells, and the
`ForeignViews` of the dimension.

### The legacy generator is not a generator type

`FillContext::build` selects `ColumnGenerator::Beta` when the biome source of a `Noise`
generator has the legacy type. The dimension file has no generator type for it. `fill_pooled`
runs the same noise fill for the two variants, and then a different surface and a different
carver pass. Thus the list of five plugins in RFD 38 is wrong: the legacy generator is a part of
the noise generator. No server removes it apart from the noise generator.

### The module graph of `worldgen_generator`

The author made the graph from the `crate::` paths outside test modules.

- `flat.rs` names only `chunk`. `flat_world.rs` names `flat`, `biome_file` and `worldgen_key`.
  The flat branch of `stages.rs` also names `ColumnBlocks`, `ColumnBiomes::Fixed`,
  `flat_y_sections`, `build_column_heightmaps` of `heightmap`, and the private function `pack`.
- `pack` makes a `FilledSnapshot` of `staging.rs`. `staging.rs` names `worldgen_feature` and the
  module `entity` of `worldgen_feature_place`. The flat branch fills none of those fields.
- `column_blocks.rs` names only `chunk`. `stored_biomes.rs` names only `chunk`.
- `lib.rs` holds the chunk lattice, the column fill, the column biomes and the legacy surface.
  It names `biome_upscale` and `multi_noise_biomes`, and no file of the feature program.
- `surface`, `modern_carvers`, `beta_caves`, `climate_box`, `routers` and `biome_upscale` name
  no file of the feature program and no placer.
- `feature_compile.rs` and `generator.rs` each name 33 or more modules of
  `worldgen_feature_place`. `beta_ores.rs` names only `ore_beta`. `trees.rs` names the files of
  `tree/`.
- `feature_program.rs` holds the enum `CompiledStructure` and the function `compile_structures`.
  They name 13 modules of `worldgen_structure_place`. `FeatureProgram` has a field of the
  compiled structures.
- `structures/place.rs` names `FeatureProgram`, `CompiledElement` and `CompiledStructure` of
  `feature_program.rs`, and `Run` and `decoration_seed` of `generator.rs`. It names 14 modules
  of `worldgen_structure_place`.
- `generation_stage.rs` of `vanilla_worldgen` makes a `StoredColumn` of `region_disk` from a
  staged column. That code names no generator.

Thus the structure program is above the feature program: a structure piece can place a feature.
The edge from `feature_program.rs` down to the structure modules is one field and one function.

### The placers and the families have one user after the plugin cut

Each real user of a placer set takes the full dispatch.

| User | Modules of `worldgen_feature_place` that it names |
|---|---|
| `feature_compile.rs`, `generator.rs` | each placer |
| `beta_ores.rs` | `ore_beta` |
| the structure program, after step A3 | none: it names `worldgen_template_place` |
| `structures/index.rs`, after job 1 of step A5 | none: the three items are in `biome` |

`plan.rs` of `worldgen_structure` names each of the 15 families. `structures/place.rs` and
`compile_structures` name each module of `worldgen_structure_place`. The data pack decides which
feature type and which structure type a world uses. Thus a crate that runs features takes each
placer, and a crate that runs structures takes each family.

### Other facts

- No open pull request changes a file of this RFD (`gh pr list --state open --json files`).
- `engine_columns/src/` has 29 entries, and `engine_host/src/` has 29. RFD 36 cuts `engine_host`
  into `engine_channel`, `engine_cells` and a remainder. It does not cut `engine_columns`.
- No crate of this RFD is in `OWN_LISTS` of the update tool after step A1.
- The crates `*_fixtures` are: `fixtures` (`crates/wire/core`), `worldgen_fixtures`
  (`crates/data/worldgen`), and in `tools/`: `engine_physics_fixtures`, `item_stack_fixtures`,
  `mob_fixtures`, `physics_fixtures` and `mcrs_molang_fixtures`. `worldgen_fixtures` is an
  optional normal dependency of the generator.
- `docs-site` names `vanilla_worldgen` in `crates/overview.mdx` (two languages),
  `server/data-packs.mdx` and `data/news.yml`. `docs/crates.md`, `docs/structures.md`,
  `docs/scattering.md` and `docs/clean-room.md` name it also.
- No specification covers the selection of a generator or the flat generator.

## Proposal

### The plugin point

The plugin point is a new crate of layer 5, `engine_generation`. It holds what each generator
plugin needs and no generator.

**The classification of the state.**

| Value | Kind | Owner |
|---|---|---|
| The `ChunkGenerator` of a dimension | authoritative truth, from the data pack | `DimensionGenerators`, written one time by `engine_server` |
| The claim of a dimension | materialized derived state: the dimension has a generator plugin | `engine_generation`; a host builder of a plugin writes it one time |
| The columns that cells wait for | authoritative truth of the host | `engine_generation` |
| The views of the dimension | materialized derived state, from the reported views | `engine_generation` |
| The plan of a generator | materialized derived state, from the registries and the seed | the plugin crate; its cost is one build for each dimension at the start |
| A finished column | temporal fact | the plugin writes it; `engine_generation` delivers it |

**The items.**

- `ColumnRequests`, a component on the label entity of a dimension. It holds the columns that
  cells ask for, each with its highest `GenerationPin`, and the views of the dimension. The
  engine fills it. A generator reads it and takes the new columns.
- `ColumnAnswers`, a component on the same entity. A generator pushes a `GenerationAnswer`. The
  engine sends each answer to each cell that asked, in the order of the column position.
- `claim_generation(host, label) -> Result<(), GeneratorClaimed>`. It inserts the two
  components. It returns the error when the entity has them.
- `GenerationPlugin`. It adds two systems to `TickDimensions`: the route system after
  `TickDimensionsSet::Tick`, and the delivery system before it. A run condition skips them when
  no entity has `ColumnRequests`.
- `stored_column`, the function that makes a `StoredColumn` from sections, heightmaps, block
  entities, entities and stored ticks. It moves from `take_generated` of `generation_stage.rs`.
  It names types of `region_disk` and `engine_world` only. `generated_ticks.rs` names a type of
  `worldgen_feature`, and the function `structures_for` names the planner. The two stay in the
  noise plugin.

`DimCells` gets one method that drains the asks of one label. `take_generation_asks`, which
drains each dimension, has no caller then, and the step deletes it. The asks cross from a cell
world to the host as a field of `DimOutput`, as today. The design adds no second mechanism.

**What a generator plugin registers.** A plugin adds one host builder to `DimensionBuilders`,
and its systems. The host builder does this for one dimension:

1. It reads the `ChunkGenerator` of the dimension from `DimensionGenerators`.
2. It returns when the value is not a variant of the plugin.
3. It reads the plan of the dimension from the plan resource of the plugin.
4. It calls `claim_generation` and inserts the component of the plugin on the label entity.

A plugin builds its plans in one system when the state `Playing` starts, as
`build_dimension_plans` does today. Thus the tables that the dimensions share are built one
time, and the spawn of a dimension compiles nothing. The function that builds a plan is in the
rules crate of the generator. The plugin crate only schedules it.

A system of the plugin is one transformation for each entity that has `ColumnRequests`,
`ColumnAnswers` and the component of the plugin. The query does the routing. No table of
plugins exists, and the engine names no variant of `ChunkGenerator`.

**How a dimension picks its generator.** The dimension file names the type id. The codec of
`game_registries` gives the variant. The plugin whose variant it is claims the dimension. A data
pack that changes the type of a dimension changes the plugin that claims it, with no code
change.

- A dimension that no plugin claims generates no column. `engine_host` calls
  `generate_through_world` only for a claimed dimension, after the host builders. The engine
  writes one error line with the dimension and the type id.
- A second claim of one dimension is an invalid configuration. `claim_generation` returns
  `GeneratorClaimed`, and the builder writes `AppExit::error()`.
- A server swaps a generator when it adds its own plugin for a variant and does not add the
  vanilla one. A server removes a generator when it adds no plugin for the variant.

A generator type that is not in the static registry `ChunkGeneratorType` has no variant. This
design adds no open codec for it: a settings shape that the engine cannot name needs a trait
object, which `AGENTS.md` forbids. The point is in "Open questions".

**The cell world.** The plugin that needs a resource in the cell world adds a cell builder, as
today. After step 5 the seed map is that resource. The flat plugin adds none.

### The noise pipeline gets two seams

The scheduler of the noise plugin reaches the feature program and the structure program through
traits, as the section "Ownership, locks, dispatch and allocation" of `AGENTS.md` shows with
`BodyView` and `NoBodies`.

- `worldgen_staging` owns the trait `Decoration`: the count of rungs, the step ranges of a rung,
  and the run of one region. Each method has a default body. The crate owns the one empty host,
  `NoDecoration`.
- `worldgen_decoration` owns the trait `StructureStage`: the compiled structures, the steps that
  hold a structure, and the placement of the pieces in one region. The crate owns the one empty
  host, `NoStructures`.
- The field of the compiled structures leaves `FeatureProgram`. `CompiledStructure` and
  `compile_structures` move up to the structure program. Thus the edge is one way.
- The starts of the structures and the terrain adaptation are in `worldgen_seed_map` after step
  5. The terrain kernel reads them there, as today.

**How the values pass.** The trait `Decoration` has a constructor that takes the plan inputs:
the registries, the blocks, the seed, the biome source of the dimension and the named
templates. The plan system of the noise plugin calls it for each dimension. `NoDecoration`
ignores the inputs. The named templates are one resource, `WorldgenTemplates`, that
`worldgen_staging` defines behind its feature `bevy`. The feature plugin writes it from the
template assets, in a public system set that the plan system runs after. Thus the noise plugin
names no item of a sibling plugin crate.

The plugin type is `NoiseWorldgenPlugin<D: Decoration = NoDecoration>`. The feature program is
`FeatureDecoration<S: StructureStage = NoStructures>`. `mcrs_minecraft_server` holds the choice:
its plugin group names `NoiseWorldgenPlugin<FeatureDecoration<VanillaStructures>>`. A server
that removes the structures names `FeatureDecoration<NoStructures>`. No `dyn` is necessary.

### The crate map

The counts of a crate that takes items of `lib.rs` or `stages.rs` are estimates. The author did
not close those two files at the level of items. Each step counts again and stops above 15.

**Layer 5.**

| Crate | Directory | Entries | Files |
|---|---|---|---|
| `engine_generation` (new) | `crates/engine/host` | 6 | `column_requests`, `column_answers`, `claim_generation`, `generation_plugin` (the two systems), `stored_column`, `lib` |

**Layer 4, rules, in `crates/rules/worldgen`.**

| Crate | Entries | Files |
|---|---|---|
| `worldgen_flat` (new) | 4 | `flat_layers` (today `flat.rs`), `flat_settings` (today `flat_world.rs`), `flat_column` (the flat branch of `stages.rs`), `lib` |
| `worldgen_terrain` (new) | 13 | `beta_caves`, `biome_window`, `climate_box`, `modern_carvers`, `surface`, `generation_planner`; from `lib.rs`: `chunk_lattice`, `column_fill`, `column_biomes`; from `stages.rs`: `terrain_column`; `terrain_scratch`; `terrain_plan`; `lib`. The section "The column biomes and the terrain" gives the content of each file. |
| `worldgen_staging` (new) | 8 | `staging`, `task`, `ring_cubes`, `stored_biomes`, `block_state`; from `stages.rs`: `column_region` (with `RegionInputs`, the part of `FillContext` that a region reads), `decoration` (the trait, `NoDecoration` and `WorldgenTemplates`); `lib` |
| `worldgen_decoration` (new) | 13 | `feature_compile`, `feature_program`, `features`, `generator`, `resolver`, `trees`, `beta_ores`, `decoration_scratch`, `template_names`; from `stages.rs`: `region_run`; `feature_plan` (the feature arm of `dimension_plan.rs` and the feature sources of `world_tables.rs`); `structure_stage` (the trait and `NoStructures`); `lib` |
| `worldgen_structure_program` (new) | 6 | `compiled_structure` (from `feature_program.rs`), `structure_run` (today `structures/place.rs`), `structure_freeze` (today `structures/mod.rs`), `structure_plan` (the structure arm of `dimension_plan.rs` and of `world_tables.rs`), `vanilla_structures` (the host of the trait), `lib` |
| `worldgen_generator` | 0 | The crate is deleted. `dimension_plan.rs` and `world_tables.rs` split by arm into the plan file of each rules crate, and each crate gets its own error type. `generate_area` and `generate_column` have users only in the example `worldgen_preview` and in benches; step 7 decides their place. |

`block_state.rs` is below the terrain and the feature program, because `routers.rs` and
`resolver.rs` both name it. `GenerationScratch` is split, because its decoration part names
`generator.rs`. If the count of step 5 gives 16 or more, the step stops: the legacy pass and the
modern pass have no witness apart.

**The column biomes and the terrain.** The author measured at commit `3d36659a3`. The column
biomes get no crate of their own. Each production reader of `BiomeWindow`, `BiomeGrid`,
`ClimateBox`, `upscale_biomes`, the function `end_biome_grid`, `PresetBiomeTables` and
`FillIds` is a terrain file. Outside the generator, only its tests, its benches, its example
and its fixtures crate name them. No production crate takes the column biomes without the
terrain. The client reads the biomes of a column from the chunk packet. `locate` and the
structure index read the biome at one position through `MultiNoiseBiomeTable` and `EndBiomes`
of `worldgen_seed_map`. Thus a column biome crate has no witness, and RFD 37 keeps the items
out of `worldgen_seed_map`.

The column biome files go into `worldgen_terrain` by the placement rule of RFD 14
(determinations 9 and 17, reading C). The rule applies because step 5 moves each file.

| Item | The files that name it after step 5 | Its place |
|---|---|---|
| `BiomeWindow` | `climate_box`, `column_biomes` | own file `biome_window` |
| `ClimateBox` | `column_biomes`, `column_fill`, `terrain_column` | own file `climate_box` |
| `BiomeGrid` | `column_biomes` only, as a result | `column_biomes` |
| `upscale_biomes` and its private items | called by `column_biomes` only | `column_biomes` |
| the function `end_biome_grid` | called by `column_biomes` only; `EndBiomes` goes to `worldgen_seed_map` | `column_biomes` |
| `PresetBiomeTables`, `require_registry` | `terrain_plan` only | `terrain_plan` |
| `FillIds`, `require_tags` | `terrain_plan` only | `terrain_plan` |
| `require_id` | called by `surface` only | `surface` |
| `ColumnCaches` | `column_fill` only, as a parameter of `fill_column_dense_any` and `generate_column` | `column_fill` |
| `apply_beta_surface`, `beta_surface_rng` | called by `terrain_column` only | `terrain_column` |

`terrain_plan` holds `TerrainPlan`, the terrain part of `FillContext`, with its constructor.
The constructor is the reader of `PresetBiomeTables` and `FillIds` today. The file also holds
the noise arm of `dimension_plan.rs`, the terrain arm of `world_tables.rs`, the carver table and
the two functions of `routers.rs`. `FillContext` splits in step 5. `RegionInputs` goes to
`worldgen_staging`, the feature program goes to the host of `Decoration` in step 6, and the
structure index goes to `SeedMap`. `terrain_scratch` holds the terrain fields of
`GenerationScratch`: the column, the caches and the material scratch.

`beta_chunk_seed` has two readers with no edge between them: `modern_carvers` of the terrain and
`beta_ores` of the feature program. It goes to `legacy.rs` of `mcrs_minecraft_random`, beside
`LegacyRandom`, which it calls. That crate has 6 entries.

The terrain has 13 entries by this estimate. Thus step 5 has a margin of two entries for an item
of `lib.rs` or `stages.rs` that the author did not place.

`column_blocks.rs` stays in the generator until step 5, and the terrain or the staging takes it.
The flat kernel does not name it: `worldgen_flat` builds each section from a `BlockPalette` with
`fill_box`, which `chunk` already has. Thus `chunk` keeps 11 entries.

`crates/rules/worldgen` then has 11 crates: 7 after stage A, plus 5, minus 1.

**Layer 6, in `crates/vanilla/world`.**

| Crate | Entries | Files |
|---|---|---|
| `vanilla_worldgen_flat` (new) | 4 | `flat_plugin`, `flat_plans` (the plan system and the host builder), `flat_columns` (the system), `lib` |
| `vanilla_worldgen_noise` (new) | 10 | `generation_stage`, `generation_dispatch`, `generation_input`, `generated_ticks`, `world_generation` (the links only), `plan_dimensions` (the system), `dimension_world`, `locate`, `noise_plugin`, `lib` |
| `vanilla_worldgen_features` (new) | 6 | `template_asset`, `template_handle`, `worldgen_registries_plugin`, `write_templates` (the system), `feature_plugin`, `lib` |
| `vanilla_worldgen_structures` (new) | 3 | `saved_monuments`, `structure_plugin`, `lib` |
| `vanilla_worldgen` | 0 | The crate is deleted in the step that moves its last file. `WorldGenPlugin` is deleted with it. |

`crates/vanilla/world` then has 7 crates. No plugin crate depends on another plugin crate. The
feature plugin and the structure plugin give a type and its plan to the type parameter of the
noise plugin, through `worldgen_staging` and `worldgen_decoration`.

The cases of `generation_tests.rs` go to `tests/it` of `vanilla_worldgen_noise`. A case that
reads a private item goes into a test module of the file that holds the item.

**`tools/fixtures/`.** The sub-group holds `engine_physics_fixtures`, `item_stack_fixtures`,
`mob_fixtures`, `physics_fixtures`, `mcrs_molang_fixtures`, and the crate
`worldgen_generator_fixtures` of step A4. `worldgen_fixtures` and `fixtures` stay in `crates/`:
each is a normal dependency of a library crate. After this RFD the fixtures of step A4 follow
the crate that holds the items they build, and the crate gets the name
`worldgen_terrain_fixtures`.

### The witness of each boundary

| Boundary | Rule | Witness | Check |
|---|---|---|---|
| `engine_generation` above `engine_host` | determination 13 of RFD 14 | `vanilla_command_set`, `console` and `vanilla_respawn` take `engine_host` without it | the stand-alone tree of `vanilla_command_set` |
| the flat part (`worldgen_flat`, `vanilla_worldgen_flat`) against the noise part, the features and the structures; no edge | step 4 of RFD 26; determination 14 of RFD 14 | the profile "Minigame server", root `vanilla_worldgen_flat` | the new row of `crates/profiles.json` |
| `worldgen_staging` below `worldgen_decoration` | determination 13 | `vanilla_worldgen_noise` takes the staging and the terrain without the feature program | its stand-alone tree holds no `worldgen_decoration` and no `worldgen_feature_place` |
| `worldgen_terrain` against `worldgen_decoration`; no edge after `block_state`, `beta_chunk_seed` and the scratch split | determination 14 | the same crate | the same tree |
| `worldgen_staging` below `worldgen_terrain`: `terrain_column` makes a `FilledSnapshot` | determination 13 | `worldgen_decoration` and `vanilla_worldgen_features` take the staging without the terrain, after step 6 | the stand-alone tree of `vanilla_worldgen_features` holds `worldgen_staging` and no `worldgen_terrain` |
| `worldgen_decoration` below `worldgen_structure_program` | determination 13 | `vanilla_worldgen_features` takes the feature program without the structure program | its stand-alone tree holds no `worldgen_structure_place` and no `worldgen_structure_program` |
| `worldgen_seed_map` below the terrain | determination 13 | `worldgen_structure_program` and `vanilla_worldgen_structures`, after step 7. `structures/place.rs` names the index and no terrain file (measured). The structure arm of the plan is an estimate. | the stand-alone tree of `vanilla_worldgen_structures` holds `worldgen_seed_map` and no `worldgen_terrain` |
| `worldgen_seed_map` below the structure program | determination 13 | `vanilla_worldgen_noise` takes the terrain and the seed map without the feature program | its stand-alone tree holds `worldgen_seed_map` and no `worldgen_feature_place` |
| `worldgen_seed_map` and `worldgen_staging`; no edge | determination 14 | `worldgen_decoration` and `vanilla_worldgen_features` take the staging without the seed map | the stand-alone tree of `vanilla_worldgen_features` holds no `worldgen_seed_map` |

The author measured the lower crates of the flat part: the stand-alone trees of `chunk` and
`heightmap` hold no worldgen crate, and those of `biome_file`, `region_disk` and `engine_host`
hold only `worldgen_key`.

**The profile work**, as condition 2 of step 4 asks: a minigame server adds `GenerationPlugin`
and `FlatWorldgenPlugin`. Each dimension whose file has the flat type gets its layers and its
biome. A dimension of another type generates nothing.

**The three plugin crates of the noise side have one common user.** `vanilla_worldgen_noise`,
`vanilla_worldgen_features` and `vanilla_worldgen_structures` are each taken only by
`mcrs_minecraft_server` and `client`. The profile row refuses the three equally, so it does not
separate them. Their boundaries stand on determination 1 of this RFD and on the sentence of
`AGENTS.md` that a crate of layer 6 is a removable plugin. Each of them is the witness of a
kernel boundary of the table. If the maintainer does not accept that, the three become one
plugin crate. Then three rows of the table lose the witness, and the kernels of the noise side
become one crate of about 36 entries. That crate has no cut that the rules allow.

### The sets that this design does not cut

The plugin cut gives no cut inside the placers or inside the families. This is a measured
result, and it is against determination 1.

| Set | Entries after this RFD | Why no cut exists |
|---|---|---|
| `worldgen_feature_place/src/` | 39, and 8 of `tree/` | `worldgen_decoration` names each placer. `beta_ores.rs` is in the same crate. |
| `worldgen_structure/src/hardcoded/` | 16 | The plan of `worldgen_seed_map` names each family. |
| `worldgen_structure_place/src/` | 16 | `worldgen_structure_program` names each module. |

**The cause** is not the plugin crate. The data pack selects a feature type and a structure
type by id. A crate that runs the data pack needs each type. Thus each placer set has exactly
one kind of user, and that user takes the full set.

**The candidate change.** The `match` on the type becomes a table on the dense id of the static
registry: `feature_type` for the placers, `structure_type` for the families. One entry holds the
`fn` pointers of one type: compile and place for a feature; site, layout, compile and place for
a family. A crate that holds some types gives its entries, and the plugin of layer 6 fills the
table. A type with no entry is a load error with the id.

This change removes the closed dispatch. It does not give a witness. A pair of placer crates
still needs a production crate or a profile row that takes one and not the other (determination
15 of RFD 14), and none exists. The author does not group the placers by topic, and does not
add a plugin crate for a group. The decision is in "Open questions".

### The changes to other RFDs

- **RFD 26, the row "Minigame server".** New text of the two cells: it builds "the engine with
  its own rules, the flat generator, and the vanilla plugins that it names". It refuses "each
  crate `vanilla_*` that it does not name; the noise generator, the features and the structures
  of world generation". The reason: RFD 2 says that a developer takes the vanilla world
  generator or writes another one. The flat generator is a generator that a lobby takes whole.
  The old text made each worldgen crate a cost of the profile, so no row was able to be the
  witness of a generator plugin.
- **`crates/profiles.json`.** The row with the root `vanilla_command_set` stays: a command set
  needs no generator. Step 4 adds this row, in the same pull request that makes the root crate.
  The check runs `cargo tree` for the root crate of each row, so a row cannot come before its
  crate.

  ```json
  { "profile": "minigame-server", "crate": "mcrs_minecraft_vanilla_worldgen_flat",
    "refuses": ["mcrs_minecraft_vanilla_*", "mcrs_minecraft_worldgen*",
                "!mcrs_minecraft_worldgen_key", "!mcrs_minecraft_worldgen_flat"] }
  ```

- **RFD 29 and RFD 40.** Each quotes the old row. Step 4 changes the two quotes.
- **RFD 38.** The list of five plugins becomes four: the legacy generator is a part of the
  noise generator. The fixtures crate of step A4 goes to `tools/fixtures/`.

## Migration

Each step is one pull request and one job for one implementer. Each step changes the root
`Cargo.toml` and `docs/crates.md`, so two steps do not run at the same time. A step leaves no
re-export of a moved item. Steps 3 to 7 start after jobs 1 and 2 of step A5 of RFD 38, which
are merged. Step 5 holds the cut of job 3.

1. **The specification.** One job for a specification author. Write `docs/spec/` pages for the
   selection of a generator by the dimension file and for the flat generator: the settings, the
   default layers, the biome. The page says what the flat settings do with structures and
   features. No code. Steps 4 and later wait for it.
2. **`tools/fixtures/`.** Move the five crates of `tools/` and the crate of step A4. Change the
   workspace members, `tools/fixtures.json` and each path in a capture procedure. No source file
   changes. Conflict: each RFD that adds a crate to `tools/`.
3. **The hub: `engine_generation`.** Alone. Crates: `engine_generation` (new), `engine_host`,
   `engine_columns`, `vanilla_worldgen`. `vanilla_worldgen` loses the asker set, the delivery
   and the views of `world_generation.rs`, and the conversion to `StoredColumn`. It claims each
   dimension that has a plan. Entries: new crate 6; `vanilla_worldgen` stays 14; `engine_host`
   and `engine_columns` do not go up. Check: the tree of `vanilla_command_set` holds no
   `engine_generation`; the tests of `mcrs_minecraft_server`. Conflict: steps 1 and 5 of RFD 36
   (`dim_cells.rs`, `sub_app_builder.rs`, the directory of `engine_host`). This step runs after
   step 5 of RFD 36, and the method goes to the crate that holds `DimCells` then.
4. **The flat generator.** Crates: `worldgen_flat` (new), `vanilla_worldgen_flat` (new),
   `worldgen_generator`, `vanilla_worldgen`,
   `mcrs_minecraft_server`, `client`. The variant `ColumnGenerator::Flat`, `GeneratorSetup::Flat`
   and the flat arm of `DimensionPlan` are deleted. Entries: generator 40 to 38; new crates 5
   and 5. Add the row to `crates/profiles.json` and change the row of RFD 26.
   Check: `cargo run -p xtask -- profiles`; a flat world in the server. Run the skill
   `run-client`, because the manifest of `client` changes. Conflict: step 5, by `stages.rs`.
5. **The staging and the terrain.** Crates: `worldgen_staging` (new), `worldgen_terrain` (new),
   `worldgen_generator`, `vanilla_worldgen_noise` (new), `vanilla_worldgen`. The scheduler gets
   the type parameter of the trait `Decoration`. Until step 6, `vanilla_worldgen` holds the
   host of the trait. This step also makes `worldgen_seed_map`, as the tables of step A5 of
   RFD 38 say: `structures/index.rs`, `structures/nearest_biome.rs`, `height_probe.rs`,
   `probe_lattice.rs`, the items of its first table, and the new `seed_map.rs`. `locate.rs`
   moves to `vanilla_worldgen_noise`, reads `Option<Res<SeedMap>>`, and names no item of the
   generator. `LocateCommandPlugin` moves with it. `beta_chunk_seed` moves to
   `mcrs_minecraft_random`. Entries: generator 37 to 17 by the file list. These 20 files leave:
   13 to the terrain (`column_caches`, `beta_caves`, `biome_upscale`, `climate_box`,
   `modern_carvers`, `surface`, `generation_planner`, `routers`, `biome_window`, `biome_grid`,
   `end_biome_grid`, `ids`, `multi_noise_biomes`), 5 to the staging, and the two probe files.
   `EndBiomes` and `MultiNoiseBiomeTable` go to `worldgen_seed_map`. New crates:
   `worldgen_staging` 8, `worldgen_terrain` 13, `vanilla_worldgen_noise` 10,
   `worldgen_seed_map` 9. Witness pair: the tree of
   `vanilla_worldgen_noise` holds `worldgen_seed_map` and no `worldgen_feature_place`.
   The seed map has two more pairs. The pair with the staging gets its witness in step 6. The
   pair with the terrain gets its witness in step 7: until then `stages.rs`,
   `dimension_plan.rs` and `generate_area.rs` of the remainder name terrain files. Thus steps
   5, 6 and 7 go to one integration branch as three pull requests. The branch merges into
   `main` after step 7. The line of `worldgen_generator/src/` stays after step 5, with 17
   entries. Change the `sources` lines of
   `concepts/layers.mdx` and `crates/use-as-library.mdx`. Conflict: steps 4 and 6.
6. **The feature program.** Crates: `worldgen_decoration` (new), `vanilla_worldgen_features`
   (new), `worldgen_generator`, `vanilla_worldgen`, `mcrs_minecraft_server`, `client`. The field
   of the compiled structures leaves `FeatureProgram`, and the trait `StructureStage` enters.
   `template_names` goes to `worldgen_decoration`: `feature_compile` is its lowest reader, and
   the freeze of the structures is above it. Entries: new crates 13 and 6. The generator goes
   from 17 to 8: `world_tables_error`, `plan_error`, `generate_area`, `world_tables`,
   `dimension_plan`, `stages`, `lib` and `structures/`. Remove the line of
   `worldgen_generator/src/` from `.deslop-please.allow` in this step. Witness pairs: the tree
   of `vanilla_worldgen_features` holds no `worldgen_structure_place`, no `worldgen_seed_map`
   and no `worldgen_terrain`. Change `server/data-packs.mdx`. Run `run-client`. Conflict: step 7.
7. **The structure program, and the end of the two old crates.** Crates:
   `worldgen_structure_program` (new), `vanilla_worldgen_structures` (new),
   `mcrs_minecraft_server`, `client`, the example `worldgen_preview`, the benches of the
   generator. Delete `worldgen_generator`, `vanilla_worldgen` and `WorldGenPlugin`. Entries: new
   crates 6 and 3. Change `docs/crates.md`, `docs/structures.md`, `docs/scattering.md`,
   `docs/clean-room.md` and `crates/overview.mdx` in two languages. Run `run-client`.
   Witness pair of the seed map: the tree of `vanilla_worldgen_structures` holds
   `worldgen_seed_map` and no `worldgen_terrain`. Stop rule: a file of the structure program
   that names a terrain item stops the step.
8. **The placers and the families.** No job. RFD 47 answers question 2: the first user
   outside world generation names each placer and no family, so no cut exists.
9. **The structures and the features of a flat dimension.** Crates: `worldgen_flat`,
   `vanilla_worldgen_flat`. Implement FLAT-STR and FLAT-FEA of `docs/spec/flat-generator.md`:
   the fields `structure_overrides`, `features` and `lakes`. The flat generator takes the seams
   of the structure program and the feature program. Thus this step starts after step 7.

The order is 1, 2, 3, 4, 5, 6, 7, 9. Steps 1 and 2 have no shared file with each other, and step 2
can run before step A4.

The checks of each step: `cargo nextest run -p <crate>` for each crate that the step touches;
`cargo run -p xtask -- commit`; `ls <crate>/src | wc -l` for each new crate; the command of the
witness pair; `grep -c '^wide-directory' .deslop-please.allow` does not go up. A step from 3 to
7 keeps the generated world equal: the parity tests of the generator are the measurement.

## Options not chosen

- **A table of generators in the engine, with one `fn` pointer for each type id.** The query on
  the component of the plugin does the same routing, and the engine holds no list.
- **An open codec for the settings of a generator.** A settings value that the engine cannot
  name needs `dyn` or `Any`.
- **A plugin crate for the legacy generator.** It is not a generator type, and no server removes
  it apart from the noise generator.
- **`dyn Decoration` in the scheduler.** `AGENTS.md` forbids a trait object. The type parameter
  has the cost that `mcrs_minecraft_server` names the full type.
- **`ColumnBlocks` in `chunk` or in a crate `worldgen_column`.** In `chunk`, the type makes a
  shallow module by the lint, and the flat kernel has no use for it. A crate for one buffer has
  no user of its own.
- **A profile row for a server with the noise generator and no structures.** The table of RFD
  26 has no such user. The option `generate_structures` of a world is a value at run time, and
  it changes no build.
- **Placer crates by topic, or one plugin crate for each placer group.** No user takes one
  group. RFD 14 ends the split by topic.
- **The row of `crates/profiles.json` in this commit.** The check reads the tree of the root
  crate, and the crate does not exist.

## Open questions

1. **Does the maintainer accept three plugin crates on the noise side?** Their only common user
   is `mcrs_minecraft_server`. Without them the terrain, the staging, the feature program and
   the structure program have no witness.
2. **What cuts the 39 placers and the 16 and 16 files of the families?** RFD 47 answers it. The plugin cut gives no
   witness. The table on the dense type id removes the closed dispatch and gives no witness
   either. A real user of one placer set is a behaviour crate that grows a tree or a plant from
   a block, without world generation. No such crate and no such specification exists. If the
   maintainer plans it, the leaf rule of RFD 26 applies: the specification names the user, the
   first step wires it, and a cut RFD measures which placers it names.
3. **A generator type that the static registry does not hold.** A server that writes its own
   generator claims the variant `Noise` or `Flat` today. A new type id needs a variant of
   `ChunkGenerator`, and the update tool writes the registry.
4. **The flat settings for structures and features.** The flat branch reads the layers and the
   biome only. If the specification of step 1 says that a flat dimension runs structures or
   features, `worldgen_flat` gets the two seams of the noise pipeline, with the empty hosts as
   the default. The profile row stays true.
5. **The type parameter in the plugin group.** `mcrs_minecraft_server` names
   `NoiseWorldgenPlugin<FeatureDecoration<VanillaStructures>>`. The alternative is an enum of
   the stages in the server crate. The author prefers the parameter.
6. **`engine_generation` in `crates/engine/host`.** RFD 36 makes that directory. Its count after
   RFD 36 is not measured here.

7. **Do steps 5 to 7 merge into `main` together?** Before step 7, the pair of
   `worldgen_seed_map` and `worldgen_terrain` has no witness. Open question 8 of RFD 38 gives
   the other choice.
8. **A flat dimension when the biome registry holds no `minecraft:plains`.** This is a question
   to the author of `docs/spec/flat-generator.md`. FLAT-SET-003 gives `minecraft:plains` when
   the field `biome` is absent or unknown. It does not say what occurs when the registry holds
   no `minecraft:plains`. Step 4 returns the error `NoFallbackBiome`, and the server stops.

## What would reopen this

- An item of `lib.rs` or `stages.rs` that the terrain and the feature program both write. Then
  `worldgen_staging` grows, or the two crates have an edge.
- A use of a placer in `worldgen_terrain` or `worldgen_staging` after step A3. The pair of step
  5 then has no witness.
- A structure family that the feature program must name to compile a feature. The edge is then
  two ways, and steps 6 and 7 are one step with one crate.
- A second consumer of `take_generation_asks` before step 3.
- A production crate that takes one placer set or one family. Then RFD 14 gives the cut of
  question 2.

## Objections

The review pass of RFD 1 did not run. No objection is recorded.

## References

- RFD 2: Mission, principles and values. `docs/rfd/0002-mission-principles-values.md`.
- RFD 14: The crate rule. `docs/rfd/0014-crate-rule-and-layer-groups.md`.
- RFD 26: The cut criteria. `docs/rfd/0026-crate-cut-criteria.md`.
- RFD 36: The cut of the engine core. `docs/rfd/0036-engine-core-cut.md`.
- RFD 38: The cut of the world generation crates. `docs/rfd/0038-worldgen-cut.md`.
- `AGENTS.md`, sections "Layers", "ECS", "Crossing a boundary" and "Ownership, locks, dispatch
  and allocation".

## Status

2026-12-09: first text. The author measured the facts at commit `f406832b5`. The coordinator
gave determinations 1 to 3 of section "Problem". The design gives the plugin point, four plugin
crates, five kernel crates and seven steps. It removes the line of `worldgen_generator/src/`.
Three lines stay, and question 2 holds them. Six questions are open.

2026-12-09, note from step A5 of RFD 38: step A5 has a new text. It sorts by item, and the
generator has 38 entries after it, not 32. Six files that this RFD counts in `worldgen_seed_map`
stay in the generator: `biome_window`, `biome_grid`, `end_biome_grid`, `preset_biome_tables`,
`ids` and `template_names`. The freeze of the structure tables stays in `structures/mod.rs`.
Thus step 4 gives 38 to 35. In step 5 the first five files are terrain files, and
`worldgen_terrain` then has about 20 entries by estimate, so step 5 stops by its own rule. The
crate map needs a place for the column biomes and a witness for it before step 5. The author
of the note did not measure one. `template_names` and the freeze need a place in steps 6 and 7.

2026-12-10, note from job 3 of step A5 of RFD 38: step 6 of RFD 41 moved `locate.rs` into
`vanilla_worldgen`, so the cut of `worldgen_seed_map` has no witness in stage A. It is a part
of step 5 now, and the table of the witnesses has three rows for it. `locate.rs` had no place
in the crate map; it goes to `vanilla_worldgen_noise`, which inserts the resource `SeedMap`.
The generator enters step 4 with 40 entries, and step 5 leaves 22 by the file list. The seed
map gets its last witness in step 7, so steps 5 to 7 merge into `main` together. Question 7 is
new.

2026-12-10, note on the count of step 5: the author measured at commit `3d36659a3`. Steps 3 and
4 did not run, and `worldgen_generator/src/` has 40 entries. The production readers of the
column biomes are terrain files only, so no crate of their own has a witness. The section "The
column biomes and the terrain" places each item by the placement rule of RFD 14. The terrain
then has 13 entries, the feature program 13 and the structure program 6. The generator has 17
entries after step 5 and 8 after step 6, so step 6 removes its line from the baseline. Two
facts are new: `ColumnRegion` holds the whole `FillContext`, and `beta_chunk_seed` has a reader
on each side of the terrain and the feature program. Step 5 splits `FillContext`, and
`beta_chunk_seed` goes to `mcrs_minecraft_random`. The lines of `worldgen_feature_place`,
`worldgen_structure_place` and `worldgen_structure/src/hardcoded/` stay: question 2 holds them,
and step 8 has no job. No production crate takes one placer or one family without the others.

2026-12-10, note from RFD 47: feature growth (`docs/spec/feature-growth.md`) is the first user
of the placers outside world generation. It names each placer through the dispatch, because a
data pack can give a configured feature each type. It names no family and no module of
`worldgen_structure_place`. Thus question 2 has a measured answer, and the three lines stay.
Two changes to this RFD follow. Step 6 of RFD 47 cuts `generator`, `feature_compile`,
`resolver`, `trees` and `beta_ores` out of `worldgen_decoration` into `worldgen_feature_run`,
and `worldgen_decoration` keeps 8 entries. RFD 47 also proposes that in step 5 of this RFD
`block_state.rs` does not go to `worldgen_staging`: its items go to the files of the types that
they take, in `block_predicate` and `worldgen_feature`, and the staging has 7 entries.

2026-12-10, note from step 4: the coordinator settled how the generation switch of a cell knows
its generator. The marker `GenerationClaim` is in `engine_cells`, and `claim_generation` of
`engine_generation` inserts it. The cell builder of `engine_cells` switches a cell to generation
through the world only when the label of its dimension has the marker. For a dimension with no
marker, it logs one error and the dimension generates no column. The cell builder of
`vanilla_worldgen` does not switch a cell any more. Step 3 added the public set
`GenerationSet` with the members `Deliver` and `Route`. A generator plugin collects its answers
before `Deliver` and reads its requests after `Route`. Step 4 implements FLAT-SET-001 to
FLAT-SET-004 and FLAT-COL-001 to FLAT-COL-002. It does not read `features`, `lakes` and
`structure_overrides`, so FLAT-STR and FLAT-FEA wait for the seams of the structure program and
the feature program. A flat setting that fails to decode stops the server when the plans are
built, not when the registries load.

2026-12-10, second note from step 4: `ColumnBlocks` stays in `worldgen_generator`. The move to
`chunk` made `chunk` a shallow module by the lint, and the flat generator does not need the
buffer. `worldgen_flat` builds each section from a `BlockPalette` with `fill_box`, the entry
point that `chunk` already has. Thus `chunk` keeps 11 entries, and the generator goes from 40
to 38, not 37. The sections "The crate map" and "The witness of each boundary", step 4 and the
option on `ColumnBlocks` show this change. The readers of
`ColumnBlocks` are the terrain files and `stages.rs`, so step 5 places `column_blocks.rs` with
the terrain or the staging. The step deletes the test that a layer list with an unknown block
gives the default layers: FLAT-SET-002 makes that list an error, and FLAT-SET-004 gives the
default layers only to the world preset. FLAT-STR and FLAT-FEA are step 9. Question 8 is new.

2026-12-10, third note from step 4: the composer orders the generators. Bevy treats two queries
as disjoint only when one has `With<X>` and the other has `Without<X>`. A query with
`With<FlatGeneration>` and a query with `With<WorldGeneration>` are not disjoint by that test,
because one entity can have the two components. Thus the two generator plugins conflict on
`ColumnRequests` and `ColumnAnswers`, and the ambiguity test fails. Each generator plugin puts
its systems in its own public set with the members `Collect` and `Request`: `FlatGenerationSet`
and `WorldGenerationSet`. `GeneratorOrderPlugin` of `mcrs_minecraft_server` puts each flat member
before the noise member of the same name. The crate that composes the generators gives their
order, and no system is marked ambiguous.
