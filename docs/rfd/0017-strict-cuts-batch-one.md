# RFD 17: The first batch of strict crate cuts

- Authors: andreypfau
- State: discussion
- Labels: crate, process

This RFD gives the first cuts of crates with a `wide-directory` finding that pass the strict
meaning test of RFD 14. Five crates close: four with a cut, and one with the placement rule
only. Two more crates get one cut each, and their remainder stays open. Read this RFD before
you split one of these crates or move a file between them.

The author read RFD 14 at commit `ac73fb02f`, which holds determinations 1 to 19. The author
read the code on the branch `deslop` at commit `d5bf3bfa0`. No build and no test ran. Each
witness comes from `cargo tree -i`. Each `use` edge comes from `grep` over `crates/`, `tools/`
and `examples/`.

## Problem

The file `.deslop-please.allow` holds a `wide-directory` line for each of these crates. RFD 14
allows no exception, so each line must go. RFD 14 also makes the meaning test strict
(determination 8). A part passes only when the full normal dependency tree of a production crate
holds the part and does not hold the other part. Many cuts of the approved crate map pass the
old manifest test and fail the strict test.

This RFD collects the cuts that pass the strict test today, or after one small code change that
the RFD names. The other cuts wait for a new design.

## What is known

**The rules.** This RFD applies these determinations of RFD 14:

| Determination | Rule |
|-|-|
| 8 | The meaning test reads the full normal dependency tree, not the manifest. |
| 9, 17 | A type that exactly one other file of its crate names lives in that file. The rule runs one pass. It counts a name only when the type is a parameter or a result. A field or a body use is not a name. |
| 10 | Generated key files live in `<domain>_key` crates. The registry catalog reads each key crate. |
| 13 | A cut has a meaning when a production crate takes the lower part without the upper part. |
| 14 | Two parts with no edge need a witness on one side only. |
| 15 | A cut into three parts or more needs a witness for each pair of parts. |
| 16 | An own dependency of an upper part counts only when a production crate takes the lower part alone. |
| 19 | A test scene or a fixture in `src/` leaves `src/`. |

**The words.** A witness is a production crate whose normal tree holds one part and does not hold
the other part. The lower part is the part that the other part depends on.

**The command.** Each witness of this RFD passed this check against each crate that names the
other part:

```sh
CARGO_BUILD_RUSTC_WORKSPACE_WRAPPER= \
  cargo tree -i <crate> -e normal --prefix none | cut -d' ' -f1 | sort -u
```

The command lists each crate whose normal tree holds `<crate>`. The empty wrapper variable is
necessary when the lint driver is not built. The workspace holds two versions of `base64`, so the
check of `profile` uses the specification `base64@0.22.1`.

**Before the cut.** A part is not a crate yet. So the check takes each crate that names an item of
the other part in its `src/`, outside test code. The witness is not one of these crates, and it is
not in the list of any of them.

**The counts.** A count is the number of entries in `src/`, with `lib.rs`, as the lint counts them.
Each count comes from `ls <crate>/src | wc -l`.

## Determination

The maintainer settled the rules in RFD 14. The maintainer has not decided the cuts of this RFD.
The maintainer settled one detail:

1. **The test scene of `goals` goes to a fixtures crate.** The goal tests and the bench of
   `goals` both use the scene, so `tests/` is not its home (determination 19 of RFD 14). The
   crate is `mcrs_minecraft_mob_fixtures` in `tools/`. It holds the scene as `pub` items. It is
   a dev-dependency of `goals`. An item that no user of the scene reads is deleted.

Each other detail of this RFD is proposed.

## Proposal

Names in the tables drop the prefix `mcrs_minecraft_` when the full name is clear.

### profile: 16 entries to 15

**Problem.** `mcrs_minecraft_profile` has 16 entries. One file, `skin_textures.rs`, is the only
file that reads `base64` and `serde_json`. Its one user is the client.

| New crate | Path | Files | Own dependency or witness | Users |
|-|-|-|-|-|
| `mcrs_minecraft_skin_textures` (2) | `crates/wire/protocol/` | `skin_textures` | Upper part. Own dependency `base64`: no other dependency of `profile` is in the list of `base64@0.22.1` or of `base64@0.23.1`. Witness of the lower part alone (determination 16): `protocol`. 149 crates hold `profile` and do not hold `client`. | `client` |
| `profile` stays (15) | | the other 14 files | | |

- `serde_json` is not an own dependency: `core` is in its list, so the remainder pulls it.
- The test module `tests/it/skin_textures.rs` moves to the new crate. `profile` then lists
  `serde_json` as a dev-dependency, because `tests/it/profile.rs` reads it.
- New `pub` items: 0. `Property` and `PlayerModelType` and their fields are `pub` today.
- Directory: `crates/wire` holds 13 members today, and RFD 12 adds 2. So the new crate goes into
  `crates/wire/protocol/` after step 2 of RFD 14. That directory then holds 3 crates.

### mcrs_engine_muxer: 19 entries to 12

**Problem.** The muxer holds two things. One is the vocabulary of the change that enters the
muxer and the codec that encodes it. The other is the muxer, its views and its streams. Six
production crates name items of the vocabulary and no muxer item.

| New crate | Path | Files | Own dependency or witness | Users |
|-|-|-|-|-|
| `mcrs_engine_tile_delta` (8) | `crates/engine/core/` | `entity_event`, `entity_id`, `replication_codec`, `tier`, `tile_blob`, `tile_delta`, `viewer_bytes` | Lower part. Witness `engine_shared`. 26 crates hold the muxer and are not in the list of `engine_edge`. | `engine_shared`, `engine_host`, `engine_player`, `engine_entity_motion_replication`, `vanilla_item_entity`, `replication`, `engine_edge`, `mcrs_engine_muxer` |
| `mcrs_engine_muxer` stays (12) | | `chunk_stream`, `muxer`, `muxers`, `planner`, `subscription`, `tile_grid`, `tile_radius`, `tile_reach`, `tile_stream`, `view`, `viewer` | | `engine_edge` |

- No file of the lower part names a file of the upper part.
- Only `engine_edge` names an item of the upper part: `ChunkStream`, `StreamNeed`, `MuxerInput`,
  `Muxers`, `TileRadius`, `View`.
- `lib.rs` of the muxer re-exports `EntityId` and `TileKey` of `mcrs_minecraft_entity_key`. The
  re-export ends. Each user takes the two types from `mcrs_minecraft_entity_key`.
  `engine_physics` names only `EntityId`, so it drops the muxer.
- New `pub` items: 4. `Tier::interval`, `Tier::lowered`, `Tier::raised` and
  `TileBlob::append_kept` are `pub(crate)` today, and files of the muxer call them.
- The crate has no `tests/` directory. The unit tests of each file move with the file.
- RFD 7, in the state prediscussion, names another cut of this crate: `mcrs_engine_tile`. Its
  file list has edges both ways at this commit. `tile_reach.rs` names `planner.rs`,
  `tile_stream.rs` names `subscription.rs`, and `muxer.rs` names `tile_delta.rs`. This cut
  replaces that item of RFD 7. RFD 14 says that group E changes RFD 7 in place.
- Directory: `crates/engine/core` goes from 12 to 13 crates, and to 10 after step 4 of RFD 14.

### entity_attribute: 28 entries to 14

**Problem.** `mcrs_minecraft_entity_attribute` holds the attribute vocabulary and the attribute
instances of an entity. The data crates `entity` and `item` name only the vocabulary.

| New crate | Path | Files | Own dependency or witness | Users |
|-|-|-|-|-|
| `mcrs_minecraft_attribute_key` (15) | `crates/data/entity/` | `attribute_bases`, `attribute_definition`, `attribute_id`, `attribute_keys`, `attribute_mask`, `attribute_modifier`, `fold`, `home_slot`, `modifier`, `modifier_operation`, `registry_keys`, `unknown_attribute`, `unknown_operation`, `value_range` | Lower part. Witnesses `entity` and `item`, and 6 more: `item_component`, `item_stack`, `game_registries`, `registry_catalog`, `predicate`, `worldgen_builtin`. | the 8 witnesses, `entity_attribute`, and each user of the remainder |
| `entity_attribute` stays (14) | | `attribute_error`, `attribute_instances`, `attribute_set`, `attribute_snapshot`, `instance`, `instance_change`, `instance_edit`, `instance_modifier`, `modifier_kind`, `saved_attribute`, `saved_attributes`, `saved_modifier`, `tolerant` | | each crate that names an instance or a saved form, for example `engine_player`, `replication` and `protocol_game` |

- No file of the lower part names a file of the upper part.
- `tolerant.rs` implements its own trait `Tolerant` for `Attribute` and `ModifierOperation`. The
  orphan rule allows this after the cut, because the trait stays in the crate of the impl.
- `physics` is not a witness. It names only key items, but behind its `testing` feature. That
  feature is off in the normal tree, and `physics` is not in the list of `entity_attribute`.
- `attribute_keys.rs` and `registry_keys.rs` are generated. Determination 10 puts them in a
  `<domain>_key` crate, and the new crate is that crate. The owner row of `minecraft:attribute` in
  `tools/mcrs_minecraft_update/src/owners.rs` names the new crate.
- The features `serde`, `wire` and `std` of `entity_attribute` also turn on the same features of
  `attribute_key`. A user that names only key items turns them on in `attribute_key`.
- No test module of `tests/it` moves: each module names an item of the remainder.
- New `pub` items: 1. `AttributeMask::with` is `pub(crate)` today, and `attribute_instances.rs`
  calls it.
- Directory: `crates/data/entity` goes from 5 to 6 crates.

### brain: 25 entries to 4, 8 and 14

**Problem.** `mcrs_minecraft_brain` holds five groups of items, and each group has its own set of
readers. The command of section "What is known" and the `use` lines of each `src/` give the sets:

| Group | Items | Crates that name it in `src/` |
|-|-|-|
| The mob view | `MobView`, `Intents`, `ControlFlags` and their value types | `mob_control`, `goals`, `engine_brain`, the stage |
| The turn | `MobBrain`, `Turn`, `BrainRules`, `Cadence`, `PlayerRow`, `PlayerFlags`, `WorldSeed` | the stage, `goals`, `engine_brain` |
| The world read | `GoalWorld`, `GroundCell`, `CellFlags`, `BuildHeight`, `straight_route` | `goals`, `engine_brain` |
| The goal tools | `Selector`, `Goals`, `GoalSpec`, `Interrupt`, `KeyedRandom`, `Part` | `goals` |
| The stage | `AiDriver`, `Stage`, `PlayerTable` and the other stage items | `engine_brain` |

A first cut put the turn, the world read and the goal tools in one middle crate. The lint
`shallow-module` found that crate: it showed 10 things and 23 of its 45 functions. The cause is
the seam, not the count. The goal tools have one reader, so the middle crate showed the private
tools of `goals` as its own interface.

**The shape.** A group goes to the lowest crate that each of its readers holds.

| Crate | Path | Files | Own dependency or witness | Users |
|-|-|-|-|-|
| `mcrs_minecraft_mob_view` (4) | `crates/rules/mob/` | `mob_view`, `intent`, `control_flags` | Lower part. Witness `mob_control`. | `mob_control`, `goals`, `engine_brain`, `brain`, `brain_stage` |
| `brain` stays (8) | | `brain`, `brain_rules`, `cadence`, `player_row`, `world_seed`, `goal_world`, `ground_cell` | Middle part. Witness `goals`. | `goals`, `engine_brain`, `brain_stage` |
| `mcrs_minecraft_brain_stage` (14) | `crates/rules/mob/` | `ai_driver`, `stage`, `stage_run`, `stage_config`, `decision_pipeline`, `tile_brains`, `replica`, `decision`, `fact`, `player_table`, `ai_delay`, `panic_causes`, `wake_scope` | Upper part. Determination 13: `goals` and `mob_control` take the lower parts without it. | `engine_brain` |
| `goals` (15) | | takes `selector`, `goal_spec`, `keyed_random` | Not a part. The files move to the crate that owns their concept, and RFD 14 asks for no test. | no change |

`brain` is the contract between a host and a brain. The host gives the turn and the world read.
The brain gives the intents. `brain` holds no tool of a brain.

Determination 15 asks for a witness for each pair:

| Pair | Witness | Side |
|-|-|-|
| `mob_view`, `brain` | `mob_control` | holds `mob_view`, does not hold `brain` |
| `mob_view`, `brain_stage` | `mob_control` | holds `mob_view`, does not hold `brain_stage` |
| `brain`, `brain_stage` | `goals` | holds `brain`, does not hold `brain_stage` |

- The edges go one way: `mob_view` names no other part, and `brain` names only `mob_view`.
- `mob_control` names `Applied`, `Intents`, `LookIntent`, `PathIntent` and `Progress`. Its
  dependencies are `mcrs_voxel`, `glam`, `numeric` and `mob_view`. No crate in its tree names the
  brain or the stage.
- `engine_brain` is the only crate that names a stage item. `goals` and `mob_control` are not in
  its list.
- **The goal tools.** `pig_brain.rs` of `goals` is the only file outside the middle crate that
  names `Selector`, `Goals` and `GoalSpec`. It returns `GoalSpec`, as `selector.rs` does, so
  `goal_spec.rs` stays a file (determination 17). The goal files of `goals` are the only production files that
  name `KeyedRandom` and `Part`. The scene of `mob_fixtures` names them too, and it already holds
  `goals`. Neither the stage nor `engine_brain` names one of these items. So
  `selector.rs`, `goal_spec.rs` and `keyed_random.rs` move to `goals`.
- `Turn::random` ends. Each of its callers was in `goals`. `KeyedRandom::of_turn` in `goals`
  takes the turn and the part, and it reads the same four keys. `WorldSeed` stays in `brain`, in
  the new file `world_seed.rs`, because the configuration of the stage names it.
- **The world read stays.** `engine_brain` implements `GoalWorld` for its block view, and it has
  `goals` only as a dev-dependency. So the trait cannot move to `goals`.
- **The scene first.** `goals/src/pig_pen.rs` was the only file of `goals` that named a stage
  item. `pig_pen.rs` and `flat_ground.rs` are a test scene behind the feature `testing`.
  Determination 19 moves them out of `src/`. The goal tests and the bench `benches/pig_stage.rs`
  both use them, so they go to the new crate `mcrs_minecraft_mob_fixtures` in `tools/`, as
  determination 1 states. The scene reads the driver through `AiDriver::hash_tiles` and
  `AiDriver::evaluations`, and `WakeScope` is a new stage file. The feature `testing` ends.
  `mob_fixtures` and `brain_stage` become dev-dependencies of `goals`. `goals` goes from 14 to
  12 entries, and the goal tools bring it to 15.
- The test modules `tests/it/decision_pipeline.rs` and `tests/it/stage_relocate.rs` move to
  `brain_stage`. The modules `selector.rs` and `keyed_random.rs` move to `goals`. The case of
  `Cadence` stays in `brain`, in the new module `cadence.rs`.
- New `pub` items: 0. `KeyedRandom::of_turn` is `pub(crate)`. Each `pub(crate)` item of the stage
  is in `tile_brains.rs`, and only files of the stage use it.
- Directory: `crates/rules/mob` goes from 4 to 6 crates.

**The lint.** `deslop-please <crate>` gave these results for each shape:

| Shape | `brain` | The other crates |
|-|-|-|
| The first cut | `shallow-module`: 10 things, 23 of 45 functions | no finding |
| The selector group in `goals`, keyed random in `brain` | `shallow-module`: 8 things, 18 of 30 functions | no finding |
| The chosen shape | no finding | no finding |

The lint prints no count for a crate without a finding. The second shape shows 8 things, and
the chosen shape removes one of them, `KeyedRandom`. So `brain` shows 7 things, and the limit of
the lint is 7. The crate has no margin. A new shown thing in `brain` brings the finding back. The world read is then the next
group to examine.

**Shapes not chosen.**

- **The turn in the stage.** `goals` then holds the stage, so the pair `brain`, `brain_stage` has
  no witness. The stage also gets 19 entries.
- **The turn in `mob_view`.** `mob_control` then holds the brain trait, so the pair `mob_view`,
  `brain` has no witness.
- **The world read in `goals`.** `engine_brain` is generic over the brain, and it has `goals`
  only as a dev-dependency. With this shape `engine_brain` takes `goals` as a normal dependency.
  Each user of the engine then builds the goals of the game.
- **Keyed random stays in `brain`.** The crate keeps a tool that only `goals` reads, and the
  finding stays.
- **A crate for the selector, or a crate for keyed random.** Each has one reader and no witness.
  Each is a crate for a single helper.
- **A crate for the world read.** The stage does not name the world read, so the set of readers
  is not the set of the turn. But `goals` and `engine_brain` each hold both groups. The only
  witness is `brain_stage`, and `brain_stage` is a part of this cut. This RFD does not use a part
  as a witness. The maintainer can decide that a part is a witness. Then this cut passes, and
  `brain` gets a margin.

### falling_block: 22 entries to 13, no cut

**Problem.** `mcrs_minecraft_falling_block` is one abstraction with one user,
`vanilla_falling_block`. No part has a witness. Nine files each hold a type that one other file
takes as a parameter or returns.

The placement rule (determinations 9 and 17) moves these files:

| File | Its type | The one file that names it | Name | Moves into |
|-|-|-|-|-|
| `ground` | `Ground` | `after_move` | parameter of `Fall::after_move` | `after_move` |
| `settings` | `Settings` | `after_move` | parameter of `Fall::after_move` | `after_move` |
| `world_height` | `WorldHeight` | `after_move` | parameter of `Fall::after_move` | `after_move` |
| `landing_event` | `LandingEvent` | `landing` | result of `Landing::events` | `landing` |
| `landing_site` | `LandingSite` | `landing` | parameter of `Fall::land` | `landing` |
| `state_flags` | `StateFlags` | `falling_block_table` | result of `FallingBlockTable::flags` | `falling_block_table` |
| `concrete_table` | `ConcreteTable` | `falling_block_table` | parameter of `FallingBlockTable::new` | `falling_block_table` |
| `pack_concrete_pairs` | `PackConcretePairs` | `concrete_table` | parameter of `ConcreteTable::load` | `falling_block_table` |
| `concrete_pairs_error` | `ConcretePairsError` | `concrete_table` | result of `ConcreteTable::load` | `falling_block_table` |

- `ConcreteTable::load` moves with its type. So the two types that it names go to
  `falling_block_table.rs` too.
- These files stay: `lib`, `after_move`, `concrete_pairs`, `fall`, `falling_block_table`,
  `gravity_tags`, `landing`, `landing_outcome`, `placement`, `remains`, `start`, `target_cell`,
  `water_contact`. The count is 13.
- `landing_outcome` stays. `landing.rs` holds `LandingOutcome` only in a field of `Landing`, and
  a field is not a name.
- `gravity_tags` stays. It holds two constants and no type.
- `placement`, `remains` and `fall` stay: two files or more name their types.
- The table reads the rule per file: a file moves with its primary type, and its secondary types
  go with it. `landing_site.rs` holds three field enums of `LandingSite`, and
  `concrete_pairs_error.rs` holds the kind enum of its error. A reading per type keeps these two
  files, and the count is 15. Both readings close the crate. Open question 3 asks which reading
  applies.
- New `pub` items: 0. `lib.rs` re-exports each type at the same path.
- No test module moves. The `wide-directory` line goes.

### inventory_click: 25 entries to 20, one cut

**Problem.** The client interface and the container gesture read the drag values and nothing
else of `mcrs_minecraft_inventory_click`.

| New crate | Path | Files | Own dependency or witness | Users |
|-|-|-|-|-|
| `mcrs_minecraft_inventory_drag` (6) | `crates/rules/inventory/` | `drag_entry`, `drag_kind`, `drag_split`, `drag_stage`, `entry_preview` | Lower part. Witness `container_gesture`. | `container_gesture`, `client_gui`, `engine_inventory_click`, `inventory_click` |
| `inventory_click` stays (20) | | the other 19 files | | |

- The five files name only each other and `inventory_transaction`. `drag.rs` stays in the
  remainder.
- `container_gesture` names `DragEntry`, `DragKind`, `DragSplit`, `DragStage` and
  `EntryPreview`. Its dependencies are `container_click` and `inventory_click`. It is not in the
  list of `inventory_client`, `inventory_server` or `engine_inventory_click`, the crates that name
  the remainder.
- `client_gui` is not a witness. It is in the list of `inventory_client` and of
  `engine_inventory_click`.
- New `pub` items: 1. `DragStage::from_button` is `pub(crate)` today, and `drag_click.rs` calls
  it.
- No test module moves. `tests/it/drag.rs` names `Drag` of the remainder.
- **The remainder stays open.** 20 entries are above the limit, and the `wide-directory` line
  stays. Eight files of the click kinds read `container_click`, and the plan layer does not.
  Determination 16 rejects that line: no production crate takes the plan layer without the click
  kinds. `inventory_server` and `inventory_client` name only `ClickError` and `ClickPlayer`, but
  both are in the list of `engine_inventory_click`, which calls `request`. The remainder needs a
  new design.
- Directory: `crates/rules/inventory` goes from 9 to 10 crates.

### anvil: 31 entries to 26, two cuts

**Problem.** `worldgen_feature` and `worldgen_structure` read only the saved form of a structure
piece from `mcrs_minecraft_anvil`. `mcrs_minecraft_save` reads only the atomic file write.

| New crate | Path | Files | Own dependency or witness | Users |
|-|-|-|-|-|
| `mcrs_minecraft_structure_piece` (4) | `crates/data/storage/` | `piece`, `structure_piece_keys`, `registry_keys` | Lower part. Witnesses `worldgen_feature` and `worldgen_structure`. | `worldgen_feature`, `worldgen_structure`, `worldgen_builtin`, `region_disk`, `vanilla_worldgen`, `anvil` |
| `mcrs_atomic_file` (3) | `crates/data/storage/` | `atomic`, `force_directory` | Lower part. Witness `save`. | `save`, `region_disk`, `anvil` |
| `anvil` stays (26) | | the other files and `fixtures/` | | |

Determination 15 asks for a witness for each pair:

| Pair | Witness | Side |
|-|-|-|
| `structure_piece`, `anvil` | `worldgen_feature` | holds `structure_piece`, does not hold `anvil` |
| `mcrs_atomic_file`, `anvil` | `save` | holds `mcrs_atomic_file`, does not hold `anvil` |
| `structure_piece`, `mcrs_atomic_file` | `save` | holds `mcrs_atomic_file`, does not hold `structure_piece` |

- `piece.rs` names only `structure_piece_keys.rs` in the crate. `structures.rs` of the
  remainder names `SavedPiece`. So the remainder depends on the part.
- The crates that name the remainder are `engine_host`, `engine_columns`, `region_disk` and
  `vanilla_worldgen`. `worldgen_feature`, `worldgen_structure` and `save` are in the list of none
  of them. `save` is also in the list of none of the five users of `piece`.
- `save` names only `write_atomic`, so it drops `anvil`. `save` keeps its re-export of `write_atomic`, so `engine_shared` does not
  change. The re-exports of `write_atomic` and `force_directory` in `anvil` end.
- `mcrs_atomic_file` has no dependency of the game, so it takes the prefix `mcrs_`. It needs
  `std::fs`, so it is not `no_std`. Layers 1 and 2 allow no files on disk, so the crate goes
  beside its users in layer 4.
- The owner row of `minecraft:worldgen/structure_piece` and the list `OWN_LISTS` in
  `tools/mcrs_minecraft_update/src/owners.rs` name `structure_piece`. The list of static
  registries in `worldgen_builtin/src/add_vanilla_worldgen.rs` names the new crate.
- **The generated keys.** Determination 10 asks for a `structure_piece_key` crate for the two
  generated files. That crate has no witness today. Only `worldgen_builtin` reads the static list
  of the keys, and `worldgen_builtin` is in the list of both users of `piece`. Thus the keys stay
  in `structure_piece` in this RFD. Open question 2 asks about this.
- New `pub` items: 1. `temp_path` is `pub(crate)` today, and `record_write.rs` calls it.
  **Superseded**: `temp_path` is not public. `replace_file` takes the writer as a closure, so the
  temporary name stays private. A public name invited copies of the sequence.
- No test module of `tests/it` moves. The unit tests of `atomic.rs` move with the file.
- **The remainder stays open.** 26 entries are above the limit, and the `wide-directory` line
  stays. `region.rs` and `record_payload.rs` read `lz4-java-wrc`, but determination 16 rejects
  that line: no production crate takes the chunk record without the region file.
  `engine_columns` and `vanilla_worldgen` name only record items, but both are in the list of
  `region_disk`, which opens a `RegionFile`. `fixture.rs` and `fixtures/`
  leave `src/` under determination 19 in the design of the remainder.
- Directory: the two crates go into `crates/data/storage/` after step 3 of RFD 14. That
  directory then holds 7 crates.

### Summary

| Crate | Before | After | New crates | `wide-directory` line |
|-|-|-|-|-|
| `profile` | 16 | 15 | `skin_textures` (2) | goes |
| `mcrs_engine_muxer` | 19 | 12 | `mcrs_engine_tile_delta` (8) | goes |
| `entity_attribute` | 28 | 14 | `attribute_key` (15) | goes |
| `brain` | 25 | 8 | `mob_view` (4), `brain_stage` (14); 3 files go to `goals` (15) | goes |
| `falling_block` | 22 | 13 | none | goes |
| `inventory_click` | 25 | 20 | `inventory_drag` (6) | stays |
| `anvil` | 31 | 26 | `structure_piece` (4), `mcrs_atomic_file` (3) | stays |

The baseline loses 5 lines of `wide-directory`. Each new crate has at most 15 entries.

## Migration

Each item is one commit and one pull request. Each is a `refactor`: it moves files and changes no
behaviour. The order inside the list is free, except where an item says "after".

1. **`refactor(profile): move the skin textures into their own crate`.** After step 2 of RFD 14.
   Move `skin_textures.rs` and its test module. `profile` drops `base64` and `serde_json`, and
   takes `serde_json` as a dev-dependency. `client` takes the new crate.
2. **`refactor(muxer): move the tile delta vocabulary into its own crate`.** Move the seven files.
   Make the four items `pub`. End the re-export of `EntityId` and `TileKey`. Each user takes the
   new crate, `mcrs_minecraft_entity_key`, or both, and drops the muxer when it names no muxer
   item.
3. **`refactor(attribute): move the attribute vocabulary into the key crate`.** Move the 14 files.
   Make `AttributeMask::with` `pub`. Each user that names only key items, `physics` with its
   optional dependency included, takes `attribute_key` in place of `entity_attribute`. Change the
   owner row of the key generator. Run the generator
   and check that `attribute_keys.rs` and `registry_keys.rs` do not change.
4. **`refactor(goals): move the pig pen scene out of src`.** Move `pig_pen.rs` and
   `flat_ground.rs` to the new crate `mob_fixtures` in `tools/`. End the feature `testing`. The
   tests and the bench take the new crate.
5. **`refactor(brain): split the mob view and the stage out of the brain`.** After item 4. Move
   the 3 view files to `mob_view` and the 13 stage files to `brain_stage`. Move `selector.rs`,
   `goal_spec.rs` and `keyed_random.rs` to `goals`, and put `WorldSeed` in `world_seed.rs`. Move
   the two test modules of the stage and the two test modules of the goal tools.
6. **`refactor(falling_block): put each single-reader type into its reader`.** Apply the nine
   moves of the table. Public paths do not change.
7. **`refactor(inventory): move the drag values into their own crate`.** Move the five files. Make
   `DragStage::from_button` `pub`.
8. **`refactor(anvil): move the atomic file write into its own crate`.** After step 3 of RFD 14.
   Move the two files. Make `temp_path` `pub`. `save` and `region_disk` take the new crate.
   **Superseded**: `temp_path` stays private, because `replace_file` takes the writer as a closure.
   A public name invited copies of the sequence.
9. **`refactor(anvil): move the saved structure piece into its own crate`.** After step 3 of RFD
   14. Move `piece.rs` and the two generated files. `worldgen_feature` and `worldgen_structure`
   take the new crate in place of `anvil`. `region_disk` and `vanilla_worldgen` take `SavedPiece`
   from the new crate. Change the owner row, `OWN_LISTS` and the list of static registries. Run the generator and check that the two files do not change.

Each commit also does these edits:

- Add the new crate to `members` and to the workspace dependencies of the root `Cargo.toml`.
- Give the new crate a `description`. Run `cargo run -p xtask -- crate-map` and commit the change
  of `docs/crates.md`.
- Add the new crate to each list of `xtask/src/checks.rs` that names its source crate, and correct
  the length of each array. For example, `inventory_drag` joins `NO_STD_PACKAGES`,
  `NO_BEVY_PACKAGES`, `PROXY_FORBIDDEN` and `INVENTORY_EDGE_PREFIXES`.
- Add the new crate to each `paths` list of `.agents/rules/` that names its source crate.
- A new crate is `#![no_std]` when its source crate is.
- Remove the `wide-directory` line of the source crate when the crate closes (items 1, 2, 3, 5
  and 6).

The check of each commit:

- `ls <crate>/src | wc -l` gives the count of section "Summary" for each crate of the commit.
- For a lower part, the `cargo tree -i` list of the new crate holds its witness, and the list of
  the remainder does not hold it. For an upper part (`skin_textures`, `brain_stage`), the list of
  the remainder holds the witness, and the list of the new crate does not hold it.
- For `skin_textures`, `profile` is not in the list of `base64@0.22.1`.
- `cargo run -p xtask -- commit` passes.
- `cargo nextest run` passes for each crate of the commit and for each user that changed.

Each item moves all callers in its own pull request and leaves no old path. So no item keeps a
migration of `AGENTS.md` open.

## Options not chosen

- **The cut `engine_world`.** It needs the parts `engine_session`, `engine_entity` and
  `server_loop`. The pair `engine_session` and `server_loop` has no witness. See open question 1.
- **A cut of the click kinds from the plan layer of `inventory_click`.** Determination 16 rejects
  the own dependency `container_click`, because no crate takes the plan layer alone.
- **A cut of the region file from the chunk record of `anvil`.** Determination 16 rejects the own
  dependency `lz4-java-wrc` for the same reason.
- **`physics` as the witness of `attribute_key`.** It reads the key items only behind the feature
  `testing`, which is off in the normal tree.
- **`client_gui` as the witness of `inventory_drag`.** It is in the list of two crates that name
  the remainder.

## Open questions

1. **`engine_world`.** `server_loop` (`server_loop`, `tick_pace`, `world_placement`,
   `world_cells`) has no edge to the other files. Against the remainder it has a witness on one
   side: `engine_physics` holds the remainder and does not hold a user of `server_loop`. The count
   of 15 also needs the part `engine_session`, and determination 15 asks for a witness for this
   pair. Each crate that names `server_loop` also names `session`. Each crate that holds
   `session` is in the list of a crate that names `server_loop`. So no witness exists on either
   side. Without `engine_session` the count is 16. RFD 7 proposes another split of
   `engine_world` into three crates, and this RFD does not test it. Does `engine_world` get a new
   design, or does the placement rule close it first?
2. **The key crate of the structure piece.** Determination 10 asks for a `structure_piece_key`
   crate. It has a witness only when the registry catalog reads the key crate in place of
   `worldgen_builtin`. Do the generated keys stay in `structure_piece` until that change, or does
   the cut of `structure_piece` wait for it?
3. **The placement rule and secondary types.** Does a file move with its primary type, so that
   its secondary types go with it? The table of `falling_block` uses this reading. The letter of
   determination 17 also moves `TargetCell` into `landing.rs` (a parameter of
   `LandingSite::read`) and `WaterContact` into `after_move.rs` (a parameter of
   `Fall::after_move`). Each of these two files keeps another item, so neither move changes the
   count. Does a type stay in its own file when that file returns it?

## What would reopen this

- A witness of this RFD is in the `cargo tree -i` list of a crate that names the other part. Then
  that cut fails, and its source crate goes back to open.
- A user starts to name an item of the remainder, and the user is a witness. The cut then needs a
  new witness.
- The maintainer reads determination 17 per type. Then the count of `falling_block` is 15, and
  the crate still closes.

## Objections

The review pass of RFD 1 has not run. A second agent that did not write this RFD reads it before
the maintainer makes the determination. Its objections go here.

## References

- RFD 1: Requests for Discussion. `docs/rfd/0001-requests-for-discussion.md`.
- RFD 7: Crate map of the engine layer, section "Related splits".
  `docs/rfd/0007-engine-crate-map.md`.
- RFD 12: Split the text crate with open recursion. `docs/rfd/0012-text-crate-split.md`.
- RFD 14: The crate rule and the sub-group directories of a layer, determinations 8 to 19.
  `docs/rfd/0014-crate-rule-and-layer-groups.md`.
- `.deslop-please.allow`: the baseline of `wide-directory`.
- `xtask/src/checks.rs`: the package lists of the commit check.
- `tools/mcrs_minecraft_update/src/owners.rs`: the owner rows of the key generator.
