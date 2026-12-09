# RFD 40: Cut the block simulation, the path search and the loot chain

- Authors: andreypfau
- State: prediscussion
- Labels: crate, rules

This RFD gives the design for five `wide-directory` findings: `simulation`, `pathfind`,
`loot_condition`, `loot_table` and `predicate`. It gives a cut with a witness for `simulation`
and for `pathfind`. It finds no cut with a witness for the three crates of the loot chain, and it
states the change of architecture that gives them a witness. Read this RFD before you split one
of the five crates or move one of their files.

The state is prediscussion. No determination exists. Section "Open questions" lists the four
decisions of the maintainer. Names in this RFD drop the prefix `mcrs_minecraft_`.

## Problem

`.deslop-please.allow` holds one line of `wide-directory` for each of the five crates. RFD 14
allows no exception, and RFD 26 gives the criteria of a cut. RFD 26 has a row only for
`pathfind`. The other four crates fall under its determination 8: the same criteria apply.

| Crate | Directory | Entries of `src/` |
|---|---|---|
| `simulation` | `crates/rules/world` | 30 |
| `pathfind` | `crates/rules/mob` | 23 |
| `loot_condition` | `crates/rules/inventory` | 51 |
| `loot_table` | `crates/rules/inventory` | 19 |
| `predicate` | `crates/data/variant` | 40 |

Two other works touch these crates. RFD 30 changes how `predicate`, `loot_condition` and
`loot_table` read an item component. Pull request #1205 gives `pathfind` its first user.

## What is known

The author read the facts at commit `a8f72dfd5`. Each `cargo tree` command ran with
`CARGO_BUILD_RUSTC_WRAPPER=` and `CARGO_BUILD_RUSTC_WORKSPACE_WRAPPER=` in the environment, as
in RFD 26. No build ran with the second variable.

- The users of a crate come from `cargo tree -i <crate> -e normal --workspace`.
- The stand-alone tree of a crate is the command of RFD 26, section "The checks".
- The edges between the files of a crate come from a script. It reads each `crate::` path of a
  file and finds the file that defines the item. The author checked each edge that a step of
  this RFD uses in the source.
- The items that a user names come from a search for `<crate>::` in `crates/`, `tools/` and
  `examples/`. A file under `tests/` or `benches/` counts as a dev-dependency.

### No crate of the scope is generator-owned

`tools/mcrs_minecraft_update/src/owners.rs` names no crate of the scope as an owner. The rows of
the loot registries name `loot`, and the rows of the predicate registries name `predicate_key`.
Thus each cut is a move of files by hand, and the generator does not undo it.

### The users

| Crate | Direct users | Crates in its stand-alone tree |
|---|---|---|
| `simulation` | `engine_world`, `engine_columns`, `engine_block`, `vanilla_command`, `server`; the tool `engine_physics_fixtures` | 39 |
| `pathfind` | none | 11 |
| `predicate` | `loot_condition`, `loot_table`, `server` | 112 |
| `loot_condition` | `loot_table`, `server` | 121 |
| `loot_table` | `server`; the example `loot_validate` | 122 |

`simulation` is a hub: the tree of 46 other workspace crates holds it. No tree of the five
crates holds Bevy, `tokio`, a crate `vanilla_*`, or a worldgen crate other than `worldgen_key`.

### `simulation`: one user takes a closed part

| User | Its tree holds | Items that its production code names |
|---|---|---|
| `engine_world` | `simulation`, not `engine_block` (213 crates) | `BlockUpdateFlags`, `GameTick`, `RandomTickTable`, `RandomTicks`, `TickingPositions`, `TickingSectionMut`, `RandomHit`, `RandomPick`, `draw_random_picks`, `SectionStreams`, `StreamSeed`, `PRECIPITATION_TILE`, `block_tile`, `Spread`, `Serial` |
| `engine_columns` | `engine_world` | `BlockUpdateFlags`, `GameTick` |
| `vanilla_command` | `engine_block` | `BlockUpdateFlags` |
| `engine_block` | `engine_columns` | the kernel: `step`, `random_step`, the queues, the shard, the messages, the output, the behaviour |
| `server` | `engine_block` | `BlockBehaviour`, `StepBlocks`, `StepSchedule`, `ChainLimit`, `KernelConfig` |

- The files that `engine_world` names are `precipitation`, `random_pick`, `random_tick_table`,
  `scalar`, `stream`, `ticking_positions`, `tile_task` and `lib`. Their edges add `footprints`,
  `section` and `sequence`. No file of this set names a file outside it, with one exception:
  `tile_task.rs` holds the trait `Spread` and the type `Serial` beside the kernel type
  `TileTask`.
- `lib.rs` holds `BlockUpdateFlags`. The kernel files `cx_update`, `message`, `output` and
  `step_writes` name it.
- `engine_columns` and `vanilla_command` name only the flags and the tick scalar. The tree of
  each holds `engine_world`. Thus no crate takes the scalars without the random tick draw, and
  a crate of the scalars alone has no witness (RFD 14, determination 8).
- `cx_update.rs` (551 lines) holds only implementations for the type `Cx` of `cx.rs`.
- `overlay.rs` holds three private types. Only `tile_task.rs` names them.
- `behaviour.rs` and the four files `step_blocks`, `step_schedule`, `step_updates` and
  `step_writes` are the contract of a block behaviour. They name `footprints`,
  `random_tick_table` and `scalar` only. The one implementation outside tests is the type
  `VanillaBlocks` in `vanilla_blocks.rs` of `server`. It implements the contract for
  `WorldKinds`, a type of `engine_block`.

### `pathfind`: pull request #1205 gives the first user

RFD 26 lists `pathfind` as a library that no crate uses, and it asks for a wiring into the brain
first. Pull request #1205 (draft) adds `pathfind` to the manifest of `mob_control`. It touches no
file of `pathfind`. Its code names two items: `Node` and `Path`.

- The tree of `mob_control` holds 8 crates today. The tree of `pathfind` holds
  `collision_world`, `collision_query` and `rustc-hash`. With #1205 `mob_control` gets all three.
- `node.rs` and `path.rs` name `collision_shape` and `mcrs_voxel` only. #1205 adds
  `collision_shape` to `mob_control` directly.
- `block_path_type.rs` and `mob_path_type.rs` hold only an implementation block for the type
  `PathQueries` of `path_queries.rs`.
- `probe.rs` holds an implementation block for the type `GroundEvaluator` of
  `ground_evaluator.rs`, and one private function that only this block calls.
- `SearchLimits` (5 lines) is a parameter in `path_search.rs` only. `PathTypeTableError` is a
  result in `path_type_table.rs` only. `MobInputs` is a parameter in `ground_evaluator.rs` only.
- `engine_brain` fills the ground cell with its own small classification, in
  `block_goal_world.rs`. No crate runs the search.

### The loot chain has one reader

The chain is `predicate`, then `loot_condition`, then `loot_table`, then `server`.

- `server` names the chain in one file, `vanilla_blocks.rs` (183 lines). It bakes the tables and
  rolls the drops of a block.
- `loot_condition` names items of 17 files of `predicate`, from each of its groups: location,
  item, entity and damage.
- `loot_table` names items of 26 files of `loot_condition`.
- The tree of `server` holds `loot_table`. Thus it holds each part of each crate of the chain.
- `examples/loot_validate` takes `loot_table`. RFD 26 does not accept an example as a witness.

Thus no production crate builds with one part of a crate of the chain and without another part.

### The profiles give no cut

The author ran the profile test of RFD 26 for each crate.

| Profile | Refused costs | Result |
|---|---|---|
| Minigame server | each crate `vanilla_*` that it does not name, the worldgen crates | No tree of the chain holds one. The chain is usable without the engine today. |
| Bot | `wgpu`, `bevy_render`, `bevy_window`, `winit` | The tree of `pathfind` holds none. |
| Kernel caller | Bevy, `tokio` | No tree of the five crates holds one. |

RFD 2 names a save editor as a user. RFD 26 has no row for it. The author tested it as a
candidate row. A save editor reads the save. The only saved form in the scope is `SavedTick`,
one type of `tick_queue.rs` with one reader. A save editor reads no predicate and no loot table,
because they are data pack files. Thus a row "Save editor" is not complete for a part of these
crates, and it gives no cut.

### Placement counts

The count is the number of files that exactly one other file of the crate names. It is an upper
estimate, because determination 17 of RFD 14 counts only parameters and results.

| Crate | Entries | Candidates | Entries after placement, estimate |
|---|---|---|---|
| `simulation` | 30 | `cx_update`, `overlay` | 28 |
| `pathfind` | 23 | 6, each checked in the source | 17 |
| `predicate` | 40 | `active_effect`, `baked_damage_predicate`, `damage_event`, `property_order`, `slot_range`; and 4 files of the item group | 35, then 31 |
| `loot_condition` | 51 | `clock_view`, `draw`, `dynamic_name`, `level_based`, `named_issue`, `nbt_number`, `nbt_path`, `param_not_allowed`, `reported`, `storage_view` | 41 |
| `loot_table` | 19 | `roll_error` | 18 |

Placement closes no crate of the scope.

### Other texts that name the files

- `docs-site/src/content/docs/en/plugins/blocks.mdx` names `simulation/src/shard.rs`.
- `docs-site/src/content/docs/en/crates/use-as-library.mdx` names `pathfind/src/lib.rs`, and
  `crates/overview.mdx` names `pathfind/Cargo.toml`.
- `docs-site/src/content/docs/en/plugins/inventory.mdx` names `predicate/src/component_holder.rs`.
- `docs-site/src/content/docs/en/server/data-packs.mdx` names `loot_tables.rs` and
  `loot_issue.rs` of `loot_table`.
- `docs/crates.md` lists each crate. #1205 changes its section `mob`.

## Determination

None. The state is prediscussion.

## Proposal

### The crates

| Old crate | New crates | Entries | Witness |
|---|---|---|---|
| `simulation` (30) | `random_tick` | 11 | `engine_world` |
| | `block_behaviour` | 6 | a crate of the vanilla block behaviour; open question 1 |
| | `simulation` | 16 | |
| `pathfind` (23) | `path` | 3 | `mob_control`, after #1205 |
| | `pathfind` | 15 | |
| `predicate` (40) | no cut today | 35 after placement | none |
| `loot_condition` (51) | no cut today | 41 after placement | none |
| `loot_table` (19) | no cut today | 18 after placement | none |

Each new crate is a rules crate of layer 4 without Bevy. `random_tick` and `block_behaviour`
live in `crates/rules/world`, which then holds 8 crates. `path` lives in `crates/rules/mob`,
which then holds 7 crates.

### `random_tick`

The crate holds the random tick draw of a world, and the tick scalars and the block update
flags that the world storage shares with the kernel.

| Entry | From |
|---|---|
| `lib` | new |
| `block_update_flags` | `BlockUpdateFlags` of `lib.rs` of `simulation` |
| `spread` | `Spread` and `Serial` of `tile_task.rs` |
| `footprints`, `precipitation`, `random_pick`, `random_tick_table`, `scalar`, `sequence`, `stream`, `ticking_positions` | the files of `simulation` |

- Dependencies: `mcrs_voxel`, `bitflags`, `random`, `volume`.
- Witness: `engine_world` builds with `random_tick` and without `simulation`. The same is true
  for `engine_columns` and for each crate whose tree holds `engine_world` and not `engine_block`.
- `engine_section` keeps `simulation` as a dev-dependency, because its bench runs the kernel. A
  dev-dependency does not count. RFD 37 moved the section storage of `engine_world` into
  `engine_section`, and the bench went with it.
- The check: the stand-alone tree of `engine_world` does not hold `simulation`.

The scalars and the flags are not a crate of their own, because no crate takes them without the
draw. Open question 4 asks if `volume` is their owner.

### The remainder of `simulation`

After the cut, `simulation` holds 22 entries. One placement move follows: `cx_update.rs` goes
into `cx.rs`, because an implementation lives in the file of its type (RFD 14, determination
22). The file then has about 830 lines. The count is then 21.

The first text of this section moved `section.rs` and kept `overlay.rs` as a candidate. The
facts do not support either move. `section.rs` holds crate-private helpers, and the kernel files
`policy`, `tick_queue` and `event_queue` use them. `random_pick` uses only one of them, the block
position of a local position in a section. Thus `section.rs` stays in `simulation`, and the two
crates compute that block position with `SectionPos::block_at` of `mcrs_voxel`.

In `mcrs_voxel`, `section_pos` names `local_pos` and never the reverse. Thus the number of local
positions is `LocalPos::COUNT`, and `SectionPos::VOLUME` does not exist.

`ticking_positions.rs` holds one crate-private helper that `overlay.rs` also used. `overlay.rs`
now keys its map by `LocalPos`, and the helper stays private. `tile_task.rs` names the types of
`overlay.rs` only as a field and as a local value. Determinations 9 and 17 count only parameters
and results, so `overlay.rs` stays.

No other production crate takes a part of the kernel alone: `engine_block` and `server` take
the queues, the shard and the step together. Thus the last cut needs a new witness.

### `block_behaviour`

The crate holds what the kernel asks of a block: `BlockBehaviour`, `BlockFacts` and the four
world aspects `StepBlocks`, `StepWrites`, `StepSchedule` and `StepUpdates`. Its entries are
`lib`, `behaviour`, `step_blocks`, `step_schedule`, `step_updates` and `step_writes`.

- Dependencies: `random_tick`, `volume`, `core`, `random`, `mcrs_voxel`.
- `simulation` then holds 16 entries. This is one entry above the limit, and this RFD gives no
  further cut.
- No production crate takes the contract without the kernel today. `VanillaBlocks` lives in
  `server`, and it needs `WorldKinds` of `engine_block`.

`AGENTS.md` puts "what a block does" in a behaviour crate without Bevy, and puts the plugin that
wires it beside that crate. `vanilla_blocks.rs` holds both in one file of `server`. The change of
architecture is:

1. `WorldKinds` moves below `engine_block`, to the data crate that owns the block kind and the
   fluid kind. It is a unit type that binds two kinds.
2. The type `VanillaBlocks` and its implementation of `BlockBehaviour` move to a crate of layer
   6 without Bevy. `server` keeps the plugin and the implementation of `BlockDrops`, a trait of
   `engine_world`.
3. That crate is the witness: its tree holds `block_behaviour` and does not hold `simulation`.

The author did not measure step 1. This cut is open question 1. Without it the line of
`simulation` stays, because no other cut has a witness.

### `path`

The crate holds the result of a path search: `Node`, `NodeId`, `Path` and `PathStatus`. Its
entries are `lib`, `node` and `path`. It is a small shared crate with one abstraction, which
determination 24 of RFD 14 allows: `pathfind` writes a path and `mob_control` follows it.

- Dependencies: `collision_shape`, `mcrs_voxel`.
- Witness: `mob_control` builds with `path` and without `pathfind`. Its tree then does not hold
  `collision_world`, `collision_query` and `rustc-hash`.
- The witness exists only when #1205 is merged. Before that, `pathfind` has no user and the cut
  has no witness.

The items that become public:

| Item | Today | After |
|---|---|---|
| the field of `NodeId` | `pub(crate)`; `open_set.rs`, `search_scratch.rs` and `targets.rs` build an id | a public constructor and a public read of the index |
| `node_count` of `path.rs` | `pub(crate)`; only `targets.rs` calls it | it moves into `targets.rs` (determination 22) and stays private to `pathfind` |

### The remainder of `pathfind`

Six placement moves come first. They need no witness and they do not wait for #1205.

| File | Lines | Goes into | Rule of RFD 14 |
|---|---|---|---|
| `block_path_type.rs` | 62 | `path_queries.rs` | determination 22: an implementation of `PathQueries` |
| `mob_path_type.rs` | 84 | `path_queries.rs` | determination 22 |
| `probe.rs` | 228 | `ground_evaluator.rs` | determination 22: an implementation of `GroundEvaluator` |
| `mob_inputs.rs` | 29 | `ground_evaluator.rs` | determination 9 |
| `search_limits.rs` | 5 | `path_search.rs` | determination 9 |
| `path_type_table_error.rs` | 19 | `path_type_table.rs` | determination 9 |

`pathfind` then holds 17 entries. With the cut of `path` it holds 15: `lib`, `ground_evaluator`,
`malus_table`, `mob_flags`, `open_set`, `path_inputs`, `path_queries`, `path_scratch`,
`path_search`, `path_type_table`, `region_world`, `search_region`, `search_scratch`,
`state_flags` and `targets`. One more file passes the limit.

RFD 26 gives the next cut as a candidate: the classification below, the search above. It stays
a candidate. It gives room below the limit, and it is not necessary for the count. Its witness
is a crate that fills the ground cell from the classification and does not run the search.

### The loot chain: no cut has a witness

The three crates have one reader, one file of `server`. A cut of one crate of the chain spares
no build. The profiles refuse no cost of the chain. Thus RFD 26, step 6 applies: the crates get
a new design, and a count is not a reason for a cut.

The cause is not the size of a file. `docs/spec/predicates.md` names five readers of a
predicate: loot conditions, enchantment effects, advancements, item components and commands.
`docs/spec/loot-conditions.md` names the command `execute if predicate`. The code has the first
reader only. The parts of the chain have no boundary, because no second reader takes one part.

The change of architecture is to add the readers that the specifications name. Each reader is a
production crate, and each gives one boundary its witness. Each line below is a candidate, as
the wiring of `pathfind` is in RFD 26.

| Reader that a specification names | It takes | It does not take | Boundary that gets a witness |
|---|---|---|---|
| The check of the components `can_break` and `can_place_on`, in the block rules | the block matcher of `predicate` | the entity, damage and item matchers | the location group of `predicate` |
| The check of the component `lock`, in the container rules | the item matcher of `predicate` | the entity and damage matchers | the item group of `predicate` |
| The command `execute if predicate` | `loot_condition` | `loot_table` | the boundary of today |
| The command that changes an item with a named modifier | the item modifiers of `loot_table` | the tables and the roll | the modifier part of `loot_table` |

The groups of `predicate`, from the edges of today:

| Group | Files | Edges |
|---|---|---|
| location | `location_predicate`, `baked_location_predicate`, `baked_block_predicate`, `property_order`, `fluid_predicate`, `baked_fluid_predicate`, `light_predicate`, `location_view`, `smoke_table` | names no other group |
| item | `baked_item_predicate`, `baked_component_predicate`, `baked_collection`, `baked_enchantment_predicate`, `baked_modifier_predicate`, `component_holder`, `exact_component`, `item_subject` | names no other group |
| entity | `entity_predicate`, `baked_entity_predicate`, `entity_view`, `entity_flags_predicate`, `entity_tags_predicate`, `equipment_predicate`, `slots_predicate`, `slot_range`, `movement_predicate`, `distance_predicate`, `active_effect`, `block_host`, `predicate_tables` | names location and item |
| damage | `damage_predicate`, `baked_damage_predicate`, `damage_source_predicate`, `baked_damage_source_predicate`, `damage_source`, `damage_event` | names entity |
| shared | `id_bits`, `predicate_issue`, `predicate_scratch` | each group names them |

The table shows where a boundary can be. It is not a cut. A group becomes a crate only when its
reader exists, and the cut RFD of that reader shows the pair witnesses.

`loot_table` does not close by file moves, as an earlier work found. `baker.rs` (888 lines) and
`loot_table_file.rs` (381 lines) each hold the table part and the modifier part. A modifier part
needs both files divided by design, and it needs its reader.

`loot_condition` has no candidate boundary inside it. Its files `condition_baker`, `node` and
`evaluation` name one another, and each reader of the table above takes the whole crate. Open
question 2 asks for the decision.

### What waits for RFD 30

Steps 10 and 11 of RFD 30 replace the code that reads an item component in the chain.

| Crate | Files that RFD 30 changes | Rule for this RFD |
|---|---|---|
| `predicate` | the 8 files of the item group; the `match` of 44 arms in `component_holder.rs` ends | no placement and no move of these files before step 11 |
| `loot_condition` | `tool.rs`, `enchanted_bonus.rs`, and the read of the item predicate in `condition_file.rs` | no placement of `tool.rs` and `enchanted_bonus.rs` before step 11 |
| `loot_table` | `modifier.rs`, `set_attribute.rs`, `work_stack.rs`, `item_rules.rs`, `baker.rs`, `loot_table_file.rs` | no move before step 11 |

The placement of the other files does not wait. It touches no file of this table. The count of
the item group after RFD 30 is not known, and the cut RFD of the `lock` reader measures it.

### The changes to RFD 26

RFD 26 is published. This RFD proposes these changes, each with its reason.

| Text of RFD 26 | Change | Reason |
|---|---|---|
| The row `pathfind`: "Wire into the brain first" | The first cut is `path` below `pathfind`, with the witness `mob_control`. The classification cut stays a candidate. | #1205 gives a user that takes the path and not the search. RFD 26 had no user. |
| Measurement 7: placement does not close `pathfind` | Placement gives 17. | The measurement counted small types. It did not count a file that holds only an implementation (determination 22 of RFD 14). |
| Step 5: a crate with one user waits for the cut of that user | Added: when the one user is not in the baseline, the crate waits for a second reader that its specification names. | The chain ends at `server`, which has 11 entries and gets no cut. |

## Migration

Each step is one pull request of the type `refactor`, and one implementer job. No step changes
behaviour. No step leaves a re-export of a moved item. Each step updates `docs/crates.md`.

1. **`random_tick`. Alone, first.** `simulation` is a hub.
   - Crates: `simulation`, the new `random_tick`, `engine_section`, `engine_block_update`,
     `engine_columns`, `engine_block`, `vanilla_command`, `server`, `engine_physics`,
     `engine_physics_fixtures`.
   - Files: move the 8 files of section "`random_tick`". Move `BlockUpdateFlags` out of `lib.rs`.
     Move `Spread` and `Serial` out of `tile_task.rs`. Move `cx_update.rs` into `cx.rs`. Keep
     `section.rs` and `overlay.rs` in `simulation`. Add `SectionPos::block_at`, and replace
     `SectionPos::VOLUME` with `LocalPos::COUNT` in each user.
   - Entries: `simulation` 30 to 21; `random_tick` 11.
   - Witness: the tree of `engine_world` holds `random_tick` and not `simulation`.
   - Conflicts: each open change of `simulation` or of the manifest of a user. Step 2.
2. **`block_behaviour`.** It needs open question 1.
   - Crates: `simulation`, the new `block_behaviour`, the new crate of the vanilla block
     behaviour, `engine_block`, `engine_world`, `server`.
   - Files: move the 5 files. Move `WorldKinds`. Move `VanillaBlocks` out of `server`.
   - Entries: `simulation` to 16; `block_behaviour` 6. The line of `simulation` stays.
   - Witness: the tree of the new behaviour crate holds `block_behaviour` and not `simulation`.
   - Conflicts: step 1; each change of `vanilla_blocks.rs`; step 7, which reads the same file.
3. **Placement of `pathfind`.** It waits for nothing.
   - Crates: `pathfind`. Files: the six moves of section "The remainder of `pathfind`", and the
     `GroundEvaluator` block of `region_world.rs` into `ground_evaluator.rs`: seven moves, and the count stays 17, because `probe.rs` calls `collides` and the six moves alone make a cycle (determination 22).
   - Entries: 23 to 17. Conflicts: step 4.
4. **`path`.** After #1205 is merged, and after step 3.
   - Crates: `pathfind`, the new `path`, `mob_control`.
   - Files: move `node.rs` and `path.rs`. Move `node_count` into `targets.rs`.
   - Entries: `pathfind` 17 to 15; `path` 3. Remove the line of `pathfind`.
   - Witness: the tree of `mob_control` holds `path` and not `pathfind`.
   - Texts: `docs/spec/pathfinding.md` where it names the crate of `Path`; `overview.mdx`.
   - Conflicts: #1205 (the files of `mob_control`, `docs/crates.md`, `Cargo.lock`).
5. **Placement of `predicate`, without the item group.** `active_effect`,
   `baked_damage_predicate`, `damage_event`, `property_order`, `slot_range`.
   - Entries: 40 to 35, at most. Conflicts: step 10 of RFD 30 only through `lib.rs`.
6. **Placement of `loot_condition` and of `loot_table`.** The 10 candidates of
   `loot_condition`, and `roll_error` of `loot_table`.
   - Entries: 51 to 41 and 19 to 18, at most. Conflicts: step 11 of RFD 30 through
     `condition_file.rs`.
7. **The readers of the loot chain.** Each reader is its own issue and its own cut RFD. This
   step has no implementer job before open questions 2 and 3.

Steps 1, 3, 5 and 6 touch different crates and can run at the same time. The three lines of the
loot chain stay after step 6. This is an order of work, as determination 12 of RFD 14 is.

The checks of each step:

- `cargo nextest run -p <crate>` for each crate that the step touches;
- `deslop-please --lang rust --allow .deslop-please.allow` reports no new finding;
- the stand-alone tree of the witness that the step names;
- `ls <crate>/src | wc -l` gives at most 15 for each new crate;
- a search of `docs-site` and `docs/spec` for each moved file.

## Options not chosen

- **A crate of the tick scalars and the block update flags.** `engine_columns` and
  `vanilla_command` name only these items, but each holds `engine_world`, which takes the draw.
  No witness exists.
- **The queues of `simulation` as a crate.** Only `engine_block` names `TickQueue` and
  `EventQueue`, and it takes the step. No witness exists.
- **Cut `predicate` into its four groups now.** `loot_condition` takes each group, and each user
  of the chain holds `loot_condition`. The cut spares no build.
- **Cut `loot_condition` into the file form, the bake and the evaluation.** No reader takes one
  of the three alone, and the files name one another in a cycle.
- **A profile row "Save editor" or "Data pack validator".** The first is not complete for a
  part of these crates. The second is not a user of RFD 2, and it refuses no dependency.
- **`loot_validate` as a witness.** RFD 26 refuses an example as a witness.
- **A cut of `pathfind` into the classification and the search now.** No crate takes the
  classification. `engine_brain` has its own, and RFD 26 keeps this cut a candidate.
- **A submodule directory, a merge of unrelated files, or a feature gate.** RFD 26 refuses each.

## Open questions

1. **The behaviour contract.** Does the vanilla block behaviour become a crate of layer 6
   without Bevy, with `WorldKinds` below `engine_block`? It is the only witness of
   `block_behaviour`. Without it `simulation` stays at 21 entries.
2. **The loot chain.** Does the maintainer accept that the three lines stay until a second
   reader exists? Which reader is first: `lock`, `can_break` and `can_place_on`,
   `execute if predicate`, or the item modifier command?
3. **`loot_condition`.** No reader of the specifications gives a boundary inside it. It needs
   its own RFD after step 11 of RFD 30. The author found no design that the measurements support.
4. **The owner of `BlockUpdateFlags`, `GameTick` and `ShardId`.** `scheduled_tick` holds
   `Kinds` and `TickUrgency`. If `scheduled_tick` owns the three items, they move there and need
   no witness. `random_tick` then has 9 entries.

Open points that the author did not measure:

- After step 2, `simulation` holds 16 entries. No step of this RFD removes its line.
- `property_order.rs` evaluates a type of `block_predicate`. It can belong to that crate.
- `nbt_path.rs` and `level_based.rs` of `loot_condition` are serde forms of types of `nbt_path`
  and `enchantment`.
- `Node` holds the state of the search beside the position and the kind. The follower reads
  only the position and the kind.

## What would reopen this

- #1205 does not merge, or it stops naming only `Node` and `Path`. Then `path` has no witness
  and `pathfind` stays at 17.
- A production crate above `engine_world` and below `engine_block` starts to name the kernel.
- A reader of the loot chain exists and takes each part. Then it is not a witness.
- RFD 30 changes its steps 10 and 11, or the item group of `predicate` leaves that crate.
- A check of determination 17 refuses one of the six moves of `pathfind`. Then the count is 16.

## Objections

The review pass of RFD 1 did not run. No objection is recorded.

## References

- RFD 2: Mission, principles and values. `docs/rfd/0002-mission-principles-values.md`.
- RFD 14: The crate rule and the sub-group directories of a layer.
  `docs/rfd/0014-crate-rule-and-layer-groups.md`.
- RFD 16: The loot registry identities. `docs/rfd/0016-loot-registry-identities.md`.
- RFD 17: The first batch of strict crate cuts. `docs/rfd/0017-strict-cuts-batch-one.md`.
- RFD 26: The cut criteria for a crate that has no witness.
  `docs/rfd/0026-crate-cut-criteria.md`.
- RFD 27: The cut of the physics crate. `docs/rfd/0027-physics-cut.md`.
- RFD 30: The item component shapes. `docs/rfd/0030-item-component-shapes.md`.
- Pull request #1205: follow a path of several nodes.
- `docs/spec/block-simulation.md`, `docs/spec/pathfinding.md`, `docs/spec/predicates.md`,
  `docs/spec/loot.md`, `docs/spec/loot-conditions.md`, `docs/spec/loot-functions.md`.

## Status

2026-12-09: first text. The author measured the facts at commit `a8f72dfd5`. No determination
exists. Two crates get a cut with a witness. Three crates get no cut, and the reason is stated.
