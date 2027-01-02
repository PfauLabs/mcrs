# RFD 37: Cut the world, entity and player crates of the engine

- Authors: andreypfau
- State: prediscussion
- Labels: crate, engine, inventory

This RFD gives the design that closes nine `wide-directory` findings: six crates of
`crates/engine`, two crates of `crates/vanilla/player` and one crate of `crates/rules/inventory`.
Eight crates get a cut with a witness. One crate closes by placement and one move to an owner.
The cut of `inventory_server` uses the profile "Anti-cheat", which this RFD adds to the closed
table of RFD 26. Read this RFD before you split one of the nine crates, move one of their
files, or add a file to one of the new crates.

This RFD holds no code. Names in this RFD drop the prefix `mcrs_minecraft_`.

**Superseded in part**: the body grid and its files, such as `body_grid_owner.rs` and `GridSlot`,
no longer exist. See [RFD 58](0058-entity-physics-pass.md), "The push neighbours".

## Problem

The baseline `.deslop-please.allow` holds a line for each of these `src/` directories. The limit
of RFD 14 is 15 entries.

| Crate | Directory | Entries | Files in the tree |
|---|---|---|---|
| `engine_player` | `crates/engine/player` | 40 | 40 |
| `inventory_server` | `crates/engine/player` | 32 | 32 |
| `vanilla_inventory` | `crates/vanilla/player` | 30 | 30 |
| `engine_columns` | `crates/engine/world` | 29 | 29 |
| `engine_world` | `crates/engine/world` | 23 | 58, in the directories `aoi`, `entity`, `session`, `world` |
| `engine_entity_motion` | `crates/engine/entity` | 23 | 23 |
| `engine_physics` | `crates/engine/entity` | 20 | 20 |
| `inventory_click` | `crates/rules/inventory` | 20 | 20 |
| `vanilla_item_entity` | `crates/vanilla/player` | 19 | 19 |

`engine_item` is not in this RFD. RFD 30 owns it.

`engine_world` passes the limit only by its `src/`. Its 58 files hide behind four module
directories. RFD 26 refuses a submodule directory as a way to lower a count. Thus this RFD
designs `engine_world` against its 58 files.

## What is known

The author read the facts at commit `a8f72dfd5`. Each `cargo tree` and `cargo metadata` command
ran with `CARGO_BUILD_RUSTC_WRAPPER=` and `CARGO_BUILD_RUSTC_WORKSPACE_WRAPPER=` in the
environment. No command compiled code.

### The users

The command is `cargo tree -i <crate> -e normal --prefix none --workspace | cut -d' ' -f1 | sort -u`.
The count holds production crates, tools and examples. The stand-alone tree is the command of
RFD 26.

| Crate | Crates above it | Crates that name it in `src/` | Stand-alone tree |
|---|---|---|---|
| `engine_world` | 46 | 38 | 213 crates |
| `engine_columns` | 31 | 7: `engine_block`, `engine_host`, `engine_player`, `engine_server`, `vanilla_light`, `vanilla_respawn`, `vanilla_worldgen` | 351 |
| `engine_player` | 28 | 21 | 359 |
| `engine_entity_motion` | 21 | 12 | 93 |
| `engine_physics` | 17 | 11 | 240 |
| `inventory_click` | 14 | 3: `engine_inventory_click`, `inventory_client`, `inventory_server` | 6 |
| `vanilla_item_entity` | 8 | 5: `server`, `vanilla_command`, `vanilla_death`, `vanilla_falling_block`, `vanilla_inventory` | 373 |
| `vanilla_inventory` | 4 | 2: `server`, the example `inventory_minigame` | 378 |
| `inventory_server` | 3 | 1: `server` | 370 |

### The method

The witness test of RFD 14 reads items before a cut. The author made one graph for the nine
crates together.

- A node is a workspace crate, or one part of a proposed cut.
- A crate has an edge to a part when a file of its `src/`, outside test code, names an item of a
  file of the part. The path goes through the `pub use` lines and the `pub mod` lines.
- A part has an edge to a part when one of its files names an item of a file of the other part.
- The other edges are the normal dependencies of `cargo metadata`.
- A crate holds a part when the part is in the closure of its edges.

With no cut, the graph gives the same list as the command above for each of the nine crates.
A witness of a pair is a production crate that holds one part and not the other part. A part of
another crate of this RFD can be a witness only after its own step. Section "The witnesses"
uses only crates that exist today, except where it says so.

### What a witness holds today through each crate

The command is the stand-alone tree of the witness, and the same tree with
`--prune <crate>`. The difference is the upper limit of what leaves the witness.

| Witness | Crate | Tree | Crates that it holds only through the crate |
|---|---|---|---|
| `client_world` | `engine_world` | 395 | `simulation`, `flume`, `futures-sink`, `mcrs_engine_cell`, `mcrs_engine_link` |
| `player_holders` | `engine_world` | 224 | `bevy_asset`, `bevy_time`, `bevy_diagnostic`, `flume`, `blake3`, the `async-*` crates and more |
| `engine_damage` | `engine_world` | 224 | the same set, and `bevy_math` |
| `engine_brain` | `engine_player` | 370 | the crates of the login path: `asn1-rs`, `hmac`, `idna`, `base64` and more |
| `vanilla_swing` | `engine_player` | 361 | `engine_columns`, `anvil`, `lz4_flex`, `mcrs_engine_store`, `game_registries` and more |
| `vanilla_light` | `engine_columns` | 357 | the crates of the login path, and `bitfield-struct` |
| `engine_brain` | `engine_physics` | 370 | `collision_table` |
| `engine_mob_attributes` | `engine_entity_motion` | 366 | no crate other than `engine_entity_motion`, by `--prune`; the built cut of section "`engine_physics` and `engine_entity_motion`" gives three more |
| `vanilla_death` | `vanilla_item_entity` | 378 | `engine_entity_motion_replication`, `engine_mob_attributes` |

### Other facts

- **Open pull requests.** #1205 changes `brain_state.rs` and `mob_ai.rs` of `engine_brain`.
  `mob_ai.rs` imports `MobIntent`, `MotionId` and `MotionState` from `engine_entity_motion`. No
  other open pull request touches a crate of this RFD.
- **The generator.** `tools/mcrs_minecraft_update/src/owners.rs` names none of the nine crates.
- **`xtask`.** `checks.rs` names `inventory_server` and `vanilla_inventory`: the inventory
  gameplay must not depend on the packet edge. `keys.rs` names the manifest of `engine_world`.
- **The rules.** `.agents/rules/memory.md` and `.agents/rules/simulation.md` name paths of
  `engine_world` and `engine_entity_motion`.
- **The profiles.** RFD 2 names a lobby and an anti-cheat as users. The closed table of RFD 26
  and `crates/profiles.json` held no row for them. Section "`inventory_server`" adds the row of
  the anti-cheat. The lobby gets no row: no text gives a cost that it refuses.
- **The lint `shallow-module`.** The author did not run the lint on a scratch copy of the new
  crates. The result is a check of each step.

## Proposal

### The reading of determination 22 of RFD 14

Determination 22 moves a function that exactly one file of its crate calls into that file. This
RFD reads it as RFD 27 does, with one more limit.

- A function that `lib.rs` exports is the primary item of its file. It stays.
- A system or an observer that only a plugin file registers is not called by that file. The
  schedule runs it. It is the primary item of its file, and it stays.
- A crate-private function that one file calls moves into that file.

The second line keeps 13 files of `inventory_server` apart. It lowers no count.

### `engine_world`: seven crates and the remainder

`engine_world` is the hub: 46 crates are above it. The client holds the column storage of the
server because the transform of an entity lives in this crate. The cut has eight parts.

| Crate | Directory | Files of today | Entries |
|---|---|---|---|
| `engine_entity` | `crates/engine/entity` | `entity/physics`, `entity/player/mod` | 3 |
| `engine_tick` | `crates/engine/world` | `tick`, `tick_pace`, `game_pause`, `pause_request`, `birth_clock` | 6 |
| `engine_dimension` | `crates/engine/world` | `world/dimension`, `world/dimension_list`, `world/world_save`, `world/channels`, `world/sub_app`, `world_seed`, `game_rules`, `entity_births`, `entity_ids` | 10 |
| `engine_session` | `crates/engine/world` | `session/sessions`, `entity/player/chunk_view`, `aoi/column_distance`, `aoi/tracker` | 5 |
| `engine_section` | `crates/engine/world` | the 12 files of `world/storage`, and `palette` | 14 |
| `engine_block_update` | `crates/engine/world` | `voxel_update`, `block_update`, `block_drops` | 4 |
| `engine_column_lifecycle` | `crates/engine/world` | the 6 files of `world/lifecycle`, `world/light_gate`, `owned_columns`, `loading_rings` | 10 |
| `engine_world` (remainder) | `crates/engine/world` | `world/dimension_builders`, `world/dimension_bundle`, `world/dimension_plugin`, `server_loop`, `world_placement`, `world_cells` | 7 |

The entries include `lib.rs`. Each crate has flat files. The seven `mod.rs` files end.

The edges, from the graph:

| Crate | Depends on |
|---|---|
| `engine_entity`, `engine_tick`, `engine_session` | no part |
| `engine_dimension` | `engine_tick` |
| `engine_section` | `engine_dimension`, `engine_tick` |
| `engine_block_update` | `engine_section` |
| `engine_column_lifecycle` | `engine_section`, `engine_dimension`, `engine_entity`, `engine_tick` |
| `engine_world` | `engine_column_lifecycle`, `engine_section`, `engine_dimension`, `engine_tick` |

What each crate is:

- **`engine_entity`.** The components that the server and the client both hold for an entity:
  `Transform`, `Rotation`, `Velocity`, `Player`, and the message `ChangeDimensionRequest`. Its
  dependencies are `bevy_ecs`, `bevy_derive`, `bevy_math`, `core`, `dimension_key`, `resource`.
  Determination 24 of RFD 14 allows this small crate: 26 production crates hold it without
  the remainder.
  **Superseded in part**: `Transform`, `Rotation`, `Velocity`, `FallDistance` and `BodyRotation`
  live in `motion_state`, so that a rules crate reads them without the engine.
  The dependency list above is superseded too. `engine_entity` now depends on `bevy_ecs` and
  `entity_kind`. It holds `Player`, `Riding` and `Passengers`. The event `EntityTeleported`
  lives in `engine_player_state`, with `EntityTeleportRequest` and `EntityTeleportChange`.
  The message for a move to another dimension is superseded: a travel uses
  `EntityTeleportRequest`. The message `RespawnDepartureRequest` is superseded too: the
  departure of a respawn is an order in `DepartureRequests` of `engine_player_state`. The message
  `EnterLevel` lives in the same crate, because a teleport takes over an entry that waits.
- **`engine_tick`.** The tick sets, the tick pace, the game pause and the birth clock.
- **`engine_dimension`.** The facts of one dimension that a system reads: the dimension
  components, the list of dimensions, the seed, the game rules, the entity ids and births, and
  the labels and queues of the sub-app.
- **`engine_session`.** The session of a player, its chunk view and the area of interest.
- **`engine_section`.** The storage of sections and columns, and the world views.
- **`engine_block_update`.** The block set request, the voxel update and the block drops. It
  has a dependency of its own: `item_stack`, for the message `BlockDropsRolled`.
- **`engine_column_lifecycle`.** The loading, the tickets, the simulation area, the light gate
  and the trace of a column.
- **`engine_world`.** The assembly: the dimension plugin, bundle and builders, and the server
  loop.

No type moves between files in this cut. A file changes only its `use` lines.

### `engine_columns`: the streams above the store

Placement comes first.

| File | Lines | Goes to | Rule of RFD 14 |
|---|---|---|---|
| `heightmap_tests.rs` | 577 | `tests/it/heightmap.rs` | 19 |
| `block_entity_packet.rs` | 16 | `column_packet.rs` | 22: only `column_packet.rs` calls `packet_entry`, and no crate names it |
| `cold_light_edit.rs` | 17 | `column_production.rs` | 9 |
| `column_store_mail.rs` | 21 | `column_store.rs` | 9 |
| `column_ticks.rs` | 20 | `stored_columns_landing.rs` | 9 |
| `wanted_column.rs` | 50 | `column_production.rs` | 9 |
| `foreign_views.rs` | 27 | `advance_production.rs` | 9 |
| `column_ticks_ask.rs` | 19 | `cold_columns.rs` | 9 and 17 |
| `column_ticks_answer.rs` | 12 | `cold_columns.rs` | 9 and 17 |

Each type of rule 9 is a parameter or a result of a function of its one namer. The systems of
`cold_columns.rs` take the two tick messages as parameters. The plugin file names them only in
a body, and determination 17 does not count a body. The crate then has 20 entries.

The function `client_heightmaps` of `heightmap.rs` has one caller, `column_packet.rs`.
Determination 22 moves it into that file. The test of that function moves with it.

The cut makes one new crate, `engine_column_streams`, in `crates/engine/world`. It holds the
stream of a column to the clients: `column_streams`, `column_packet`, `light_codec`,
`held_light`, `hot_ticket`. It has 6 entries. It depends on `engine_columns`.
`engine_columns` keeps the store, the production and its driver `advance_production`, the
store plugin, the cold and stored columns, the column light, the heightmap and the tick
exchange. It has 15 entries.

The witness is `vanilla_light`. It names `ColdLightEdit`, `ColumnLight`, `LitSection`,
`ColdStageLandSet`, `ColumnProduction` and `update_column_heightmaps`. Each is an item of the
remainder. It names no item of the streams. Its stand-alone tree has 368 crates. The tree holds
`engine_columns` and does not hold `engine_column_streams`. The upper part adds no dependency
of its own, and determination 13 of RFD 14 lets such a part pass.

#### The rules of the cut line

1. **Each crate registers its own systems.** `ColumnStorePlugin` stays in `engine_columns` and
   registers the systems of the store, the production and the cold columns.
   `ColumnStreamPlugin` is in `engine_column_streams`. It registers the stream systems, the two
   hot ticket observers and `track_hot_tickets`. The dimension builder of `engine_host` adds
   both plugins, as it does today.
2. **The driver of the production stays with the production.** The driver is
   `advance_production`, a chain of five systems. They call nine crate-private methods of
   `ColumnProduction` and two of `ColumnStoreLink`. Its four
   tests read five more crate-private items of the store. It stays in `engine_columns`.
3. **The production reads the streams through one trait.** `advance_production` must know if
   the clients hold a column. That fact belongs to `ColumnStreams`. The remainder owns the
   trait `HeldColumns` with the one method `holds`, and the empty host `NoHeldColumns`. Both
   are in `advance_production.rs`, their one namer. The chain comes from
   `advance_production<H: HeldColumns>`, and the plugin is `ColumnStorePlugin<H>`.
   `ColumnStreams` implements the trait, and `engine_host` adds
   `ColumnStorePlugin::<ColumnStreams>`. A host that takes `engine_columns` without the streams
   adds `ColumnStorePlugin::<NoHeldColumns>`. This is the shape that `AGENTS.md` gives for a read of
   the world. The call stays at the same place of the chain, so the behaviour does not change.
   Each host also inserts the resource `WallClock` and updates it before each tick. The plugin
   needs real time to select when it reads an unreadable column again.
4. **The order goes through two sets of the remainder.** `ColumnStreamSet` moves into
   `column_store_plugin.rs`, and that plugin configures it. The new set `ColumnProductionSet`
   holds the five systems of `advance_production`. `ColumnStreamPlugin` puts
   `report_player_views` before that set and `land_viewed_columns` after it. No system becomes public for an order.
5. **A test of the streams drives the store through its public side.** The two tests of
   `column_streams.rs` stay unit tests of the upper crate, because they read private state of
   `ColumnStreams`. They add `ColumnStorePlugin` to an `App` and run `FixedUpdate`. They read
   the asks of the store with `take_sent` and `take_generation_asks`. They read the production
   with `is_idle`, `has_dropped`, `release_dropped` and `take_viewed`. The first test becomes a
   table of three columns, one world for each column. No assertion is lost, and no item becomes
   public for a test.

The author made this layout in a work tree at commit `5d4515045`. Each of the two changed tests
fails when the rule that it guards is broken: a failed neighbour that is fetched again, a
stream that does not ask the production, and a stream that does not queue a dropped column. The tests of the two crates
and of `engine_player`, `engine_host`, `engine_block`, `vanilla_light`, `vanilla_worldgen`,
`vanilla_respawn` and `server` pass. The ECS lint driver reports nothing on the two crates,
`engine_host` and `engine_player`. Without its `expect`, the generic `advance_production` gets
the finding `mcrs::alloc_in_tick`, so the driver reads a generic system. `deslop-please` removes
the line of `engine_columns` and adds no finding.

#### Why the first plan did not fit

The first plan moved `column_store_plugin.rs` and `advance_production.rs` into the upper crate.
An implementer did that step and stopped. The plan had three defects.

- The plugin was in the upper crate, and 12 of its systems stayed in the remainder. The ECS
  lint driver does not check a system that one crate defines and another crate registers. Five
  `expect` lines of the remainder stopped. A design must not depend on that blind spot. Step 5
  of this RFD already gives the rule: `engine_mob` got its own plugin.
- `advance_production` and the two tests of `column_streams.rs` read crate-private items of
  the store and the production. The move made 12 methods and the type `Lights` public, and
  the tests needed five more readers of the store and one `cfg(test)` helper. An item must not
  become public for a test.
- The 12 systems and their three run conditions became public only for the plugin. The public
  set of the remainder was much larger than the table of this RFD.

### `engine_player`: the state, the swing, the flow, and the replication above them

The text of 2026-12-09 for this crate did not fit, and the text below replaces it. Step 8
stopped before a change. Section "Why the first plan of `engine_player` did not fit" gives the
four gaps. The cut has four parts now, and step 10 changes with step 8.

RFD 7 names the two jobs of this crate and the cycle between them. The cycle is one type.
`consume_inbound_player_spawn.rs` inserts the marker `AnnounceJoin`, and
`publish_player_tiles.rs` defines it. The marker moves to `consume_inbound_player_spawn.rs`,
the file that inserts it. After that move no file of the flow names a replication file.

Placement: `player_bundle.rs` (22 lines) goes into `consume_inbound_player_spawn.rs`
(determination 21: a type with derives only, in its one holder). `persistence_fixture.rs` leaves
`src/` (determination 19). Rule 5 gives its new places. The crate then has 38 entries.

| Crate | Files | Entries |
|---|---|---|
| `engine_player_state` | `client_info`, `client_on_ground`, `game_mode`, `loaded_client`, `network_id`, `own_attributes_set`, `player_dimensions`, `player_sprinting`, `player_state`, `respawn_packet`, `saved_transform`, `shift_key`, `teleport` | 14 |
| `engine_player_swing` | `swing` | 2 |
| `engine_player_flow` | `carried_attributes`, `cell_crossing`, `client_view_distance`, `consume_inbound_player_spawn`, `departure`, `dimension_change`, `enter_level_packets`, `max_health`, `minecraft_entity`, `op_level`, `persistence`, `player_dimension_change`, `player_flow_plugin`, `player_order` | 15 |
| `engine_player` (remainder) | `despawn_inbound_player`, `dim_player_plugin`, `drain_player_despawn`, `movement`, `player_attributes_plugin`, `player_signal`, `player_tracker`, `pose_systems`, `publish_player_swings`, `publish_player_tiles`, `publish_pose`, `send_own_attributes` | 13 |

The entries include `lib.rs`. The three new crates go to `crates/engine/player`. The swing
depends on the state. The flow depends on the swing and the state. The remainder depends on the
three. Three files are new: `own_attributes_set.rs`, `player_flow_plugin.rs` and
`publish_player_swings.rs`. `saved_transform.rs` is the file `transform_serde.rs` with a new
name.

- **`engine_player_state`.** The facts of a player that a crate reads without the flow: the
  loaded client, the client facts, the input flags, the game mode, the teleport state, the body
  and the player file state, each with the plugin that keeps it. It also holds the teleport request
  of a player and a mob, and the departure requests.
- **`engine_player_swing`.** The swing of a player: the request, the cooldown and the plugin.
  Determination 24 of RFD 14 allows this small crate. It holds one abstraction of 223 lines
  without its tests, and five crates share it: `vanilla_swing`, `vanilla_inventory`, `vanilla_block_place`, the
  flow and the remainder.
- **`engine_player_flow`.** How a player enters, leaves and changes a dimension, with the saved
  snapshot that the transfer carries. The persistence stays with the flow: `departure.rs` and
  `consume_inbound_player_spawn.rs` call seven functions of `persistence.rs`, and no crate
  holds the persistence without the flow.
- **`engine_player`.** The dimension plugin, the movement, and the replication of a player.

#### The measurements of this text

The author measured at commit `87c2bd356`, with the method of section "The method". The graph
has one node for each of the four parts. No command compiled code, and the author built no part
of this cut.

- Only files of the flow name the items of `op_level.rs` and `minecraft_entity.rs`. Only
  `persistence.rs`, `swing.rs` and `player_bundle.rs` name the items of `player_state.rs`. Only
  `dim_player_plugin.rs` names `PoseSystems`. No file of the crate names the items of
  `player_dimensions.rs` and `respawn_packet.rs`.
- The flow of the first plan has 13 files. With `op_level.rs`, `minecraft_entity.rs` and
  `player_state.rs` at their readers, a plugin file and `lib.rs`, it has 18 entries.
- With the swing as a crate, `swing.rs` leaves the flow, and `player_state.rs` has a reader
  below the flow: 16 entries. `respawn_packet.rs` goes to the state crate by rule 3: 15 entries.
- The stand-alone tree of `engine_player` has 341 crates. The dependencies of the state crate
  give a tree of 315 crates, and the swing adds one crate, `mcrs_minecraft_swing`.
- `engine_brain` (356 crates) loses 19 crates when it takes only the state. The list holds
  `engine_columns`, `engine_column_streams`, `engine_column_lifecycle`, `anvil`, `lz4_flex`,
  `mcrs_engine_store` and `flume`. `inventory_server` (353) loses 25.
- `vanilla_swing` (344) and `vanilla_inventory` (351) each lose 24 crates when they take the
  state and the swing without the flow.
- With `OwnAttributesSet` in the state crate, four more crates hold only the state:
  `engine_mob_attributes` (loses 24), `engine_entity_motion_replication` (23),
  `vanilla_attributes` (24) and `vanilla_item_entity` (17).
- `engine_channel` names `Departure`, `OrderedPlayer` and `PlayerTransfer`. It holds the flow
  and no item of the remainder.
- The reader table of the author follows paths of items. The author also read the fields and
  the methods that cross a new boundary. The fields of `SwingPlayer`, `PlayerFileState` and
  `PendingTeleport` and the methods of `TeleportState` are public today. `SwingPlayer` is
  `non_exhaustive`, and only `swing.rs` builds it. The one private field that crosses is that
  of `SavedTransform`.
- Eight crates of `crates/data` have `lib.rs` and one more file, and `.deslop-please.allow`
  holds no line of `shallow-module`. The lint result of the swing crate itself is not measured.
- The feature `telemetry-tracy` has two users, `drain_player_despawn.rs` and
  `publish_player_tiles.rs`. Both stay in the remainder, so the feature stays on
  `engine_player`.
- No open pull request touches `engine_player`, `engine_cells`, `engine_player_death` or
  `vanilla_inventory_persistence`.

#### The rules of the cut line

1. **Each crate registers its own systems.** The ECS lint driver does not check a system that
   one crate defines and another crate registers. The file of a state component holds the
   plugin that keeps the component, as `loaded_client.rs` and `client_info.rs` do today.
   - `PlayerSprintingPlugin` is new, in `player_sprinting.rs`. It makes `Player` require
     `PlayerSprinting`, and it adds the observer `handle_player_command`.
   - `ShiftKeyPlugin` is new, in `shift_key.rs`. It makes `Player` require `ShiftKey`, and it
     adds the observers `handle_player_input` and `handle_interact`.
   - `GameModePlugin` adds the system `send_game_mode` to `Update`.
   - `DimPlayerPlugin` adds the two new plugins where it has the same lines today. An
     observer has no order, so the behaviour does not change. No observer and no system of the
     state crate becomes public.
2. **An order between two crates goes through a set.** The lowest crate that orders against a
   set owns its type. No system becomes public for an order.
   - `GameModeSendSet` is new, in `game_mode.rs`. `GameModePlugin` puts `send_game_mode` into
     the set, after `AnnounceOpLevel`. Today a chain puts
     `send_game_mode` after the three systems of `AnnounceOpLevel`, and no other crate adds a
     system to that set. Thus the order after the set gives the same edges.
   - `DimPlayerPlugin` puts `despawn_inbound_player` after `GameModeSendSet`. This replaces
     the order after the system `send_game_mode`.
   - `OwnAttributesSet` moves from `send_own_attributes.rs` to the new file
     `own_attributes_set.rs` of the state crate. `engine_mob_attributes` names no other item
     of `engine_player`. `DimPlayerPlugin` still puts `send_own_attributes` into the set.
   - `PoseSystems` stays in the remainder. Each crate that orders against it holds the
     remainder: `engine_player_death` and `server`.
   - The test `a_despawn_is_handled_after_a_spawn_drained_in_the_same_tick` stays in
     `dim_player_plugin.rs`, because that file sees each crate. It becomes one test over a
     table. A row is an order that must fail to build: the despawn before
     `InboundPlayerSpawnSet`, `GameModeSendSet` before `AnnounceOpLevel`, and the despawn
     before `GameModeSendSet`. The last two rows guard the two orders that now cross a crate.
3. **An item goes to the crate of its readers.** A file goes to the state crate in three cases:
   a file of the swing or of the remainder reads it, a file of the state crate reads it, or no
   file of the four parts reads it. A line of `dim_player_plugin.rs` that only registers a
   system does not count, because rule 1 moves that line.
   - `op_level.rs`, `minecraft_entity.rs` and `max_health.rs` stay with the flow. Thus
     `AnnouncedOpLevel`, `op_level_packet` and `EntityBundle` stay crate-private, and the
     systems `refresh_op_levels` and `send_op_level` stay beside
     `consume_inbound_player_spawn`, which their chain names.
   - `player_state.rs` goes to the state crate, because `swing.rs` reads `PlayerFileState`.
   - No file of the four parts reads `player_dimensions.rs` and `respawn_packet.rs`. They go
     to the lowest crate that builds them, so a user pays for no part above it.
4. **The hand-over of a player waits for the write of its file.** Today `engine_cells` calls
   `flush_player_saves` after `depart_players` and `cross_players`, when one of them gave a
   player. A host that does not make this call lets a late write replace the file of a player
   that is in another world. The wait moves into the two functions. Each of them calls
   `flush_player_saves` when it added a departure or a crossing.
   - `flush_player_saves` becomes crate-private. `engine_cells` is its one caller outside the
     crate, and `take_output` loses the call and its condition.
   - The behaviour is the same. `take_output` makes a new output for each call, so the two
     conditions are the same. Between the two calls `take_cell_mail` queues no write of a
     player file. A flush of an idle queue changes no state.
   - The test `a_departing_player_waits_for_the_running_write_of_its_file` moves from
     `dim_tick.rs` of `engine_cells` to the test module of `persistence.rs`. Only that module
     can build a queue with a blocked writer, because the field is private. The helper
     `app_with_running_writes` already does it with a struct literal. The test calls
     `depart_players` and asserts that the write finished first. It fails when
     `depart_players` does not wait.
   - `PlayerSaveQueue::gated` ends. The feature `test-support` of `engine_player` ends, and
     `engine_cells` drops it from its manifest.
   - `BackgroundWriter::running` stays behind the feature `test-support` of `engine_shared`.
     That gate is a job for `engine_shared`. This step does not add a use of it: the tests of
     `persistence.rs` use it today.
5. **A fixture does not depend on the crate that it tests.** A fixtures crate that names
   `PlayerPersistencePlugin` makes a cycle with the unit tests of `engine_player`. A test that
   reads a crate-private item cannot leave `src/`: `CarriedPlayer::take`, `cross` and
   `autosave_players` are such items. Thus the fixture splits along its dependency.
   - `temp_world_dir` and `test_profile` need only `std`, `engine_shared` and `protocol`. They
     go to the new crate `tools/fixtures/mcrs_minecraft_player_file_fixtures`. It has 3
     entries and no dependency on a crate of this cut.
   - Two crates share it in this step: `engine_player` and `vanilla_inventory_persistence`.
     The file `tests/it/player_item_file.rs` of the second crate holds a copy of each function
     with the same profile id. Step 8 changes the imports of that file, so it removes the two
     copies. `tests/it/saved_health.rs` of `engine_player_death` makes the same directory by
     hand. Step 10 changes its imports, and the file then takes `temp_world_dir`.
   - `Marker` and `persistence_test_app` name the plugin. They go into the test module of
     `persistence.rs`, their one user after this step. The tests of `departure.rs` do not read
     `Marker`. Their module builds its app from `PlayerPersistencePlugin` and `WorldSave`.
   - Determination 19 of RFD 14 sends a fixture of one crate to `tests/`. The first half of
     this rule shows why it cannot apply to these unit tests. The second half of the
     determination applies: a shared fixture goes to a fixtures crate.
6. **The saved form of a transform has its own name.** `transform_serde::Pose` becomes public,
   because `persistence.rs` reads it from the state crate. Its name is the name of
   `mcrs_minecraft_pose::Pose`, and `player_dimensions.rs` of the same crate uses that type.
   The type becomes `SavedTransform`, with the public fields `pos` and `rotation`. The file
   becomes `saved_transform.rs`, after its primary item, and the two `serde(with)` attributes
   of `teleport.rs` name the new module.

Step 8 and step 10 each add their new crates to the member list of the root `Cargo.toml` and
to `docs/crates.md`. Step 8 adds the fixtures crate to both. Each step changes the `sources`
of the pages that section "The texts that change" lists for `engine_player`, for the files
that the step moves.

#### Step 10: the swing and the flow

The author did not build this step. The rules above apply to it.

- **The swing.** `swing.rs` reads only the state: `PlayerFileState`.
  `PlayerSwingPlugin` already registers the start of a swing, now the observer `start_swing`. The replication of a swing
  belongs to the remainder: only `player_tracker.rs` names `publish_player_swings` and
  `has_pending_player_swings`. The two functions move to the new file
  `publish_player_swings.rs` of the remainder, and `PlayerTrackerPlugin` registers them as it
  does today. `PendingPlayerSwings` becomes public with the methods `is_empty` and `drain`.
  `PlayerTrackerPlugin` still adds the resource: without the replication no system drains
  the queue. **Superseded** by section 9 of [RFD 84](0084-memory-of-idle-players.md):
  `PlayerSwingBroadcastPlugin` adds the start, the queue and the replication of a swing.
- **The flow.** `PlayerFlowPlugin` is new, in `player_flow_plugin.rs`. It registers each system
  and each observer of the flow that `DimPlayerPlugin` registers today, with the same order:
  the join chain with the two op level systems in `AnnounceOpLevel`,
  `on_client_view_distance`, `receive_transfers`,
  `obey_orders`, and the two save systems. It adds the messages and the resources that these
  systems read. `DimPlayerPlugin` adds `PlayerFlowPlugin`, `PlayerSwingPlugin` and the plugins
  of the state crate.
- **The sets.** `InboundPlayerDespawnSet` moves from `despawn_inbound_player.rs` to
  `player_flow_plugin.rs`. `vanilla_inventory_persistence` orders against it and names no
  other item of the remainder. `PlayerFlowPlugin` chains its two members after
  `InboundPlayerSpawnSet`. `DimPlayerPlugin` puts `despawn_inbound_player` after
  `InboundPlayerSpawnSet`, after each member of `InboundPlayerDespawnSet` and after
  `GameModeSendSet`. The table of the order test names `InboundPlayerSpawnSet`, not the system.
- **The tests.** A test of `swing.rs` that adds `PlayerTrackerPlugin` or calls `player_order`
  moves to `tests/it` of `engine_player`, the crate that sees the swing, the flow and the
  tracker. A test that reads only items of `swing.rs` stays. The tests of `persistence.rs`,
  `departure.rs` and `cell_crossing.rs` stay unit tests of the flow.
- **The stop conditions.** The implementer stops and reports when a test that must move reads
  a crate-private item of the swing or of the flow, when a system of the flow needs an order
  against a system of the remainder that no set gives, or when `deslop-please` reports
  `shallow-module` on the swing crate. This RFD then gets a new text for the step.

#### Why the first plan of `engine_player` did not fit

- `DimPlayerPlugin` stayed in the remainder and registered three observers and three systems
  of files of the state crate. The state crate had 15 entries and no room for a plugin file.
- The fixtures crate named `PlayerPersistencePlugin`, and the unit tests of three files of
  `engine_player` use the fixture. That is a cycle of dev-dependencies.
- The plan ended the feature `test-support` and gave `PlayerSaveQueue::gated` no home. A test
  of another crate called it, and it builds a private field.
- `transform_serde::Pose` became public with the name of a type of another crate.
- The state crate held `op_level.rs`, `minecraft_entity.rs` and `pose_systems.rs`, which no
  crate reads without the flow or the remainder. `AnnouncedOpLevel`, `op_level_packet` and
  `EntityBundle` became public only for the flow, and the order of the op level systems after
  the join crossed a crate.
- The witness of the flow against the remainder was `vanilla_swing`, which names only
  `swing.rs`. The cut that this witness shows is the swing.

### `engine_physics` and `engine_entity_motion`: the components below the pass

Each crate gets the shape of the plugin rule of RFD 26: the components and resources that other
crates read are the lower part, and the systems and the plugin are the upper part.

**`engine_physics`.** The new crate `engine_mob` in `crates/engine/entity` holds `mobs`,
`mob_swing`, `entity_index`, `mob_publish`, `mob_changes`, `entity_writes`, `mob_spawn_request`,
`physics_tables`. It has 9 entries. It is the mob as other crates read it. `engine_physics`
keeps the two plugins, the crowd hits, the mob spawn with its four helper files, the swing of a
mob and the despawn. It has 12 entries. The cut needs no placement.

**`engine_entity_motion`.** The text of 2026-12-09 for this crate did not fit, and the text
below replaces it. Step 6 stopped before a change, for four causes.

- The set `MotionPass` stayed in the pass crate. `engine_mob` and `engine_damage` order systems
  against that set, and `engine_mob_attributes` names both crates. The witness thus held the
  pass.
- `movers.rs` holds a system and a run condition. The pass plugin registers them. The state
  crate had no plugin, and a system that another crate registers is not in the range of the
  ECS lints.
- The state crate held `regrids`, `tile_edits`, `expired`, `crowd_candidates` and
  `stirred_tiles`. The pass writes the queues of these files. Thus the edits of the body grid
  and each queue of a worker thread became public items of a layer 5 crate. (Superseded by
  RFD 58: `stirred_tiles` is gone.)
- The pass writes the field of `GridSlot` and the field `stepped_at` of `StepOutcome`. The table
  of the public items did not list them.

The cause of the four is one rule of the first text: a resource that another crate reads is
state. The rule of this text is: the state crate holds an item only when a crate other than the
driver of the pass names it. The drivers are `engine_physics` and `client_entity`. They call
`MotionStep::run`, and they hold the pass by design.

The new crate `engine_entity_motion_state` in `crates/engine/entity` holds `motion_state`,
`motion_id`, `motion_kind`, `motion_hold`, `mob_intent`, `step_outcome`, `grid_slot`, `movers`
and `motion_pass`. It has 10 entries. It holds no system, no observer, no hook and no plugin. It
is `#![no_std]` with `alloc`. Its dependencies are `bevy_ecs`, `glam`, `collision_query`,
`entity_key`, `entity_tick` and `motion_state`.

- `motion_pass.rs` holds the four sets `MotionPass`, `MotionRelease`, `MotionSteps` and
  `MotionEffects`. A set is a name that crates order against. It lives in the lowest crate that
  its users share. The pass plugin still configures the order of the sets.
- `Movers` is the sorted list of the entities that moved in the tick. It has the reader
  `entities` and the writer `replace`. `replace` keeps the order invariant. The queues of the worker threads are a crate-private resource of the pass. The
  system drains each queue in place, so a queue keeps its capacity.
- `GridSlot` loses its remove hook, because the hook writes `Regrids`. The pass plugin adds an
  observer of the removal of `GridSlot` with the same effect. The observer lives in
  `regrids.rs`.
- `GridSlot` gets a public field and loses the method `row`. The field `stepped_at` of
  `StepOutcome` becomes public. The other motion components already have public fields.

`engine_entity_motion` keeps the pass: `motion_step`, `motion_pass_plugin`, `body_grid_owner`,
`collect_movers`, `collect_step_effects`, `living_flags`, `regrids`, `tile_edits`, `expired`,
`crowd_candidates` and `stirred_tiles`. It has 12 entries. `collect_movers.rs` is new. It holds
the queues of the movers, the system that calls `Movers::replace`, and its run condition. Each
item that was crate-private stays crate-private. (Superseded by RFD 58: `stirred_tiles` is gone,
and `rest_wake` wakes the resting entities.)

One pass of determination 9 of RFD 14 over the pass crate, with the count of determination 17,
gives four files. The step places each of them, because the rule applies to each crate.

| File | Lines | Type | The one file that names it | Rule |
|---|---|---|---|---|
| `crowding.rs` | 7 | `Crowding` | `motion_step.rs`, a parameter of `MotionStep::run` | determination 9 |
| `expiry_cause.rs` | 5 | `ExpiryCause` | `expired.rs`, a field of `Expiry` | determination 21 |
| `part_work.rs` | 102 | `PartWork` | `body_grid_owner.rs`, a parameter of `apply` | determination 9 |
| `section_cache.rs` | 106 | `SectionCache` | `motion_step.rs`, a parameter of `simulate` | determination 9 |

The first two rows are sufficient for the count: without the last two rows the crate has 14
entries. `motion_step.rs` gets 596 lines. Determination 20 says that a file size gives no bound
on the move, so the file does not split again.

One file names each of six more types in a parameter or a result. `TileBatch`, `Departure`,
`Arrival`, `Expiry` and `CrowdCandidate` already live in the file that holds them in a field.
That file is the target of determination 20 when a move makes a cycle. `TileEdits` has three
holders, and a move into `body_grid_owner.rs` makes a cycle with `regrids.rs`. The six types
stay. The author did not build these six moves.

The author built this cut at commit `68ce534dc`. The results:

- `cargo check --workspace --all-targets` with the ECS lint driver as the wrapper: no error
  and no warning.
- `deslop-please` with the target of `xtask`, without the line of `engine_entity_motion`: no
  finding. This includes `shallow-module`, `module-cycle` and `wide-directory` for the two
  crates.
- The users of the pass crate are `engine_physics` and `client_entity` only. The state crate
  has 14 users.
- The test `the_body_grid_equals_a_full_rebuild_after_spawn_move_death_and_despawn` of the pass
  crate passes with the observer. It fails when the pass plugin does not add the observer. Thus
  the change of the hook has a test.
- `cargo nextest run` for the pass crate and its 12 users with tests: 499 tests pass.
- `cargo run -p xtask -- commit` passes. `lint-baseline` writes 41 findings and changes no lint
  expectation.
- `cargo nextest run --workspace` did not run. It is a check of the step.

### `vanilla_item_entity`: the launch below the simulation

The new crate `vanilla_item_launch` in `crates/vanilla/player` holds `launch`,
`launch_sequence`, `item_entity_commands_ext`, `item_spawn_request` and `thrower`. It has
6 entries. It is how another crate asks for an item entity. `vanilla_item_entity` keeps the
plugin and the systems, and has 15 entries.

- The system `spawn_requested` stays in the remainder, because its plugin registers it. It moves
  from `item_spawn_request.rs` into the new file `spawn_requested.rs`, with `FixedKey`. The
  order `release_block_drops`, `spawn_requested`, `spawn_motions` does not change. Superseded: no
  spawn has a request. The two files and the request of a mob are deleted, the entity index is in
  `mcrs_minecraft_engine_entity`, and a caller spawns an entity with a bundle. See
  [RFD 67](0067-plugin-owned-entities.md), "A spawn is a bundle".
- Each item goes to the crate of its readers. Only the remainder reads `Owner` and `FixedKey`,
  so they stay in the remainder. The launch writes `Launching` and `LaunchSequence`, so they
  move with it.
- `ItemEntityPlugin` keeps the `init_resource` of `LaunchSequence`, so the behaviour does not
  change. Superseded: `LaunchSequence` is deleted. An item gets its network id when it is dropped,
  and the network id gives the order of the births.
- The step 9 row changed from 13 and 7 to 15 and 6, because the first text moved a system away from
  the plugin that registers it.

### `vanilla_inventory`: the persistence above the gameplay

Two changes come before the cut.

- `has_carried` is a property of `PlayerItems`, and `PlayerItems` is a type of `inventory_file`.
  It becomes the method `PlayerItems::has_carried` in `inventory_file`. RFD 26 lets a property
  move only down to the crate of its type. After the move `apply_close.rs` names no file of the
  persistence.
- Placement by determination 22: `apply_creative_drop.rs`, `apply_selected_slot.rs`,
  `clear_items.rs` and `hand_action.rs` hold one crate-private function each, and only
  `player_inventory_commands_ext.rs` calls it. `apply_close.rs` has one caller,
  `close_menu_moves.rs`. The five functions go into their callers.

The new crate `vanilla_inventory_persistence` in `crates/vanilla/player` holds
`inventory_persistence_plugin`, `carried_codec`, `departure_close`, `item_file_codec`,
`player_file`, `player_file_codec`, `capture_holders`, `saved_stack`, `kept_equipment`,
`ender_items`. It has 11 entries. It depends on `vanilla_inventory`. `vanilla_inventory` keeps
the gameplay plugin and has 15 entries.

A test follows its fixture. The fixture goes to the lowest crate that sees every item it reads.
The shared fixture of `tests/it` adds `InventoryPersistencePlugin`, so it goes to
`vanilla_inventory_persistence`. Each test file that uses the fixture and the bench
`sync_menus` go with it. A test file that uses neither the fixture nor the persistence stays in
`vanilla_inventory`.

No production crate holds one part without the other: `server` takes both. The witness is the
profile "Minigame server" of RFD 26. The example `inventory_minigame` names `PlayerInventories`,
`PlayerInventoryCommandsExt` and `VanillaInventoryPlugin`, and no item of the persistence. A
minigame server gives each player a kit and does not read or write a player file. The profile
refuses each crate `vanilla_*` that it does not name, and RFD 29 uses the same cost for its row.
The refused cost is the new crate itself. The author did not measure a dependency that only the
persistence files hold. This RFD adds the row to `crates/profiles.json`:

```json
{ "profile": "minigame-server", "crate": "mcrs_minecraft_inventory_minigame",
  "refuses": ["mcrs_minecraft_vanilla_inventory_persistence"] }
```

### `inventory_click`: placement and one move to an owner

The crate has one user that names its kernel: `engine_inventory_click`. `inventory_client` and
`inventory_server` name only `ClickPlayer` and `ClickError`, and each of them holds
`engine_inventory_click`. Thus no cut has a witness. No part holds Bevy, so the profile "Kernel
caller" refuses no cost of a part.

- Placement by determination 22: `clone`, `pick_up_all`, `quick_move` and `throw` are
  crate-private, and only `request.rs` calls them. They go into `request.rs`. The crate then has
  16 entries.
- `drag.rs` holds `Drag`, the kind and the entries of a drag in progress. It names no item of
  `inventory_click`; it names only `inventory_drag`. `inventory_drag` owns the values of a menu
  drag. Thus `drag.rs` moves down to `inventory_drag`, which goes from 6 to 7 entries. RFD 14
  needs no test for a move to the crate that owns the concept. The methods `len`, `open`,
  `reset` and `insert` of `Drag` become public.

The crate then has 15 entries.

### `inventory_server`: the decode and the sync above the input side

RFD 26 sent this crate to its step 6. This section gives the design and the decision. The
maintainer delegated the design decisions, and the author of this text made this one. The
author read the facts at commit `87c2bd356`.

#### The facts

- The crate has 31 entries. Its one user is `server`. `vanilla_inventory` takes it as a
  dev-dependency for the tests of `tests/it/server` and for one bench.
- The crate has three jobs that only the plugin joins.

| Job | Files | Workspace crates that only this job names |
|---|---|---|
| The decode: a packet becomes the message `InventoryInput` | 4, and the observer of `set_creative_mode_slot.rs` | `network`, `engine_player`, `nbt` |
| The input side: the view model `MenuSync`, and the systems that apply an `InventoryInput` | 13, the plugin file, and the system of `set_creative_mode_slot.rs` | `engine_inventory_click`, `inventory_click`, `container_click`, `game_mode`, `engine_tick`, `item_component`, `inventory_player` |
| The sync: a menu becomes packets | 11 | `engine_bus`, `engine_session`, `wire` |

- The edges go one way. The decode names `InventoryInput` and `ClaimedSlot`, and it names
  `WireNames` only to make a `RegistryNames`. The sync names `MenuSync`, `CloseOrigin`,
  `MenuQueue`, `SentSelected`, `MenuSlots` and `cursor_slot`. The input side names no file of
  the decode and no file of the sync. One edge goes the other way: `open_menu_sync` inserts
  `CreativeDrops`, a rate limit that only the input side reads.
- The stand-alone trees give the cost of each job. The command is the command of RFD 26 for
  each dependency of a job, and the tree of a job is the union. The counts do not hold the
  crate of the job itself, so `cargo tree -p` of a built crate prints one line more, and one
  more for each crate of this cut below it.

| Set | Crates below it | What it holds more than the row above |
|---|---|---|
| The input side | 188 | |
| The input side and the sync | 220 | 32 crates: `protocol_game`, `protocol`, `engine_bus`, `engine_session`, `game_registries`, `registry_catalog` and the data crates below them |
| The crate today | 352 | 132 crates, all from the decode: `network`, `tokio`, `engine_player`, `engine_columns`, `anvil`, `save`, and the crates of the login path |

- No open pull request touches the crate. The generator owns no file of it.

#### The decision

The anti-cheat of RFD 2 gets a row in the closed table of RFD 26. This is choice 2 of the first
text, for the anti-cheat only.

| Profile | It builds | It refuses |
|---|---|---|
| Anti-cheat | a server whose plugin reads the packets of a client, checks them, and queues the input commands itself | the stock decode crate of each packet that the plugin checks |

The reasons are these.

- RFD 2 names the anti-cheat as a user that takes the crates it needs and nothing else.
- `AGENTS.md` says that what the server does with a packet goes through a public point that a
  user can replace. The command `ApplyInventoryInput` is that point. A command has no cancel. Thus
  a plugin that refuses a click must be the one source of `ApplyInventoryInput`. The message
  `InventoryInput` is only a record of an applied input. A write of that message applies nothing.
- The plugin of the decode is the point that the anti-cheat replaces: a server that adds the
  stock plugin applies a second `InventoryInput` for each packet. The crate boundary gives the
  cost. The refused cost is the decode crate itself and the 132 crates that only it holds. The
  row of `vanilla_inventory_persistence` has the same kind of cost, and that cut is merged.
- The work of the profile is complete without the decode. The anti-cheat compares the claims of
  a click with `MenuSync`, queues `ApplyInventoryInput`, and puts a menu into `MenuQueue` when it
  refuses a click. The command applies the input, and the sync sends the menu again.

The other choices do not pass.

- **Choice 1, the example `inventory_minigame`.** The policy of the example in
  `examples/dependencies.json` forbids `inventory_click` and `inventory_client_view`, and the
  input side holds both. The example presses a menu entry through `EntryPressed`. It has no
  reason to queue `ApplyInventoryInput`: the variant `Click` carries a container id and a state id,
  and only the sync makes them. A use of `InventoryInput` in the example would exist only for
  the witness.
- **Choice 3, the profile "Second edge".** Determination 2 of RFD 26 refuses it, and no Bedrock
  crate has a user.
- **A row for the lobby.** A lobby shows a menu whose entries are buttons. `apply_click` is the
  one writer of `EntryPressed` for a click of a client, so a lobby takes the input side. No text
  gives a cost of this crate that a lobby refuses. The lobby gets no row.

#### The witness of each pair

The row of the anti-cheat gives a witness for the decode against the input side, and for the
decode against the sync. It gives no witness for the input side against the sync: the
anti-cheat takes both. No other profile and no crate of today takes one without the other.

The order of the cuts gives that witness, as step 5 of RFD 26 says. The first cut makes the
decode a production crate. Then the witness test of RFD 14 runs again for the second cut, and
the decode crate is the witness: it builds with the input side and without the sync. This is the
rule of section "The method": a part can be a witness only after its own step. A decoder is a
real user of the input side alone. It writes the input message and sends no packet. The stock
decoder is that user in the repository, and the decoder of an anti-cheat is the same kind.

| Pair | Test of RFD 14 | Witness | Holds | Does not hold |
|---|---|---|---|---|
| `inventory_server`, `inventory_server_decode` | own user, opposite form | profile "Anti-cheat", root `inventory_server` | the input side and the sync | the decode: 132 crates, with `tokio` and `network` |
| `inventory_server`, `inventory_server_sync` | own user, opposite form; own dependency | `inventory_server_decode` | the input side | the sync. The tree of `inventory_server` loses the 32 crates of the sync |
| `inventory_server_sync`, `inventory_server_decode` | own user, determination 14 | profile "Anti-cheat", root `inventory_server_sync` | the sync | the decode |

The second row is the weak row of this cut. The coordinator accepted it on 2026-12-09: a user
of the input side alone stops paying for 32 external crates, so the test of RFD 14 holds. The decode
crate holds `protocol_game` and `engine_bus` through other crates, so its own build loses only
the sync crate. The 32 crates leave the build of each user that takes the input side alone, and
the decode crate is the proof that such a user exists. The ruling of this text has three
grounds. Step 15 is a cut into two parts, and its witness is a crate that exists at that time.
Section "The method" lets a part be a witness after its own step. The merged cut of
`vanilla_inventory_persistence` accepts the new crate itself as the cost.

The first profile row cannot fail: the decode depends on the input side, and Cargo refuses a
cycle. It records the profile. The second row is the guard: it fails when the sync gets a
dependency on the decode.

The rows of `crates/profiles.json` are these. Step 14 adds the first row, and step 15 adds the
second row.

```json
{ "profile": "anti-cheat", "crate": "mcrs_minecraft_inventory_server",
  "refuses": ["mcrs_minecraft_inventory_server_decode"] },
{ "profile": "anti-cheat", "crate": "mcrs_minecraft_inventory_server_sync",
  "refuses": ["mcrs_minecraft_inventory_server_decode"] }
```

The type `Profile` of `xtask/src/dependency_tree.rs` gets the variant `AntiCheat`, which reads
as `anti-cheat`. RFD 26 gets the row of the table and a dated note.

#### The three crates

The three crates are in `crates/engine/player`, in layer 5. The remainder keeps the name
`inventory_server`, because the name `inventory_input` belongs to a crate of the client. The
prefix `mcrs_minecraft_inventory_server` of the packet edge check of `xtask` covers the two new
names, so the check does not change.

| Crate | Files of `src/` | Entries |
|---|---|---|
| `inventory_server`: the input side | `inventory_input`, `claimed_slot`, `menu_sync`, `close_origin`, `menu_queue`, `sent_selected`, `menu_slots`, `apply_inventory_input`, `apply_click`, `apply_creative_packet` (new), `forget_rejected_swap`, `refuse_menu_of_dead`, `inventory_server_plugin`, `lib` | 14 |
| `inventory_server_sync` | `open_menu_sync`, `close_menu_sync`, `send_full_state`, `sync_menus`, `sync_held_slot`, `menu_content`, `sent_stack`, `slot_stack`, `full_sends`, `wire_names`, `inventory_server_set`, `inventory_sync_plugin` (new), `lib` | 13 |
| `inventory_server_decode` | `decode_click`, `decode_hand_action`, `close_container`, `set_carried_item`, `set_creative_mode_slot`, `inventory_decode_plugin` (new), `lib` | 7 |

Each item is in the crate of its readers.

- `set_creative_mode_slot.rs` holds two primary items. The observer stays in that file and goes
  to the decode. The system `apply_creative_packet` and its two private functions go to the new
  file `apply_creative_packet.rs` of the input side (determination 22).
- `WireNames` has four readers in the sync and one in the decode. It stays crate-private in the
  sync. The decode observer takes `Res<ItemTable>` and `Res<CurrentRegistries>` and calls
  `RegistryNames::new`, as `inventory_client` and `vanilla_inventory_persistence` do. This adds
  no helper, and the input side does not get `game_registries`.
- `cursor_slot` is a property of `PlayerHolders`. It becomes the method
  `PlayerHolders::cursor_slot` in `player_holders`, which already names `SlotRef`. RFD 26 lets a
  property move down to the crate of its type. `player_holders` keeps 14 entries.
- `CreativeDrops` is state of the input side. `open_menu_sync` does not insert it. The system
  `apply_creative_packet` reads `Option<&mut CreativeDrops>`, uses the default value when the
  player has none, and inserts the result. The default value has a counter of zero, and a
  counter of zero does not change with time, so the limit is the same. A player without the
  component has no `MenuSync` on the first menu, and the system stops there as it does today. Then one file names the
  type, and it moves into `apply_creative_packet.rs` (determination 9).
- `InventoryServerSet` goes to the sync: only the plugin of the sync orders against it.
- `FullSends`, `SentStack`, `slot_stack` and `LastContainerId` have readers only in the sync.

Each crate registers its own systems.

| Plugin | Crate | It adds |
|---|---|---|
| `InventoryServerPlugin` | `inventory_server` | `MenuPlugin` and `MenuClickPlugin` when they are absent; the messages `InventoryInput` and `PlayerInventoryAction`; the resources `MenuQueue` and `BirthClock`; the apply of each `InventoryInput` at its packet; the observers `forget_rejected_swap` and `refuse_menu_of_dead` |
| `InventorySyncPlugin` | `inventory_server_sync` | the message `OutboundPlayerPacket`; the resources `FullSends` and `MenuQueue`; the set `InventoryServerSet::Sync` with its order; `send_full_state`, `sync_held_slot` and `sync_menus` in a chain; the observers `open_menu_sync` and `close_menu_sync` |
| `InventoryDecodePlugin` | `inventory_server_decode` | the message `InventoryInput`; the five decode observers |

No plugin of the cut adds another plugin of the cut. A plugin registers the message or the
resource that its systems read, and a second registration changes nothing. Thus the three
plugins have no order, and a server that replaces the decode adds two of them.
`server` adds the three plugins in `item_entities.rs`. The fixture of `tests/it/server` and the
bench `sync_menus` of `vanilla_inventory` add the same three plugins, and `vanilla_inventory`
takes the two new crates as dev-dependencies. No crate of the cut depends on
`vanilla_inventory`, so no dev-dependency cycle exists. These tests stay where they are: they
drive `VanillaInventoryPlugin` through the edge, and they name only public items.

No crate keeps a re-export of an item of another crate.

### The witnesses

Each witness is a production crate that exists today, unless the row says "profile".

**`engine_world`, 28 pairs.**

| Witness | Holds | Does not hold |
|---|---|---|
| `client_world`, `client_control`, `client_gui` | `engine_entity`, `engine_tick` | each of the other six parts (12 pairs) |
| `player_holders`, `inventory_client` | `engine_entity` | `engine_tick` (1 pair) |
| `engine_shared` | `engine_tick`, `engine_dimension`, `engine_session` | `engine_entity`, `engine_section`, `engine_block_update`, `engine_column_lifecycle`, the remainder |
| `engine_physics` | `engine_dimension`, `engine_section`, `engine_block_update` | `engine_session`, `engine_column_lifecycle`, the remainder |
| `gui_debug` | `engine_column_lifecycle`, `engine_section` | `engine_block_update`, `engine_session`, the remainder |
| `engine_block`, `engine_brain`, `engine_columns` and 14 more | each of the seven new crates that they name | the remainder |

The rows of `engine_shared` give `engine_dimension` against `engine_session` no witness by
themselves; `engine_physics` and `gui_debug` hold `engine_dimension` without `engine_session`.
The pair `engine_section`, `engine_block_update` has one witness only: `gui_debug`, which reads
the column trace.

**The other crates.**

| Pair | Witness | Holds | Does not hold |
|---|---|---|---|
| `engine_columns`, `engine_column_streams` | `vanilla_light` | the remainder | the streams |
| `engine_player_state`, each of the three parts above it | `engine_brain`, `inventory_server`, and after step 8 `engine_mob_attributes`, `engine_entity_motion_replication`, `vanilla_attributes`, `vanilla_item_entity` | the state | the swing, the flow, the remainder (3 pairs) |
| `engine_player_swing`, `engine_player_flow` | `vanilla_swing`, `vanilla_inventory` | the swing | the flow |
| `engine_player_swing`, `engine_player` | `vanilla_swing`, `vanilla_inventory`, `engine_channel` | the swing | the remainder |
| `engine_player_flow`, `engine_player` | `engine_channel`, and after step 10 `vanilla_inventory_persistence` | the flow | the remainder |
| `engine_mob`, `engine_physics` | `engine_brain`, `engine_mob_attributes`, `vanilla_death` and 8 more | `engine_mob` | the remainder |
| `engine_entity_motion_state`, `engine_entity_motion` | `engine_mob_attributes`, `engine_mob`, `engine_damage`, `engine_brain`, `engine_entity_motion_replication`, `vanilla_death` and 5 more | the state | the pass; measured on the built cut. Each of the 11 trees loses `engine_entity_motion`. Each tree other than those of `engine_brain` and `vanilla_command_set` also loses `async-channel`, `event-listener` and `event-listener-strategy` |
| `vanilla_item_launch`, `vanilla_item_entity` | `vanilla_death`, `vanilla_falling_block`, `vanilla_command`, `vanilla_inventory` | the launch | the remainder |
| `vanilla_inventory`, `vanilla_inventory_persistence` | profile "Minigame server", root `inventory_minigame` | the gameplay | the persistence |
| `inventory_server`, `inventory_server_decode` | profile "Anti-cheat", root `inventory_server` | the input side and the sync | the decode |
| `inventory_server_sync`, `inventory_server_decode` | profile "Anti-cheat", root `inventory_server_sync` | the sync | the decode |
| `inventory_server`, `inventory_server_sync` | `inventory_server_decode`, after step 14 | the input side | the sync |

The check after each cut is the command of RFD 14 for each part of the pair.

### The items that become public

A cut makes a crate-private item public when a file of an upper crate uses it.

| Crate | Items | Upper crate |
|---|---|---|
| `engine_player_state` | `ListedGameMode` and `GameModePlugin` of `game_mode.rs`; `AcceptOutcome`, `landing` and `teleport_to` of `teleport.rs`; `SavedTransform` with its two fields; `Ints` and `player_state_keys` of `player_state.rs`; the new items `PlayerSprintingPlugin`, `ShiftKeyPlugin` and `GameModeSendSet` | `engine_player` in step 8; the swing, the flow and the remainder after step 10 |
| `engine_player_swing` | `PendingPlayerSwings` with its methods `is_empty` and `drain` | `engine_player` |
| `engine_player_flow` | `CrossedAt` and its field; `AnnounceJoin`; `queue_player_save` of `persistence.rs`; `SwingOrder` with `SwingOrder::new` (**Superseded**: removed with `PlayerOrder::Swing`, because nothing wrote that order; a user triggers the event `SwingPlayer`); the new items `PlayerFlowPlugin` and the moved `InboundPlayerDespawnSet` | `engine_player` |
| `engine_columns` | `ColumnProduction::{want, has_dropped, release_dropped}`; `ColumnStoreLink::{take_viewed, is_refused}`; `ViewedColumn` with its three fields; `Delivery`; `ClientColumns` and its method `take`; the new items `HeldColumns`, `NoHeldColumns` and `ColumnProductionSet` | `engine_column_streams` |
| `engine_entity_motion_state` | the field of `GridSlot`; the field `stepped_at` of `StepOutcome`; `Movers::replace` | `engine_entity_motion` |
| `vanilla_item_launch` | `Launching` with its three fields; `LaunchSequence` | `vanilla_item_entity` |
| `inventory_drag` | four methods of `Drag` | `inventory_click` |
| `inventory_file` | `PlayerItems::has_carried` | `vanilla_inventory`, `vanilla_inventory_persistence` |
| `inventory_server` | `MenuSync::new`; a method of `MenuSync` that moves to the next state id; a method that gives the view for a change; a method that gives the `CloseOrigin`; `CloseOrigin`; `MenuQueue` with its field and `settle`; `SentSelected` with its field; `MenuSlots` with its two fields, `len` and `slot` | `inventory_server_sync` |
| `player_holders` | the new method `PlayerHolders::cursor_slot` | `inventory_server`, `inventory_server_sync` |
| `inventory_server_sync` | `InventorySyncPlugin`; `InventoryServerSet` stays public | `server` |
| `inventory_server_decode` | `InventoryDecodePlugin` | `server` |
| `vanilla_inventory` | `from_holders`, `close_inventory_menu`, `apply_close_moves`, `close_place`, `hand_launch`, `launch_from_player`, `Place` with `Place::OPEN`, `Carried`, `CloseMove` | `vanilla_inventory_persistence` |

Step 8 also removes public items of `engine_player`: `flush_player_saves`,
`PlayerSaveQueue::gated` and the three fixture functions of the feature `test-support`.

The step of each cut lists the exact items in its pull request. No type property moves to a user
crate.

### The directories

| Directory | Today | After |
|---|---|---|
| `crates/engine/world` | 4 | 10 |
| `crates/engine/entity` | 8 | 11 |
| `crates/engine/player` | 7 | 12 |
| `crates/vanilla/player` | 7 | 9 |
| `crates/rules/inventory` | 10 | 10 |
| `tools`, members with a Rust file | 14 | 15 |

### The texts that change

- `docs/crates.md`: one line for each new crate, and the lines of the nine crates.
- `.agents/rules/memory.md` and `.agents/rules/simulation.md`: the paths of `engine_world` and
  `engine_entity_motion`.
- `xtask/src/keys.rs`: the manifest path of `engine_world`, if the item that it reads moves.
- `xtask/src/dependency_tree.rs`: the variant `AntiCheat` of `Profile`, in step 14.
- `crates/profiles.json`: the two rows of section "`inventory_server`".
- RFD 26: the row "Anti-cheat" of the table of step 4, and a dated note.
- `docs/inventory-design.md` and `docs/inventory-client-design.md`: the row of `inventory_server`
  in each crate table.
- `xtask/src/checks.rs`: the crate list holds `inventory_server`, and the packet edge check names
  `vanilla_inventory`. Step 11 adds `vanilla_inventory_persistence` to that check.
- `AGENTS.md`: no change.
- RFD 7, section "Related splits": a dated note that this RFD replaces its three-part cut of
  `engine_world` and answers its open question 6.
- The pages of `docs-site` whose `sources` name a moved file:

| Crate | Pages under `docs-site/src/content/docs` |
|---|---|
| `engine_world` | `en/plugins/{players,dimensions,blocks,paper-to-mcrs,mental-model,first-plugin,rust-for-java}`, `en/concepts/world-and-entities`, `en/crates/overview`, `ru/plugins/{players,dimensions}` |
| `engine_player` | `en/plugins/{players,damage-and-death,customize-server,inventory,blocks,persisted-components}`, `en/server/worlds`, `en/concepts/{parallel-tick,world-and-entities,scaling}`, `en/reference/env-vars`, `en/crates/overview`, `ru/plugins/persisted-components` |
| `engine_columns` | `en/crates/overview`, `ru/crates/overview`, `en/concepts/world-and-entities` |
| `engine_entity_motion` | `en/crates/overview`, `en/concepts/{parallel-tick,world-and-entities}` |
| `engine_physics` | `en/crates/overview`, `en/plugins/{not-paper,players}`, `en/concepts/{parallel-tick,world-and-entities}`, `ru/concepts/parallel-tick` |
| `vanilla_inventory` | `en/crates/overview`, `en/plugins/{inventory,persisted-components}` |
| `inventory_server` | `en/crates/overview`, `en/plugins/inventory`, `ru/plugins/inventory`. The `sources` of `en/plugins/inventory` name `inventory_server_plugin.rs`, `open_menu_sync.rs` and `set_creative_mode_slot.rs`; the last two get the path of their new crate, and the second list gets `apply_creative_packet.rs`. The sentence of each page that gives the plugin five observers names `InventoryDecodePlugin` |
| `vanilla_item_entity`, `inventory_click` | `en/crates/overview` |

## Migration

Each step is one pull request of the type `refactor` and one job of one implementer. No step
changes behaviour. No step leaves a re-export of a moved item. Each user changes its `use` lines
and its manifest in the same pull request.

The steps 1 to 4 change the `use` lines of up to 46 crates. Each of them runs alone, and no
other step of this RFD is open at the same time.

| Step | Crates | Work | Entries before and after | Witness pairs to check | Conflicts |
|---|---|---|---|---|---|
| 1 | `engine_world`, its users | Add `engine_tick` (5 files) and `engine_entity` (2 files). | 58 files to 51 | `engine_entity` against `engine_tick`: `player_holders` | each step |
| 2 | `engine_world`, its users | Add `engine_dimension` (9 files) and `engine_session` (4 files). | 51 to 38 | the pairs of the two crates with steps 1 and 2 | each step |
| 3 | `engine_world`, its users | Add `engine_section` (13 files), `engine_block_update` (3 files) and `engine_column_lifecycle` (9 files). Remove the four module directories. Remove the line of `engine_world`. Change the texts of `engine_world`. | 38 files to 7 entries | all 28 pairs | each step |
| 4 | not used | Steps 3 and 4 of the first plan are one step. | | | |
| 5 | `engine_physics` | Add `engine_mob` (8 files). Remove the line. | 20 to 12; new 9 | `engine_brain` | chain B; #1205 has no shared file |
| 6 | `engine_entity_motion`, its 13 users | Add `engine_entity_motion_state` (7 files moved, `movers.rs` and `motion_pass.rs` new). Add `collect_movers.rs`. Change the hook of `GridSlot` into an observer of the pass plugin. Place four files. Remove the line. Add the path of the new crate to `.agents/rules/memory.md`. Add the manifest and `lib.rs` of the new crate to the `sources` of the three pages, and its row to `en/crates/overview`. Change the crate name in the sentence of `en/concepts/world-and-entities` and `ru/concepts/world-and-entities`. The skill `mcrs-update-docs` adds the row of `ru/crates/overview`. | 23 to 12; new 10 | `engine_mob_attributes`, `engine_mob`, `engine_damage`: the state without the pass | chain B; #1205: the three imports of `mob_ai.rs` change to the state crate, and the second of the two pull requests rebases them |
| 7 | `engine_columns` | Place nine files and `client_heightmaps`. Add `engine_column_streams` (5 files). Add `HeldColumns` and `ColumnProductionSet`. Move the hot ticket systems to `ColumnStreamPlugin`. Change the two tests of `column_streams.rs`. Remove the line. | 29 to 15; new 6 | `vanilla_light` | chain A |
| 8 | `engine_player`, `engine_cells`, `vanilla_inventory_persistence`, `tools/fixtures`, the users of the state | Move `AnnounceJoin`. Place `player_bundle`. Add the fixtures crate (2 functions), and place `Marker` and `persistence_test_app`. Move the wait for the player file into `depart_players` and `cross_players`, with its test. Remove `PlayerSaveQueue::gated` and the feature `test-support`. Add `engine_player_state` (12 files moved, `own_attributes_set.rs` new). Add `PlayerSprintingPlugin`, `ShiftKeyPlugin` and `GameModeSendSet`. Rename `Pose` to `SavedTransform`. Make the order test a table. | 40 to 26; new 14; fixtures 3 | `engine_brain`, `inventory_server`, `engine_mob_attributes`: the state without the remainder | chain A |
| 9 | `vanilla_item_entity` | Add `vanilla_item_launch` (5 files). Add `spawn_requested.rs`. Remove the line. | 19 to 15; new 6 | `vanilla_death` | chain B |
| 10 | `engine_player`, `engine_player_death`, the users of the swing and the flow | Add `engine_player_swing` (1 file). Add `engine_player_flow` (13 files moved, `player_flow_plugin.rs` new). Add `publish_player_swings.rs` to the remainder. Move `InboundPlayerDespawnSet`. Move the swing tests that add the tracker. Use `temp_world_dir` in the tests of `engine_player_death`. Remove the line. | 26 to 13; new 2 and 15 | `vanilla_swing`, `vanilla_inventory`: the swing without the flow; `engine_channel`: the flow without the remainder | chain A |
| 11 | `vanilla_inventory`, `inventory_file` | Move `has_carried`. Place five functions. Add `vanilla_inventory_persistence` (10 files). Add the profile row. Remove the line. | 30 to 15; new 11 | the profile check | chain B |
| 12 | `inventory_click`, `inventory_drag` | Place four functions. Move `drag.rs`. Remove the line. | 20 to 15; `inventory_drag` 6 to 7 | none: no cut | chain C |
| 13 | `inventory_server` | Place `last_container_id`. | 32 to 31 | none | chain C |
| 14 | `inventory_server`, `server`, `vanilla_inventory`, `xtask` | Add the variant `AntiCheat` and the first profile row. Add `inventory_server_decode`: move `decode_click`, `decode_hand_action`, `close_container` and `set_carried_item`; cut `set_creative_mode_slot.rs` into the observer, which moves, and the new file `apply_creative_packet.rs`, which stays. The observer calls `RegistryNames::new`. Add `InventoryDecodePlugin`. Remove `network`, `engine_player` and `nbt` from the manifest of the remainder. Change the texts of the decode. The line of `wide-directory` stays. | 31 to 27; new 7 | the profile check; the tree of the remainder holds no `tokio`, no `network` and no `engine_player` | chain C |
| 15 | `inventory_server`, `player_holders`, `server`, `vanilla_inventory` | Move `cursor_slot` to `PlayerHolders::cursor_slot`. Make `apply_creative_packet` the one owner of `CreativeDrops`, and place the type in its file. Add `inventory_server_sync` with the 11 files of section "The three crates" and `InventorySyncPlugin`. Make the items of section "The items that become public" public. Add the second profile row. Remove the line. Change the texts of the sync. | 27 to 14; new 13; `player_holders` stays at 14 | `inventory_server_decode` is in the list of `inventory_server` and not in the list of `inventory_server_sync`; the profile check; the tree of `inventory_server` holds no `protocol_game`, no `engine_bus` and no `engine_session` | chain C; step 8 and step 10 change `use` lines of `inventory_server`, and the second pull request rebases |

Step 3 moves about 3,300 lines. It passes the limit of about 3k added lines of `AGENTS.md`,
because `engine_section` has no witness against the remainder before `engine_block_update` and
`engine_column_lifecycle` exist. The lines are moved lines.

The steps 5 to 15 make three chains. The steps of one chain share user crates, so they run in
the order of the chain, one at a time.

- Chain A: 7, 8, 10. They share `engine_player`, `engine_block`, `engine_cells` and
  `engine_server`. `engine_columns` and `engine_player` are the hubs after `engine_world`.
- Chain B: 5, 6, 9, 11. They share `server`, `engine_brain`, `vanilla_death`, `vanilla_command`,
  `vanilla_item_entity` and `vanilla_inventory`. The witness of step 6 is true only after
  step 5.
- Chain C: 12, 13, 14, 15. They share `inventory_server`. Step 15 needs the crate of step 14
  as its witness.

Two chains can run at the same time. They change different `use` lines of `server`,
`vanilla_death`, `vanilla_command` and `vanilla_inventory`, and the same lines of the root
`Cargo.toml`, `docs/crates.md`, `.deslop-please.allow` and `en/crates/overview.mdx`. The second
pull request rebases. The author did not measure the conflicts for each file.

The checks of each step:

- `cargo nextest run -p <crate>` for each crate that the step touches, and
  `cargo nextest run --workspace` once before the push;
- `ls <crate>/src | wc -l` gives at most 15 for each crate that the step closes;
- the command of RFD 14 for each pair of the step;
- `deslop-please --lang rust --allow .deslop-please.allow` reports no new finding, with
  `shallow-module` and `module-cycle` for each new crate;
- `cargo run -p xtask -- profiles` for the steps 11, 14 and 15;
- a test that names a crate-private item of another part moves to `tests/it` of the upper
  crate. No item becomes public for a test.

A step whose new crate gets a finding of `shallow-module` stops. Its author reports the counts,
and this RFD gets a new text for that crate.

## Options not chosen

- **`engine_world` in three crates, as RFD 7 proposes.** The session crate of RFD 7 holds the
  transform, the block updates and the game rules. The client then still holds the block
  updates. The world crate has 30 flat files.
- **The transform in `engine_tick` or in its own crate.** `engine_tick` and a transform crate
  have no witness as a pair: `client_world` names both, and each crate above it holds both.
  With `Player` in the same crate, `player_holders` is the witness.
- **`engine_block_update` in `engine_section`.** The crate then has 17 entries.
- **`engine_block_update` in the remainder.** `engine_physics` then holds the remainder, and
  the pair `engine_column_lifecycle`, `engine_section` loses its witness.
- **The persistence of a player as its own crate.** No crate holds it without the flow. A row
  for the lobby could be its witness, and no text gives the cost that a lobby refuses.
- **The replication of a player below the flow.** `departure.rs` and `player_order.rs` name
  `swing.rs`, and the plugin names each replication file. The cut then needs four type moves.
- **Three parts of `engine_player`, with the swing in the flow.** The flow then has 18 entries
  with each item at its readers. With `op_level.rs`, `minecraft_entity.rs` and
  `player_state.rs` in the state crate, the count passes, and `AnnouncedOpLevel`,
  `op_level_packet`, `EntityBundle`, `Ints` and `player_state_keys` become public only for the
  flow.
- **One plugin of the state crate in its own file.** `LoadedClientPlugin`, `ClientInfoPlugin`
  and `GameModePlugin` are public and other crates add them one at a time. A plugin that adds
  them all is a second way to do the same thing.
- **The op level systems in the state crate.** Their chain starts at
  `consume_inbound_player_spawn`. The state crate then owns a set for a system of the flow, and
  three items become public for one reader.
- **`persistence_fixture.rs` as a test module of `src/`.** Determination 19 of RFD 14 refuses
  it, and the flow has no entry for it.
- **A fixtures crate that depends on `engine_player`.** The unit tests of `engine_player` then
  build two copies of the crate, and the plugin of one copy does not register the components of
  the other.
- **A public function that makes a blocked `PlayerSaveQueue`.** No production code calls it. An
  item must not become public for a test.
- **The tests of `departure.rs` through the public API.** `depart_players` and the transfer
  message need the full dimension plugin. The tests then guard less.
- **A join crate between the flow and the remainder.** `vanilla_respawn` is its one candidate
  witness, and it holds the remainder through `engine_block`.
- **Three crates for `engine_columns`: store, production, streams.** No crate holds the store
  without the production.
- **The store plugin and `advance_production` in `engine_column_streams`.** Section
  "Why the first plan did not fit" gives the three defects.
- **A set of held columns as a component of the remainder.** The streams then write a second
  copy of a fact that `ColumnStreams` owns, in six systems. The trait reads the one copy.
- **A stream system that asks for the relight before or after `advance_production`.** The
  production then reads `last_written` at another moment, or fetches one tick later. That
  changes behaviour.
- **The packet encoders as a crate below the store.** No crate holds the encoders without the
  store.
- **`inventory_click` in a vocabulary crate and a gesture crate.** Each holder of the
  vocabulary holds `engine_inventory_click`, which names the gestures.
- **`ClickPlayer` in `inventory_player`.** The type is the player as the click kernel reads it.
  `inventory_player` does not own that concept.
- **A third crate of `vanilla_inventory` for the commands trait.** No crate takes the trait
  without the plugin.
- **`inventory_server` in three crates in one step.** The input side then has no witness against
  the sync at the time of the cut. The decode crate must exist first.
- **The sync as the lowest crate of `inventory_server`.** The sync and the state have 18 entries
  after each placement. The input side names no file of the sync, so the sync is the upper part.
- **A crate for `InventoryInput` alone, below the three jobs.** The cut then has four parts and
  six pairs, and the input side and the sync are two upper parts with no witness between them.
- **The input side and the sync in one crate.** The crate has 27 entries, and placement gives no
  more than 23.
- **`WireNames` in the input side.** The input side then holds `game_registries`, and no file of
  it reads the type.
- **A feature, a module directory, a merge of two files, a unit struct as a name space.** RFD 26
  refuses each of them.

## Open questions

1. **Determination 22 against "a merge of files".** Steps 7, 11 and 12 place 11 crate-private
   functions into their one caller. The count of `engine_columns` does not depend on the
   answer: the two functions of step 7 go to files of the upper crate. RFD 26 refuses a merge of files that only lowers a count.
   RFD 27 used the same placement for two procedures. `vanilla_inventory` and `inventory_click`
   do not pass without it. Does the owner accept this placement for these crates?
2. **The decision for `inventory_server`.** Answered: choice 2, for the anti-cheat. Section
   "`inventory_server`" gives the row and the reasons. The witness of the input side against
   the sync is `inventory_server_decode`, a crate that step 14 of the same chain makes. The
   coordinator accepted that witness on 2026-12-09.
3. **The lobby and the anti-cheat.** Settled. The anti-cheat gets the row "Anti-cheat" in the
   table of RFD 26: it refuses the stock decode crate of each packet that its plugin checks.
   The lobby gets no row. A lobby takes the engine and the plugins that it names, as a minigame
   server does, and no text gives a cost that only a lobby refuses.
4. **`gui_debug` as the one witness of one pair.** Is the debug screen a sufficient witness
   for `engine_section` against `engine_block_update`?
5. **The profile row of `vanilla_inventory_persistence`.** The one refused cost is the new crate
   itself. Does the owner accept the row? Without it `vanilla_inventory` has no cut.
6. **The result of `shallow-module`.** `engine_entity`, `engine_tick` and
   `engine_entity_motion_state` hold mostly types. The lint result of each is not measured.
   For `engine_entity_motion_state` the result is measured on the built cut: no finding.

## What would reopen this

- A new file in a crate with 15 entries: `engine_player_flow`, `engine_columns`,
  `vanilla_inventory`, `inventory_click`.
- A system or an observer of one part of `engine_player` that a plugin of another part
  registers, or a system that becomes public for an order.
- An item of `engine_player_state` that only files of the flow read.
- A dependency from the fixtures crate of the player file to a part of `engine_player`.
- A host that hands a player over through a function other than `depart_players` and
  `cross_players`. The wait for the player file is then not kept.
- A system, an observer or a plugin in `engine_entity_motion_state`, or an item of that crate
  that only a driver of the pass names.
- A dependency from `client_world` to a part of `engine_world` other than `engine_entity` and
  `engine_tick`.
- A system of `engine_columns` that a plugin of another crate registers, or a second reader of
  `ColumnStreams` in `engine_columns` that `HeldColumns` does not cover.
- A dependency from `vanilla_light` to `engine_column_streams`, or from `engine_brain` to a
  part of `engine_player` other than the state or to the remainder of `engine_physics`.
- A dependency from `vanilla_swing` to `engine_player_flow`, or from `engine_channel` to
  `engine_player`.
- A use of the persistence in the example `inventory_minigame`. The profile check then fails.
- A dependency from `inventory_server` to `protocol_game`, `engine_bus` or `network`, or from
  `inventory_server_decode` to `inventory_server_sync`. The witness of step 15 is then false.
- A second writer of `EntryPressed` for a click of a client. A lobby can then refuse the input
  side, and the lobby can get a row.
- A finding of `shallow-module` or `module-cycle` on a new crate.
- A second user of the kernel of `inventory_click` that does not hold `engine_inventory_click`.
  Then a cut of that crate has a witness.

## Objections

The review pass of RFD 1 did not run. No objection is recorded.

## References

- RFD 2: Mission, principles and values. `docs/rfd/0002-mission-principles-values.md`.
- RFD 7: The engine crate map. `docs/rfd/0007-engine-crate-map.md`.
- RFD 8: The item stack model. `docs/rfd/0008-item-stack-model.md`.
- RFD 14: The crate rule and the sub-group directories of a layer.
  `docs/rfd/0014-crate-rule-and-layer-groups.md`.
- RFD 26: The cut criteria for a crate that has no witness.
  `docs/rfd/0026-crate-cut-criteria.md`.
- RFD 27: Cut the physics kernel into eight crates. `docs/rfd/0027-physics-cut.md`.
- RFD 30: The shapes of the item components. `docs/rfd/0030-item-component-shapes.md`.
- `AGENTS.md`, sections "Layers", "ECS" and "Crossing a boundary".
- `.agents/rules/simulation.md`.

## Status

2026-12-09: first text. The author measured the facts at commit `a8f72dfd5`. No determination
exists. Six questions are open. The lint `shallow-module` is not measured for the new crates.

2026-12-09: new text for `engine_entity_motion`. Step 6 stopped before a change, because the
witness held the pass through `MotionPass`. The maintainer delegated the rulings to the author
of this text. The author built the new cut at commit `68ce534dc` and measured it. The sets and
`Movers` are in the state crate, the queues and the edits of the grid stay crate-private in the
pass crate, and the hook of `GridSlot` is an observer of the pass plugin.

2026-12-09: step 7 has a new cut line. The maintainer gave the rulings of this step to the
author. Section "`engine_columns`" holds the five rules, the proof and the defects of the first
plan. `advance_production` and the store plugin stay in the remainder. The remainder has 15
entries and the new crate has 6. The stand-alone tree of `vanilla_light` has 368 crates at
commit `5d4515045` with the cut.

2026-12-09: new text for `engine_player`. Step 8 stopped before a change, for four gaps: the
plugin of the remainder registered systems of the state crate, the fixtures crate made a cycle,
`PlayerSaveQueue::gated` had no home, and `Pose` became public with the name of another type.
The maintainer gave the rulings of this step to the author. The author measured at commit
`87c2bd356` and built no part. The cut has four parts: the state (14 entries), the swing (2),
the flow (15) and the remainder (13). Step 10 changes with step 8. The wait for the player file
moves into `depart_players` and `cross_players`. Each pair of parts has a witness that exists
today.

2026-12-09: new text for `inventory_server`. The maintainer delegated the design decisions, and
the author of this text settled questions 2 and 3 at commit `87c2bd356`. The anti-cheat of RFD 2
gets a row in the table of RFD 26. Step 14 is now two steps: step 14 cuts the decode with that
row as its witness, and step 15 cuts the sync with the decode crate as its witness. The crates
have 14, 13 and 7 entries. They hold 188, 220 and 352 crates below them. The lint
`shallow-module` is not measured for the two new crates. The coordinator, who holds the design
decisions of the maintainer, accepted the row of the anti-cheat, the decode crate as the witness
of step 15, and the place of the tests of `tests/it/server`.
