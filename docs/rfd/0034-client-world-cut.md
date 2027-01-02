# RFD 34: Cut the client world, the client inventory and the client entities

- Authors: andreypfau
- State: prediscussion
- Labels: crate, client

This RFD gives the design that closes the `wide-directory` findings of three crates of
`crates/engine/client`: `client_world`, `inventory_client` and `client_entity`. `client_world`
becomes seven crates. `inventory_client` becomes three crates. `client_entity` gets a placement
and no cut, and this RFD says why. Read this RFD before you split one of the three crates, move
one of their files, or add a file to one of the new crates.

Names in this RFD drop the prefix `mcrs_minecraft_`. This RFD holds no code.

## Problem

| Crate | Entries in `src/` | Limit |
|---|---|---|
| `client_world` | 77 | 15 |
| `inventory_client` | 32 | 15 |
| `client_entity` | 22 | 15 |

RFD 26 gives a direction for `client_world` and for `client_entity`. It gives none for
`inventory_client`. Four facts make that direction incomplete.

- RFD 26 makes `client_world` wait for the cut of `client_gui`. Two crates of RFD 5 exist now,
  `gui_debug` and `gui_figure`, and they are witnesses today.
- RFD 26 says that the column model cannot move down, because `column.rs` uses Bevy. The file
  uses only `bevy::math::IVec3` now.
- Three edges of `client_world` go up, so each user of one item pays for the full crate. Section
  "The three hub edges" gives them.
- `client_entity` has one user, the binary `client`. No production crate can be a witness.

## What is known

The author read the facts on the branch `d2-rfd-clientworld` at commit `a8f72dfd5`. Each
`cargo tree` command ran with `CARGO_BUILD_RUSTC_WRAPPER=` and
`CARGO_BUILD_RUSTC_WORKSPACE_WRAPPER=` in the environment, because a tree needs no lint driver.

### The users

The command is `cargo tree -i <crate> -e normal --prefix none | cut -d' ' -f1 | sort -u`.

| Crate | Crates above it |
|---|---|
| `client_world` | `client`, `client_gui`, `client_control`, `client_entity`, `gui_debug`, `gui_figure`, the example `inventory_bot_click`, the tool `mcp` |
| `inventory_client` | each crate of the row above, and `client_world` |
| `client_entity` | `client` |

The author read the `use` lines of each `src/` outside test code.

| User | Items of `client_world` |
|---|---|
| `gui_figure` | `LocalMotion`, `Player`, `InSession` |
| `gui_debug` | `ColumnStore`, `CurrentDimension`, `Player`, `ChunkCacheRadius` |
| `client_entity` | `ColumnStore`, `Columns`, `ColumnChange`, `JoinedGame`, `Player`, `SessionSet`, `InSession`, `session_boundary`, `apply_entity_data` |
| `client_control` | `AttackInput`, `ScriptedInput`, `MovementInput`, `Reach`, `block_target`, `frame_target`, `SendChat`, `SendSelectedSlot`, `ColumnStore`, `FoodLevel`, `JoinedGame`, `LocalMotion`, `LocalPlayerTick`, `Player`, `PlayerLoad`, `world_ticks_run` |
| `client_gui` | the chat items, the world list items, `Screen`, `LocalServer`, `Target`, `frame_target`, `PlayerKilled`, `RequestRespawn`, `RespawnScreen`, `GuiTick`, `FoodLevel`, `HardcoreMode`, `PermissionLevel`, `ColumnStore`, `CameraSectionReady`, `JoinedGame`, `Player`, `sign` |
| `inventory_bot_click` | `ClientRegistriesPlugin`, `GameModePlugin`, `GAME_CLIENTBOUND`, `Player`, `asset_source` |

| User | Items of `inventory_client` |
|---|---|
| `client_gui` | `MenuInput`, `MenuAction`, `CreativeClick`, `CreativeArea`, `CreativeScreen`, `InventoryClientSet`, `shows_inventory_menu` |
| `client_world` | `InventoryClientPlugin` (in `registries.rs`), `HandInput`, `InventoryClientSet` |
| `client` | `HandInput` |
| `inventory_bot_click` | `MenuInput`, `MenuAction`, `RemoteMenu`, `InventoryClientSet` |

`client` names one item of `client_entity`: `ClientEntityPlugin`.

### The stand-alone trees

The command is the stand-alone tree of RFD 26. The control rows show that the command finds a
cost: the tree of `network` holds `tokio`, and the tree of `engine_world` holds `bevy_ecs`.

| Crate | Crates | The tree holds |
|---|---|---|
| `client_world` | 395 | `bevy_ecs`, `tokio`, `network`, `save`, `command`, `chat_client`, `light_engine`, `player_tick`, `inventory_transaction` |
| `gui_debug`, `gui_figure`, `client_control`, `client_entity` | 398 to 537 | each cost of the row above, through `client_world` |
| `inventory_client` | 351 | `bevy_ecs`, `tokio`, `network` |
| `protocol_game`, `chunk`, `light_engine`, `volume`, `block_entity`, `collision_query`, `collision_world` | 9 to 123 | no `bevy_ecs`, no `tokio`, no `network` |

Thus each witness crate pays for the chat, the world store and the player tick today. The tree
of `gui_debug` and the tree of `gui_figure` hold none of `client_gui`, `client_control` and
`client_entity`.

### The three hub edges

1. **`Player` requires the state of four plugins.** `player.rs` has `#[require(LastSentHotbarSlot,
   PlayerLoad, AttackCounter, LastMainHandKind, FrameTarget)]`. Thus the marker names
   `attack_counter_plugin`, `frame_target`, `hotbar_sync` and `player_load`, and through them the
   column store and the local motion. Each of the six users names `Player`.
2. **The registries plugin installs the login and the inventory.** `ClientRegistriesPlugin` calls
   `joined_game_packets::add_observers` and adds `InventoryClientPlugin`. The login observers
   name the game mode, the health, the local motion and the respawn screen.
3. **`session.rs` holds the local server types.** It names `SaveLock` of `save`. The session
   items `InSession` and `session_boundary` need no `save`.

`bevy_app` 0.20.1 has `App::register_required_components` (`src/app.rs`, line 952). A plugin
uses it to add a required component to a component of a lower crate.

### Other facts

- **Test fixtures.** `test_session.rs` (313 lines) and `column_fixtures.rs` (107 lines) are
  `#[cfg(test)]` modules of `src/`. Twelve files use them. The test module of ten of them has
  `use super::*`, so those are unit tests that can read private items. The author did not
  measure `health_packets` and `player_killed`.
- **A duplicate.** `client_tables.rs` of `client_entity` holds `ClientTables(Tables)`.
  `collision_tables.rs` of `client_world` holds `ClientPhysicsTables(Tables)`. Each builds the
  same tables from the same blocks.
- **Files with no Bevy in `client_world`.** `column`, `columns`, `section`, `extent`, `dimension`,
  `column_decode_error`, `section_light`, `section_light_change`, `unlit_column_light`,
  `light_check` and `sign_entity`. `client_light` takes `&mut ColumnStore`. `collision_view`
  names two rules crates. `neighbourhood` holds `Arc<Column>`.
- **Prediction takes the world.** `predict_click`, `predict_creative`, `predict_hands` and
  `open_screen` are queued commands that take `&mut World`.
- **Open pull requests.** #1217 changes `chat.rs` and `hotbar.rs` of `client_gui`. #1158 changes
  RFD 5. #707 changes the root `Cargo.toml`, which each step that adds a crate also changes.
  #1205 and #1145 change no file of the three crates and no root manifest.
- **The generator.** `tools/mcrs_minecraft_update/src/owners.rs` names none of the three crates.
- **Directories.** `crates/engine/client` holds 3 crates. `crates/data/world` holds 15.
  `crates/data/protocol` holds 3.

### The shared facts

`AGENTS.md` says that a fact of the server and the client is one component in a shared crate.
The author searched `crates/` for a second type of each name below. The search is by name only.

| Type | Class | Result |
|---|---|---|
| `Abilities` | shared fact | `game_mode` owns it. `abilities.rs` holds only the packet observers. |
| `FoodLevel`, `HardcoreMode`, `RespawnScreen`, `PermissionLevel` | fact that the server sends | No second type found. The server has no component for them to share. |
| `LocalMotion` | prediction state | It holds the kernel state of `player_motion_state` that no component holds. |
| `LastSentMovement`, `LastSentInput`, `LastSentHotbarSlot` | last-sent value | Client only. |
| `MovementInput`, `AttackInput`, `ScriptedInput`, `Screen`, `GuiTick` | interface state | Client only. |
| `Fuse`, `ItemEntityStack` | fact that the server sends | No second type of these names found. |
| `ClientTables` | derived state | Duplicate of `ClientPhysicsTables`. Step 9 removes it. |
| `Column`, `Section`, `Dimension` | received state | The server holds no type for them to share. Section "The column models" gives the comparison. |
| `Extent` | value type | Duplicate of `ColumnLayout` of `volume`. Step 3 removes it. |

### The column models

The author compared the models at commit `5b8561e4d` and repeated the trees and the counts at
commit `151dcb4f7`. Each tree is the stand-alone tree of RFD 26.

`chunk` holds no column and no section. It holds the storage vocabulary: `PalettedContainer`,
`VoxelPalette`, `SharedVoxelPalette`, `LightStorage`, `BlockLight`, `SkyLight`,
`SectionNibbles` and `ColumnHeights`. A column model of the server exists in two places.

| Fact | `Column` of `client_world` (layer 5) | `StoredColumn` of `anvil` (layer 4) | The section entities of the server (layer 5) |
|---|---|---|---|
| Blocks | a dense array of 4096 `BlockStateId` and the list of the states, for each section | `ChunkBlocks` of `chunk` | `ChunkBlocks` as a component, `engine_section` |
| Biomes | `PalettedContainer<u8>` of `chunk` | `BiomePalette` of `chunk` | not measured |
| Light | one byte for each cell, two nibbles, and one row below and above the sections | `BlockLight` and `SkyLight` of `chunk` | `BlockLight` and `SkyLight` as components, `engine_column_streams` |
| Heightmaps | none | `ColumnHeightmapSet` | components of `engine_columns` |
| Block entities | the signs only | each block entity, and the unknown ones as NBT | not measured |
| Other facts | none | status, ticks, structures, post-processing, upgrade data, blending data | the section stage |
| Source | the chunk packet and the light packet | the region file | the generator and the region file |
| Writer | the block, light and sign packets | the save | the simulation |

- `StoredColumn` is the save record of one column at each generation status. It holds facts
  that the server never sends.
- `Column` is the state of one full column that a chunk packet gives and the later packets
  change. It holds only facts that the packets carry.
- The readers of the blocks share one interface, the trait `BlockVolume` of `volume`.
  `DimensionView` of `engine_section` and `Snapshot` of `volume_paletted` are hosts on the
  server. They give the section view `PalettedSection`. The macro of `columns.rs` makes
  `ColumnStore` and `Neighbourhood` hosts on the client. They give the section view
  `DenseSection`. The macro also implements `LightVolume` and `BiomeVolume`.

The author did not measure the speed of the dense array against the palette.

The readers of `Column`, `Columns`, `Section`, `Extent`, `Dimension` and `SignEntity` outside
`client_world` are `client_terrain`, `client_light`, `client_entity` and `client`.

The cost of `Column` in `chunk`, from the stand-alone tree:

| Crate | Crates in its tree | Holds `chunk` |
|---|---|---|
| `chunk` | 16 | yes |
| `protocol_clientbound` | 123 | yes |
| `block_entity` | 105 | no |
| `protocol` | 43 | no |
| `volume` | 24 | no |

- `Column::decode` takes `ChunkData`, `LightData` and `ColumnLight` of `protocol_clientbound`.
  `protocol_clientbound` depends on `chunk`, so the decode in `chunk` makes a cycle.
- `SignEntity` holds `SignTexts` of `block_entity`. The tree of `chunk` then goes from 16 crates
  to more than 105. 26 of the 27 direct users of `chunk` hold `block_entity` today, so the cost
  falls mostly on `chunk` itself and on one user.
- `chunk` has 11 entries. The ten files of the set give 21.
- `Extent` holds `min_section_y: i32` and `sections: usize`. `ColumnLayout` of `volume` holds
  `min_section_y: i32` and `sections: u32`. 12 files of `client_world` and 6 files outside it
  name `Extent`.
- `Dimension` of `client_world` holds the name, the extent and the sky light of the current
  dimension. `Dimension` of the crate `dimension` holds the id of a dimension type. The two
  types have one name and no common field.

## Proposal

### `inventory_client`: three crates

The crate holds three sets of files. The edges go from the prediction to the other two sets.
The receive set and the input set have no edge between them.

| Crate | Layer | Files | Entries |
|---|---|---|---|
| `inventory_client` | 5 | `container_close`, `container_set_content`, `container_set_slot`, `set_cursor_item`, `set_player_inventory`, `open_screen`, `respawn`, `clear_first_slot`, `leave_container_menu`, `local_inventory`, `remote_menu`, `creative_screen`, `inventory_client_plugin`, `lib` | 14 |
| `inventory_input` | 5 | `menu_input`, `menu_action`, `creative_click`, `hand_input`, `inventory_client_set`, `lib` | 6 |
| `inventory_predict` | 5 | `predict_click`, `predict_creative`, `predict_hands`, `apply_menu_inputs`, `close_menu`, `empty_creative_cursor`, `creative_drop_counter`, `click_purpose`, `click_source`, `outbox`, `outgoing`, `send_outbox`, `inventory_predict_plugin`, `lib` | 14 |

- `inventory_client` keeps its name. It applies the inventory packets of the server to the item
  holders of the local player. This is world state.
- `inventory_input` is the vocabulary of a click: what a GUI or a bot asks for. `creative_area.rs`
  moves into `creative_click.rs`, the one file of its crate that names `CreativeArea`
  (determination 9 of RFD 14). Determination 24 of RFD 14 allows the small crate: five crates
  share it.
- `inventory_predict` predicts the clicks of the local player and sends them. This is input.
- `InventoryClientPlugin` splits. `inventory_client_plugin.rs` keeps the packet observers.
  `InventoryPredictPlugin` takes the two system sets, the outbox and the prediction systems.
- The change of design is the installer. `ClientRegistriesPlugin` adds only the receive plugin.
  The program that sends clicks adds `InventoryPredictPlugin`: `client` and the example
  `inventory_bot_click`.

| Pair | Witness |
|---|---|
| `inventory_input`, `inventory_predict` | `client_gui` and `client_control` build with the input and without the prediction. |
| `inventory_client`, `inventory_predict` | `gui_debug`, `gui_figure` and `client_entity` build with the receive side and without the prediction. |
| `inventory_client`, `inventory_input` | `gui_debug` and `gui_figure` build with the receive side and without the input. |

The witnesses stop the cost of `inventory_predict`. Its own dependencies are
`inventory_transaction`, `inventory_click`, `inventory_player` and `container_click`.

Each module of `tests/it` moves to `inventory_predict`, whose test application adds the two
plugins. Thus `fixture.rs` has one copy.

### `client_world`: eight crates

| Crate | Layer, directory | Files | Entries |
|---|---|---|---|
| `client_column` | 4, `crates/data/protocol` | `column`, `columns`, `section`, `dimension`, `column_decode_error`, `section_light`, `section_light_change`, `unlit_column_light`, `light_check`, `lib` | 10 |
| `client_session` | 5 | `session`, `registries`, `received`, `receive_error`, `collision_tables`, `clock_sync`, `pong`, `game_packets`, `asset_source`, `joined_game`, `player`, `local_world_pause`, `player_view`, `lib` | 14 |
| `client_column_cache` | 5 | `column_store`, `column_cache_plugin`, `arrivals`, `settle_columns`, `client_light`, `collision_view`, `neighbourhood`, `block_prediction`, `column_change`, `client_terrain_set`, `dimension_switch`, `camera_section_ready`, `sign`, `lib` | 14 |
| `client_player` | 5 | `joined_game_packets`, `local_motion`, `local_player`, `movement_input`, `previous_position`, `player_at`, `player_load`, `apply_entity_data`, `game_mode`, `abilities`, `hardcore_mode`, `health_packets`, `respawn_screen`, `client_player_plugin`, `lib` | 15 |
| `client_local_world` | 5 | `world_list`, `local_server`, `screen`, `lib` | 4 |
| `client_world` | 5 | `attack_input`, `scripted_input`, `block_target`, `frame_target`, `gui_tick`, `request_respawn`, `player_killed`, `hotbar_sync`, `send_chat`, `server_text`, `client_world_plugin`, `lib` | 12 |
| `client_chat` | 5 | `chat`, `chat_history`, `chat_packets`, `client_chat_plugin`, `lib` | 5 |
| `client_local_player` | 5 | `local_player_plugin`, `walk`, `player_loading`, `attribute_packets`, `block_breaking`, `attack_counter_plugin`, `lib` | 7 |

Each crate of layer 5 goes to `crates/engine/client`.

**`client_column`.** The column of a client: the decode of a chunk packet into sections, light
and signs, the changes that the later packets apply, and the trait `Columns`. Its entry point is
the decode of `Column`. It holds one model and no Bevy. The cut is the layer test of step 3 of
RFD 26. `sign_entity.rs` moves into `column.rs`, the one file that names it. `column.rs` takes
`IVec3` from `glam`.

- **The owner.** No existing crate owns the concept, so condition 5 of the layer test makes a new
  crate. `chunk` owns the storage vocabulary that `Column` uses, and no column. `anvil` owns the
  save record. `protocol_clientbound` owns the packets, and `Column` is the state that the
  packets change. Section "The column models" gives the facts.
- **No second model.** `Column` and `StoredColumn` hold different facts from different sources.
  The readers of the blocks of both read through the traits of `volume`. Thus no pull request
  deletes a first model.
- **`Extent` ends.** Each user takes `ColumnLayout` of `volume`. The field names stay.
  `column_bounds` uses `ColumnLayout::min_y` and `ColumnLayout::height`.
- **The macro `column_volume`.** It implements the traits of `volume` for a store of columns.
  Its two users, `column_store.rs` and `neighbourhood.rs`, stay in `client_world` until step 6.
  The macro becomes `#[macro_export]`, and `column_bounds` becomes public. No test module of the
  moved files uses `column_fixtures.rs` or `test_session.rs`.

**`client_session`.** The session with a server: the registries, the tables that come from
them, the clock, the dimension of the player, the view that the server sets, and the marker
`Player`. `item_table_cache.rs` moves into `registries.rs`, the one file that names it.

**`client_column_cache`.** The store of the loaded columns, the arrival and the settle passes,
and the light. `refused_chunk.rs` moves into `arrivals.rs`, the one file that names it.
`neighbourhood` and `collision_view` stay in this crate. The first holds `Arc<Column>`, which a
new crate of layer 4 must not hold. The second names two rules crates, and a data crate must not
depend on a rules crate.

**`client_player`.** The state of the local player that the packets write, and the login that
spawns the player. `food_level.rs` moves into `health_packets.rs`, the one file of its crate that
names `FoodLevel`. The new file `client_player_plugin.rs` holds `ClientPlayerPlugin`, which adds
the observers of this crate.

**`client_local_world`.** The world list and the state of the local server. The new file
`local_server.rs` takes `LocalServer`, `LocalServerPhase`, `LocalWorldOrigin`, `OpenLocalWorld`,
`LocalServerStopped` and the two error types from `session.rs`. Its own dependency is `save`.
Determination 24 of RFD 14 allows the small crate: `client` and `client_gui` share it, and it
holds one model.

**`client_world`.** The remainder keeps the name. It holds the aim and the input state of the
local player, and the intent `SendChat` with its system `send_chat`. `SendChat` is an intent of
the local player, as `SendSelectedSlot` is. `last_sent_hotbar_slot.rs` moves into
`hotbar_sync.rs`. The new file `client_world_plugin.rs` adds the systems of `frame_target`,
`request_respawn`, `player_killed` and `send_chat`, and the message `SendChat`.

**`client_chat`.** The chat state, the chat packets, the history file and `ClientChatPlugin`.
It takes `client_world` for `GuiTick`. `player_killed` and `chat_packets` both read
`server_text`, so it stays in `client_world` as a public function in its own file. A user of
`SendChat` takes `client_world` and pays nothing for the chat. `client_control` is such a user,
and it is the witness for step 24 of RFD 33: its tree holds `client_world` and no `client_chat`.

**`client_local_player`.** The systems that drive the local player: the walk, the block
breaking, the load of a level and the attributes. Its own dependencies are `player_tick`,
`entity_tick` and `collision_query`. `client` and `client_headless` take it; `client_headless` adds `LocalPlayerPlugin`.

### The three changes of design

1. **`Player` requires nothing.** Each plugin that owns a required component registers it with
   `App::register_required_components`. `HotbarSyncPlugin` registers `LastSentHotbarSlot`.
   `ClientPlayerPlugin` registers `PlayerLoad`. `AttackCounterPlugin` registers `AttackCounter`
   and `LastMainHandKind`. `ClientWorldPlugin` registers `FrameTarget`.
2. **Each crate has a plugin that adds its own systems.** `ClientRegistriesPlugin` does not add
   the login observers. `LocalPlayerPlugin` adds only the systems of its crate. No system
   becomes public for the plugin of another crate.
3. **`session.rs` loses the local server types.**

A program adds each plugin that it needs. `client` and the example `inventory_bot_click` add
`ClientPlayerPlugin`. Each change keeps the behaviour when the program adds the same set of
systems as today.

### The edges

| Crate | Depends on |
|---|---|
| `client_column` | no part |
| `client_local_world` | no part |
| `client_session` | `inventory_client` |
| `client_column_cache` | `client_column`, `client_session` |
| `client_player` | `client_session` |
| `client_world` | `client_column_cache`, `client_player`, `inventory_input` |
| `client_local_player` | `client_world` and each part below it |

### The check of the edges

The author read each file of each part in full, with its test modules and with the names that
`lib.rs` exports again. A part names a part above it in six places. Five are the hub edges 1 and
2, which step 2 removes. The sixth is the wire test `a_slot_from_the_server_goes_back_once` of
`hotbar_sync.rs`. It waits for `ServerboundClientTickEnd`, which only `LocalPlayerPlugin` sends.
That test moves to `tests/it` of `client_local_player` in step 8.

### The witness for each pair

After the cut, each witness holds these parts.

| Witness | Holds |
|---|---|
| `gui_figure` | `client_session`, `client_player` |
| `gui_debug` | `client_column`, `client_session`, `client_column_cache` |
| `client_control` | each part except `client_local_world` and `client_local_player` |
| `client_gui` | each part except `client_local_player` |

| Witness | Builds with | Builds without |
|---|---|---|
| `gui_figure` | `client_session` | `client_column`, `client_column_cache` (2 pairs) |
| `gui_figure` | `client_player` | `client_column`, `client_column_cache`, `client_local_world`, `client_world`, `client_local_player` (5 pairs) |
| `gui_debug` | `client_session` | `client_player`, `client_local_world`, `client_world`, `client_local_player` (4 pairs) |
| `gui_debug` | `client_column` | `client_local_world`, `client_world`, `client_local_player` (3 pairs) |
| `gui_debug` | `client_column_cache` | `client_local_world`, `client_world`, `client_local_player` (3 pairs) |
| `client_control` | `client_world` | `client_local_world`, `client_local_player` (2 pairs) |
| `client_gui` | `client_local_world` | `client_local_player` (1 pair) |
| the layer rule and the profile row | `client_column` | `client_column_cache` (1 pair) |

These are the 21 pairs of seven parts. The pair of the last row has no production witness. Its
witness is the layer rule of step 3 of RFD 26, and this row of `crates/profiles.json` keeps it
true:

- profile `online-world-map`, crate `mcrs_minecraft_client_column`, refuses `bevy*`, `tokio`,
  `mcrs_minecraft_network` and `mcrs_minecraft_client_world`.

The online world map decodes chunk packets into columns and gives them to a mesher through
`Columns`. The profile "Bot" gives no cut: no file of the three crates holds a cost that the bot
refuses.

### `client_entity`: no cut

`client` is the one user, and it names one item. No profile refuses a cost of a part. The layer
test finds one file, `delta`. Thus no cut has a witness, today or after the cut of `client`.

This RFD makes two changes that lower the count for a reason of design.

| Change | Entries |
|---|---|
| Today | 22 |
| `client_tables.rs` ends. The systems read `ClientPhysicsTables` of `client_session`. | 21 |
| `simulated_motion.rs` moves into `receive.rs`, the one file that calls the function (determination 22 of RFD 14). | 20 |

The crate stays at 20 entries, above the limit. Step 6 of RFD 26 applies: the crate needs a new
design. The author gives the cause and one candidate, and makes no claim that the candidate
passes.

- The cause: the crate holds the packet side, the motion between two packets, and two derived
  inputs of the renderer (`entity_light`, `sleeping_beds`). Its description names only the first.
- The candidate: `entity_light` and `sleeping_beds` go to the entity view crate that the cut of
  `client` makes. The model of the motion between two packets (`delta`, and the types of
  `tracked_velocity`, `orb_interpolation` and `moved_entity`) goes down to a rules crate without
  Bevy by the layer test. The author did not measure whether that model has no Bevy.

### The standard library

| Crate | Start | Reason |
|---|---|---|
| `client_column` | `std` | `chunk`, `protocol_clientbound`, `block_entity`, `volume` and `protocol` have no `#![no_std]`. The commit message names `chunk`. |
| each crate of layer 5 | `std` | Bevy with the feature `std`, and `network` with `tokio`. |

### The items that become public

The lists are estimates from the `pub(crate)` items that an upper crate names. Each step gives
the exact list in its pull request.

| Crate | Items | Upper crates |
|---|---|---|
| `client_column` | `SectionLight`, `SectionLightChange`, `LightCheck`, `SectionSlot`, `OPEN_SKY`, `Section::air`, `column_bounds`, the macro `column_volume`, and the methods `arrives_unlit`, `relight`, `light_row`, `block_state`, `set_block_state`, `holds_section`, `has_sign`, `set_sign`, `remove_sign`, `section_light`, `set_section_light` and `light` of `Column` | `client_world`, then `client_column_cache` |
| `inventory_client` | `LocalInventory`, `StackNames`, `clear_first_slot`, `leave_container_menu` | `inventory_predict` |
| `client_player` | the methods of `LoadProgress`, `LastSentMovement` and `LastSentInput`; `MovePacket`; `capture_previous_position` | `client_local_player` |
| `client_world` | `LastSentHotbarSlot` stays private. `server_text` is public: `player_killed` and `client_chat` read it. | none |

No type property moves to a user crate. No free function replaces a method.

### The lints that the author did not measure

The author did not run `shallow-module` and `module-cycle` on the new parts. `inventory_input`
and `client_local_world` hold mostly types, so they are the parts at risk. Each step runs
`deslop-please` on its new crate. A finding stops the step and comes back to this RFD.

### The texts that change

- `docs/crates.md`: `cargo run -p xtask -- crate-map` writes it.
- `docs-site`, the `sources` lists: 20 pages name one of the three crates, and some name a
  file of `src/`, for example `column.rs`, `registries.rs` and `health_packets.rs`. The author
  did not list each line. The step that moves a file changes its line, in English and in
  Russian. The check is in section "The checks of each step".
- `.agents/rules/`: each `paths` line that names one of the three crates.
- `.deslop-please.allow`: the line of each crate goes in the step that closes it.
- RFD 26: a dated note in its section "Status" points to this RFD.

## Migration

Each step is one pull request of the type `refactor` and one job of an implementer. No step
changes behaviour. No step leaves a re-export of a moved item. Steps 1 and 2 change a hub, so
each of them runs alone. Steps 2 to 8 change `client_world` and the `use` lines of its six
users, so they run one after the other. Step 9 names items of `client_session`, so it runs
after step 4.

| Step | Work | Entries before and after | Conflicts with |
|---|---|---|---|
| 1 | Cut `inventory_client`. Add `inventory_input` and `inventory_predict`. Split the plugin. `ClientRegistriesPlugin` adds only the receive plugin; `client` and `inventory_bot_click` add `InventoryPredictPlugin`. Move `tests/it` to `inventory_predict`. Remove the allow line. | 32 to 14, 6 and 14 | step 2 (`registries.rs`) |
| 2 | Prepare `client_world`. Apply the three changes of design. Apply the placement of `sign_entity`, `item_table_cache`, `refused_chunk`, `food_level` and `last_sent_hotbar_slot`. Add `local_server.rs`, `client_player_plugin.rs` and `client_world_plugin.rs`. Change `IVec3` in `column.rs`. The two fixture files stay in `src/`, as section "The fixtures" says. | 77 to 75 | each later step |
| 3 | Move 9 files of `client_column` to `crates/data/protocol`. Remove `extent.rs`; each user takes `ColumnLayout`. Export `column_volume`. Add the profile row. | 73 to 63; new crate 10 | steps 4 to 8 |
| 4 | Move the 13 files of `client_session`. | 63 to 50; new crate 14 | steps 5 to 9 |
| 5 | Move the 3 files of `client_local_world`. | 50 to 47; new crate 4 | steps 6 to 8 |
| 6 | Move the 13 files of `client_column_cache`. | 47 to 34; new crate 14 | steps 7 to 9 |
| 7 | Move the 14 files of `client_player`. | 34 to 20; new crate 15 | steps 8 and 9 |
| 8 | Move the 6 files of `client_local_player`. Remove the allow line of `client_world`. | 20 to 14; new crate 7 | step 9 |
| 9 | `client_entity`: remove `client_tables.rs`, move `simulated_motion`. The allow line stays. | 22 to 20 | none after step 8 |

The counts of steps 3 to 8 do not include the two fixture files. Each count is 2 higher while
`test_session.rs` and `column_fixtures.rs` stay in `src/` of `client_world`.

### The fixtures

Determination 19 of RFD 14 moves a fixture out of `src/`. The unit tests that use the two
fixtures read private items, so a move of those tests to `tests/it` makes private items public.
The maintainer forbids that.

A fixture follows its tests. The tests of `test_session.rs` and `column_fixtures.rs` read private
items, so each fixture file stays in `src/` as a `#[cfg(test)]` module. It leaves `src/` in the
step that moves its tests out of `client_world`, when the crate that owns those items is cut.
A step does not copy a fixture into a test module and does not make an item public for a test.
The rule is the same as for `loader_tests` in step 10 of RFD 33.

1. A fixture function that names only public items of a lower crate goes to a new fixtures crate
   `tools/fixtures/mcrs_minecraft_client_session_fixtures`. It takes the plugins of the crate
   under test as a parameter, so it depends on no crate that uses it.
2. A test that reads only public items moves to `tests/it` of the crate that owns its system.
3. A test that reads a private item keeps its setup in its own test module.

Stop condition: a test needs a private item and a fixture function of a crate above its own
crate. The implementer stops and reports the test.

### The checks of each step

- `cargo nextest run -p <crate>` for each crate that the step touches.
- `ls <crate>/src | wc -l` gives at most 15 for each new crate.
- `deslop-please --lang rust --allow .deslop-please.allow` reports no new finding.
- The command of RFD 14 for each pair of the step: the witness is in the list of the first crate
  and not in the list of the second crate.
- Step 1: the stand-alone tree of `client_gui` does not hold `inventory_predict`.
- Step 3: `cargo run -p xtask -- profiles` passes with the new row.
- Step 3: the stand-alone tree of `client_column` holds none of `bevy_ecs`, `tokio`, `network`
  and `client_world`.
- Step 3: `git grep -nw Extent -- crates` prints nothing.
- Step 3: `cargo nextest run` for `client_column`, `client_world`, `client_terrain`,
  `client_light`, `client_entity` and `client`, the users of the moved items.
- Step 5: the stand-alone tree of `gui_debug` does not hold `client_local_world`.
- `git grep -n '<old path of the file>' -- docs-site .agents docs ':!docs/rfd'` prints nothing
  for each file that the step moves.
- Step 8: the stand-alone tree of `client_control` does not hold `client_local_player`.
- Steps 2 to 8 change `*client*` crates, so each needs a run of the skill `run-client`.

`crates/engine/client` ends with 11 crates. `crates/data/protocol` holds 4 crates at commit
`151dcb4f7` and ends with 5. `tools/fixtures` gets two
crates.

## Options not chosen

- **Wait for the cut of `client_gui`.** RFD 26 orders it. `gui_debug` and `gui_figure` exist and
  give a witness for 20 pairs today.
- **The chat as a crate at the first text.** Refused then: the pair of the chat and the aim state
  had no witness. Step 24 of RFD 33 gives it: `client_control` takes `SendChat` and no chat state.
- **`Column` in `chunk`.** The decode makes a cycle with `protocol_clientbound`. The signs add
  `block_entity` to each of the 33 users of `chunk`. `chunk` goes from 11 to 21 entries.
- **The model without the decode and the signs in `chunk`.** It adds no dependency. It still
  gives `chunk` more than 15 entries, and it puts the model in one crate and its entry point in
  another crate.
- **`Column` in `protocol_clientbound`.** The crate holds the packets. `Column` is the state that
  the packets change.
- **The macro `column_volume` stays in `client_world` with its two users.** It is one file more in
  `client_world`, and it goes to `client_column_cache` in step 6. That crate then has 15 entries
  and no margin.
- **A wrapper type in place of the macro `column_volume`.** The orphan rule forbids an `impl` of a
  trait of `volume` for each type that implements `Columns`. A wrapper changes the type that each
  caller gives as a volume, which is a change outside the cut.
- **`collision_view` and `neighbourhood` in `client_column`.** The first makes a data crate
  depend on a rules crate. The second puts an `Arc` in a new crate of layer 4.
- **`client_column` in `crates/data/world`.** The directory holds 15 crates.
- **`player_view` in `client_column_cache`.** The crate then has 15 entries and no margin.
  `gui_debug` reads `ChunkCacheRadius` in each of the two places.
- **A cut of the receive side of the inventory from the input vocabulary through `client_gui`
  alone.** With the prediction in the session plugin, each user pays for the prediction.
- **A cut of `client_entity` into the packet side and the simulation.** `client` takes each part.
- **A move of each system into the plugin file that schedules it.** It is a merge of files by
  count.
- **A feature, a module directory, a merge of two files, a unit struct as a name space.** RFD 26
  refuses each of them.

## Open questions

1. **The chat cut.** Answered by step 24 of RFD 33. The intent `SendChat` has its own file in
   `client_world`, and the chat moves to the new crate `client_chat`. `client_control` is the
   witness: it takes `client_world` and no `client_chat`.
2. **`client_entity` stays at 20 entries.** Answered by RFD 49. The crate gives its drawing
   inputs to `client_entity_view`, and two more items move by the placement rule. Its allow line
   goes in step 2 of RFD 49, after step 9 of this RFD.
3. **The fixtures.** Closed. A fixture follows its tests. The tests read private items, so the
   fixture and its tests stay in `client_world` until the crate that owns those items is cut.
   Step 2 keeps the two fixture files in `src/`.
4. **The installer of the prediction.** Step 1 makes `client` and the example add
   `InventoryPredictPlugin`. Does the maintainer accept that a program adds it?
5. **`sign.rs`.** It reads the family and the mount of a sign from a block. The owner of that
   concept can be the crate `block`. The author did not measure it.

6. **The owner of the column model.** Closed. `chunk` holds no column, so `client_column` is
   not a second model beside it. `Column` and `StoredColumn` of `anvil` hold different facts
   from different sources, and the readers of both use the traits of `volume`. `chunk` cannot
   own `Column`: the decode makes a cycle with `protocol_clientbound`, and the signs add
   `block_entity` to each user of `chunk`. `Extent` is a duplicate of `ColumnLayout`, and step 3
   removes it. Section "The column models" gives the facts.
7. **The storage of the client.** Moved to a later RFD. `Column` stores dense blocks and packed
   light. The server stores `ChunkBlocks`, `BlockLight` and `SkyLight` of `chunk`. A change of
   the client store to the types of `chunk` is a change of design, not a cut. It needs a
   measurement of the mesh reads and the light reads. Does the maintainer want an RFD for it?
   Step 3 does not wait for this answer.

## What would reopen this

- A dependency from `gui_figure` to the column cache, or from `gui_debug` to `client_player`.
  The pairs of that witness then have no witness.
- A dependency from `client_control` to `client_local_player` or to `client_local_world`.
- A plugin of the session that adds `InventoryPredictPlugin` again.
- A new file in `client_player`. It has 15 entries and no margin.
- A fact in `Column` that the server also holds in a component of `chunk`, other than the blocks,
  the biomes and the light. That fact is then one component in the shared crate.
- A crate of layer 4 that owns a column of received state. `Column` then goes to that crate.
- A finding of `shallow-module` or `module-cycle` on a new crate.
- A production crate that reads client entities without the client binary. It is the first
  witness for a cut of `client_entity`.

## Objections

The review pass of RFD 1 did not run. No objection is recorded. The author did not load the
skills `bevy-ecs` and `rust-style` before the design; the reviewer checks the three changes of
design against them.

## References

- RFD 5: Split the client GUI into crates by screen. `docs/rfd/0005-gui-crates.md`.
- RFD 14: The crate rule and the sub-group directories of a layer.
  `docs/rfd/0014-crate-rule-and-layer-groups.md`.
- RFD 26: The cut criteria for a crate that has no witness.
  `docs/rfd/0026-crate-cut-criteria.md`.
- RFD 27: Cut the physics kernel into eight crates. `docs/rfd/0027-physics-cut.md`.
- `AGENTS.md`, sections "Layers", "ECS" and "Ownership, locks, dispatch and allocation".

## Status

2026-12-09: first text. The author measured the facts at commit `a8f72dfd5`. No determination
exists. Six questions are open.

2026-12-10: open question 3 is closed. The lead decided it for the maintainer: the two fixture
files stay in `src/` until their tests leave `client_world`. Step 2 goes from 77 to 75 entries.

2026-12-10: open question 6 is closed. The author measured the facts at commit `5b8561e4d` and
repeated the trees at `151dcb4f7`. `chunk` holds no
column. `client_column` keeps its place, and step 3 removes `Extent` and exports the macro
`column_volume`. Open question 7 is new.

2026-12-10: step 3 is done. The lead decided three points for the maintainer. A
`#[macro_export]` macro in a crate of layer 4 is accepted for `column_volume`. The profile name
`online-world-map` is accepted. Open question 7 goes to a later RFD, and this RFD does not
answer it.

2026-12-10: the lead decided that `OPEN_SKY` and `Section::air` stay private to
`client_column`. Only the tests of `client_world` read them, and no item becomes public only for a
test. The fixture of `client_world` builds each value through the public API of `Column` and
`Section`.

2026-12-25: the decision on `Section::air` is superseded, and the item no longer exists. It gave a
section of air the biome 0, although the server sends the biomes of each section. `Column` now
holds each section with its biomes. Only the blocks of a section can be absent.

2027-01-02: `VoxelPalette` and `SharedVoxelPalette` no longer exist. The blocks of a section are
`SectionStates`, an alias of `PalettedContainer`, and `ChunkBlocks` is the one shared form of them.

2026-12-10: open question 2 is answered by RFD 49, `docs/rfd/0049-client-entity-cut.md`. The
author of RFD 49 measured the candidate of section "`client_entity`: no cut". The half that moves
the model of the motion down lowers no count. The half that moves the drawing inputs has a
witness, `client_headless`, when the three writes of `entity_visual_frame` leave together. Step 9
of this RFD does not change. RFD 49 runs its two steps after it.

2026-12-10: two rulings for step 4. First, a struct that another crate builds gets a constructor
in its own crate. `ClientPhysicsTables::new` is public, and its field stays private. Its user is
a program that installs its own block set without `ClientRegistriesPlugin`. Second, step 4 adds
`tools/fixtures/mcrs_minecraft_client_fixtures`. It holds `Server`, the scripted server of the
client tests, with `assert_next_information`. The test of `player_view` moves to `tests/it` of
`client_session`. `Joined` and `joined` stay in `test_session.rs`. The crate is a
dev-dependency only.

2026-12-10: the lead decided the fixture of step 8 for the maintainer. The new crate
`tools/fixtures/mcrs_minecraft_client_session_fixtures` holds the Bevy test session. It holds the
app builder, `login`, `spawn_info` and `receive`. The builder takes the plugins as a parameter
and adds no `LocalPlayerPlugin`. The crate depends on `client_session` and `client_fixtures`. It
is not in `NO_BEVY_PACKAGES`. Its helpers return a `Result` and do not unwrap.

2026-12-10: `client_world`, `client_local_player` and `client_player` take the new crate as a
dev-dependency. Step 8 removes `test_session.rs` from `src/` of `client_world`. Step 8 also
removes the copy of `login`, `spawn_info` and `receive` in the tests of `client_player`. The wire
test of `hotbar_sync.rs` moves to `tests/it` of `client_local_player`, because it needs both
crates and reads only public items. The other tests of `client_world` give their own list of
plugins when they need no `LocalPlayerPlugin`.

2026-12-10: the builder of the fixture also takes the bundle of the player as a parameter,
because `client_player` takes the fixture and the fixture must not name `client_player`. The
stone floor of the walk tests goes to the fixture. The unit tests in `src/` and the test in
`tests/it` of `client_local_player` share it. Thus the fixture also depends on `client_column`,
`client_column_cache` and `physics_fixtures`.

2026-12-10: open question 1 is answered. `SendChat` and `send_chat` get the file `send_chat.rs` in
`client_world`. `chat`, `chat_history`, `chat_packets` and `client_chat_plugin` move to the new
crate `client_chat`. `server_text` becomes the public file `server_text.rs` of `client_world`,
because `player_killed` and `client_chat` both read it. `client_world` ends with 12 entries.
