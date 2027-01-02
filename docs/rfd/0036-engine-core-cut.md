# RFD 36: Cut the six wide crates of the engine core

- Authors: andreypfau
- State: prediscussion
- Labels: crate, engine

This RFD gives the design that closes six `wide-directory` findings of the engine layer:
`engine_shared`, `engine_host`, `engine_edge`, `engine_server`, `command_engine` and
`replication`. The six crates become 16 crates. Each `src/` holds at most 15 entries by the full
count. Each new boundary has a production crate as its witness. No lint exception, no feature
gate and no module directory is necessary. Read this RFD before you split one of these crates,
move one of their files, or add a file to one of them.

This RFD holds no code. Names drop the prefix `mcrs_minecraft_`.

## Problem

The baseline `.deslop-please.allow` holds one line for each of the six crates. The limit of RFD
14 is 15 entries.

| Crate | Directory | Entries in `src/` |
|---|---|---|
| `engine_shared` | `crates/engine/core` | 26 |
| `engine_host` | `crates/engine/core` | 29 |
| `engine_edge` | `crates/engine/core` | 27 |
| `engine_server` | `crates/engine/core` | 20 |
| `command_engine` | `crates/engine/core` | 30 |
| `replication` | `crates/engine/entity` | 27 |

Three facts make the cuts hard.

- `engine_shared` is a hub. 31 workspace crates hold it in their tree. Its tree holds `network`,
  `tokio`, `save` and `replication`, so each of the 31 crates pays for them.
- `engine_server` and `engine_edge` are a chain with one top user,
  `mcrs_minecraft_server`. RFD 26 gives no witness for a crate with one user.
- RFD 7 decided the six engine crates and a later crate `engine_login`. It gives no witness
  for a boundary, and RFD 14 came after it.

## What is known

The author read the facts on the branch `d2-rfd-enginecore` at commit `a8f72dfd5`. Each `cargo`
command ran with `CARGO_BUILD_RUSTC_WORKSPACE_WRAPPER=` in the environment.

### The checks before the design

| Fact | Value | Command |
|---|---|---|
| Open pull requests that touch the six crates | 0 | `gh pr list --state open --json number,files` |
| Rows of the generator for the six crates | 0 | `grep` of the crate names in `tools/mcrs_minecraft_update/src/owners.rs` |
| Files of `docs-site/src` that name a path of the six crates | 34 | `grep -rlE 'mcrs_minecraft_(engine_shared\|...)/' docs-site/src` |
| Other tracked texts that name the crates | 2 | `.agents/rules/simulation.md`, `xtask/src/checks.rs` |
| Crates in `crates/engine/core` | 13 | `ls crates/engine/core \| wc -l` |
| Crates in `crates/engine/entity` | 8 | `ls crates/engine/entity \| wc -l` |

No crate of the scope is owned by the generator. Thus each cut is a move of files.

### The users

The list of users is `cargo tree -i <crate> -e normal --prefix none --workspace`. The direct
users come from `grep -rlE '^<crate>\b' --include=Cargo.toml crates tools examples`.

| Crate | Crates above it | Direct users |
|---|---|---|
| `engine_shared` | 31 | 24: 11 vanilla crates, 10 engine crates, `console`, `inventory_server`, `client` (feature `singleplayer`) |
| `replication` | 32 | 9: `engine_shared`, `engine_host`, `engine_edge`, `engine_player`, `engine_player_death`, `engine_entity_motion_replication`, `vanilla_item_entity`, `vanilla_falling_block`, `mcrs_minecraft_server` |
| `engine_host` | 12 | 9: `engine_edge`, `engine_server`, `command_engine`, `console`, `vanilla_worldgen`, `vanilla_command`, `vanilla_command_set`, `vanilla_respawn`, `mcrs_minecraft_server` |
| `engine_edge` | 6 | 4: `engine_server`, `console`, `vanilla_command`, `mcrs_minecraft_server` |
| `engine_server` | 4 | 3: `mcrs_minecraft_server`, `vanilla_command`, `client` (feature `singleplayer`) |
| `command_engine` | 6 | 4: `mcrs_minecraft_server`, `vanilla_command`, `vanilla_command_set`, `chat_server` |

### The stand-alone trees

The command is the stand-alone tree of RFD 26. The count includes the root crate.

| Crate | Crates in the tree | The tree holds |
|---|---|---|
| `engine_world` | 213 | no `network`, no `tokio`, no `save` |
| `replication` | 126 | no Bevy, no `tokio`; `protocol_game`, `registries`, `mcrs_engine_tile_delta` |
| `engine_shared` | 341 | `network`, `tokio`, `save`, `time`, `replication` |
| `engine_columns` | 351 | `engine_shared`; no `engine_player` |
| `engine_player` | 358 | `engine_shared`, `engine_columns`; no `engine_host` |
| `engine_host` | 370 | `engine_block`, `engine_registries`, `registry_load`, `assets` |
| `command_engine` | 372 | `engine_host` |
| `engine_edge` | 372 | `mcrs_engine_muxer`, `engine_host` |
| `engine_server` | 381 | `engine_edge`, `client_jar` (default feature) |

The inverse tree inside one stand-alone tree shows the path of a cost. The command is
`cargo tree -p <user> -e normal -i <cost> --depth 1 --config 'resolver.feature-unification="selected"'`.

| User | Cost | Direct parents of the cost in the tree of the user |
|---|---|---|
| `engine_columns` | `network` | `engine_shared` |
| `engine_columns` | `tokio` | `network`, `quinn`, `wtransport` |
| `engine_columns` | `save` | `engine_shared` |
| `engine_columns` | `replication` | `engine_shared` |
| `command_engine` | `engine_block` | `engine_host` |
| `command_engine` | `engine_registries` | `engine_host` |
| `command_engine` | `registry_load` | `engine_registries` |
| `command_engine` | `assets` | `engine_host`, `engine_registries` |
| `console` | `mcrs_engine_muxer` | `engine_edge` |
| `chat_server` | `command_engine` | `chat_server` |
| `vanilla_command` | `registry_load` | `engine_registries`, `engine_server` |

`engine_columns` names seven items of `engine_shared`: `ColumnChange`, `ColumnRequest`,
`ColumnVersion`, `PlayerView`, `ViewerPosition`, `PacketPayload` and `GameTime`. It names no
session message, no list and no persistence item. `vanilla_light` gets `engine_shared` only
through `engine_columns`.

### The edges inside each crate

The author read the `crate::` paths of each file, with the test module removed, through the
`pub use` lines of `lib.rs`. The proposal gives the closed sets that this search found. Five
edges decide the design.

1. `engine_shared`: `bus.rs` holds the outbound messages and the inbound messages in one file.
   `InboundPlayerPacket` names two types of `network`. `InboundPlayerSpawn` names
   `PersistedSnapshot`. `PacketPayload::kind` returns `PacketKind` of `network::metrics`. The
   callers of `kind` are `bridge.rs` and `bridge_queue.rs` of `engine_edge`.
2. `engine_shared`: `banlist.rs`, `whitelist.rs` and `json_list.rs` name no other file of the
   crate. `engine_player` names `OpList` in three files, so `ops.rs` is not a part of the lists.
3. `engine_host`: `dim_cells.rs` names `AutosaveCadence` of `autosave.rs`, and
   `game_pause_host_plugin.rs` names `PlayerRoster` of `roster.rs`. `autosave.rs` names no
   other file of the crate.
4. `engine_server`: the files `status`, `login`, `configuration`, `join_sources`, `keep_alive`,
   `session_state`, `loopback_ops` and `shutdown` name no file outside their set. From
   `engine_edge` they name items of `bridge.rs`, `disconnect.rs`, `join.rs`, `session.rs` and
   `latency.rs` only. `runner.rs`, `engine_plugin.rs` and `server_core_plugin.rs` name items
   of `muxer_link.rs`, `muxer_plugin.rs`, `tick_wake.rs` and `muxer_placement.rs`.
5. `engine_edge`: the ten files `bridge`, `bridge_queue`, `probes`, `session`, `disconnect`,
   `dim_inputs`, `join`, `latency`, `packet_delivery` and `online_count` name no file outside
   their set. None of them names `mcrs_engine_muxer`, `mcrs_engine_link` or `flume`. This
   search checked the names in each file, not the readers of each file. A check of the readers
   finds that `departure_routing.rs`, `dim_outputs.rs` and `muxer_link.rs` are the only readers
   of `packet_delivery.rs`. Thus `packet_delivery.rs` stays in `engine_edge`.

### The features

`grep -rn 'cfg(.*feature' <crate>/src` gives these facts. One feature hides a whole module:
`world-access` gates `tile_delta_log.rs` of `engine_edge`, so the lint counts 26 entries there.

- `world-access` (`engine_host`, `engine_edge`, `engine_server`): gates items inside
  `dim_cells.rs`, `column_views.rs`, `entity_replication.rs`, `muxer_link.rs` and
  `muxer_stage.rs`. It adds no dependency. Step 2 of RFD 26 gives no part.
  **Superseded**: the feature `world-access` is deleted. The server tests run jobs in a dimension
  through `tools/fixtures/mcrs_minecraft_dimension_job_fixtures`.
- `client-jar` (`engine_server`): gates items of `data_pack.rs`, one file of 51 lines, and the
  dependency `client_jar`. Step 2 of RFD 26 rejects a part of one function. The file stays.
- `test-support` (`engine_shared`): gates one function of `background_writer.rs`.

### The profiles

The closed table of RFD 26 gives no cut in this scope.

- **Proxy** refuses Bevy. `replication` holds no Bevy today, and both of its parts hold none.
  Each other crate of the scope is a Bevy crate. No part passes condition 3.
- **Bot** refuses the renderer. No crate of the scope holds it.
- **Minigame server** refuses the vanilla crates and the worldgen crates. No tree of the scope
  holds one; `worldgen_key` is the only match, and the profile row allows it.
- **Lobby** is a user of RFD 2. It is not a row of the closed table, so no cut rests on it. See
  "Open questions".

Thus each witness of this RFD is a production crate, by the tests of RFD 14.

## Proposal

### The crates

| Old crate | New crates | Entries | Directory | Layer |
|---|---|---|---|---|
| `engine_shared` (26) | `engine_bus` (new) | 8, later 9 | `crates/engine/core` | 5 |
| | `engine_access` (new) | 4 | `crates/engine/core` | 5 |
| | `engine_dimensions` (new) | 3 | `crates/engine/core` | 5 |
| | `engine_shared` | 14 | `crates/engine/core` | 5 |
| `replication` (27) | `replication` | 15 | `crates/engine/entity` | 5 |
| | `replication_codec` (new) | 14 | `crates/engine/entity` | 5 |
| `engine_host` (29) | `engine_channel` (new) | 8 | `crates/engine/host` | 5 |
| | `engine_cells` (new) | 13 | `crates/engine/host` | 5 |
| | `engine_host` | 10 | `crates/engine/host` | 5 |
| `engine_server` (20) | `engine_login` (new) | 9 | `crates/engine/host` | 5 |
| | `engine_server` | 12 | `crates/engine/host` | 5 |
| `engine_edge` (27) | `engine_bridge` (new) | 11 | `crates/engine/host` | 5 |
| | `engine_edge` | 15 | `crates/engine/host` | 5 |
| `command_engine` (30) | `command_context` (new) | 14 | `crates/engine/command` | 5 |
| | `command_effects` (new) | 11 | `crates/engine/command` | 5 |
| | `command_engine` | 11 | `crates/engine/command` | 5 |

Each count includes `lib.rs`. The directories after the cuts: `crates/engine/core` 12,
`crates/engine/host` 7, `crates/engine/command` 3, `crates/engine/entity` 9.

### `engine_shared`

**`engine_bus`** holds what a dimension system writes for the edge, and the game time.

- `outbound.rs`: the outbound half of `bus.rs`. Items: `OutboundPlayerPacket`, `PacketTarget`,
  `PacketPayload`, `PlayerInfoEntry`, `to`, `to_target`, `send_own_entity_state`.
- `column_change.rs`, `column_request.rs`, `column_version.rs`, `player_view.rs`,
  `block_action_ack.rs`, `clock.rs`.
- Later, from `command_engine`: `system_message.rs` (see "`command_engine`").

`engine_bus` must not hold `network`. `PacketPayload::kind` returns `PacketKind`, and the method
is a property of the payload, so it stays on the payload. Thus the type `PacketKind` moves
down: from `network::metrics` to `mcrs_minecraft_protocol`, which owns the packet table.
`network` already depends on `protocol`, and `protocol/src` has 12 entries. This move is the
prerequisite step.

**`engine_access`** holds `banlist.rs`, `whitelist.rs` and `json_list.rs`. It names no item of
`engine_shared`.

**`engine_dimensions`** holds `running_dimensions.rs` and `dimension_generators.rs`. The
function `rank` of `dimension_order.rs` has one caller, `running_dimensions.rs`, and moves into
that file (determination 22 of RFD 14). The crate names no item of `engine_shared`.

**`engine_shared`** keeps 13 files: `ability`, `background_writer`, `inbound` (the inbound half
of `bus.rs`), `default_game_mode`, `dim_inbox_drain`, `game_profile`, `ops`,
`persisted_registry`, `replicated`, `saved_spawn`, `server_edit`, `spawn_override`,
`tile_events`. It depends on `engine_bus`, because `server_edit.rs` names `PacketPayload`.

| Pair | Witness | The witness stops paying for |
|---|---|---|
| `engine_bus` below `engine_shared` | `engine_columns`, and `vanilla_light` through it | `engine_shared`, `network`, `tokio`, `save`, `replication` |
| `engine_access`, no edge to `engine_shared` | `engine_player` builds with `engine_shared` and without `engine_access` | `engine_access` only |
| `engine_dimensions`, no edge to `engine_shared` | `engine_player` builds with `engine_shared` and without `engine_dimensions` | `engine_dimensions` only |
| `engine_bus` against `engine_access` and `engine_dimensions` | `engine_columns` | the two crates |
| `engine_access` against `engine_dimensions` | `engine_player_death` names `RunningDimensions` and no list | `engine_access` only |

The first row is the cut that pays. The other rows pass the own-user test of RFD 14
(determination 14). They remove no external dependency from a tree: `time` and `serde_json`
stay in the tree of `engine_shared` through `network` and `engine_world`.

### `replication`

The cut line is the reader of a value. A file stays in `replication` when a dimension crate
names one of its items. A file moves to the codec when only the edge reads it.

**`replication`** keeps the values that a dimension crate writes for the edge. It keeps 13 files
as they are: `attribute_state`, `encode`, `mob_report`, `mob_signal`, `mob_spawn`, `mob_state`,
`player_data`, `player_entries`, `player_spawn`, `replication_data`, `spawn_look`,
`swing_recipients`, `wire_id`. It gets one new file, `pose.rs`. With `lib.rs` that is 15 entries.

**`replication_codec`** holds the state of the edge and each type that only the edge reads:
`entity_codec`, `mob_tracker`, `mob_trackers`, `player_list`, `list_packets`, `hold_set`,
`delivery`, `motion`, `player_input`, `delta_base`, `move_choice`, `mob_bundle`,
`subject_attributes`. With `lib.rs` that is 14 entries. It depends on `replication`. Its one
user is `engine_edge`. `mcrs_minecraft_server` names it only in its tests.

Three edges cross the line. Each has one change.

- `Pose` is in `delta_base.rs` today. `player_data.rs` and `player_spawn.rs` hold it in a field,
  and `engine_player` writes it. The struct moves to `pose.rs` of `replication`. Two files name
  it, so determination 9 of RFD 14 gives it a file of its own. `DeltaBase` and the other items
  of `delta_base.rs` go to the codec.
- `PlayerEntries::changed_from` calls `health_entry` of `mob_bundle.rs`. The function builds one
  metadata entry. The method builds its two other entries in place, and it builds the health
  entry in place too. `health_entry` stays private in the codec, with `mob_bundle.rs`.
- `MobSignal::encode` is `pub(crate)` today. Its two callers, `entity_codec.rs` and
  `mob_trackers.rs`, move to the codec. The method becomes `pub`. It is a property of
  `MobSignal`, so it stays in the file of its type. No other item gets a wider visibility.

`SpawnLook` is `#[non_exhaustive]`, and `mob_trackers.rs` matches on it from the codec. The
match gets a wildcard arm that writes a warning and makes no tracker. This is the rule of the
skill `rust-style` for a match on such an enum from another crate. `entity_codec.rs` already
ends its match on the events with a wildcard arm. The attribute stays, because the dimension
crates build the enum and a new look must not break them.

The cut makes no placement. A cut step moves files across the line and changes only the edges
that cross it. Thus no count rests on a placement. `swing_recipients.rs`, `wire_id.rs` and
`mob_spawn.rs` stay as files, and the count is 15 with them.

After the cut, eight files of `replication` have one namer in the crate. Step 10 of the
migration is the placement pass for them. It can only lower the count.

| Item | File today | The one namer | Determination of RFD 14 |
|---|---|---|---|
| `PlayerData`, `MobReport` | `player_data.rs`, `mob_report.rs` | `replication_data.rs` | 9 |
| `Recipients`, `PlayerSpawn` | `swing_recipients.rs`, `player_spawn.rs` | `player_data.rs` | 21 |
| `MobSpawn` | `mob_spawn.rs` | `mob_report.rs` | 21 |
| `SpawnLook` | `spawn_look.rs` | `mob_spawn.rs` | 21 |
| `wire_id`, `record` | `wire_id.rs`, `encode.rs` | `mob_signal.rs` | 22 |

The witness is each crate that takes `replication` without the codec (determination 13 of RFD
14): `engine_shared`, `engine_host`, `engine_player`, `engine_player_death`,
`engine_entity_motion_replication`, `vanilla_item_entity`, `vanilla_falling_block`, and each
crate above them that is not above `engine_edge`. `replication` holds 334 lines after the cut.
The witnesses stop paying for the 4,765 lines of the 13 codec files. No external dependency
leaves a tree: the stand-alone tree of `replication` holds the same crate names before and
after the cut. `replication` drops its direct edges to `entity_type_key` and `rustc-hash`, and
the feature `wire` of `entity_attribute`.

The checks of the layout ran on the base `68ce534dc`. `cargo check --workspace --all-targets`
passes. The 28 tests of the two crates pass. The lint baseline loses the line `wide-directory`
of `replication` and gets no line: 42 findings, then 41. No test names an item that is not
`pub` for a production user.

Both crates hold no Bevy. They stay in `crates/engine/entity`, because `replication` depends on
`mcrs_engine_tile_delta`, a crate of `crates/engine/core`.

### `engine_host`

**`engine_channel`** holds the messages that cross between the host, the edge and a dimension:
`channel_types`, `command_handoff`, `dim_mail`, `held_joins`, `player_roster`, `to_coordinator`,
`to_muxer`. The set names no other file of `engine_host`.

**`engine_cells`** holds the dimension cells and the sub-app of a dimension: `dim`,
`dim_cells`, `dim_tick`, `cell_mail`, `sub_app_builder`, `entity_id_ranges`, `roster`, `join`,
`assign_global_entity_id`, `chunk_record_compression`, `synchronous_chunk_writes`, and
`autosave`. `autosave.rs` goes below, because the cells read `AutosaveCadence`. The feature
`world-access` moves with `dim_cells.rs`.

**`engine_host`** keeps the plugins of the server-wide state: `coordinator_plugin`,
`world_state`, `birth_clock`, `game_pause_host_plugin`, `world_clock_host_plugin`,
`server_state_host_plugin`, `ban_list_host_plugin`, `op_list_host_plugin`,
`whitelist_host_plugin`. It depends on `engine_cells`.

| Pair | Witness | The witness stops paying for |
|---|---|---|
| `engine_channel` below `engine_cells` | `command_engine`, `vanilla_command_set`, `vanilla_respawn`; `chat_server` through `command_engine` | `engine_cells` and `engine_host`. For `command_engine` also `engine_block`, `engine_registries`, `registry_load` and `assets` (measured). The other witnesses are not measured. |
| `engine_channel` below `engine_host` | the same crates | the same |
| `engine_cells` below `engine_host` | `vanilla_worldgen` names `DimCells`, `TickDimensions`, `TickDimensionsSet` only | `engine_host` only |

`console` names `CommandHandoff`, `SourceState` and `ToDim` of the channel, and `DimInputs` of
the edge. `dim_inputs.rs` names `TickDimensions`. Thus `console` keeps `engine_cells`.

### `engine_server`

RFD 7, determination 3, decided the crate `engine_login`. This RFD gives its file list and its
witness, and changes the list of RFD 7.

**`engine_login`** holds the phases of a session before play and at its end: `status`, `login`,
`configuration`, `join_sources`, `keep_alive`, `session_state`, `loopback_ops`, `shutdown`. It
names no item of the remainder.

**`engine_server`** keeps the assembly: `server_core_plugin`, `server_network_plugin`,
`dimension_worlds_plugin`, `engine_plugin`, `runner`, `between_ticks`, `server_thread`,
`world_options`, `world_open_error`, `require`, `data_pack`. It depends on `engine_login`.

RFD 7 put `server_network_plugin` in `engine_login`. That file requires
`DimensionWorldsPlugin`, so it would make an edge from the lower part to the upper part. It
stays in `engine_server`. RFD 7 did not list `join_sources` and `session_state`; they go with
their namers.

One edge goes from the upper part to the lower part: `server_thread` inserts the shutdown signal
of `shutdown`. `ShutdownPlugin` owns the system that reads the signal, so it registers that system.

The witness is `vanilla_command`. It names one item of the crate, `login::JoinLimits`. After
the cut it takes `engine_login` without `engine_server`. It stops paying for `engine_server`,
and with the cut of `engine_edge` for `engine_edge` and `mcrs_engine_muxer`. `registry_load`
stays in its tree through `engine_registries`.

### `engine_edge`

**`engine_bridge`** holds the session side of the edge: `bridge`, `bridge_queue`, `probes`,
`session`, `disconnect`, `dim_inputs`, `join`, `latency`, `online_count`, and the new file
`bridge_plugin`. A crate registers its own systems, so `MuxerPlugin` cannot register the
systems of the bridge after the cut. `BridgePlugin` registers them, and `MuxerPlugin` adds
`BridgePlugin`. Two systems of `engine_edge` order against the bridge through public system
functions: `forward_backlog` runs after `dispatch_encode`, and `forward_latency` runs after
`send_online_count`. The crate holds 11 entries with `lib.rs`. It also takes the feature
`telemetry-tracy`, because only `bridge.rs` and `disconnect.rs` read it.

**`engine_edge`** keeps the muxer side: `muxer_plugin`, `muxer_link`, `muxer_stage`,
`column_views`, `entity_replication`, `dim_outputs`, `dim_lifecycle`, `departure_routing`,
`backlog`, `forward_latency`, `batch_pacing`, `tick_wake`, `game_packets`, `packet_delivery`,
and 2 placements. It depends on `engine_bridge`. `mcrs_engine_muxer`, `mcrs_engine_link`,
`flume` and `replication_codec` are its own dependencies.

The 2 placements are types with derives only and one holder, `muxer_link.rs` (determination
21 of RFD 14): `muxer_placement.rs` (5 lines) and `tile_delta_log.rs` (13 lines, behind
`world-access`). `muxer_link.rs` is their one holder in the crate before the cut, so the
placements do not rest on the cut. `view_radius.rs` holds one constant, and
`entity_replication.rs` is its one reader. A constant that one file reads is a private detail
of that file, by the reasoning of determinations 9 and 21 of RFD 14 for types. It has no reader
outside the crate. Thus it goes into `entity_replication.rs` as a private constant.
`GAME_SERVERBOUND` of `game_packets.rs` is public, and the tests of `mcrs_minecraft_server`
read it, so the file stays. The crate ends at exactly 15.

| Witness | It names | It stops paying for |
|---|---|---|
| `console` | `DimInputs` | `engine_edge`, `mcrs_engine_muxer`, `replication_codec` |
| `engine_login` | items of `bridge`, `disconnect`, `join`, `session`, `latency` | the same |
| `vanilla_command` | `send_online_count`, and `JoinLimits` through `engine_login` | the same, and `engine_server` |

### `command_engine`

`system_message.rs` holds two functions that build an `OutboundPlayerPacket`: `system_message`
and `system_chat`. They move down to `engine_bus`, beside `to` and `send_own_entity_state`.
`chat_server` names only `system_chat`, so `chat_server` drops `command_engine` from its
manifest. It stops paying for `command_engine` and `engine_host`. The author did not measure which
other crates leave its tree.

**`command_context`** holds what a command handler reads while it runs: `context`,
`command_set`, `command_targets`, `dimension_targets`, `player_targets`, `dimension_entry`,
`player_entry`, `command_failure`, `invocation`, `modified`, `handler`, `running_command`,
`command_tree`.

**`command_effects`** holds what a command plugin adds to the app and what its handler does to
the server: `app_commands`, `call`, `registrar`, `command_tree_builder`, `handlers`,
`command_output`, `command_outbox`, `effect_queue`, `operator_broadcast`, `worlds`. It depends
on `command_context`.

**`command_engine`** keeps the pass and its plugin: `plugin`, `pass`, `executor`, `parse_line`,
`player_source`, `command_queue`, `command_event`, `command_limits`, `answer_suggestion`,
`command_tree_packets`. It depends on both.

The system `send_command_tree` leaves `command_tree.rs` for `plugin.rs` of `command_engine`. Only
that plugin registers the system, and the crate that registers a system owns it.

#### The line between the three crates

The first build of this cut put the registration on both sides of a boundary. The registrar and
the tree builder were in `command_context`, and `AppCommandsExt` was in `command_effects`. Thus
5 items became public for `command_effects` only: `CommandTreeBuilder::register`,
`Registration`, `Modifiers`, `HandlerKey` and `Handlers::insert`. The lint `shallow-module`
reported `command_context`:
it showed 32 of its 50 functions. The lint did not see 7 more functions that another crate
calls. This section counts the real callers, not the callers that the lint sees.

The cut follows one rule: an item goes to the lowest crate that holds all its readers.

- **The registration is one unit, and it is in `command_effects`.** Each crate that names
  `CommandRegistrar` also names `AppCommandsExt`: `vanilla_command`, `vanilla_access` and the
  tests of `mcrs_minecraft_server`. `vanilla_command_set` names neither. Thus `registrar.rs`,
  `CommandTreeBuilder` and the handler tables move to `command_effects`, beside
  `app_commands.rs`. The 5 items are private to that crate again.
- **`Handler` stays in `command_context`.** The tree and the running command hold it. The
  registrar builds it, so it gets the constructor `Handler::new` and three getters. The handler
  tables answer `Handlers::system(handler)`. `Handler::system_in` and
  `Handler::runs_in_any_world` go.
- **An item with readers only in the pass is in `command_engine`.** `CommandTreePackets`,
  `player_source` and `PlayerLevels` move there and become private. `level_of` goes into
  `player_source`, its one caller. `dimension_position` goes: the table answers `index_of`, and
  the pass searches its own buffer before it fills the table.
- **No foreign re-export.** `command_context` does not re-export `SourceState`. A caller imports
  it from `engine_channel`.
- **One way to do one thing.** `CommandContext::source` takes a `SourceState`.
  `CommandContext::source_of` goes. `CommandContext::graph` goes: the pass reads the resource
  `CommandTree`. `CommandTargets::player_count` goes: the iterator of the players has a length.
- **`CommandTargets` is two tables.** One type had 12 functions for two different sets of keys.
  `DimensionTargets` answers by index, by label and by name. `PlayerTargets` answers by session
  and by name. `CommandTargets` holds the two tables as public fields and has no function. It
  stays one resource, because it is one snapshot with one owner: the pass fills it, takes it out
  of the world and lends it to `Worlds`. Two resources are the alternative. They cost one more
  accessor on `CommandContext` and one more loan to `Worlds`, and they give no reader a smaller
  dependency. A getter that returns the slice of the dimensions is not a solution: 6 callers
  then search or index the slice, and the lint `field-leak` reports it. The lookups stay
  methods of the table.

These functions have a caller in another crate after the cut. No list is longer than 7. Four
lists hold exactly 7 (see "Open questions").

| Crate | Type | Functions |
|---|---|---|
| `command_context` | `CommandContext` | `arg`, `opt`, `source`, `lookup`, `targets`, `line` |
| `command_context` | `DimensionTargets` | `iter`, `get`, `index_of`, `named`, `rebuild` |
| `command_context` | `PlayerTargets` | `iter`, `get`, `get_mut`, `named`, `rebuild` |
| `command_context` | `CommandFailure` | `translate`, `failed`, `text` |
| `command_context` | `Handler` | `new`, `command`, `branch`, `world` |
| `command_context` | `CommandTree` | `new`, `graph` |
| `command_context` | `Invocation` | `new`, `stage` |
| `command_effects` | `AppCommandsExt` | `add_command`, `add_modifying_command`, `add_command_effect` |
| `command_effects` | `CommandRegistrar` | `literal`, `arg` |
| `command_effects` | `NodeRef` | `requires`, `runs`, `redirect`, `modify`, `fork`, `in_any_world`, `id` |
| `command_effects` | `CommandOutput` | `send`, `tell`, `success`, `fork`, `effect` |
| `command_effects` | `Worlds` | `new`, `targets`, `world_mut`, `teleport`, `set_game_mode`, `edit_clock` |
| `command_effects` | `CommandTreeBuilder` | `freeze` |
| `command_effects` | `Handlers` | `system` |
| `command_engine` | `CommandPlugin` | `new` |

`RunningCommand`, `CommandOutbox` and `CommandTargets` are plain data with public fields. Each
is a resource that its plugin makes with `Default`.

`RegistrationError` is in `registrar.rs`, because `CommandTreeBuilder::register` returns it.

#### `mcrs_command_graph`

The lint also reports `mcrs_command_graph`: `GraphBuilder` shows 8 functions. The finding is old.
A type annotation in the old `plugin.rs` hid one call from the lint.

`GraphBuilder::order_children` goes. `GraphBuilder::freeze` takes the order of the children of
the root. This changes the method that RFD 29 added.

- An order is correct only when the node has all its children. A call before a later
  registration leaves the new child out of the order. `freeze` is the one point where the list
  is complete.
- The method had one caller. That caller gave the root and called `freeze` in the next line.
- A caller that has no order gives an empty list.

`GraphBuilder` then shows 7 functions: `new`, `literal`, `argument`, `executes`, `redirect`,
`link`, `freeze`. `Graph` shows 6: `node`, `node_count`, `nodes`, `followed_redirect`,
`argument`, `short_usage`.

#### The witnesses

| Pair | Witness |
|---|---|
| `command_context` below `command_effects` | `vanilla_command_set` names `CommandContext`, `CommandSet`, `CommandTargets`, `CommandFailure` only |
| `command_context` below `command_engine` | `vanilla_command_set` |
| `command_effects` below `command_engine` | `vanilla_command` and `vanilla_access` name no item of the pass; `mcrs_minecraft_server` adds `CommandPlugin` |

In each pair the witness stops paying for the sibling crate only. No external dependency leaves
a tree. The manifest of `command_context` loses `engine_bus`, `engine_shared`, `protocol_game`,
`bytes` and `thiserror`. Each stays in its stand-alone tree through another dependency
(measured: 355 lines). The cut passes determinations 13 and 15 of RFD 14. The maintainer decides
if that is enough (see "Open questions").

### The checks

After each step, `ls <crate>/src | wc -l` gives the count of the table. For each witness row,
`cargo tree -i <part> -e normal --prefix none --workspace` holds the witness, and the same
command for the other part does not. For the first row of `engine_shared`, the stand-alone tree
of `engine_columns` holds none of `mcrs_minecraft_network`, `tokio`, `mcrs_minecraft_save` and
`mcrs_minecraft_replication`.

Two rows go into `crates/profiles.json`. They keep a boundary of today true.

| Profile | Crate | Refuses |
|---|---|---|
| `kernel-caller` | `mcrs_minecraft_replication` | `bevy*`, `tokio` |
| `kernel-caller` | `mcrs_minecraft_replication_codec` | `bevy*`, `tokio` |

### The texts that change

- RFD 6 is in the state prediscussion. It gives a new design for the messages of
  `engine_channel` and for the edits of `server_edit.rs`. This RFD moves those files and does
  not change them. The author did not read the proposal of RFD 6 in full; the step that lands
  second corrects its file list.
- RFD 7 is in the state prediscussion. Its determination 3 and its section "Related splits" get
  the file list of `engine_login` of this RFD. Its table of crates gets the 10 new crates.
- RFD 14, table of the sub-group directories: the row of `crates/engine/host` gets the seven
  crates of this RFD, and a new row gives `crates/engine/command`. RFD 14 is published, so it
  gets a dated note.
- `.agents/rules/simulation.md`: the `paths` line of `replication` gets the line of
  `replication_codec`.
- `docs/crates.md` comes from `cargo run -p xtask -- crate-map`.
- Each step corrects the paths of the files that it moves in `docs-site/src` and in
  `xtask/src/checks.rs`.

## Migration

Each step is one job of one implementer and one `refactor` pull request. A step changes no
behaviour. A step removes the line of its crate from `.deslop-please.allow`.

1. **The directories.** Alone, and first. Move `engine_host`, `engine_edge` and `engine_server`
   to `crates/engine/host`, and `command_engine` to `crates/engine/command`, by the list of
   edits of RFD 14, section "Migration". Entries: no change. `crates/engine/core` goes from 13
   to 9 crates. The hub adds 3 crates there, so the move must come before the hub: 13 and 3 is
   a new finding. Conflicts: each later step.
2. **`PacketKind` moves to `protocol`.** Crates: `protocol`, `network`, `engine_shared`,
   `engine_edge`, and the example `tick_load` of `mcrs_minecraft_server`. Files: the enum of
   `network/src/metrics.rs`. Entries: `protocol` 12, then 12 or 13. Check: the stand-alone tree
   of `protocol` does not change. Conflicts: step 3 (`bus.rs`).
3. **The hub: `engine_shared`.** Alone. Crates: `engine_shared`, the 3 new crates, and the
   manifest and the `use` lines of its 24 direct users. Files: `bus.rs` splits into
   `outbound.rs` and `inbound.rs`; 6 files to `engine_bus`; 3 to `engine_access`; 2 to
   `engine_dimensions`; `dimension_order.rs` ends. Entries: 26, then 14, 8, 4 and 3. Witness
   pairs: the table of "`engine_shared`". Conflicts: each other step.
4. **`replication`.** Crates: `replication`, `replication_codec`, `engine_edge` (5 files that
   name the codec, and the manifest), and the dev-dependencies of `mcrs_minecraft_server`.
   Files: 13 to the codec; `Pose` from `delta_base.rs` to the new `pose.rs`; no placement.
   Entries: 27, then 15 and 14. Check: the witness list, the two profile rows, and the lint
   baseline with one line less and no new line. Conflicts: step 8 (the files of
   `engine_edge`). It can run beside step 5; the shared files are the root `Cargo.toml` and
   `engine_edge/Cargo.toml`.
5. **`engine_host`.** Crates: `engine_host`, `engine_channel`, `engine_cells`, and its 9 direct
   users. Files: 7 to the channel; 12 to the cells. Entries: 29, then 10, 8 and 13. Witness
   pairs: the table of "`engine_host`". Conflicts: steps 6, 7 and 8 (the `use` lines of
   `command_engine`, `engine_server` and `engine_edge`).
6. **`command_engine`.** After step 5. Crates: `command_engine`, the 2 new crates,
   `engine_bus`, `chat_server`, `vanilla_command`, `vanilla_command_set`,
   `mcrs_minecraft_server`, `vanilla_access`, and `mcrs_command_graph` with the tests of its
   users. Files: `system_message.rs` to `engine_bus`; 13 to the context; 10 to the effects.
   Entries: 30, then 11, 14 and 11; `engine_bus` 9. The step also changes
   `GraphBuilder::freeze`. Witness pairs: the table of "`command_engine`". Conflicts: step 7
   (the manifests of `vanilla_command` and `mcrs_minecraft_server`).
7. **`engine_server`.** After step 5. Crates: `engine_server`, `engine_login`,
   `vanilla_command`, `mcrs_minecraft_server`, `client`. Files: 8 to `engine_login`. Entries:
   20, then 12 and 9. Witness: `vanilla_command`. Conflicts: steps 6 and 8.
8. **`engine_edge`.** After steps 4 and 7. Crates: `engine_edge`, `engine_bridge`,
   `engine_login`, `engine_server`, `console`, `vanilla_command`, `mcrs_minecraft_server`.
   Files: 9 to the bridge and the new `bridge_plugin`; 2 placements; `view_radius` into
   `entity_replication`. Entries: 27, then 15 and 11. Witnesses: `console`,
   `engine_login`, `vanilla_command`. Conflicts: none after it.
9. **The texts.** RFD 7, the note in RFD 14, `.agents/rules/simulation.md`.
10. **The placement pass of `replication`.** After step 4. Crate: `replication`. Files: the
    table of "`replication`". Entries: 15, then fewer. Four rows are chains: the namer of one
    row is the item of another row. Determination 17 of RFD 14 says that the rule runs one
    pass, so the step needs a ruling on the chains first (see "Open questions"). Conflicts:
    none.

Steps 1, 2 and 3 are one migration after the other. Then at most three steps are open at one
time, as `AGENTS.md` says.

## Options not chosen

- **Keep `PacketKind` in `network`.** Then `engine_bus` holds `network` and `tokio`, and
  `engine_columns` saves only `save` and `replication`. A function `kind` in `engine_edge` is a
  property of a type in the crate of its user, which RFD 26 refuses.
- **`ops.rs` in `engine_access`.** `engine_player` reads `OpList`, so no crate builds without
  the lists then, and the cut has no witness.
- **The persisted registry as a crate.** `InboundPlayerSpawn` names `PersistedSnapshot`, and
  `engine_player` names both. No crate takes one without the other.
- **`engine_login` with `server_network_plugin`, as RFD 7 lists it.** The lower part then names
  `DimensionWorldsPlugin` of the upper part.
- **Move `JoinLimits`, `DimInputs` and `send_online_count` down to `engine_shared`.** Then
  `engine_server` and `engine_edge` have one user and no witness, and step 6 of RFD 26 applies.
  The items stay, and their users are the witnesses.
- **`engine_cells` above the state plugins.** `coordinator_plugin.rs` adds each plugin, so it is
  the top. `vanilla_worldgen` is a witness only when the cells are the lower part.
- **The cut of `replication` at the nine files that hold the state of the edge.** This was the
  first text of this RFD. It left `delta_base`, `move_choice`, `mob_bundle` and
  `subject_attributes` in `replication`, because `Pose` and `health_entry` are in two of them.
  Only the codec calls the methods of their types. Thus 30 items had to become `pub` for one
  user, and `replication` got a `shallow-module` finding: it showed 20 of its 32 functions.
  That cut also reached 15 entries only with three placements, so the placements carried the
  count.
- **A cut of `replication` with `SpawnLook` exhaustive.** The codec then needs no wildcard arm,
  and a new look is a build error in the codec. It is also a build error in each crate outside
  the workspace that matches on the enum. The attribute stays.
- **The two parts of `replication` in layer 4.** `replication` depends on
  `mcrs_engine_tile_delta`, which is in a directory of layer 5. That crate moves first, and
  the move is not in this scope.
- **A cut of `engine_edge` at the stage that runs on the link.** `column_views.rs` and
  `muxer_stage.rs` name `engine_shared` and `engine_world`, so the layer test of RFD 26 fails.

## Open questions

1. **`PacketKind` in `protocol`.** The type has five variants for the telemetry of the bridge.
   Is `protocol` its owner? Without this move the hub cut pays less (see "Options not chosen").
   Determination: yes. The delegate of the maintainer settled this question. `protocol` owns
   `PacketKind`.
2. **A witness that saves a sibling crate only.** Seven boundaries remove no external
   dependency: `engine_access`, `engine_dimensions`, `engine_cells` against `engine_host`,
   `replication_codec`, `engine_login`, and the two boundaries of `command_engine`. Each passes RFD 14. Does the
   maintainer accept them, or does one of these crates need another design?
3. **The placement after a cut.** `replication` and `engine_edge` end at exactly 15 entries.
   `wire_id.rs` holds one function, and `mob_spawn.rs` one struct with derives. Two of its three
   placements are valid only after the cut, when `mob_trackers.rs` is in the other crate.
   Determination 17 of RFD 14 says that the rule runs one pass. Does a pass in a new crate
   count?
   Determination for `replication`: the delegate of the maintainer settled it. The cut makes no
   placement, and `replication` holds 15 entries without one. Each of the three placements is a
   correct reading of determination 21 or 22 after the cut. A step must not use such a reading
   to reach its count. The question stays open for the chains of step 10: `SpawnLook` goes to the file of `MobSpawn`, and `MobSpawn` goes to the file of
   `MobReport`, which goes to `replication_data.rs`.
   Determination for `engine_edge`: the delegate of the maintainer settled it. `muxer_link.rs`
   is the one holder of `MuxerPlacement` and `TileDeltaLog` in the crate before the cut. The
   two placements are thus valid without the cut, and step 8 makes them.
4. **The names.** `engine_bus`, `engine_access`, `engine_dimensions`, `engine_channel`,
   `engine_cells`, `engine_bridge`, `command_context`, `command_effects`, `replication_codec`.
5. **The directory `crates/engine/command`.** Without it `crates/engine/core` holds exactly 15
   crates.
6. **The lobby.** RFD 2 names a lobby as a user. The closed table of RFD 26 has no row for it.
   A row needs a list of refused costs, for example `save`, `region_disk` and `anvil`. With
   such a row, `persisted_registry.rs` and the two lists get a profile witness. This RFD does
   not use it.
7. **`clock.rs` in `engine_bus`.** `engine_columns` reads `GameTime`. Its owner by concept is
   `engine_world`, which has 23 entries and its own line in the baseline. The file moves again
   when RFD 7 cuts `engine_world`.

8. **The lists of `command_engine` that hold exactly 7.** `command_context` shows 7 types,
   `command_effects` shows 7 types, `NodeRef` shows 7 functions and `GraphBuilder` shows 7
   functions. One more public function with a caller in another crate brings a
   `shallow-module` finding back. The cut has no margin.
9. **The name `command_effects`.** The crate now holds the registration and the effects. Does
   it need a name that covers both?
10. **A record that another crate builds.** `pass.rs` builds `PlayerEntry` and `DimensionEntry`
    by literal, and they have public fields only. Does the constructor rule apply to such a
    record? With two constructors `command_context` shows 9 types.

## What would reopen this

- A step finds an edge that the search of `crate::` paths did not see, for example through a
  macro or a glob import.
- `protocol` cannot own `PacketKind`.
- The maintainer refuses a witness that saves a sibling crate only.
- RFD 6 lands its shared state first. Then `server_edit.rs` and the three list plugins have a
  new owner, and the counts of `engine_shared` and `engine_host` change.

## Objections

The review pass of RFD 1 did not run. No objection is recorded.

## References

- RFD 2: Mission, principles and values. `docs/rfd/0002-mission-principles-values.md`.
- RFD 6: The host and dimension boundary. `docs/rfd/0006-host-dimension-boundary.md`.
- RFD 7: Crate map of the engine layer. `docs/rfd/0007-engine-crate-map.md`.
- RFD 14: The crate rule and the sub-group directories of a layer.
  `docs/rfd/0014-crate-rule-and-layer-groups.md`.
- RFD 26: The cut criteria for a crate that has no witness.
  `docs/rfd/0026-crate-cut-criteria.md`.
- RFD 29: Cut the vanilla commands into three crates. `docs/rfd/0029-vanilla-command-cut.md`.
- `.agents/rules/simulation.md`, `crates/profiles.json`.

## Status

2026-12-09: first text. The author measured the facts at commit `a8f72dfd5`. No determination
exists.

2026-12-09: the delegate of the maintainer settled open question 1. `protocol` owns
`PacketKind`. Step 2 moved the type, and step 3 cut the hub.
`vanilla_access` now holds the plugins and the commands of the ban list and the whitelist. It
uses the list types and does not own them. `engine_host` also names the list types, and it
cannot depend on a vanilla crate. Thus `engine_access` keeps the three files of the proposal.

2026-12-09: the delegate of the maintainer changed the cut of `replication`. An implementer
built the first cut. It put `DeltaBase`, `MoveChoice`, `Entries`, `LivingEntries` and
`SubjectAttributes` in one crate and each caller of their methods in the other. The lint
baseline got a `shallow-module` line for `replication`, and 30 items became `pub`. The new line
follows the reader of a value: the four files that only the edge reads go to the codec, and
`Pose` gets a file in `replication`. Step 4, the table of the crates and open question 3 have
the new text, and step 10 is new. The delegate proved the layout on the base `68ce534dc`.

2026-12-09: the delegate of the maintainer changed the cut of `command_engine`. An implementer
built the first cut. It put the registrar and the tree builder in `command_context` and their
only caller in `command_effects`. The lint baseline got two `shallow-module` lines, for
`command_context` and for `mcrs_command_graph`. The new line follows the reader of an item: the
registration is one unit in `command_effects`, the items of the pass are in `command_engine`,
and `CommandTargets` is two tables. `GraphBuilder::freeze` takes the order of the root. The
section "`command_engine`", the table of the crates and step 6 have the new text. The delegate
proved the layout on the base `cda2515de`: the lint reports 32 findings, and no line is new.
