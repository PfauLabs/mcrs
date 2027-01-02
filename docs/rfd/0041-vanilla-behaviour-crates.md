# RFD 41: The vanilla behaviour crates and the place of each vanilla command

- Authors: andreypfau
- State: prediscussion
- Labels: crate, command

This RFD closes the `wide-directory` finding of `mcrs_minecraft_vanilla_command`. It tests one
direction: a command is the face of a behaviour, and the behaviour is a crate of layer 6. It
gives the test that makes a crate `vanilla_*` a refused cost of RFD 26. It applies that test to
each candidate, and it gives the crates, the witnesses and the steps. Read it before you move a
command file, add a command, or move the ban list, the whitelist, the weather or a game rule.

The result has four parts.

- One behaviour crate passes today: `vanilla_access`, the ban list and the whitelist of a
  dedicated server. Its witness is a production crate, the client.
- The weather, the game rules, the pace of the tick and the world clock do not pass today. The
  engine reads their state, and what is left for a vanilla crate is one helper. Section "B,
  second reading" proposes that crate again, as a question for the maintainer.
- The selector does not become public. It gets no second user, and it fails the full count.
- After steps 1 to 4 of this RFD, `vanilla_command` has 24 files.

The amendment of 2026-12-09 adds a second result. RFD 36 cuts the engine core, and the author
measured each command file against its crates.

- The crates of RFD 36 give no boundary inside `vanilla_command`. They change what a file
  costs. They do not change who takes the commands: `mcrs_minecraft_server` stays the one user.
- The cause is the model of the crate. It is a list with one file for each command, so it
  grows with the game. The old step 5 cut the list in two, and no user takes one half.
- The new model is: the owner registers. A command lives in the crate of layer 6 whose plugin
  applies its effect. Steps 5 to 9 replace the old step 5.
- The first text of the amendment did not reach the count of 15: it gave 17 files, and 16
  after step 10 of RFD 6.

The note of 2026-12-09 "step 7 is settled" adds a third result. The author measured the crate
after steps 1 to 5 and after steps 4 to 6 of RFD 36.

- Step 7 runs. The crate `vanilla_server_state` takes three systems that hold a vanilla rule
  and that `engine_host` holds today, and five command files.
- Step 8 applies determination 9 of RFD 14 to `ForcedColumns`. The type moves into
  `forceload.rs`.
- After step 8, `vanilla_command` has 15 entries in `src/`. The count does not wait for RFD 6.

Names in this RFD drop the prefix `mcrs_minecraft_`.

**Superseded in part**: the crate `body_grid` no longer exists. See
[RFD 58](0058-entity-physics-pass.md), "The push neighbours".

## Problem

`vanilla_command` has 22 entries in `src/`: 20 files, the module directory `world/` with 8 files,
and `world.rs`. It holds 19 command files. `.deslop-please.allow` holds its line. RFD 26 refuses
a module directory as a way to lower a count, so the real count is 28 files, without `world.rs`.

RFD 29 is published. Its steps 1 to 4 are done: the order of the root, the placement, the end of
the duplicate view, and the crate `vanilla_command_set`. Its step 5 is not done.

The text of RFD 29 on this branch is not its last text. The branch `deslop-vcmd-rfd5`, commit
`92cb0a70a`, adds a status entry. It says that the pair `vanilla_command_server`,
`vanilla_command` has no witness: the entity part holds a refused cost only through `summon.rs`,
and one file is not a part. That text puts RFD 29 back to the state discussion.

A draft with the number 32 (branch `deslop-vcmd-domain`, commit `0cab28098`) tested a second
model. It found that a command is a thin face over state that a crate of the engine owns. It
named five changes, A to E, and it left six questions open. The coordinator asked this RFD to
design those changes and to settle one question: is a crate `vanilla_*` that holds a behaviour a
refused cost of RFD 26?

## What is known

The author read the facts on the branch `d2-rfd-vanillacmd` at commit `a8f72dfd5`. Each
`cargo tree` command ran with `CARGO_BUILD_RUSTC_WORKSPACE_WRAPPER=` in the environment. A
statement of this section is a measurement, unless it says "RFD 29" or "derived".

### The users and the trees

`cargo tree -i mcrs_minecraft_vanilla_command -e normal --workspace --prefix none` lists three
users: `mcrs_minecraft_server`, `mcrs_minecraft_client` and the root package `mcrs`. The client
and `mcrs` take the crate through `mcrs_minecraft_server`.

The stand-alone tree is the command of RFD 26:
`cargo tree -p <crate> -e normal --prefix none --config 'resolver.feature-unification="selected"'`.
Each count includes the root crate.

| Crate | Crates in the tree | Crates `vanilla_*` | Notes |
|---|---|---|---|
| `vanilla_command` | 412; 396 with `--no-default-features` | 3 | itself, `vanilla_command_set`, `vanilla_item_entity` |
| `vanilla_command_set` | 385 | 1 | itself |
| `mcrs_minecraft_server` | 481 | 13 | holds `engine_server` and `command_engine` |
| `mcrs_minecraft_client` | 680 | 13 | holds `mcrs_minecraft_server` and `vanilla_command` |
| `mcrs` | 490 | 13 | the server program |
| `player_motion_state` | 13 | 0 | no `bevy_ecs`, no `tokio` |
| `engine_shared` | 341 | 0 | |
| `engine_host` | 370 | 0 | |
| `engine_server` | 381 | 0 | |
| `engine_columns` | 351 | 0 | 29 entries, a line in the allow file |

### The other checks

- No open pull request touches `vanilla_command`, `vanilla_command_set`, `engine_shared`,
  `engine_host` or `engine_server`. `gh pr list --state open` lists #1217, #1205, #1158, #1145
  and #707.
- `tools/mcrs_minecraft_update/src/owners.rs` names none of these crates. No file of this RFD is
  generator-owned.
- Eight files of `docs-site` name a path below `mcrs_minecraft_vanilla_command/src`:
  `data/status.yml`, and in `content/docs/en`: `crates/overview.mdx`, `plugins/players.mdx`,
  `plugins/commands.mdx`, `plugins/damage-and-death.mdx`, `start/faq.mdx`,
  `concepts/parallel-tick.mdx` and `reference/commands.mdx`.
- RFD 36 designs the cuts of `engine_shared`, `engine_host` and `engine_server`. The first
  text of this RFD came before it. Section "What this RFD needs from the engine" gives the
  points for it.

### The owner of the state of each command

The author read the `use` lines of each command file and searched the workspace for each state
type.

| State | Value type lives in | Readers outside the commands |
|---|---|---|
| `BanList`, `Whitelist` | `engine_shared` | `engine_server` (`login.rs`, `server_network_plugin.rs`), `engine_host` (5 files), `vanilla_command_set` (`set.rs`, for the names of the argument), `mcrs` (`main.rs`) |
| `OpList` | `engine_shared` | `engine_player` (3 files), `engine_server` (3 files), `engine_host`, `mcrs_minecraft_server`, `mcrs_minecraft_client` (`local_server.rs`), `mcrs` |
| `GameRules` | `engine_world` | `engine_block`, `engine_physics`, `engine_player`, `engine_host`, `save`, four crates `vanilla_*` |
| `TickPace` | `engine_world` | `engine_world` (`server_loop.rs`), `engine_block`, `engine_edge`, `engine_player`, `engine_host` |
| `GameTime` | `engine_shared` | `engine_block`, `engine_columns`, `engine_player` (5 files), `engine_player_death`, `engine_host` |
| `WorldClocks`, `AdvanceTime` | `environment`, layer 4 | `engine_host`, the client |
| `Weather` | `engine_shared` | `engine_host` only: `server_state_host_plugin.rs` and `world_state.rs`, which saves it |
| `ForcedColumns` | `vanilla_command` | none. No system reads the set. |

- `DimInput` and `DimOutput` of `engine_host` hold one closed field for each of these values and
  one for each edit kind. A crate above the engine cannot add a field. RFD 6 gives the generic
  form, and its step 2 is not done.
- `CoordinatorPlugin` of `engine_host` adds `BanListHostPlugin`, `WhitelistHostPlugin`,
  `OpListHostPlugin`, `WorldClockHostPlugin` and `ServerStateHostPlugin`.
- `login.rs` of `engine_server` holds the gate. `Admission::admit` refuses a banned profile and a
  profile that the whitelist does not allow. The observer `enforce_bans` ends the connections of a
  profile that the ban list refuses after an edit. An edit of the whitelist ends no connection.
- `local_server.rs` of the client names `OpList`. It names no ban list and no whitelist. `mcrs`
  reads the three lists from their files.

### The needs of each file after RFD 36

The author made this measurement on the branch `d2-rfd-vanillacmd2` at commit `f406832b5`. The
trees have the counts of commit `a8f72dfd5`: `vanilla_command` 412, `vanilla_command_set` 385.
A count is the number of crate names in a stand-alone tree.

The crates of RFD 36 do not exist yet. Thus each line that names one of them is derived: the
author read the items that each file names outside its test module, and took the new crate of
each item from the file lists of RFD 36.

| Files | Items of the engine that they name | Crates after RFD 36 (derived) |
|---|---|---|
| each command file | `Call`, `CommandOutput`, `EffectQueue`, `Worlds`, `CommandRegistrar`, `CommandFailure` | `command_effects`, `command_context` |
| each command file | `VanillaCommands`, `VanillaContext`, the two views | `vanilla_command_set`: the floor |
| `ban.rs`, `whitelist.rs` | the lists, `edit_bans`, `edit_whitelist` | `engine_access`, `engine_channel` |
| `op.rs` | `OpList`, `edit_ops` | `engine_shared`, `engine_channel` |
| `time.rs` | `EditClock`, `GameTime` | `engine_bus` |
| `gamerule.rs`, `tick.rs`, `weather.rs`, `server_change.rs` | `ServerEdit`, `edit_server`, `GameRules`, `TickPace` | `engine_shared`, `engine_channel`, `engine_world` |
| `list.rs` | `JoinLimits`, `DimensionBuild` | `engine_login`, `engine_world` |
| `world/plugin.rs` | `send_online_count`, `announce_tick_state`, `system_message` | `engine_bridge`, `engine_host`, `engine_bus` |
| `fill.rs` | `CommandHandoff`, `DimMail`, `BlockCommandsExt`, `BlockTurn`, `GameRules` | `engine_channel`, `engine_block`, `engine_world` |
| `forceload.rs`, `gamemode.rs`, `teleport.rs`, `data.rs`, `select.rs` | items of `engine_player` and `engine_world` | the floor |
| `damage.rs`, `kill.rs`, `mob_hit.rs` | `PendingHits`, `DamageRequest` | the floor: `engine_damage` |
| `attribute.rs` | `MobAttributes`, `AttributeEdit` | `engine_mob_attributes` |
| `summon.rs` | `MobSpawnRequest`, `ItemSpawnRequest` (superseded: `summon` spawns a bundle) | the floor, and `vanilla_item_entity` with 6 crates below it |
| `locate.rs` | the generator and the structures | the 16 crates of the feature `locate` |

The floor is the tree of `vanilla_command_set`. After RFD 36 it loses `engine_host`,
`engine_block`, `engine_registries`, `registry_load` and `assets`, because the set and
`command_context` name only items of `engine_channel` (derived from the witness rows of RFD 36).

These facts are measured at commit `f406832b5`.

- `cargo tree -i mcrs_minecraft_vanilla_command -e normal --workspace --prefix none` lists
  `mcrs_minecraft_server`, `mcrs_minecraft_client` and `mcrs`. RFD 36 adds no user.
- The tree of `vanilla_command` with `--no-default-features` holds one worldgen crate,
  `worldgen_key`, and three crates `vanilla_*`: itself, the set and `vanilla_item_entity`.
- The trees of `vanilla_worldgen` (412 crates) and of each other crate `vanilla_*` outside
  `crates/vanilla/command` hold no `command_engine` and no `vanilla_command_set`.
- The tree of `vanilla_command_set` holds 15 crates that the tree of `vanilla_worldgen` does
  not hold: the set, `command_engine`, `mcrs_command`, `command_argument`,
  `command_argument_vanilla`, `command_coordinate`, `command_registry`, `nbt_path`,
  `engine_physics`, `engine_damage`, `engine_entity_motion`, `entity_tick`, `body_grid`,
  `collision_query` and `collision_table`.
- The users of `vanilla_worldgen` are `mcrs_minecraft_server`, `mcrs_minecraft_client` and
  `mcrs`. Each holds the set today. The client names `vanilla_worldgen` in the feature
  `singleplayer`, which also names `mcrs_minecraft_server`.
- `attribute.rs` triggers the event `AttributeEdit`, and a plugin of `engine_mob_attributes`
  applies it. `Worlds::set_game_mode` calls `engine_player`. `list.rs` reads the players of the
  command targets and `JoinLimits`.
- `vanilla_worldgen` has 14 entries. One is `generation_tests.rs`.
- The registration is free of the crate: a plugin of each crate calls `add_command` and
  `add_command_effect` of `AppCommandsExt`. `ROOT_ORDER` of the set gives the order of the
  root, so the `commands` packet does not depend on the crate that registers a command
  (step 1 of RFD 29, done).
- `Worlds` of `command_engine` has the methods `teleport`, `set_game_mode` and `edit_clock`.
  It has no method for a `ServerEdit`. `server_change.rs` holds that function and a wrapper
  type, in 10 lines.
- `server_state_host_plugin.rs` of `engine_host` has 75 lines. Its observer sets `AdvanceTime`
  from the rule `advance_time`, and one system counts the clear weather.
- 12 test files of `mcrs_minecraft_server` add `VanillaCommandsPlugin` without
  `WorldCommandsPlugin`. No production crate adds one without the other.
- `tools/mcrs_minecraft_update/src/owners.rs` names none of `vanilla_worldgen`, `engine_host`
  and `command_engine`. The open pull requests are the five of section "The other checks".
- Two files of `docs-site` name a file that steps 5 to 8 move: `data/status.yml` and
  `content/docs/en/reference/commands.mdx`.

### The selector

Seven command files name `select.rs`: `attribute`, `damage`, `data`, `execute`, `gamemode`,
`kill` and `teleport`. None of `ban`, `whitelist`, `op`, `time`, `weather`, `gamerule`, `tick`,
`fill`, `forceload`, `list` and `locate` names it. RFD 29, determination 2, gives the full count:
the set with the selector shows 22 functions and hides 12, and a crate of `entity_view.rs` and
`select.rs` shows 15 and hides 5. Each fails.

### The relative move

`relative_move.rs` builds the relative form of a teleport: the position, the look and the flags
of the position packet. It names `bevy_math`, `core`, `protocol_game` and `trig`, and no crate
with `bevy_ecs`.

`player_motion_state`, a rules crate, holds the type `Teleport` with the flags `Relative` and the
function that applies it. `teleport.rs` of `engine_player` builds a `Teleport` in `teleport_to`
and turns `Relative` into the flags of the packet bit for bit. Thus `relative_move.rs` is a
second model of one rule, and the owner of the rule is `player_motion_state`. That crate has 4
entries.

### The state after steps 1 to 5

The author made this measurement on the branch `d2-r41-s7-design` at commit `e174fe379`. Steps
1 to 5 of this RFD and steps 4 to 6 of RFD 36 are merged. Step 6 of this RFD and step 7 of
RFD 36 are not merged.

`vanilla_command` has 18 entries in `src/`: 16 files, `world.rs`, and the directory `world/`
with 7 files. Thus it has 23 files without `world.rs`. `.deslop-please.allow` has 31 lines, and
one is the line of this crate.

| Crate | Entries of `src/` |
|---|---|
| `vanilla_access` | 8 |
| `vanilla_command_set` | 4 |
| `vanilla_worldgen` | 14 |
| `engine_host` | 8 |
| `engine_channel` | 8 |
| `engine_cells` | 14 |
| `command_context` | 14 |
| `command_effects` | 11 |
| `command_engine` | 11 |

The stand-alone trees:

| Tree | Crates |
|---|---|
| `vanilla_command_set`, the floor | 363 |
| `command_effects` | 351; the floor holds each of its crates except the crate itself |
| `vanilla_command` | 434 |
| `vanilla_command` with `--no-default-features` | 417 |
| `vanilla_access` | 412 |
| `engine_host` | 391 |
| `engine_edge` | 394 |
| `engine_server` | 403 |
| `mcrs_minecraft_server` | 513 |

The tree of `vanilla_command` with `--no-default-features` holds 54 crates that the floor does
not hold. Three of them are `engine_server`, `engine_edge` and `engine_host`. These files name
them outside a test module:

| Crate | Files of `vanilla_command` that name it | Item |
|---|---|---|
| `engine_server` | `list.rs` | `JoinLimits` |
| `engine_edge` | `world/plugin.rs` | `send_online_count`, as an order of `report_sprint` |
| `engine_host` | `world/plugin.rs` | `announce_tick_state`, as an order of `report_sprint` |
| `engine_bus` | `time.rs`, `world/plugin.rs` | `EditClock`, `GameTime`, `system_message` |
| `environment`, `environment_key`, `command_registry` | `time.rs` | the clocks |
| `game_rule` | `world/gamerule.rs` | the rule definitions |

The author built two scratch manifests and deleted them after the measurement. `cargo tree`
reads only the manifests.

| Scratch tree | Crates |
|---|---|
| `vanilla_command` with `--no-default-features`, without the eight dependencies of the table above | 401 |
| `vanilla_server_state` with the dependencies of `time`, `gamerule`, `weather` and `tick` | 365 |
| the same, and `engine_host` | 408 |
| the same, and `engine_host` and `engine_edge` | 411 |
| the same, and `engine_server` and `engine_world` for `list.rs` | 412 |

`plugin.rs` and `list.rs` are the only namers of `engine_world`. It is the ninth dependency
that leaves the manifest of `vanilla_command`. The tree of 401 crates is measured without the
first eight.

- The tree of 365 crates is the floor, `command_effects` and the crate itself.
- The 16 crates that `vanilla_command` loses are `engine_server`, `engine_edge`, `engine_host`,
  `engine_cells`, `engine_block`, `engine_dimensions`, `engine_registries`, `registry_load`,
  `assets`, `simulation`, `block_behaviour`, `block_break`, `replication_codec`,
  `mcrs_engine_muxer`, `bevy_state` and `bevy_state_macros`.

These facts are read from the code at the same commit.

- `server_state_host_plugin.rs` of `engine_host` has 73 lines. It names two game rules. Its
  observer sets `AdvanceTime` from the rule `advance_time`. Its system `advance_weather` counts
  the clear weather down only when the rule `advance_weather` is on.
- `world_state.rs` of `engine_host` sets `AdvanceTime` from the same rule a second time, after
  it loads the rules of a save that holds rules. It reads and saves the resource `Weather`. It
  does not name `advance_weather`. Thus the count of the clear weather needs no plugin point
  for the save.
- `AdvanceTime` has other writers. `native.rs` and `web.rs` of the client insert it in the
  client world. Five test files of `mcrs_minecraft_server` insert it in a host, and four of
  them insert `false` while the rule keeps its default. Thus `AdvanceTime` is a setting of the
  host, and the rule is one of its writers.
- `world/plugin.rs` holds `report_sprint`. The system sends the report of a sprint to each
  player as a system message. Its text is built in `tick.rs`.
- Three systems write `OutboundPlayerPacket` in `Update` in one order: `send_online_count` of
  `engine_edge`, `report_sprint`, and `announce_tick_state` of `engine_host`. Each names the
  function of the other crate. No set type exists.
- The only writer of a `ServerEdit` is `Worlds::edit_server`. `dim_mail.rs` of `engine_channel`
  applies it in the dimension, and the observer of `engine_host` applies it in the host.
- `plugin.rs` adds `list::copy_join_limits` to `DimensionBuilders`. That function copies
  `JoinLimits` of the host into each dimension.
- No file of `time`, `gamerule`, `tick`, `weather` and `list` names another file of the crate,
  with the test modules. Thus no file names the selector.
- `fill.rs` holds `ForcedColumns` in a field of a system parameter, and in no parameter and no
  result of a function. `forceload.rs` has it as a parameter of three functions.
  `world/plugin.rs` names it in a body.
- No crate outside `vanilla_command` names `ForcedColumns`, `HitMob`, `SetGameMode` or
  `Facing`. `tests/it/command/commands.rs` of `mcrs_minecraft_server` names `Teleport` and
  `TeleportPlayer`. 5 test files add `WorldCommandsPlugin`, and 12 add only
  `VanillaCommandsPlugin`.
- `list` is a root literal of a local server (PERM-CMD-004). Thus `list.rs` cannot live in
  `vanilla_access`, which the client does not build.
- `gh pr list --state open` lists the five pull requests of section "The other checks".
  `owners.rs` names none of the crates of steps 7 and 8.
- Two files of `docs-site` name a file that steps 7 and 8 move: `data/status.yml`, and
  `content/docs/en/reference/commands.mdx`, which names 9 such files.

## Determination

No determination exists. The author proposes these five points for the maintainer.

1. **A crate `vanilla_*` is a refused cost when it passes the behaviour test.** The profile
   "Minigame server" of RFD 26 refuses "each crate `vanilla_*` that it does not name". Its
   column "It builds" says "the vanilla plugins that it names". Thus the cost is a plugin that
   changes what the server does. The test has three conditions.
   1. The crate holds a system or an observer that runs when no command is registered.
   2. A host can leave the plugin of the crate out. No crate of layers 1 to 5 names an item of
      the crate, and the engine starts and ticks without it.
   3. A host that leaves it out gets a different result that a test can see.

   A crate that fails condition 1 holds no behaviour. `vanilla_command_set` is such a crate. It
   is the lower part of the commands, not a cost. Thus the entry
   `!mcrs_minecraft_vanilla_command_set` in a profile row is not an exception. It states a fact
   of this test. A crate that holds only commands is a sibling part, and it is not a refused
   cost for another command crate.
2. **The value type stays with the lowest reader. The behaviour moves up.** A state type that a
   crate of the engine reads stays in the engine. A vanilla crate takes the systems that apply,
   save and enforce the state, when the engine gives a plugin point for them. A crate that takes
   only a wrapper around a call of the engine is a crate for one helper.
3. **A command lives in the crate of the behaviour that it drives, when that crate passes the
   test.** Each other command is a face over the engine and lives in a command crate.
4. **The owner registers.** The owner of a command is the crate of layer 6 whose plugin applies
   the effect of the command. A host that leaves that plugin out gets no effect from the
   command. The plugin of the owner registers the command, and the file of the command lives in
   the owner. When the plugin that applies the effect is a plugin of the engine, the command
   has no owner of layer 6, and it stays in `vanilla_command`. A new command names its owner in
   its pull request. `vanilla_command` takes a new file only when the command has no owner and
   the crate has fewer than 15 entries.
5. **A command without an owner lives with the state that it reads or edits.** Point 4 gives
   no owner to a command when a plugin of the engine applies its effect. The scope of the state
   then decides the crate.
   - Global state has one writer in the main app, and each dimension gets it as a read-only
     copy. `AGENTS.md` gives that definition in its section "ECS". A command of global state
     lives in `vanilla_server_state`, which holds the vanilla rules of that state.
   - Each other command reads or edits one entity or one dimension. It lives in
     `vanilla_command`.

   The point does not move a command to a crate that only reads a result of the effect. Thus
   `kill.rs` does not go to `vanilla_death`.

   Three tests decide a move of a command to an owner.
   1. The cycle test: the tree of `vanilla_command_set` does not hold the owner.
   2. The cost test: each user of the owner holds the set today, or the RFD of the move states
      the crates that the user starts to pay for.
   3. The count test: the owner has at most 15 entries after the move.

## The behaviour test for each candidate

### A: the access lists

| Part | Today | Passes |
|---|---|---|
| The gate at login: the ban check and the whitelist check | `engine_server`, `login.rs` | yes: it runs at each login |
| The end of a connection after an edit | `engine_server`, `login.rs`, two observers | yes |
| The apply of an edit in the host and the write of the file | `engine_host`, two host plugins | yes |
| The commands `ban`, `pardon`, `banlist`, `whitelist` | `vanilla_command` | faces of the three parts above |

A host without the crate admits each profile and writes no list file. The engine needs no list
to start. Thus the access lists are a behaviour. Condition 2 needs one change of the engine: a
plugin point for the gate.

### B: the weather, the game rules, the pace of the tick and the world clock

| System or state | Today | Can a vanilla crate take it? |
|---|---|---|
| `GameTime` and its advance | `engine_host`, `world_clock_host_plugin.rs` | no: five crates of the engine read it |
| The time packet of each clock | the same file | no: it is the projection of state of the engine and of layer 4 |
| The apply of a clock edit | the same file | no: the edit crosses the boundary in a field of the engine |
| `GameRules` and the apply of a rule | `engine_world`, `engine_shared` | no: `engine_block`, `engine_physics` and `engine_player` read it; `fill.rs` reads it |
| `TickPace`, the ticking packets | `engine_world`, `engine_shared`, `engine_host` | no: the server loop reads the pace; `engine_edge` orders a system after `announce_tick_state` |
| The count of the clear weather | `engine_host`, one system of 5 lines | only after `world_state.rs` saves the weather through a plugin point |
| The rule `advance_time` sets `AdvanceTime` | `engine_host`, 8 lines of one observer | yes |

What a vanilla crate can take is one observer and, later, one counter. That is one helper, and
the crate fails condition 3 for each other part. Thus B gives no crate today. The commands
`time`, `gamerule`, `tick` and `weather` are faces over the engine.

Section "B, third reading" corrects this table. The count of the clear weather can move today,
and the rule `advance_time` is set in two places.

The weather becomes a behaviour when its rules are built: the rain and thunder cycle, the level
that a dimension shows, and the vote of the sleepers. A specification comes first. Then the
crate `mcrs_minecraft_vanilla_weather` of layer 6 owns `Weather` and its cycle, and it takes
`weather.rs`. It needs step 2 of RFD 6, so that the edit and the save cross the boundary
without a field of the engine. This RFD names the crate and does not build it.

### C: the forced columns

`ForcedColumns` is state of a dimension that only two command files read. No system keeps a
forced column loaded, so CMD-FL-004 of `docs/spec/command-forceload.md` is not built. RFD 6,
determination 6, gives the owner: one `Ticket` with a flag for persistence. The mark of a forced
column is such a ticket. Thus `forced_columns.rs` ends in step 10 of RFD 6. A move to
`engine_columns` before that step adds entry 30 to a crate over the limit, for state that no
system of that crate reads. This RFD does not move the file.

### D: the relative move

It is a merge into the owner, not a move of a file. `relative_move` becomes a function of
`player_motion_state` that returns a `Teleport`. The types `RelativeMove` and `Pose` end:
`Teleport` carries the position, the look and the flags, and the function that applies a
teleport gives the final look. `RelativeRotation` and `DimensionChange` move with the function,
because they are its parameters. The witness is the layer rule of step 3 of RFD 26: the
stand-alone tree of `player_motion_state` holds no `bevy_ecs`.

### E: the selector

Not done. A public selector needs a user outside `vanilla_command`, and no file that leaves
names it. A public selector in the set fails the full count of RFD 29. Two facts reopen it: a
production crate that selects entities and is not `vanilla_command`, and a design of
`EntityView` that passes the full count in a lower crate.

### B, second reading: the owner of the server-wide state

Point 4 of section "Determination" asks for the owner of `time`, `weather`, `gamerule` and
`tick`. The effect of each is an edit that a plugin of `engine_host` applies. Thus the owner is
in the engine today, and three homes are possible.

| Home | Result |
|---|---|
| `engine_host` | Rejected. The layer check refuses an edge from layer 5 to `vanilla_command_set`. The tree of the set holds `engine_host` today, so the edge is a cycle before step 6 of RFD 36. After that step the tree of `engine_host` gets `engine_physics`, `engine_damage`, `engine_entity_motion` and the command crates of layer 4 (derived from the difference of the two trees). |
| `vanilla_command`, as today | The count stays above 15: see "The count". |
| a crate of layer 6 that takes the behaviour that can move today | The proposal of step 7. It needs a decision. |

RFD 6 is in the state prediscussion. Its proposal makes the clocks, the tick pace, the weather
and the game rules data of the type `Shared<T>`, and a library exports its set of them. Its
example names that set `VanillaShared`. RFD 6 names no crate and no layer for it. This RFD
proposes the crate: `mcrs_minecraft_vanilla_server_state`, of layer 6.

The crate holds one behaviour today: the rule `advance_time` sets `AdvanceTime`. The observer
moves from `server_state_host_plugin.rs`. A host without the crate has clocks that no rule
stops. The report of a sprint also moves, into `tick.rs`, but the commands plugin adds it, so
it does not count for condition 1.

The crate passes the three conditions of the behaviour test by the letter. The first text of
this RFD refused it, because the behaviour is one observer. That reading stands until the
maintainer decides. The witness of step 7 is a profile row, and the cost that the row refuses
is 8 lines of behaviour today. Step 2 of RFD 6 makes the behaviour real: the set, the apply
systems of the four data and the count of the clear weather move to the crate.

The observer applies no edit of the four commands; `engine_host` applies each. Thus the crate
is the owner by point 4 only after step 2 of RFD 6. Before that step, step 7 puts the faces
in the crate that gets their state. That is a second part of the decision.

### B, third reading: step 7 is settled

Open question 2 asked if the crate passes the behaviour test with one observer of 8 lines. The
measurement of section "The state after steps 1 to 5" changes the facts, so the author decides
it: step 7 runs. These are the reasons.

**The engine holds three vanilla rules today.** `AGENTS.md` says that the engine has no vanilla
behaviour by default. Each row is a system that names a game rule or a text of the game.

| Behaviour | Today | In `vanilla_server_state` | A host without the plugin |
|---|---|---|---|
| The rule `advance_time` stops the clocks | `engine_host`, two writes of `AdvanceTime`: after the load and after an edit | one observer of `ServerEdit` | `AdvanceTime` keeps its value when the rule changes |
| The rule `advance_weather` gates the count of the clear weather | `engine_host`, `advance_weather` | the same system | `Weather::clear_ticks` does not go down |
| The server reports the end of a sprint | `vanilla_command`, `report_sprint` | the same system | no player gets the report |

- Each system runs when no command is registered, so the crate passes condition 1. A sprint
  starts from a `ServerEdit`, and each plugin can write one through `Worlds::edit_server`.
- No crate of layers 1 to 5 names an item of the crate. The engine starts and ticks without
  it, so the crate passes condition 2.
- The last column gives a result that a test can read for each system, so the crate passes
  condition 3.
- The rule gets one write path in place of two. `world_state.rs` triggers one `ServerEdit` for
  each rule that it loads, in place of its direct write. The observer of the engine applies
  it, and the observer of the new crate sets `AdvanceTime` for the rule `advance_time`.
- The new observer writes `AdvanceTime` in the same two cases as today: a load of a save that
  holds rules, and an edit of the rule. It does not write on a change of another rule or at
  the start of a host without a save. Thus a host that inserts `AdvanceTime` keeps its value.

The move of the three systems is correct without the commands. It removes each name of a game
rule from the systems of `engine_host`.

**The apply of an edit stays in the engine.** The observer of `engine_host` calls `apply_edit`
of `engine_shared` for a `ServerEdit`. A move of that observer makes the crate the owner by
point 4, but the crate then takes a wrapper around one call of the engine. Point 2 refuses
that. Thus the crate is not the owner by point 4. Point 5 puts the commands in it.

**The five commands are commands of global state.** The host is the one writer of the clocks,
the game rules, the weather, the tick pace and the join limit, and each dimension gets a copy.
`time`, `gamerule`, `weather` and `tick` edit that state. `list` reads the join limit, and its
builder function copies the limit into each dimension. `fill` and `forceload` read and edit one
dimension, so they stay.

**The witness is a profile row with a measured cost.** It is not a production crate: no
production crate builds one of the two crates without the other.

- The profile "Minigame server" is a row of RFD 26. It builds the engine with its own rules.
- The work of the profile, in one sentence: a minigame server registers the commands of an
  entity and of a dimension, and its own rules own the clocks, the weather and the pace.
- `vanilla_server_state` passes the behaviour test, so it is a refused cost by point 1.
- The profile also stops paying for 16 crates: the tree of `vanilla_command` goes from 417 to
  401 crates. They are not costs of the profile table, so they are not the witness. They are a
  check of the cut.

**The schedule order needs a set type.** `report_sprint` must run after `send_online_count`
and before `announce_tick_state`. The two names cost the new crate 46 crates: 411 in place of
365. A set type goes to the lowest crate that orders against it, and that crate is
`engine_host`: `engine_edge` already depends on it. `engine_host` gets one set type with three
members in one chain: the online count, the reports, and the tick state. The new crate then
holds `engine_host` and not `engine_edge`, and its tree has 408 crates without `list.rs`. See
open question 7. `engine_host` is a hub with nine users, so the set type is step 7a, alone.

## Proposal

### The count

Each line is one change and its reason. The count is the number of files in `src/`, with the
files of `world/` and without `world.rs`.

| After | Files | Leaves `vanilla_command` | Reason |
|---|---|---|---|
| steps 1 to 4 | 24 | `ban`, `op`, `whitelist`, `relative_move` | the first text |
| step 5 | 23 | `server_change` | A second way to apply an edit of the engine. `time` uses `Worlds::edit_clock`. |
| step 6 | 22 | `locate` | The owner is `vanilla_worldgen`. |
| step 7 | 17 | `time`, `weather`, `gamerule`, `tick`, `list` | Point 5: they are commands of global state. |
| step 8 | 15 | `world/plugin`, `forced_columns` | One crate with no boundary inside has one plugin. `ForcedColumns` has one namer by determinations 9 and 17 of RFD 14. |

Steps 1 to 5 are done, and the count of 23 files is measured. The lint counts entries, and the
directory `world/` is one entry.

| After | Files, without `world.rs` | Entries of `src/` |
|---|---|---|
| step 5, measured | 23 | 18 |
| step 6 | 22 | 17 |
| step 7 | 17 | 15 |
| step 8 | 15 | 15 |

After step 7, `world/` holds `fill.rs`, `forced_columns.rs`, `forceload.rs` and `plugin.rs`.
The 15 entries rest on the directory, and RFD 26 refuses a directory as a way to lower a
count. Thus the line of the allow file stays until step 8.

The 15 files after step 8: `attribute`, `damage`, `data`, `entity_view`, `execute`, `fill`,
`forceload`, `gamemode`, `kill`, `lib`, `mob_hit`, `plugin`, `select`, `summon`, `teleport`.
They hold 10 command files. A plugin of the engine applies the effect of each, and each reads
or edits one entity or one dimension. The crate has no free entry: see point 4 for a new
command.

These files stay, and the reason is a rule, not the count.

- `mob_hit.rs`: `damage.rs` and `kill.rs` name `HitMob` in a parameter (determination 9 of
  RFD 14).
- `entity_view.rs`: `attribute.rs`, `execute.rs`, `select.rs` and `teleport.rs` name
  `EntityView` in a parameter or a result. For `select.rs` see "E: the selector".
- `kill.rs` does not merge into `damage.rs`. The two commands share one effect, but each has
  its own grammar and its own text.

### The crates

Each crate is of layer 6 and uses Bevy. The entries include `lib.rs`.

| Crate | Directory | Entries | Content |
|---|---|---|---|
| `vanilla_access`, new | `crates/vanilla/server` | 8 | the gate, the observer `enforce_bans`, the two host plugins, `ban.rs`, `whitelist.rs`, `op.rs`, one plugin file |
| `vanilla_server_state`, new | `crates/vanilla/server` | 9 | `time`, `weather`, `gamerule`, `tick`, `list`, `advance_time_rule`, `clear_weather_count`, one plugin file |
| `vanilla_worldgen` | `crates/vanilla/world` | 15 | one file more: `locate.rs` |
| `vanilla_command` | `crates/vanilla/command` | 15 | the 15 files of section "The count" |
| `vanilla_command_set` | `crates/vanilla/command` | 4 | no change |
| `player_motion_state` | `crates/rules/physics` | 5 | one file more: `relative_move.rs` |

`crates/vanilla/server` goes from 1 to 3 crates. `crates/vanilla/command` keeps 2 crates. The
crate `vanilla_command_server` of the first text is withdrawn.

**`mcrs_minecraft_vanilla_access`.** The access lists of a dedicated server.

- It owns the behaviour: who can join, who is removed after an edit, and the list files.
- `engine_shared` stays the owner of the value types `BanList`, `Whitelist`, `OpList`, their
  entries and their edit types. `engine_host` still carries them across the boundary, and
  `set.rs` still reads the names of the ban list.
- It has two plugins. `AccessPlugin` takes the two lists as its configuration, adds the gate and
  the host observers. `AccessCommandsPlugin` registers the commands. A host without vanilla
  commands adds only the first.
- `op.rs` moves here when the specification of step 1 says that a local server does not register
  `op` and `deop`. The op list stays in the engine, because `engine_player` and the client read
  it. The crate then has 8 entries, else 7.
- It links `command_engine`, whose tree holds `tokio`. Thus it uses `std`.

**`mcrs_minecraft_vanilla_server_state`.** The vanilla rules and the faces of the state that
one server holds for each dimension.

- It has two plugins, as `vanilla_access` has. Each plugin registers the systems of its own
  crate.
- `ServerStatePlugin` adds the three systems of section "B, third reading". The observer of
  the rule `advance_time` is in `advance_time_rule.rs`. The count of the clear weather is in
  `clear_weather_count.rs`. `report_sprint` and its run condition are in `tick.rs`, beside the
  text of the report.
- `ServerStateCommandsPlugin` registers `time`, `weather`, `gamerule`, `tick` and `list`. It
  registers the effects for `EditClock` and `ServerEdit`, and it adds `copy_join_limits` to
  `DimensionBuilders`.
- The engine stays the owner of the value types and of the apply of an edit, by point 2 of
  section "Determination".
- It shows the two plugins and no other item.
- After step 2 of RFD 6 the crate exports the set of the four data.

**`vanilla_worldgen`.** `LocateCommandPlugin` registers `locate`. `WorldGenPlugin` does not add
it: a host adds the command plugin by itself, and `mcrs_minecraft_server` adds both. The
feature `locate` of `vanilla_command` ends. `generation_tests.rs` is a test file in `src/`.
The cut of the worldgen group owns its move. If that move lands first, the crate has 14
entries after step 6.

**`vanilla_command`.** `VanillaCommandsPlugin` is its one plugin. `WorldCommandsPlugin`, the
directory `world/` and `world.rs` end. `ForcedColumns` lives in `forceload.rs` and is not
public: no crate outside names it.

### The witnesses

| Pair | Witness | Kind |
|---|---|---|
| `vanilla_access`, each other crate | `mcrs_minecraft_client` builds `mcrs_minecraft_server` and each command crate without `vanilla_access` | a production crate, RFD 14 |
| `vanilla_access`, `vanilla_command` | a row with the root `vanilla_command` that refuses `vanilla_access` | profile "Minigame server" |
| `vanilla_command` without `locate.rs` | a row with the root `vanilla_command` that refuses each worldgen crate except `worldgen_key`. Measured: the tree with `--no-default-features` holds only `worldgen_key`; the default tree holds 13 worldgen crates. | profile "Minigame server" |
| `locate.rs` in `vanilla_worldgen` | no new boundary. Each of the three users of `vanilla_worldgen` holds the set today (measured). | the cost test of point 4 |
| `vanilla_server_state`, `vanilla_command` | a row with the root `vanilla_command` that refuses `vanilla_server_state`. No production crate builds one without the other. A tree check of step 7, not a part of the row: the tree goes from 417 to 401 crates (measured in a scratch manifest). | profile "Minigame server"; section "B, third reading" |
| `vanilla_command_set`, each upper crate | each other upper crate builds the set without it | a production crate, as RFD 29 |
| `relative_move` in `player_motion_state` | the stand-alone tree holds no `bevy_ecs` | layer test, RFD 26 step 3 |

The first witness is true only when `mcrs_minecraft_server` does not depend on `vanilla_access`.
The root package `mcrs` adds the two plugins. The tests of `mcrs_minecraft_server` take the
crate as a dev-dependency, and the witness command reads normal edges only.

The rows of `crates/profiles.json`:

```json
{ "profile": "minigame-server", "crate": "mcrs_minecraft_vanilla_command",
  "refuses": ["mcrs_minecraft_vanilla_access", "mcrs_minecraft_vanilla_server_state",
              "mcrs_minecraft_worldgen*", "!mcrs_minecraft_worldgen_key"] }
```
It is one row. Step 3 added it with the first entry. Step 6 adds the two worldgen entries. Step
7 adds `vanilla_server_state`. The row names no crate of the engine: the profile builds the
engine, so `engine_server`, `engine_edge` and `engine_host` are not costs of the profile table.
Step 7 checks them with `cargo tree`. The row does not refuse `mcrs_minecraft_vanilla_*`:
`summon.rs` names a crate `vanilla_*`. See open question 6.

The checks after the cut:

- `cargo tree -i mcrs_minecraft_vanilla_access -e normal --workspace --prefix none` lists `mcrs`
  and the crate itself;
- the stand-alone tree of `mcrs_minecraft_client` does not hold `mcrs_minecraft_vanilla_access`;
- `scripts/hooks/run-checks profiles` passes with the row;
- after step 6, the stand-alone tree of `vanilla_command` holds no worldgen crate except
  `worldgen_key`, and the tree of `vanilla_worldgen` holds the set;
- after step 7, the stand-alone tree of `vanilla_command` holds none of `engine_server`,
  `engine_edge` and `engine_host` (measured in the scratch manifest), and it does not hold
  `engine_login` (derived: `list.rs` is the one namer of `JoinLimits`);
- after step 7, the stand-alone tree of `vanilla_server_state` does not hold `engine_edge`,
  when step 7 of RFD 36 is done. It holds `engine_login` through `list.rs`, and `engine_host`
  through the set type.

The trees of `vanilla_server_state` are measured in a scratch manifest: see section "The state
after steps 1 to 5". The tree with `engine_login` is not measured, because that crate does not
exist on this branch. It is a check of step 7.

### What this RFD needs from the engine

These are changes of `engine_server` and `engine_host`. RFD 36 owns the cut of those crates.
It keeps point 4: the value types of the two lists go to `engine_access`, and `ops.rs` stays in
`engine_shared`. It moves `login.rs` to `engine_login`, and point 3 names `engine_server`
after its step 7. The events of point 1 are in `engine_connection`.
`engine_host` has 8 entries after step 6 of RFD 36 and step
3 of this RFD (measured). Step 7a adds one set type. Step 7 moves two rule systems out of
`server_state_host_plugin.rs` and changes the load of the rules in `world_state.rs`. The crate
then has 8 or 9 entries.

Two witness rows of RFD 36 name `vanilla_command`, and steps 3 and 7 change them.

- `engine_login` below `engine_server`: the witness is `vanilla_command`, through `JoinLimits`
  of `list.rs`. After step 7 that namer is `vanilla_server_state`. `vanilla_access` is not a
  witness: the events of the gate are in `engine_connection`.
- `engine_bridge` below `engine_edge`: `vanilla_command` names `send_online_count` in
  `world/plugin.rs`. After step 7 no crate of layer 6 names that function: the order goes
  through the set type of `engine_host`. `console` and `engine_login` stay witnesses of that
  pair.

The points for the engine:

1. **A plugin point for the gate at login, in `engine_connection`.** The contract:
   - a gate reads the connection with its `GameProfile` before the engine admits it;
   - a gate refuses the connection with a text, and the engine ends the connection with it;
   - with no gate, the engine admits each profile that passes its own limits;
   - the limits of the engine stay in the engine: the full server and the join rate.

   The shape is two events in the module `server_side_connection_event` of `engine_connection`. The
   profile is the component `GameProfile` of the connection.
   - The engine triggers `Auth` on the connection when the profile is known.
   - The engine triggers `Login` on the connection at the entry to the world, because a list can
     change between the two.
   - An observer sets the field `refusal` of the event to a cause and a text to refuse the
     connection.

   After the observers, the engine reads `refusal`. It refuses the connection with the text, or
   it applies its own limits and admits. The answer is a field and not a component, because it
   has no use after the engine reads it. The shape uses no trait object and no stored closure.

   The first text proposed a public system set. A system set does not keep the behaviour, for
   two reasons:
   - The engine admits a login in the same command flush as its login packet. Thus a login sees
     each login before it in the same tick: the full server, the count for each address and the
     duplicate session. A system set moves the admission to a later system, and two logins of
     one tick then do not see each other.
   - An operator passes the whitelist. Thus the engine grants the operator status to a local
     player when it accepts the login, and that comes after the whitelist check.
2. **`CoordinatorPlugin` does not add `BanListHostPlugin` and `WhitelistHostPlugin`.** The two
   files leave `engine_host`: 29 entries become 27.
3. **`ServerNetworkPlugin` loses the fields `whitelist` and `banlist`.** `AccessPlugin` takes
   them.
4. **The value types stay.** `banlist.rs`, `whitelist.rs`, `json_list.rs` and `ops.rs` of
   `engine_shared`, and the fields of `DimInput` and `DimOutput`, do not move in this RFD.
5. **A set type for the notices of the host, in `engine_host`.** It has three members in one
   chain: the online count, the reports, and the tick state. `engine_host` puts
   `announce_tick_state` in the last member. `engine_edge` puts `send_online_count` in the
   first member and does not name `announce_tick_state`. A crate of layer 6 puts a report in
   the second member. `announce_tick_state` is then not public.
6. **`engine_host` sets no `AdvanceTime`, and its systems name no game rule.** `world_state.rs`
   triggers one `ServerEdit` for each rule that it loads, and its write of `AdvanceTime` ends.
   The rule branch of the observer in `server_state_host_plugin.rs` ends. `advance_weather` and
   its run condition leave. The observer still applies each `ServerEdit`.

### The changes to other RFDs

- **RFD 29.** Steps 1 to 4 stand. Step 5 is withdrawn: its pair has no witness, and RFD 36
  gives it none. Steps 5 to 9 of this RFD replace it. Determination 3 of RFD 29 stands for the
  files that stay: the crate has one plugin.
- **RFD 26, determination 7.** It keeps `locate` as a feature of the command crate, because the
  other choice was a crate of one file. Step 6 changes it: `locate.rs` moves to its owner, an
  existing crate, and the feature ends. The reason is the full count: the lint does not count
  a module behind a feature, and RFD 26 forbids a count that rests on that gap.
- **RFD 29, section "Placement".** It keeps `world/forced_columns.rs`, because `ForcedColumns`
  is `pub` and three files name it. Step 8 changes that. Determination 17 of RFD 14 counts a
  parameter and a result: by that count only `forceload.rs` names the type. No crate outside
  names it, so it is not a public item. See open question 8.
- **RFD 36.** The two witness rows of section "What this RFD needs from the engine".
- **RFD 38.** Its table of users names `vanilla_command` with the feature `locate` for
  `worldgen_generator` and `worldgen_structure`. After step 6 the user is `vanilla_worldgen`
  only. RFD 38 uses `vanilla_command` as no witness.
- **RFD 6, step 3.** It puts the three lists and the gate in one crate `vanilla_player`. The
  client names the op list and not the other two. Thus the ban list, the whitelist and the gate
  go to `vanilla_access`, and the op list, the default game mode and the default operator level
  stay for `vanilla_player`. When step 3 of RFD 6 moves the value types up, `set.rs` needs the
  banned names through a lookup of the engine, so that the set does not depend on
  `vanilla_access`.
- **The draft with the number 32.** It is not merged. Changes A and F are `vanilla_access`.
  Change B gives no crate today. Change C waits for the ticket. Change D is a merge. Change E is
  not done.

## Migration

Each step is one job of one implementer and one pull request. No step leaves a re-export of a
moved item.

| Step | Type | Crates | Entries of `vanilla_command`, files | Conflicts with |
|---|---|---|---|---|
| 1 | `docs(spec)` | none | 28 | none |
| 2 | `refactor` | `engine_server` | 28 | the cut of `engine_server` |
| 3 | `feat` | `vanilla_access`, `engine_server`, `engine_host`, `vanilla_command`, `mcrs_minecraft_server`, `mcrs` | 25 | steps 4 and 5; the cuts of `engine_host` and `engine_server` |
| 4 | `refactor` | `player_motion_state`, `vanilla_command`, `mcrs_minecraft_server` (tests) | 24 | steps 3 and 5 |
| 5 | `refactor` | `command_engine`, `vanilla_command` | 23 | step 6 of RFD 36; steps 3, 4, 7 |
| 6 | `refactor` | `vanilla_worldgen`, `vanilla_command`, `mcrs_minecraft_server` | 22 | steps 3, 4, 5, 7, 8; the cut of the worldgen group |
| 7a | `refactor` | `engine_host`, `engine_edge`, `vanilla_command` | 22 files, 17 entries | steps 6 and 7; step 8 of RFD 36 |
| 7 | `refactor` | `vanilla_server_state` (new), `engine_host`, `vanilla_command`, `mcrs_minecraft_server` | 17 files, 15 entries | steps 6, 7a and 8; step 7 of RFD 36 |
| 8 | `refactor` | `vanilla_command`, `mcrs_minecraft_server` (tests) | 15 files, 15 entries | steps 6 and 7 |
| 9 | step 10 of RFD 6 | see the step | 15 | RFD 6 |

Step 2 goes first and alone: `engine_server` is a hub. Steps 3 to 8 each change `lib.rs`,
`plugin.rs` or `Cargo.toml` of `vanilla_command`, so they run one after the other. Steps 1 to
5 are done. Steps 6, 7a, 7 and 8 run in that order. Step 7a goes alone: `engine_host` is a hub.
It does not wait for step 6. Step 8 runs after step 7, because the count of 15 needs the two
steps and step 7 moves three files out of `world/`. The count of 15 also needs step 6.

The order against RFD 36: steps 2 and 3 ran before its step 7. Step 7 of this RFD runs after
step 7 of RFD 36, so that `list.rs` names `engine_login` from the first commit of the new
crate. Step 7a changes `muxer_plugin.rs` of `engine_edge`, and step 8 of RFD 36 moves the online
count to `engine_bridge`. Thus the two steps run one after the other, in any order.

1. **The specification.** A specification author adds one rule to
   `docs/spec/command-permissions.md`: the root literals that a local server does not register.
   The experiment is a local world of the client of the game and a read of its `commands`
   packet. The rule decides `op.rs`, and it decides step 3. If a local server registers `ban`,
   `pardon`, `banlist` or `whitelist`, `mcrs_minecraft_server` must add the plugin, the client
   is no witness, and step 3 does not run.
2. **The plugin point.** Add the two gate events that point 1 of the engine describes.
   Move the ban check and the whitelist check of `Admission::admit` into two gate observers of
   the same crate: `check_auth` for `Auth` and `check_login` for `Login`.
   Each gate reads `OpList`: an operator passes the whitelist. `JoinCheck`, `banned_reason` and
   `not_whitelisted_reason` have no caller outside `login.rs`.
   No behaviour changes. Check: `cargo nextest run -p mcrs_minecraft_engine_server` and
   `-p mcrs_minecraft_server`.
3. **`vanilla_access`.** Create the crate. Move the two gate observers and the two enforce observers
   from `login.rs`. Move `ban_list_host_plugin.rs` and `whitelist_host_plugin.rs` from
   `engine_host`. Move `ban.rs`, `whitelist.rs`, and `op.rs` by the rule of step 1, with their
   effects. Remove the two plugins from `CoordinatorPlugin` and the two fields from
   `ServerNetworkPlugin`. Add the two plugins in `mcrs`. Add the crate as a dev-dependency of
   `mcrs_minecraft_server`, and add the plugins to the hosts of `tests/it/access` and
   `tests/it/connection/login_profile.rs`. Add the first profile row. Entries: `vanilla_command`
   28 to 25 files, `engine_host` 29 to 27. Checks: the three checks of section "The witnesses".
   The local server loses the commands and the gate, so the type is `feat`.
4. **The relative move.** Add `relative_move.rs` to `player_motion_state` with a result of the
   type `Teleport`. Change `teleport.rs` of `vanilla_command` and its effect to it. Delete
   `relative_move.rs`, `RelativeMove` and `Pose` of `vanilla_command`. Move the test module with
   the function. Change the tests of `mcrs_minecraft_server` that name `RelativeRotation`. The
   step first checks that `Teleport` carries each field of `RelativeMove`; if it does not, the
   step stops and reports the field. Entries: `player_motion_state` 4 to 5. Check: the
   stand-alone tree of
   `player_motion_state` holds no `bevy_ecs`; `tests/it/command/teleport_commands.rs` passes.
5. **The edit of the server.** Add the method `edit_server` to `Worlds`, beside `edit_clock`.
   Register the effect for `ServerEdit` in the plugin. Change `gamerule.rs`, `tick.rs` and
   `weather.rs` to `EffectQueue<ServerEdit>`. Delete `world/server_change.rs` and the type
   `ServerChange`. No test of `mcrs_minecraft_server` names the type. Entries: `vanilla_command`
   24 to 23 files; `command_engine` no change. Check: `cargo nextest run -p
   mcrs_minecraft_command_engine -p mcrs_minecraft_vanilla_command -p mcrs_minecraft_server`.
6. **`locate` goes to its owner.** It runs when the maintainer confirms the change of
   determination 7 of RFD 26. Move `locate.rs` to `vanilla_worldgen` and add
   `LocateCommandPlugin` there. Add the plugin to the group of `mcrs_minecraft_server`. Remove
   the feature `locate` and its three optional dependencies from `vanilla_command`. Add the
   two worldgen entries to the profile row. Entries: `vanilla_command` 23 to 22 files,
   `vanilla_worldgen` 14 to 15.
   Witness pairs: the two rows of `locate.rs` in section "The witnesses". A test host that
   runs `locate` adds the new plugin. Checks: the fourth check of that section; the test of the
   `commands` packet.
7a. **The set type of the notices.** Add the set type of point 5 of section "What this RFD
   needs from the engine" to `engine_host`. Change `muxer_plugin.rs` of `engine_edge` and
   `world/plugin.rs` of `vanilla_command` to it. `announce_tick_state` is then not public. The
   packet order of the three notices does not change. Entries: `engine_host` 8, or 9 if the set
   type gets its own file. Check: `cargo nextest run` for the three crates and for
   `mcrs_minecraft_server`; the schedule has no new ambiguity.
7. **`vanilla_server_state`.** It has three parts, in one pull request.
   - The crate. Create `vanilla_server_state` in `crates/vanilla/server`. Move `time.rs`,
     `list.rs`, and `gamerule.rs`, `tick.rs` and `weather.rs` of `world/`, each with its test
     module. Move `report_sprint` and `sprint_reported` into `tick.rs`.
   - The rules. Add `advance_time_rule.rs`: one observer of `ServerEdit` that writes
     `AdvanceTime` for the rule `advance_time`. Change `world_state.rs` to trigger one
     `ServerEdit` for each rule that it loads, and delete the two writes of `AdvanceTime` in
     `engine_host`. Move `advance_weather` and its run condition into `clear_weather_count.rs`.
     Move the assertion on `AdvanceTime` of the load test of `world_state.rs` to a test of the
     new crate.
   - The plugins. `ServerStatePlugin` adds the three systems. `ServerStateCommandsPlugin`
     registers the five commands, the effects for `EditClock` and `ServerEdit`, and
     `copy_join_limits`. Add the two plugins to the group of `mcrs_minecraft_server`. Remove
     the two effects and the builder line from the plugins of `vanilla_command`. Remove the
     nine dependencies of section "The state after steps 1 to 5" from its manifest. Add the
     entry `vanilla_server_state` to the profile row.

   A test host of `mcrs_minecraft_server` that runs one of the five commands adds the commands
   plugin. A test host that reads `AdvanceTime` after a rule edit adds `ServerStatePlugin`.
   The new crate takes no dev-dependency on `mcrs_minecraft_server`.

   The step changes no behaviour of the server program, so its type is `refactor`. A host that
   adds `CoordinatorPlugin` without the new plugin loses the three behaviours; no production
   crate is such a host.

   Entries: `vanilla_command` 22 to 17 files and 17 to 15 entries; `vanilla_server_state` 9;
   `engine_host` no change. Witness pair: the row of
   `vanilla_server_state` in section "The witnesses". Checks: the last two checks of that
   section; `scripts/hooks/run-checks profiles`; the cases of `tests/it/runtime` and
   `tests/it/command` pass; the full count of `shallow-module` for the new crate.

   The step stops and reports when one of these is true:
   - a system reads `GameRules` or `AdvanceTime` after the load and before the edits of the
     load are applied;
   - a test of `mcrs_minecraft_server` that inserts `AdvanceTime` fails;
   - the tree of the new crate holds `engine_edge`;
   - a file that stays names an item of a file that moves.
8. **One plugin.** Move `fill.rs` and `forceload.rs` from `world/` into `src/`. Move
   `ForcedColumns` and its test module into `forceload.rs`, and make it `pub(crate)`
   (determinations 9 and 17 of RFD 14). Move the registrations of `world/plugin.rs` and
   `ForcedColumnsPlugin` into `plugin.rs`. Delete `WorldCommandsPlugin`, `world/plugin.rs`,
   `world/forced_columns.rs` and `world.rs`. Change the 5 test files of
   `mcrs_minecraft_server` that add both plugins. Remove the line of `vanilla_command` from
   `.deslop-please.allow`. Entries: 17 to 15 files; the lint counts 15 entries before and
   after. Check: the lint
   passes for the crate with no allow line; the test of the `commands` packet, with the
   command plugins of the group in two orders. The step stops and reports when the move of
   `ForcedColumns` makes a `module-cycle` finding.
9. **The forced columns.** It is step 10 of RFD 6, not a step of this RFD. That step replaces
   the mark of a forced column with a `Ticket`, and `ForcedColumns` ends. The count of
   `vanilla_command` does not change, and it does not wait for this step.

Steps 3, 6, 7 and 8 change these texts: `docs/crates.md`, the root `Cargo.toml`, and the eight
files of `docs-site` of section "The other checks". Steps 7 and 8 change `data/status.yml` and
`reference/commands.mdx` of `docs-site`, which name 8 paths that the two steps
move. Steps 2 and 3 also change
`server/connections.mdx` of
`docs-site` in English and in Russian, which names the login file and the host plugins.

The checks of each step: `cargo nextest run -p <crate>` for each crate that the step touches,
`ls <crate>/src | wc -l` for each crate that gets or loses a file, and the test
`the_commands_packet_does_not_depend_on_the_order_of_the_command_plugins`.

## Options not chosen

- **A crate for the weather, the game rules, the pace and the clock today.** The first text
  did not choose it. The amendment proposed it as step 7. Section "B, third reading" settles
  it.
- **The observer that applies a `ServerEdit` in `vanilla_server_state`.** It makes the crate
  the owner by point 4. It is a wrapper around one call of the engine, and an engine without
  the plugin then drops each edit of a rule. Point 2 refuses it.
- **`report_sprint` with the two function names for its order.** The new crate then holds
  `engine_edge` and `engine_host` only for an order: 411 crates in place of 365 (measured).
- **Step 7 after step 2 of RFD 6.** The line of the allow file then waits for a change of the
  boundary. The three rule systems can move today, and the layer rule asks for the move.
- **`list.rs` in `vanilla_command`.** The crate then has 16 files after step 8, and its tree
  keeps `engine_server` and, after RFD 36, `engine_login` for one file.
- **`ForcedColumns` in its own file.** Determination 17 of RFD 14 counts a parameter and a
  result, not a field. Only `forceload.rs` names the type by that count.
- **`HitMob` in `damage.rs`.** Two files name the type in a parameter, so determination 9 of
  RFD 14 keeps `mob_hit.rs`.
- **The value types of the lists in `vanilla_access` now.** `engine_host` carries them in closed
  fields, and `set.rs` reads the ban list. The move needs step 2 of RFD 6.
- **`vanilla_access` as a dependency of `mcrs_minecraft_server`.** The client then holds the
  crate, and the production witness ends.
- **A crate for the commands of `vanilla_access` apart from its behaviour.** The set is not a
  refused cost by determination 1, so the pair has no witness.
- **The selector in `vanilla_command_set`, or in a crate of its own.** See "E: the selector".
- **`ForcedColumns` in `engine_columns` now.** See "C: the forced columns".
- **`locate` as a feature of `vanilla_command`.** The first text kept it. The count of this
  amendment needs the move, and the move has a measured profile witness.
- **A command in the crate of the engine that owns its state.** RFD 36 ends the count reason.
  Three reasons stay. The layer check refuses the edge to the set. The cycle test fails for
  `engine_player`, `engine_physics`, `engine_damage` and `engine_world`, which the tree of the
  set holds (measured). For `engine_host` see "B, second reading".
- **A cut of `vanilla_command` at a crate of RFD 36.** No user takes one part. See "The needs
  of each file after RFD 36".
- **The old step 5, with the rule observer in `vanilla_command_server`.** The observer gives
  that crate a behaviour, but `fill` and `forceload` are faces of one dimension, not of the
  server-wide state. The crate then has no single owner.
- **`summon.rs` in `vanilla_item_entity`.** That crate has 19 entries, and the example
  `inventory_minigame` holds it without the set (measured). The cost test fails.
- **`kill.rs` in `vanilla_death`, `damage.rs` in `vanilla_player_attack`.** A host without those
  plugins still gets the effect of the two commands. They are not the owners.
- **A merge of `kill.rs` into `damage.rs`, or of `mob_hit.rs` into one of them.** The only
  reason is the count.

## Open questions

1. **Does the maintainer accept determination 1?** It reads the profile table of RFD 26.
2. **Does `vanilla_server_state` pass the behaviour test today?** Closed by section "B, third
   reading". The crate takes three rule systems that the engine holds today, not one observer.
   The maintainer can still refuse the profile row as a witness. Then step 7 keeps its first
   three parts without the five command files, the count is 20 after step 8, and the line of
   the allow file stays.
3. **Which file is the last to leave?** Closed. `list.rs` leaves in step 7 by point 5, and
   `forced_columns.rs` ends in step 8 by determinations 9 and 17 of RFD 14. The selector does
   not become public.
4. **Which root literals does a local server not register?** Closed by step 1. Rule PERM-CMD-004
   of `docs/spec/command-permissions.md` gives the list. A local server does not register `op`
   and `deop`, so `op.rs` moves to `vanilla_access` in step 3.
5. **Does the maintainer accept point 4, "the owner registers"?** It replaces the list model
   of the crate. With it, the crate does not grow with the game.
6. **Where does `ItemSpawnRequest` live?** Superseded: the message is deleted. `summon.rs`
   depends on the vanilla crates whose components it sets. The old text follows.
   `summon.rs` names it, so the tree of
   `vanilla_command` holds `vanilla_item_entity` and 6 crates below it (RFD 29, later text). A
   profile row that refuses each crate `vanilla_*` needs the message in a crate of the engine,
   or a plugin point of `summon` for an entity type. No count of this RFD needs the answer.

7. **Is `engine_host` the right crate for the set type of the notices?** It is the lowest
   crate that orders against the set. The new crate then pays for `engine_host`: 408 crates in
   place of 365 (measured). Each host that adds `ServerStatePlugin` has `engine_host`, because
   that crate applies each `ServerEdit`. A set type in `engine_bus` costs the new crate
   nothing, but `engine_bus` orders no system against it. The author keeps `engine_host`.

8. **Does the maintainer accept point 5 and the placement of `ForcedColumns`?** Each is a
   reading of the author, and the count of 15 needs the two.
   - Without point 5, `list.rs` stays, and the count is 16.
   - Without the placement, `forced_columns.rs` stays until step 10 of RFD 6, and the count is
     16. RFD 29 read determination 9 of RFD 14 without determination 17.

## What would reopen this

- A crate of layers 1 to 5 that names an item of `vanilla_access`.
- A dependency from `mcrs_minecraft_server` to `vanilla_access`.
- A rule of step 1 that says that a local server registers a command of the access lists.
- A new command without an owner, when `vanilla_command` has 15 entries.
- A production crate that builds `vanilla_server_state` without `vanilla_command`, or the
  reverse. Then the pair has a production witness.
- A system of `engine_host` that names a game rule again.
- A new command without an owner that reads or edits one entity or one dimension. Then
  `vanilla_command` has 16 files, and the selector question of section "E" opens again.
- A file of `vanilla_command` that names `ForcedColumns` in a parameter or a result, other
  than `forceload.rs`.
- A step of RFD 36 that changes the crate of an item of section "The needs of each file after
  RFD 36".
- A built weather cycle. Then `vanilla_weather` passes the test and takes `weather.rs`.
- Step 2 of RFD 6. Then the value types of the lists can move up.
- A stand-alone tree of a new crate that differs from section "The witnesses".

## Objections

The review pass of RFD 1 did not run. No objection is recorded.

## References

- RFD 6: The host and dimension boundary. `docs/rfd/0006-host-dimension-boundary.md`.
- RFD 14: The crate rule and the sub-group directories of a layer.
  `docs/rfd/0014-crate-rule-and-layer-groups.md`.
- RFD 15: The command crate split. `docs/rfd/0015-command-crate-split.md`.
- RFD 26: The cut criteria for a crate that has no witness.
  `docs/rfd/0026-crate-cut-criteria.md`.
- RFD 29: Cut the vanilla commands into three crates. `docs/rfd/0029-vanilla-command-cut.md`.
- `AGENTS.md`, sections "Layers" and "Crossing a boundary".
- `docs/spec/command-permissions.md`, PERM-CMD-001. `docs/spec/command-forceload.md`,
  CMD-FL-004.
- `crates/profiles.json` and the check `profiles` of `xtask`.

## Status

2026-12-09: first text. The author measured the users and the stand-alone trees at commit
`a8f72dfd5`, and read the state types and their readers. One behaviour crate passes the test.
No scratch crate was built, no tree of a new crate is measured, and the full count of
`shallow-module` was not made for `vanilla_access` and `vanilla_command_server`. The shape of the
plugin point is a proposal. Five questions are open. The finding does not close in this text:
step 5 has no witness. No dated note is in RFD 6 or RFD 29 yet; the pull request of step 3 adds
them.

2026-12-09, amendment after RFD 36. The author measured the trees at commit `f406832b5` and
read the items that each command file names. The crates of RFD 36 give no boundary in
`vanilla_command`; each line that names one of them is derived, not measured. The old step 5
and the crate `vanilla_command_server` are withdrawn. Point 4 of section "Determination", "the
owner registers", and steps 5 to 9 replace them. Steps 5, 6 and 8 are settled by a measurement
and give 21 files. Step 7 gives 17 files and waits for open question 2. Step 9 is step 10 of
RFD 6 and gives 16. One file more has no owner; open question 3 asks for it. Thus the finding
does not close by this text. The start of 24 files rests on step 1. No scratch crate was built, and
the full count of `shallow-module` was not made
for `vanilla_server_state`. The first text asked RFD 36 for four points; section "What this
RFD needs from the engine" now gives the answer.

2026-12-09, after steps 1 and 2. Rule PERM-CMD-004 closes open question 4. Step 2 gives the
plugin point the shape of a gate event and a gate observer, not a system set. Section "What this
RFD needs from the engine" gives the reasons. Five questions are open: 1, 2, 3, 5 and 6.

2026-12-09, step 7 is settled. The author measured the crate at commit `e174fe379`, after steps
1 to 5 of this RFD and steps 4 to 6 of RFD 36: 23 files, 18 entries, and the trees of section
"The state after steps 1 to 5". Two scratch manifests gave the tree of the new crate and of the
remainder; they are deleted. The decision: step 7 runs. `vanilla_server_state` takes three rule
systems that the engine holds against the layer rule, and the five commands of global state by
the new point 5. The apply of a `ServerEdit` stays in the engine. Step 8 moves `ForcedColumns` into `forceload.rs` by
determinations 9 and 17 of RFD 14. The count is 15 files and 15 entries after step 8, and step 9
is not necessary for it. Open questions 2 and 3 are closed, and questions 7 and 8 are new. Step
7a adds the set type alone, because `engine_host` is a hub. The witness of step 7 is a profile
row, not a production crate. The count of 15 has no free entry, and it needs steps 6, 7 and 8.
Not measured: the tree of the new crate with `engine_login`, and the full count of
`shallow-module` for the new crate. Each is a check of step 7. Open: 1, 5, 6, 7 and 8.
