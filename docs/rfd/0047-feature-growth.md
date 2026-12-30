# RFD 47: Feature growth, the first user of the placers outside world generation

- Authors: andreypfau
- State: prediscussion
- Labels: crate, worldgen, vanilla, block

This RFD answers open question 2 of RFD 43. The question asks what cuts the 39 entries of
`worldgen_feature_place/src/`, the 16 entries of `worldgen_structure_place/src/` and the 16
entries of `worldgen_structure/src/hardcoded/`. RFD 43 names one possible user: a behaviour that
grows a tree or a plant from a block, without world generation. `docs/spec/feature-growth.md`
now states that behaviour. This RFD gives its crates, the place of its data, the path from the
block random tick and from a bone meal use to a placed feature, and the measurement of what the
user names.

The result has three parts.

- Growth is a real user of the placers. It is the leaf user of leaf rule 3 of RFD 26.
- Growth names each placer. A configured feature can have each feature type of the data pack,
  and GRO-PLC-001 places what the data pack names. Thus growth gives no cut inside the placers,
  and it names no structure family and no module of `worldgen_structure_place`. The three lines
  of `.deslop-please.allow` stay after each step of this RFD.
- Growth gives a witness for two other boundaries: the compiled feature dispatch below the
  decoration scheduler, and the shared piece model of `worldgen_structure` below the families.

The state is prediscussion. No determination exists. Names in this RFD drop the prefix
`mcrs_minecraft_`.

## Problem

RFD 43 ends with three sets above 15 entries. Each set has one kind of user, and that user takes
the full set. RFD 43 says that the data pack selects a feature type and a structure type by id,
so a crate that runs the data pack needs each type. Its question 2 asks for a user that takes
one placer set. The leaf rule of RFD 26 then applies: the specification names the user, the
first step wires it, and a cut RFD measures which placers it names.

The specification exists. No crate grows a sapling, a mushroom, a fungus or a plant today, and
no crate uses bone meal on a block.

## What is known

The author read the facts at commit `a9ec5a9ab` and checked the counts again at `1a88a1fd4`. Each
`cargo tree` command ran with `CARGO_BUILD_RUSTC_WRAPPER=` in the environment.

### The three sets

| Set | Entries | Users of the crate (`cargo tree -i <crate> -e normal --workspace --depth 1`) |
|---|---|---|
| `worldgen_feature_place/src/` | 39, and 8 files in `tree/` | `worldgen_generator` |
| `worldgen_structure_place/src/` | 16 | `worldgen_generator` |
| `worldgen_structure/src/hardcoded/` | 16: 15 families and `mod.rs` | the crate itself; its users are `vanilla_worldgen`, `worldgen`, `worldgen_builtin`, `worldgen_generator`, `worldgen_structure_place`, `worldgen_template_place` |

`grep -c '^wide-directory' .deslop-please.allow` gives 23 at `a9ec5a9ab` and 22 at `8f0185d02`. The three lines of this RFD and the
line of `worldgen_generator/src/` are four of them.

### The stand-alone tree of the placers

The tree of `worldgen_feature_place` (command of RFD 26, section "The checks") holds 183 lines,
no `bevy*` crate and no `tokio`. It holds `worldgen_template_place`, `worldgen_structure` and
`worldgen_feature`.

- `worldgen_feature_place` names `worldgen_template_place` in one file: `room.rs` calls
  `reorient`.
- `worldgen_template_place` names one module of `worldgen_structure`: `spawn_condition`, in
  `entity.rs`.
- `spawn_condition.rs` of `worldgen_structure` names no other module of its crate.

### The feature dispatch

The compiled form of a feature and its dispatch are in `worldgen_generator` today. RFD 43, step
6, moves them to `worldgen_decoration`.

| File | Lines | It holds | It names in `worldgen_structure` |
|---|---|---|---|
| `generator.rs` | 553 | `Generator` (57 arms), `Nested`, `Run`, `RunScratch`, `decoration_seed` | `PieceBox`, `orient::random_rotation` |
| `feature_compile.rs` | 1159 | the compile of a configured feature and of a placed feature | none |
| `resolver.rs` | 878 | `Resolver`, `world_states`, the state masks | none |
| `trees.rs` | 863 | the tree tables and the compile of a tree | none |
| `beta_ores.rs` | 211 | the legacy ore pass | none |
| `block_state.rs` | 339 | `try_resolve_state`, `resolve_palette_state`, `state_of` | none |
| `template_names.rs` | 125 | the names of the templates of features and structures | `Structure` |

- `Generator::place` and `Nested::place` take `W: WorldGenVolume`. The trait is in
  `worldgen_feature::placer`. It is the sum of `BlockVolumeMut`, `HeightVolume`, `BiomeVolume`,
  `ScheduleTicks<GenerationKinds>` and `BlockEntityVolumeMut` of `volume`, with three methods of
  its own: `world`, `extent` and `would_survive`.
- The 57 arms of `Generator` cover the 60 type ids of the codec of `Feature`: the 59 entries of
  the static registry `minecraft:worldgen/feature_type` in `assets/mcrs/reports/registries.json`,
  and `mcrs:beta_populate`. Thus a data pack can name each arm, the legacy ore pass included.
- `routers.rs` of the terrain names `try_resolve_state` of `block_state.rs`. `resolver.rs`,
  `trees.rs`, `feature_compile.rs` and `world_tables.rs` name its other items.
- `try_resolve_state` takes `BlockState` of `block_predicate`. `resolve_palette_state` takes
  `PaletteState` of `worldgen_feature`. `block_predicate` depends on `block` and has 7 entries.
  `worldgen_feature` depends on `block_predicate` and holds `block` only through it.
  `DYNAMIC_SHAPE_BLOCKS` has no reader outside `block_state.rs`.

### The worldgen registries

`WorldgenRegistriesPlugin` of `vanilla_worldgen` adds the built-in worldgen entries to
`RegistryAdditions` and requests the templates of the data pack. Thus the registries
`worldgen/feature` and `worldgen/placed_feature` and the templates exist in a server that adds
this plugin. RFD 43, step 6, moves the plugin to `vanilla_worldgen_features`.

### The block simulation

- The block contract is the trait `BlockBehaviour<K>` of `block_behaviour` (6 entries). Its
  hooks take `W: StepBlocks + StepWrites + StepSchedule<K> + StepUpdates<K>`. No hook reads the
  light, a heightmap, a biome or a block entity.
- `StepWrites::set` takes a flag word `BlockUpdateFlags` and a limit for each set.
- `BlockSimulationPlugin<B, D>` of `engine_block` takes one value `B` of the block contract. The
  server makes `B` in `vanilla_blocks.rs` of `mcrs_minecraft_server`: it bakes `BlockSupport`
  from `Blocks` and `CurrentRegistries` when the dimension world starts. The production
  implementations of the contract are `BlockSupport` and the empty host `InertBlocks`. Since
  [RFD 6](0006-host-dimension-boundary.md), section "Baked tables", `BlockTablesPlugin` makes `B`
  in the host, one time for all dimension worlds.
- `Env::random_step` of `simulation` runs the random ticks of each tile in parallel, over the
  volume `OverlaidVolume` of `overlay.rs`. A random pick whose `reach` does not fit its tile, or
  that leaves its tile, is undone. It runs again after the tiles, in one serial pass on the
  shard (`random_hit`, `reruns`). The region of a tile in `region.rs` is 128 blocks wide: an
  edge of 64 and a margin of 32 on each side. Thus `Footprints::UNBOUNDED`, a reach of 255,
  never fits a tile.
- Six files implement the hooks outside the two production hosts: four test modules of
  `simulation` (`random_ticks.rs`, `colour_phases.rs`, `probe.rs`, `colour_oracle.rs`),
  `world_cells.rs` of the tests of `mcrs_minecraft_server`, and two benches (`random_ticks.rs`
  of `engine_section`, `random_ticks_save.rs` of `mcrs_minecraft_server`).
- In the serial pass a read of a position that another partition owns gives
  `Unavailable::Foreign` and counts in `foreign_reads` of the report.
- The random tick hook gives a `LegacyRandom`. `Generator::place` takes a `WorldgenRandom`.

### The item use path

- `engine_block` turns the packet of a use on a block into the event `UseItemOnRequest`.
- `BlockPlacePlugin` of `vanilla_block_place` is a dimension plugin. Its observer handles the
  event when the packet arrives, reads the blocks through `WorldView`, and queues a turn of
  `apply_blocks` ([RFD 65](0065-block-rules-and-placement-writes.md)).

### The specification

- GRO-SRC-001 gives the growth sources and their features. The data pack has no field that
  connects a block to a feature, so the table of the specification is the source.
- GRO-PLC-001 places the feature that the registry holds under the id. A data pack that changes
  a configured feature changes the result. When the registry has no entry, the placement fails
  and the server logs no error.
- GRO-PLC-002 asks for parity of the distribution only, not of the random values.
- GRO-PLC-003 reads the dimension at the time of the use or of the tick.
- GRO-TRE-005 and GRO-BML-003 remove a block, place the feature and put the block back when the
  placement fails. Each set has its flag word.
- GRO-BML-001 removes the item when the target is valid, also when the roll fails.
- Unresolved U1 asks which sets a placement makes in a live dimension. No rule answers it.

### Other checks

- **Open pull requests.** #707, #1145, #1158, #1205 and #1217 are open. No one of them touches a
  crate of this RFD (`gh pr list --state open --json files`).
- **Generator.** `owners.rs` of `keys_generator` names no crate of this RFD.
- **Site.** `crates/overview.mdx` (two languages) lists `worldgen_feature_place` and
  `worldgen_generator` in its `sources`. No page names a sapling or bone meal.
- **Layer 6.** No crate in `crates/vanilla/` is free of Bevy today. `AGENTS.md` places behaviour
  crates without Bevy in layer 6. The pair `falling_block` and `vanilla_falling_block` is the
  nearest model: a crate without Bevy and its plugin crate.

## Proposal

### The crate map

| Crate | Layer, directory | Entries | It holds |
|---|---|---|---|
| `growth` (new) | 6, `crates/vanilla/world` | about 11 | the rules of the specification: the source table, the tree sets, the growth step, the tree growth, the bone meal test, the roll and the action, the grass attempts, the flower lists, the bake, the live volume, and `impl BlockBehaviour<K> for Growth`. No Bevy. |
| `vanilla_growth` (new) | 6, `crates/vanilla/world` | about 4 | `GrowthPlugin`: the observer that queues the turn of a bone meal use, and the answer system of that turn. |
| `worldgen_feature_run` (new, step 6) | 4, `crates/rules/worldgen` | about 7 | the compiled feature dispatch: `generator`, `feature_compile`, `resolver`, `trees`, `beta_ores`, the error type, `lib` |
| `block_behaviour` | 4, `crates/rules/world` | 6 to 10 | three aspect traits of the step world and the hook of a bone meal use |
| `engine_block` | 5, `crates/engine/world` | no change | the variant of `BlockTurn` for a bone meal use |
| `mcrs_minecraft_server` | 6 | 11 | the composed block contract in `vanilla_blocks.rs`; `GrowthPlugin` in the plugin group |

The counts of `growth` and `vanilla_growth` are estimates by rule group. The step that makes a
crate counts again and stops above 15.

`growth` depends on `block_behaviour`, `block`, `registries`, `worldgen_feature` (the
definitions) and the crate that holds the dispatch. `vanilla_growth` depends on `growth`,
`engine_block`, `engine_item` and `engine_bus`. No crate below layer 6 names `growth`.

### The table of the growth sources

**The classification.**

| Value | Kind | Owner |
|---|---|---|
| The block of a growth source and its feature ids (GRO-SRC-001, GRO-TRE-001) | authoritative truth, not shipped as data | a typed table in `growth` |
| A configured feature, a placed feature, a biome, a tag | authoritative truth, from the data pack | the registries |
| The trunk base height of a shortest tree, the `foliage_radius` and the type of a huge mushroom | derived state | read from the loaded definition in the bake |
| The bone meal flower list of a biome (GRO-GRS-002) | derived state | the bake walks the biome and the tag |
| The baked growth table: a row for each dense block id, the compiled features, the masks | materialized derived state | `Growth`, inside the block contract value of the dimension |

**The rule.** `AGENTS.md` says: derive what ships as data. The game ships the definitions of the
features and of the biomes, and `growth` reads them. The game ships no connection of a block to
a feature (GRO-SRC-001). That connection is a typed table in `growth`: a constant list of rows,
each with a block key of `block_key` and feature ids. A row holds ids only. It holds no height,
no radius, no weight that the data pack also holds.

The weights of the lists of GRO-TRE-001 are a part of the connection: the data pack has no
weight for a tree of a sapling. They stay in the table.

**Superseded in part.** [RFD 6](0006-host-dimension-boundary.md), section "Baked tables", moves
the block bake to the host, one time for all dimension worlds. The three paragraphs on the bake
below record the earlier plan of one bake in each dimension world.

**The bake.** `Growth::bake(blocks, registries, templates)` runs where `BlockSupport::bake` runs
today, one time when a dimension world starts. It makes one dense row for each block id. For
each id of the table it finds the entry of the registry and compiles it with the dispatch. An
id that the registry does not hold gives an empty entry, and the placement of that entry fails
with no log line (GRO-PLC-001). The bake compiles only the features that the table and the
flower lists reach. Its cost is one compile of about 40 features for each dimension at the
start.

**A data pack that changes a feature.** The table holds the id `minecraft:oak`, not the oak tree.
A data pack that changes the definition of `minecraft:oak`, also to another feature type, changes
what the bake compiles. No code changes. A data pack that adds a biome or changes the tag
`minecraft:can_spawn_from_bone_meal` changes the flower lists. A data pack cannot add a block,
so it cannot add a row.

**No shared program.** The bake does not read the `FeatureProgram` of world generation. That
program compiles the steps of the biomes and exists only for a noise dimension. The two
compiled sets have two owners and different contents. No `Arc` joins them.

**The inputs of the bake.** The bake reads the registries of the dimension world and the named
templates. `WorldgenRegistriesPlugin` gives both (section "The worldgen registries"). A server
that adds growth and does not add that plugin bakes empty entries, and no feature grows
(GRO-PLC-001). A flat world grows trees when its server adds the plugin. `vanilla_growth` does
not depend on the crate of that plugin, because a plugin crate does not depend on a sibling
plugin crate (RFD 26, "The plugin rule"). `mcrs_minecraft_server` adds the two plugins.

### How a random tick reaches growth

The random tick reaches growth only through the one value `B` of `BlockSimulationPlugin`.

- `vanilla_blocks.rs` of `mcrs_minecraft_server` gets the type `VanillaBlocks` with two fields:
  `BlockSupport` and `Growth`. It implements `BlockBehaviour<WorldKinds>` and sends each hook to
  the field that owns it. `update_shape` goes to `BlockSupport`. `random_ticks`, `reach`,
  `random_tick` and the bone meal hook go to `Growth`. No `dyn` is necessary.
- `Growth::random_ticks` gives the random tick kind for each state of a sapling and of a
  propagule. `Growth::reach` gives `Footprints::UNBOUNDED` for a sapling with `stage` 1 and for a
  propagule with `hanging` false. Thus a tick that can grow a tree runs in the serial pass on the
  shard, with the full volume. Each other growth tick keeps the default reach.
- The hook gives a `LegacyRandom`, the dimension random of SIM-RNG-001. A placement takes one
  draw of 64 bits from it and seeds a `WorldgenRandom` with that draw. GRO-PLC-002 allows this.

### How a bone meal use reaches growth

The constraints are four. The reads occur at the time of the use (GRO-PLC-003). Each set of a
removal, a placement and a put back has its flag word, and a read sees the sets before it
(GRO-TRE-005, GRO-BML-003). The item goes or stays with the result of the use (GRO-BML-001). The
next packet reads the world and the item after the use (PLC-TCK-001). The kernel is
the one mechanism that writes blocks with a flag word and reads its own writes. A turn runs the
kernel at the handling of the packet
([RFD 65](0065-block-rules-and-placement-writes.md), "Each player action runs before the next packet").
Thus the use is a turn.

1. An observer of `vanilla_growth` handles `UseItemOnRequest`. When the
   item in the hand is `minecraft:bone_meal`, it queues a turn with `apply_blocks_then`. The turn is a
   new variant of `BlockTurn` that holds the target. The input of the answer system names the player
   and the hand.
2. At the turn, the kernel reads the state of the target. It calls the hook `fertilize` of the block
   contract with the target, its state and the dimension random. The hook returns `NotValid`
   or `Used`. The writes of the hook complete with their cascades before the turn ends.
3. The turn gives its `TurnResult` to the answer system. `Used` gives `Ok(TurnReport)`, also when the
   roll failed and `changed` is 0. `NotValid` gives `Err(TurnError::Refused)`, with a reason of its own.
4. For `Ok`, the answer system does these steps:
   - It removes one item, except for a player with infinite materials.
   - It sends the level event 1505 with the data 15 to the players within 64 blocks.
   - It triggers `SwingPlayer`.

   For `Err`, it does nothing, and the item stays.

The result of this turn comes from the hook only. A refused write inside a growth fails the growth, and
the use still takes the item (GRO-BML-001).

The turn of a packet has the game time of the previous tick. The caller states no time.

The default `fertilize` of the contract returns `NotValid`. `InertBlocks` thus refuses each use.
This RFD adds no dispenser. A dispenser acts inside its scheduled tick, so it cannot queue a turn
there. Open question 8 covers it.

**Superseded**: an earlier text wrote the message `FertilizeRequest`. The block tick ran the request in
its serial phase, and it wrote the outcome with a ticket in the message `Fertilized`. That model had
these defects:

- The next packet of the tick read the world before the growth.
- The held item changed after later packets had read it.
- The use and its outcome needed a ticket. The answer system of a turn gets its own result.

The two messages, the ticket and the step of the block tick are gone.

### How a placement writes into the live dimension

The dispatch takes `W: WorldGenVolume`. `growth` holds `LiveVolume<'w, W>`, the one host of that
trait over the step world. It is a type of one file and one user, so it stays in `growth`
(determination 24 of RFD 14 refuses a crate for it).

- A read goes to `StepBlocks::state`. `Unavailable::Outside` gives void air.
- A set goes to `StepWrites::set` with one flag word. U1 decides that word. Until the
  specification answers U1, no step of this RFD that places a feature merges.
- A heightmap, a biome and a block entity go to three new aspect traits of `block_behaviour`:
  `StepColumns` (the heightmaps, the biome and the build height), `StepLight` (the raw
  brightness of PRED-LOC-007) and `StepBlockEntities`. Each trait has default bodies that return
  `None` or do nothing. `block_behaviour` owns the one empty host of each trait. `cx.rs` of
  `simulation` implements the three traits through its volume. The volume gets the reads as
  methods of `SimulatedSections` in `access.rs`, with default bodies that return `None`. Thus a
  test volume needs no change. `OverlaidVolume` forwards the reads, so a tick in a tile task
  reads the light too: a sapling with `stage` 0 keeps the default reach and runs in a tile.
  `cell_volume.rs` of `engine_block` gives the values.
- A scheduled tick goes to `StepSchedule`.
- A read of a position that another partition owns fails the placement. The growth then puts the
  removed blocks back (GRO-TRE-002, step 5). Open question 6 asks the owner about this choice.

The bone meal hook runs in a turn, on the full volume of the dimension. A turn has no tile and no serial
pass. The two hooks use the same `LiveVolume`.

The random tick hook and the bone meal hook get the three aspect traits in their bound. The
other hooks do not change. A new bound changes the signature of each implementation of the
hook, so step 2 changes the six files of section "The block simulation" that implement
`random_tick`.

**Superseded**: an earlier text said that a bone meal use on a column of another partition returns
`NotValid`. The rule used the serial phase of the block tick. Open question 7 asks the owner for the
rule of a turn.

### The witness of each boundary, and a verdict for each line

**What growth names.** By the source, growth names the entry of the dispatch: `Nested::place`,
`Generator::place` and the compile of one configured feature and of one placed feature. Through
the arms of `Generator`, it names each module of `worldgen_feature_place`, `tree/` included, and
`reorient` of `worldgen_template_place`. It names no structure family, no module of
`worldgen_structure_place`, and no file of the terrain, the staging or the seed map.

**What its tree holds.** This is a prediction, not a measurement. The pull request of step 4
runs this command and gives its output.

```sh
cargo tree -p mcrs_minecraft_growth -e normal \
  --config 'resolver.feature-unification="selected"' --prefix none \
  | awk '{print $1}' | sort -u | grep -E '^mcrs_minecraft_worldgen'
```

After step 4 the tree holds `worldgen_decoration` and each crate below it: `worldgen_staging`,
`worldgen_feature_place`, `worldgen_template_place`, `worldgen_structure` and `worldgen_feature`.
After step 6 it holds `worldgen_feature_run` in place of `worldgen_decoration` and
`worldgen_staging`. At each step it holds no `worldgen_terrain`, no `worldgen_seed_map`, no
`worldgen_structure_place` and no `worldgen_structure_program`. If the output differs, the step
stops (see "Migration").

| Boundary | Rule | Witness | Check |
|---|---|---|---|
| `growth` without Bevy, `vanilla_growth` with Bevy | step 3 of RFD 26 (the layer test); profile "Kernel caller" | the layer rule; `growth` is one model. The work of the profile: a library caller bakes `Growth` from the registries and runs the growth of one block on its own host of the step traits. | a new row of `crates/profiles.json`: profile `kernel-caller`, crate `mcrs_minecraft_growth`, refuses `bevy*` and `tokio` |
| `vanilla_growth` and each other crate | determination 1 of RFD 41 | `vanilla_growth` passes the behaviour test: it holds systems, a host leaves it out, and the result differs. The profile "Minigame server" refuses it as a crate `vanilla_*` that it does not name. | the row of `vanilla_command_set` stays true |
| `worldgen_feature_run` below `worldgen_decoration` | determination 13 of RFD 14 | `growth` takes the dispatch without the scheduler and the staging | the command above, after step 6 |
| the piece model of `worldgen_structure` below the families | determination 13 | `growth` takes `PieceBox`, `orient` and `spawn_condition` without a family | not a step of this RFD; see the verdict for `hardcoded/` |

**The verdict for each line.**

| Line | Verdict | Cause | Step that removes it |
|---|---|---|---|
| `worldgen_feature_place/src/` | stays | Growth names each placer. A data pack can give `minecraft:oak` each of the 60 types, and GRO-PLC-001 places it. No production crate takes one placer set. | none; open question 2 |
| `worldgen_structure_place/src/` | stays | Growth names no module. It is not a user of the set. | none; open question 2 |
| `worldgen_structure/src/hardcoded/` | stays | Growth names no family. A cut of the families above the piece model has a witness. But the families crate then holds the 15 family files, `lib`, and the two files that name a family, `plan` and `piece_nbt`: 18 entries or more. The line moves and does not go. The author did not run the placement pass of RFD 14 on the families. | none; open question 2 |

Thus growth answers question 2 of RFD 43 with a measured "no" for the three sets. The leaf rule
is satisfied: the user exists, and the RFD states what it names.

### The changes to other RFDs

- **RFD 43, the crate map.** `worldgen_decoration` loses `generator`, `feature_compile`,
  `resolver`, `trees` and `beta_ores` to `worldgen_feature_run` in step 6 of this RFD. It keeps
  `feature_program`, `features`, `region_run`, `decoration_scratch`, `template_names`,
  `feature_plan`, `structure_stage` and `lib`: 8 entries. `decoration_seed` moves from
  `generator.rs` to `region_run.rs`. Its callers are the region run and the structure run; the
  dispatch does not call it.
- **RFD 43, step 5, a proposal.** `block_state.rs` does not go to `worldgen_staging`. Its items
  go to the file of the type that each takes (reading C of RFD 14): `try_resolve_state` to
  `block_state.rs` of `block_predicate`, and `resolve_palette_state` with
  `DYNAMIC_SHAPE_BLOCKS` to `template.rs` of `worldgen_feature`. That move gives
  `worldgen_feature` a direct edge to `block`, which its tree holds today. `state_of` goes to
  `resolver.rs`, its main reader. Thus the dispatch does not need the staging, and the staging
  has 8 entries. If step 5 of RFD 43 runs before this proposal is accepted, step 6 of this RFD
  makes the move.
- **RFD 43, question 2 and step 8.** This RFD answers the question. Step 8 has no job.
- **RFD 26, the table of the baseline.** The row of `worldgen_structure_place` names RFD 47 for
  the measured result.

## Migration

Each step is one pull request and one implementer job. A step updates `docs/crates.md` and the
`sources` of `crates/overview.mdx` in two languages when it adds a crate. A step leaves no
re-export of a moved item.

1. **The specification.** One job for the specification author. Answer U1. Also answer three
   new questions: a placement that reaches a position outside the loaded columns (U2); the
   entities that a feature spawns in a live dimension (U3); the heightmap kinds of world
   generation in a live dimension (U4). Steps 4 and 5 wait for this step. No code.
2. **The hub: the aspects of the step world.** Type `refactor`. Alone. Crates: `block_behaviour`
   (`step_columns.rs`, `step_light.rs`, `step_block_entities.rs`, `behaviour.rs`: the bound of
   `random_tick`), `simulation` (`access.rs`, `overlay.rs`, `cx.rs`, and the four test modules
   of the hooks), `engine_block` (`cell_volume.rs`), `engine_section` and
   `mcrs_minecraft_server` (the benches and `world_cells.rs`: the signature of `random_tick`).
   Each trait has default bodies, and no hook reads it yet. Entries: `block_behaviour` 6 to 9;
   `simulation` no change. Tests: none new; the tests of `simulation`, `engine_block` and
   `mcrs_minecraft_server` stay green. About 300 lines. Runs after step 3 of RFD 45, which
   moves four files out of `simulation`. Conflict: step 3 of RFD 45. The step adds no write of
   a placement, so it does not wait for U1.
3. **The bone meal path of the engine.** Type `feat`. Crates: `block_behaviour`
   (`behaviour.rs`, one outcome type), `simulation` (one method of `Env` beside `break_block`, and
   `output.rs`), `engine_block` (`block_turn.rs`, `take_turn.rs`). The default hook
   returns `NotValid`. The step waits for the answer to open question 7. Entries:
   `block_behaviour` 9 to 10; `engine_block` no change. Test: one case in `tests/it` of
   `engine_block` that a contract which returns `Used` with no write gives `Ok` with `changed` 0.
   Conflict: step 2. The step writes no block through a placement, so it does not
   wait for U1. (Superseded in part: an earlier text added the file `fertilize.rs` and changed the block
   tick.)
4. **The growth rules.** Type `feat`. Crates: `growth` (new), `mcrs_minecraft_server`
   (`vanilla_blocks.rs`, `Cargo.toml`). Runs after step 1, step 3, and step 6 of RFD 43, so that
   `worldgen_decoration` exists. `growth` depends on `worldgen_decoration` for steps 4 and 5.
   The step makes the compile of one feature by id public in `worldgen_decoration`. Tests: one
   table over the experiments GRO-E1 to GRO-E17 on a fake step world, and one case each for
   GRO-TRE-004 and GRO-GRS-002 over the vanilla data pack. Add the row `kernel-caller` of
   `growth` to `crates/profiles.json`. Run the command of the witness and give its output in
   the pull request. About 1300 lines.
5. **The bone meal plugin.** Type `feat`. Crates: `vanilla_growth` (new),
   `mcrs_minecraft_server` (`lib.rs`: the plugin group). Test: one case in `tests/it` of
   `mcrs_minecraft_server`: a use on a sapling with a fixed seed grows a log, and the stack
   loses the items of GRO-E1. Run the skill `run-client` for a use in the singleplayer world.
   About 350 lines. Conflict: step 4, by `mcrs_minecraft_server`; the cut of `engine_item` in
   RFD 46, because the plugin removes the item through `engine_item`.
6. **The dispatch cut.** Type `refactor`. Crates: `worldgen_feature_run` (new),
   `worldgen_decoration`, `growth`, `vanilla_worldgen_features`, `worldgen_structure_program`.
   Move `generator.rs`, `feature_compile.rs`, `resolver.rs`, `trees.rs` and `beta_ores.rs`.
   `decoration_seed` moves to `region_run.rs`. When `block_state.rs` is in `worldgen_staging`,
   move its items as section "The changes to other RFDs" says. Entries: new crate 7;
   `worldgen_decoration` 13 to 8. Run the command of the witness: the tree of `growth` holds `worldgen_feature_run` and no
   `worldgen_decoration`. About 200 lines of changed `use` lines; the moved files are not
   counted. Conflict: each step of RFD 43 that is not merged.

The order is 1, 2, 3, 4, 5, 6. Steps 1 and 2 have no shared file and can run at the same time.
No step removes a line of `.deslop-please.allow`.

The checks of each step: `cargo nextest run -p <crate>` for each crate that the step touches,
and `cargo nextest run --workspace` once before the push; `cargo run -p xtask -- commit`;
`ls <crate>/src | wc -l` for each crate of the step; `grep -c '^wide-directory'
.deslop-please.allow` does not go up; `cargo run -p xtask -- profiles`.

Stop rules. The implementer stops and reports to the author when one of these occurs.

- The output of the witness command of step 4 or step 6 holds `worldgen_terrain`,
  `worldgen_seed_map`, `worldgen_structure_place` or `worldgen_structure_program`. After step
  6 it also holds `worldgen_staging`.
- An item of `block_state.rs` has readers on the two sides and no owner below them.
- The output of step 4 lacks `worldgen_feature_place`. Then a cut of the placers can exist, and
  the verdict of this RFD is wrong.
- A crate of a step gets a 16th entry, or `simulation` gets a new file.
- A placement needs a flag word, an entity spawn or a heightmap kind that step 1 did not state.
- A hook other than the random tick hook and the bone meal hook needs a new bound.
- The bake needs an item of world generation other than the dispatch and its inputs.
- A step needs a new `#[allow]`, a new `#[expect]` or a new `alloc_sites` attribute.

## Options not chosen

| Option | Why not |
|---|---|
| The table as a JSON file of mcrs in `assets/` | The game ships no such file, so the format is an invention. A data pack cannot add a block, so no data pack needs to change the table. A typed table is checked when it compiles. |
| The table from the update tool | The game data has no source for it (GRO-SRC-001). |
| The heights, the radius and the type of a feature in the table | The data pack holds them. A copy goes stale when a data pack changes the feature. |
| Growth reads the `FeatureProgram` of world generation | A flat dimension has no program. The program compiles other features. A shared program needs `Arc`, which `AGENTS.md` forbids. |
| `growth` in layer 4, beside `falling_block` | `AGENTS.md` places a behaviour without Bevy in layer 6. The table is vanilla content, not a generic kernel. Open question 3 asks the owner. |
| One crate for the rules and the plugin | The rules then pull Bevy, and the profile "Kernel caller" cannot take them. |
| `LiveVolume` in its own crate | One type with one user is a crate for one helper. A second live user moves it (see "What would reopen this"). |
| The bone meal use as a list of block writes from a plugin system | A placement reads its own writes, and a put back needs the state before the removal. The plugin then needs a second volume that buffers writes: a second write mechanism. |
| The test and the roll in the observer of the use, the action in the turn | The test and the action then read the dimension at two times, against GRO-PLC-003. |
| A message that the block tick reads, with the outcome in a second message | The next packet reads the world and the item before the use. See "How a bone meal use reaches growth". |
| A generic hook "use an item on a block" | No second user exists. Open question 4 asks the owner. |
| `dyn` for the dispatch or the volume | `AGENTS.md` forbids a trait object. |
| Placer crates by topic | No user takes one group. RFD 14 ends the split by topic. |

## Open questions

1. **For the owner: the determination.** Is the design of section "Proposal" accepted, with the
   result that no step removes one of the three lines? Recommended answer: yes. The measurement
   of step 4 confirms or refutes the verdict before step 6.
2. **For the owner: the direction for the three lines.** Growth gives no cut. Step 6 of RFD 26
   then asks for a new design. Two directions exist.
   - (a) A candidate, not a witness. The feature dispatch becomes a generic set of placer
     groups, with no `dyn`: each group is a type that compiles and places its own type ids, and
     the set is a type parameter that the server names. A type id with no group is a load error
     with the id. A minigame server that grows plants takes only the group of the types of
     GRO-SRC-001: `tree`, the two huge mushrooms, `huge_fungus`, `vegetation_patch`,
     `simple_block`, `overlay`, `block_column`, `weighted_random_selector` and `no_op`. Three
     facts weigh against it. In that lean build, a data pack that changes `minecraft:oak` to
     another type gives a load error, so section "The table of the growth sources" is true only
     for a full build. The row of the profile refuses `mcrs_minecraft_worldgen*`, so the
     candidate needs a new row and a ruling that the growth group is not "a feature of world
     generation". The generic dispatch is not measured.
   - (b) A new design of the placers in its own RFD, as step 6 of RFD 26 asks.
   Recommended answer: (b) for `worldgen_structure_place` and the families, because no user of
   this RFD takes a structure. For the placers, a ruling on (a) first; with no ruling, (b).
3. **For the owner: the names and the layer.** `growth` in layer 6, `vanilla_growth`, and
   `worldgen_feature_run`. Recommended answer: accept. The pair follows `falling_block` and
   `vanilla_falling_block`; the layer follows `AGENTS.md`.
4. **For the owner: the hook.** The block contract gets `fertilize`, a hook for one item. The
   alternative is one hook for each use of an item on a block, with the item as an argument.
   Recommended answer: `fertilize`. The general hook has no second user.
5. **For the owner: the wait.** Step 4 waits for step 6 of RFD 43. The alternative is an edge
   from `growth` to `worldgen_generator` now, and a change of the users of `growth` in each step
   of RFD 43 that moves the dispatch. Recommended answer: wait. Step 1 also blocks step 4.
6. **For the owner: a placement across two partitions.** A tree that reaches a column of another
   partition fails and puts the sapling back. Vanilla has no partitions, so a tree at the border
   of a cell does not grow. The alternative is a forward of the whole growth to the partition
   that owns the column, through the cell mail. Recommended answer: fail and count it in the
   report; a forward needs the writes of two partitions in one transaction, which the step does
   not give. U2 asks the specification author what the game does at an unloaded column.
7. **For the owner: a turn at the edge of what the dimension can write.** The determination of question 6 used
   the serial phase of the block tick. A bone meal use is now a turn. Two cases need a rule:
   - The target is in a column that is not loaded, or that this partition does not write. Recommended
     answer: the turn gives `Err`, and the item stays.
   - The target is valid, and the tree reaches such a column. Recommended answer: the determination of
     question 6 stays. The growth fails and puts the blocks back, and the use takes the item, as for a
     failed roll. The count of the failure needs a place in the output of a turn.
8. **For the owner: a dispenser with bone meal.** A dispenser does the steps of GRO-BML-001 inside its
   scheduled tick. A turn cannot run there. Recommended answer: the scheduled tick hook of the
   dispenser calls the same growth function on the step world. The item of the dispenser is block
   entity data, so this waits for a write of block entities in the kernel.

## What would reopen this

- The output of step 4 lacks a placer module. Then a cut inside the placers has a witness.
- Step 1 answers U1 with sets that bypass the neighbour updates or the client sync. Then
  `LiveVolume` does not write through `StepWrites`, and section "How a placement writes into the
  live dimension" changes.
- A second live user of a placement: the `place` command, the end gateway, the dragon fight or
  the bonus chest. Then `LiveVolume` moves to a crate that the two users share.
- A data pack format of the game that connects a block to a feature. Then the table goes, and
  the bake reads the data.
- The owner answers question 2 with (a). Then a follow-up RFD gives the cut of the placers.

## Objections

The review pass of RFD 1 did not run. No objection is recorded.

## References

- RFD 14: The crate rule and the sub-group directories of a layer.
  `docs/rfd/0014-crate-rule-and-layer-groups.md`.
- RFD 26: The cut criteria for a crate that has no witness. `docs/rfd/0026-crate-cut-criteria.md`.
- RFD 41: The vanilla behaviour crates and the place of each vanilla command.
  `docs/rfd/0041-vanilla-behaviour-crates.md`.
- RFD 43: Cut the world generation plugin into generator plugins.
  `docs/rfd/0043-worldgen-generator-plugins.md`.
- RFD 45: Cut the queues out of the block simulation kernel. `docs/rfd/0045-simulation-cut.md`.
- `docs/spec/feature-growth.md`, `docs/spec/block-simulation.md`, `docs/spec/predicates.md`,
  `docs/spec/arm-swing.md`.
- `AGENTS.md`, sections "Layers", "ECS", "Crossing a boundary" and "Ownership, locks, dispatch
  and allocation".

## Status

2026-12-10: first text. The author measured the facts at commit `a9ec5a9ab` and the counts again
at `1a88a1fd4`. The design gives two crates of layer 6, one crate of layer 4, three aspect traits
and one hook of the block contract, and six steps. It removes no line of
`.deslop-please.allow`. Six questions are open.

2026-12-10, note on the base: the branch moved to `976f80c23` (step 3 of RFD 43, the crate
`engine_generation`), and then to `8f0185d02`. The allow file lost one line of another crate. No count of this RFD changed: `worldgen_generator/src/` has 40 entries,
`simulation/src/` 16, `engine_block/src/` 14.

2026-12-10, determination: the coordinator ruled on five questions.
Question 1: the design of section "Proposal" is accepted, and no step removes one of the three
lines. Question 3: the names `growth`, `vanilla_growth` and `worldgen_feature_run`, and layer 6
for `growth`, are accepted. Question 4: the block contract gets the specific hook `fertilize`.
Question 5: step 4 waits for step 6 of RFD 43. Question 6: a tree that reaches a column of
another partition fails, the growth puts the removed blocks back, and the report counts the
failure. Question 2 goes to RFD 48 (`docs/rfd/0048-worldgen-placer-cut.md`), which measures
direction (a) and gives the verdict of step 6 of RFD 26 for the three lines. The state does not
change in this note.

2026-12-27: a bone meal use is a turn with an answer. This replaces the request to the block tick and
its outcome message. The section "How a bone meal use reaches growth", the crate map, step 3 of the
migration and the options changed. The random tick path did not change: it still uses the tiles and the
serial pass. Questions 7 and 8 are new and open.
