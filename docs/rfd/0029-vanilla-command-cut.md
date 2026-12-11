# RFD 29: Cut the vanilla commands into three crates

- Authors: andreypfau
- State: published
- Labels: crate, command

This RFD gives the design that closes the `wide-directory` finding of
`mcrs_minecraft_vanilla_command`. It is step 7 of section "The order" of RFD 26. The crate
becomes two new crates and a remainder that keeps the name. Each crate has at most 15 entries
and no finding of `shallow-module` by the full count. No lint exception is necessary. Read this
RFD before you split the crate, move one of its files, or add a command to one of the three
crates.

The state is published. Section "Determination" records the four rulings. Names in this RFD
drop the prefix `mcrs_minecraft_`.

## Problem

`vanilla_command` has 25 files and the module directory `world/` in `src/`. The lint counts 26
entries. The limit of RFD 14 is 15. The baseline `.deslop-please.allow` holds the line of this
crate. RFD 26 refuses a module directory as a way to lower a count, and `world/` is one.

RFD 26 gives the direction: `world/` becomes a crate, the administration commands leave the
entity commands, and a shared crate holds the selector and the entity views. Six facts make the
direction incomplete.

- The crate has one user, `mcrs_minecraft_server`. Thus no production crate outside the cut is a
  witness.
- RFD 26 says that `world/` has no edge to the parent. That is not correct. Five files of
  `world/` name `VanillaCommands` and `VanillaContext` of `set.rs`.
- RFD 26 calls the selector shared. Only the entity commands name it.
- The administration commands and the world commands have no witness between them. Their
  stand-alone trees differ only behind the feature `locate`.
- `world/block_view.rs` repeats three functions of `dimension_view.rs`.
- The order of the commands in the `commands` packet is the order of registration. A cut by
  plugin changes that order.

## What is known

The author read the facts on the branch `deslop` at commit `28430fc8e`. Each `cargo` command ran
with `CARGO_BUILD_RUSTC_WORKSPACE_WRAPPER=` in the environment.

### The counts

| Fact | Value | Command |
|---|---|---|
| Entries in `src/` | 26 | `ls crates/vanilla/command/mcrs_minecraft_vanilla_command/src \| wc -l` |
| Entries by the lint | 26 | `deslop-please mcrs_minecraft_vanilla_command --lang rust --json` |
| Files in `src/world/` | 10 | `ls .../src/world \| wc -l` |
| Modules behind the feature `locate` | 1 | `grep -n -A1 'cfg(feature' src/lib.rs` |
| Crates with a normal dependency | 1 | `grep -rl '^mcrs_minecraft_vanilla_command\b' --include=Cargo.toml crates tools examples` |
| Functions that the lint counts | 216 | the scratch copy of the lint, see "The method of the counts" |
| Functions that the crate shows today | 0 | the same |

The lint counts 25 files and 1 directory. It counts `locate.rs`, because the feature `locate`
is in the default set.

### The user

`mcrs_minecraft_server` adds `VanillaCommandsPlugin` and `WorldCommandsPlugin` in one plugin
group. Its `src/` names those two plugins and `VanillaCommands`. Its `tests/it` names also
`VanillaContext`, `Teleport`, `TeleportPlayer` and `RelativeRotation`. No other crate names an
item of `vanilla_command`. No manifest and no script turns the feature `locate` off.

### The edges between the files

The author read each `crate::` and `super::` path outside test code.

- `set.rs` holds the command set `VanillaCommands`, the alias `VanillaContext` and the system
  parameter `VanillaWorld`. Each command file names `VanillaCommands`. `set.rs` names `MobView`.
- `mob_view.rs` names no sibling file. `entity_view.rs` names `mob_view.rs`. `select.rs` names
  `entity_view.rs`, `mob_view.rs` and `set.rs`.
- `ban.rs`, `op.rs`, `whitelist.rs`, `list.rs`, `time.rs` and `locate.rs` name only `set.rs`.
- The five command files of `world/` name `set.rs` and files of `world/`. They name no other
  file of the parent.
- `attribute.rs`, `damage.rs`, `data.rs`, `execute.rs`, `gamemode.rs`, `kill.rs` and
  `teleport.rs` name `select.rs`. `summon.rs` names the function `display_name` of `mob_view.rs`.
- `mob_hit.rs`, `dimension_view.rs` and `relative_move.rs` have callers only in the seven files
  above. `kill.rs` calls one function of `damage.rs`, and `execute.rs` calls one function of
  `data.rs`.

Thus only the entity commands name the selector and `EntityView`. The selector is not shared.

### The duplicate view of the blocks

`dimension_view.rs` holds `DimensionView`, a system parameter that reads the blocks of the
dimension. `world/block_view.rs` holds `BlockView`, a second system parameter over the same
components.

| Function | `DimensionView` | `BlockView` |
|---|---|---|
| a column is loaded | `loaded(x, z)` | `loaded(x, z)`, the same body; `is_loaded(pos)` calls it |
| a position is readable | `readable` | `readable`, the same two errors and the same bounds |
| the block state of a position | `block_state` | `block_state`, the same lookup |
| the entity of the dimension | none | `dimension` |
| a block entity, a height | `block_entity`, `height` | none |

`data.rs` and `execute.rs` use `DimensionView`. Only `fill.rs` uses `BlockView`. `fill.rs`
holds `BlockView` in a read-only system parameter, and its system has no query that writes a
heightmap or a block entity. Thus `fill.rs` can hold `DimensionView`. `AGENTS.md` says: delete a
duplicate that you find in code you touch.

### The costs

The profile "Minigame server" of RFD 26 refuses each crate `vanilla_*` that it does not name, and
the worldgen crates. The author searched the stand-alone tree of the crate for both. Each count
of this table includes the root crate.

| Cost | Where | Command |
|---|---|---|
| `vanilla_item_entity` | Only `summon.rs` names it. `cargo tree -i` gives the crate itself as the only path. | `cargo tree -i mcrs_minecraft_vanilla_item_entity -p mcrs_minecraft_vanilla_command -e normal --prefix none --config 'resolver.feature-unification="selected"'` |
| 12 worldgen crates | Only `locate.rs` names them, behind the feature `locate`. The tree with `--no-default-features` holds none of them. | the stand-alone tree of RFD 26, with and without `--no-default-features` |
| `worldgen_key` | Each tree holds it, also the tree of `engine_world`. It is a key crate. | the stand-alone tree of `engine_world` |

The stand-alone tree has 411 crates with the feature `locate` and 395 crates without it. No
other crate `vanilla_*` is in the tree. Thus the profile finds two refused costs, and each is in
one file.

### The administration commands against the world commands

The author measured the two parts of the first text of this RFD as crates. The administration
part is `ban`, `op`, `whitelist` and `list`. The world part is the files of `world/`, `time` and
`locate`.

A scratch crate for each part held the dependencies that the files of the part name. Each also
depended on a scratch crate for the command set. The scratch crates are not in a commit. The
command is the stand-alone tree of RFD 26. The counts do not include the scratch crates.

| Tree | Crates |
|---|---|
| the administration part | 387 |
| the world part, with `locate` | 402 |
| the world part, with `--no-default-features` | 386 |

| Comparison | Crates that only the administration part holds | Crates that only the world part holds |
|---|---|---|
| with `locate` | `engine_server` | `worldgen`, `worldgen_aquifer`, `worldgen_carver`, `worldgen_density`, `worldgen_density_function`, `worldgen_density_router`, `worldgen_feature`, `worldgen_feature_place`, `worldgen_generator`, `worldgen_structure`, `worldgen_structure_place`, `worldgen_surface`, `rayon`, `rayon-core`, `crossbeam-deque`, `crossbeam-epoch` |
| without `locate` | `engine_server` | none |

- `engine_server` comes from `list.rs`. It is a crate of the engine. The profile "Minigame
  server" builds the engine, so it does not refuse this crate.
- Each of the 16 crates of the world part is behind the feature `locate`. A difference behind a
  feature is the feature test of step 2 of RFD 26. Determination 7 of RFD 26 already decided
  that test: `locate.rs` stays behind its feature. It is not a witness for a cut between the
  other files.
- The author searched the `use` lines of the 14 files of the two parts for a crate `vanilla_*`
  and for a worldgen crate. Only `locate.rs` names one. Thus no other boundary inside the two
  parts has a refused cost.

Thus the pair has no witness, and RFD 14 does not allow a cut between the two parts.

### The order of registration and the packet

`docs/spec/command-parser.md`, CMD-TREE-002, says that the children of a node have one fixed
order, and that the server selects it. The `commands` packet, the parse, the suggestions and the
usage text visit the children in that order. The glossary of that specification says that the
order is the order of registration.

- `mcrs_command_graph` keeps the children of a node in a `Vec`, in the order of registration.
- The root has 23 literals today, in this order: `execute`, `gamemode`, `teleport`, `tp`,
  `locate`, `summon`, `kill`, `damage`, `attribute`, `data`, `time`, `ban`, `pardon`, `banlist`,
  `op`, `deop`, `list`, `whitelist`, `fill`, `forceload`, `gamerule`, `weather`, `tick`. The
  first 18 come from `VanillaCommandsPlugin`.
- `locate` is between two entity commands. Thus no order of two plugins gives the order of
  today after a cut.
- `player_tree` of `mcrs_minecraft_command` gives a node the number of its place in the list of
  nodes of the graph. That place is the order of creation. Thus the bytes of the packet depend
  on the order of registration of each command, not only on the order of the root.
- `docs/spec/commands-packet.md`, CMDP-TREE-003, leaves the choice of the numbers unspecified.
- No test pins the order. The case
  `an_operator_sees_completes_and_runs_a_plugin_command_that_a_guest_cannot` of
  `mcrs_minecraft_server` sorts the literals before it compares them.
- No test reads a node of a tree of `player_tree` by a fixed number. The author searched the
  tests of `mcrs_minecraft_command`, `command_argument_vanilla`, `chat_client` and
  `mcrs_minecraft_server`, and the probe tool, for a literal number of a node. Each test finds a
  node by the name of a child.
- A command effect runs in the order in which the commands write the effects. The order of the
  calls of `add_command_effect` has no effect on it: each call adds one queue for one type.

### The method of the counts

The JSON of `deslop-please` holds counts only for a crate with a finding. Thus the first text of
this RFD used a scratch copy of `deslop-please` 0.2.0 that prints the counts of each module that
`src/lint/shallow.rs` judges. RFD 27 used the same method.

The lint did not see each call. For the four files `set`, `mob_view`, `entity_view` and `select`
it reported 12 shown functions. It did not count `VanillaWorld::registry_lookup`,
`VanillaWorld::mob_by_uuid` and the methods of `Selection`, although a command file calls them.
A result that passes through a call that the lint does not see is not a result. Thus this RFD
uses the full count, as amendment 1 of RFD 23 does.

The full count has these rules.

- Each function outside a trait `impl` block counts. A wrapper also counts.
- A function is shown when a file of an upper crate calls it. The author searched each file
  outside the part for the name of each function, and read the type at each call.
- The lists follow the rule of the lint. A method is in the list of its type. A free function
  is in the list of each type of the crate that its code names, or in a list of its own.

A crate is shallow when three conditions are true together.

- It shows more than 7 functions.
- One of its lists is longer than 7.
- It hides no more functions than it shows.

| Part | Functions | Shown | Hidden | Lists | Result |
|---|---|---|---|---|---|
| `set`, `mob_view`, `entity_view`, `select` | 34 | 22 | 12 | 8 things; `EntityView`, 8 | it fails |
| `entity_view`, `select` | 20 | 15 | 5 | `EntityView`, 8 | it fails |
| `set`, `mob_view` | 14 | 13 | 1 | 3 things; `MobView`, 7 | it passes: no list is longer than 7 |
| `set`, `mob_view`, `dimension_view` with `dimension` | 25 | 20 | 5 | 5 things; `MobView`, 7 | it passes: no list is longer than 7 |

The list of `EntityView` has its 7 methods and the function `targets_or_self`, which names the
type. The author derived the 8 from the rule of the lists. The lint of the first text printed 7,
and that run did not count each call. With 7, the first row still fails by its 8 things, and the
second row passes at the limit. The decision does not use that row: the selector stays where
its only user is.

### Placement

Step 1 of RFD 26 comes first. Determination 22 of RFD 14 moves two functions.

| File | Lines | Moves into | Reason |
|---|---|---|---|
| `scale_text.rs` | 95 | `data.rs` | Only `data.rs` calls `scale_text`. The test module goes with it. |
| `world/landing.rs` | 22 | `world/fill.rs` | Only `fill.rs` calls `run_next_tick`. |

These files stay.

| File | Reason |
|---|---|
| `world/server_change.rs` | `ServerChange` is `pub` in `lib.rs`, and three files name it. |
| `world/forced_columns.rs` | `ForcedColumns` is `pub` in `lib.rs`, and three files name it. |
| `mob_hit.rs` | `HitMob` is `pub` in `lib.rs`, and two files name it. |
| `relative_move.rs` | `relative_move` is `pub` in `lib.rs`. It is the primary item of its file, and its four types are its parameters and its result. |
| `dimension_view.rs` | Two files name `DimensionView`, and `fill.rs` is the third after the duplicate ends. |

`world/block_view.rs` is not a placement case. It ends, because it is a duplicate. No test file
and no fixture is in `src/`. The crate has no `tests/` directory. After the placement the crate
has 25 entries in `src/`, and `world/` has 9 files. After the end of the duplicate `world/` has
8 files.

## Determination

The maintainer delegated the design decisions of this work to the coordinator. On 2026-12-07 the
coordinator gave the rules of these four points. The author applied the rules and proposes the
results. The author finds no point that needs a further ruling. The points settle the two open
questions of the first text.

1. **The number.** Another draft has the number 28. This RFD has the number 29.
2. **Only the full count decides `shallow-module`.** Each function that an upper part calls is
   shown. The crate of the first text with `set`, `mob_view`, `entity_view` and `select` fails:
   22 shown, 12 hidden, 8 things. Thus the selector and `EntityView` stay with the entity
   commands, which are their only users. No function moves to lower a count, and no hidden
   function is added.
3. **The administration commands and the world commands are one crate.** The pair has no
   witness. Section "The administration commands against the world commands" gives the
   measurement. A default feature is not a witness, and this RFD invents no user. A crate of 16
   entries is not accepted. The crate has 15 entries, because `world/block_view.rs` ends as a
   duplicate of `dimension_view.rs`. The duplicate is the reason of that change.
4. **The `commands` packet does not depend on the order of the plugins.** The command set gives
   the order of the children of the root, and that order is the order of today. The numbers of
   the nodes follow a visit of the tree. One step makes both changes before the first cut, and
   one test pins the result. Each step of the cut is then a `refactor` step that changes no
   byte of the packet.

## Proposal

### The crates

Each crate is a crate of layer 6 with Bevy. Each goes to the sub-group directory
`crates/vanilla/command/`, which holds 1 crate today and 3 after the cut. The numbers are the
full count of section "The method of the counts". The entries include `lib.rs` and the gated
file `locate.rs`.

| Crate | Entries | Functions | Shown | Hidden | Longest list | Full count |
|---|---|---|---|---|---|---|
| `vanilla_command_set` | 4 | 25 | 20 | 5 | 5 things; `MobView`, 7 | passes: no list is longer than 7 |
| `vanilla_command_server` | 15 | about 90 | 0 | about 90 | none | passes: it shows at most 7 functions |
| `vanilla_command` | 14 | about 96 | 0 | about 96 | none | passes: it shows at most 7 functions |

The two totals with "about" come from the 216 functions of the lint and the moves of this RFD.
A crate that only a plugin group uses shows no function. The build function of a plugin is a
function of a trait. No crate calls another function of the two upper crates.

**`mcrs_minecraft_vanilla_command_set`.** The vanilla command set and the views that a vanilla
command reads: the registries, the mobs and the blocks of a dimension.

- Files: `set`, `mob_view`, `dimension_view`.
- Public items: `VanillaCommands`, `VanillaContext`, `VanillaWorld`, `MobView`, `display_name`,
  `DimensionView`, `unloaded`.
- Dependencies: `bevy_ecs`, `bevy_math`, `mcrs_voxel`, `block` with the feature `bevy`,
  `block_entity`, `command`, `command_argument`, `command_argument_vanilla`, `command_engine`,
  `command_registry`, `core` with the feature `bevy`, `damage` with the feature `bevy`,
  `engine_entity_motion`, `engine_host`, `engine_physics`, `engine_player`, `engine_shared`,
  `engine_world`, `entity_key`, `entity_tick`, `entity_type_key`, `heightmap` with the feature
  `bevy`, `protocol`, `registries`, `resource`, `text`.
- Witness: `vanilla_command_server` and `vanilla_command` each build with this crate and without
  the other. The profile row of this crate refuses `vanilla_item_entity` and the worldgen
  crates.
- The profile work, as condition 2 of step 4 of RFD 26 asks: a minigame server registers its
  own commands on `VanillaCommands`. It uses the vanilla arguments and the three views, and it
  takes no vanilla command.
- The shown functions are the lists of three views: `VanillaWorld` 5, `MobView` 7 and
  `DimensionView` 6. The free functions `display_name` and `unloaded` are two more things. Each
  shown method is a property of its own view. The crate hides `mob_view`, `local`,
  `column_entity`, `column` and `section`.
- `MobView` is here because `VanillaWorld` returns it. `DimensionView` is here because both
  upper crates read it. The plugin rule of RFD 26 lets two plugin crates share only through the
  lower part.
- Determination 24 of RFD 14 allows this small crate. Two crates share it, and it holds one
  abstraction: the command set with the views of its commands.

**`mcrs_minecraft_vanilla_command_server`.** The commands that read or change the server or a
dimension and select no entity: `fill`, `forceload`, `gamerule`, `weather`, `tick`, `time`,
`locate`, `ban`, `op`, `whitelist` and `list`.

- Files: `plugin`, `fill`, `forced_columns`, `forceload`, `gamerule`, `server_change`, `tick`,
  `weather`, `time`, `ban`, `op`, `whitelist`, `list`, and `locate` behind the feature `locate`.
- Public items: `ServerCommandsPlugin`, `ForcedColumns`, `ServerChange`. `ServerCommandsPlugin`
  replaces `WorldCommandsPlugin`, because it also registers the commands of the access lists.
- Dependencies: `vanilla_command_set`, `bevy_app`, `bevy_ecs`, `mcrs_command_graph`,
  `mcrs_command_reader`, `mcrs_voxel`, `block`, `command`, `command_argument`,
  `command_argument_vanilla`, `command_coordinate`, `command_engine`, `command_registry`,
  `engine_edge`, `engine_host`, `engine_player`, `engine_server`, `engine_shared`,
  `engine_world`, `entity_type_key`, `environment` with the feature `bevy`, `environment_key`,
  `game_rule`, `game_rule_key`, `network`, `protocol`, `resource`, `resource_id`, `simulation`,
  `text`, `rand`, `tracing`. The feature `locate` is in the default set. It adds `bevy_math`,
  `keys`, `worldgen_key`, `worldgen_generator` with the feature `bevy`, and
  `worldgen_structure`.
- Witness: the profile row of this crate refuses `vanilla_item_entity` and `vanilla_command`.
- The profile work: a minigame server adds `ServerCommandsPlugin`. It gets the commands of the
  server and of a dimension without a vanilla rule of an entity.
- `locate` stays a feature of this crate, as determination 7 of RFD 26 says. `time.rs` moves
  here because it changes a clock of the world and names only `set.rs`. The effect that edits a
  clock and the three effects of the access lists move with their commands. The move changes no
  behaviour, because the effects run in the order in which the commands write them.
- The crate has 15 entries and no margin. Section "What would reopen this" gives the rule for
  the next command.

**`mcrs_minecraft_vanilla_command`.** The remainder. It keeps the name and holds the commands
that select an entity, with the selector: `execute`, `gamemode`, `teleport`, `summon`, `kill`,
`damage`, `attribute` and `data`.

- Files: `plugin`, `attribute`, `damage`, `data`, `entity_view`, `execute`, `gamemode`, `kill`,
  `mob_hit`, `relative_move`, `select`, `summon`, `teleport`.
- Public items: `VanillaCommandsPlugin`, `SetGameMode`, `HitMob`, `Teleport`, `TeleportPlayer`,
  `Facing`, `relative_move`, `RelativeMove`, `RelativeRotation`, `DimensionChange`, `Pose`.
- Dependencies: `vanilla_command_set` and the dependencies of today, without each dependency
  that only a moved file names. Among them are `network`, `engine_server`, `engine_edge`,
  `simulation`, `environment`, `environment_key`, `game_rule`, `game_rule_key`, `resource_id`
  and the three optional worldgen dependencies. The feature `locate` ends in this crate.
- It is the only crate of the three that holds `vanilla_item_entity`.
- `EntityView`, `SelectionBuffers`, `Selection`, `select` and `targets_or_self` stay
  `pub(crate)`. Only files of this crate name them.

### The edges

| Crate | Depends on |
|---|---|
| `vanilla_command_set` | no part |
| `vanilla_command_server` | `vanilla_command_set` |
| `vanilla_command` | `vanilla_command_set` |

The two upper crates have no edge between them. This is the shape of the plugin rule of
RFD 26: two plugins share state through the lower part only.

### The witness for each pair

Determination 15 of RFD 14 asks for a witness for each of the 3 pairs. A profile witness is a
row of `crates/profiles.json` with the profile `minigame-server`.

| Pair | Witness | Cost of the other side |
|---|---|---|
| `vanilla_command_server`, `vanilla_command` | the row of `vanilla_command_server` | `vanilla_item_entity`, a refused cost |
| `vanilla_command_set`, `vanilla_command` | the crate `vanilla_command_server`; the row of `vanilla_command_set` | `vanilla_item_entity`, a refused cost |
| `vanilla_command_set`, `vanilla_command_server` | the crate `vanilla_command`; the row of `vanilla_command_set` | none without `locate`; the witness is a real crate |

The author measured the first pair. A scratch crate held the dependencies of the 14 files of
`vanilla_command_server`. Both trees ran with `--no-default-features`. The tree of
`vanilla_command` of today holds 7 crates that the scratch tree does not hold:
`vanilla_item_entity`, `item_entity`, `engine_item`, `engine_mob_attributes`,
`engine_entity_motion_replication`, `inventory_player` and `inventory_transaction`. The profile
refuses the first one. The scratch tree holds no crate that the other tree does not hold.

`summon.rs` is the only file that names `vanilla_item_entity`. RFD 26 names this cut and this
cost in its row of `vanilla_command`.

The rows are:

```json
{ "profile": "minigame-server", "crate": "mcrs_minecraft_vanilla_command_set",
  "refuses": ["mcrs_minecraft_vanilla_*", "mcrs_minecraft_worldgen*", "!mcrs_minecraft_worldgen_key"] },
{ "profile": "minigame-server", "crate": "mcrs_minecraft_vanilla_command_server",
  "refuses": ["mcrs_minecraft_vanilla_*", "!mcrs_minecraft_vanilla_command_set"] }
```

The check does not test the root of a row. `worldgen_key` is not refused, because the tree of
`engine_world` holds it. The row of `vanilla_command_server` does not refuse the worldgen
crates: a row has no field for features, and the default set holds `locate`.

The last two pairs use a new crate as a real witness. Step 5 of RFD 26 allows it. A cut makes
new crates, then the witness test of RFD 14 runs again, and the new crates are the witnesses.

The check before the cut is the table of section "The costs". The checks after the cut are:

- `scripts/hooks/run-checks profiles` for the profile pairs;
- `cargo tree -i mcrs_minecraft_vanilla_command_set -e normal --prefix none | cut -d' ' -f1 | sort -u`
  for the real pairs. The list holds both upper crates, and neither upper crate is in the list
  of the other.

### The items that become public

| Crate | Items | Upper crates that use them |
|---|---|---|
| `vanilla_command_set` | `VanillaWorld::mobs`, `VanillaWorld::mob` and `VanillaWorld::mob_by_uuid`; `MobView` with 5 fields and 7 methods; `display_name` | `vanilla_command` |
| `vanilla_command_set` | `DimensionView` with the methods `loaded`, `readable`, `block_state`, `block_entity`, `height` and `dimension`; `unloaded` | `vanilla_command`, `vanilla_command_server` |

`VanillaWorld::registry_lookup` and `VanillaWorld::blocks` are public today. The cut of the two
upper crates makes no item public, because no upper crate names the other. No type property
moves to a user crate. No free function replaces a method.

### The standard library

`AGENTS.md` says that a new library crate starts as `#![no_std]` unless a dependency forbids it.
RFD 27 reads "forbids" so: the dependency links `std`. Each of the two new crates depends on
`command_engine`, and the stand-alone tree of `command_engine` holds `tokio`. Thus each new
crate uses `std`, and the commit message of each step names `command_engine`.

### The order of the root and the numbers of the packet

Two rules make the `commands` packet a function of the command tree alone. Step 1 of the
migration adds both, before the first cut.

**The command set gives the order of the root.**

- `CommandSet` of `command_engine` gets the associated constant `ROOT_ORDER`, a list of names.
  Its default is the empty list.
- `GraphBuilder::freeze` of `mcrs_command_graph` takes a list of names and puts the children
  of the root in that order. A child that the list does not name stays after the named
  children, in the order of registration. RFD 36 replaced the separate method of the first
  design, because an order is complete only at the freeze.
- The tree builder gives `ROOT_ORDER` to `freeze`.
  The parse, the suggestions, the usage text and the packet read the same graph. Thus the
  invariant of CMD-TREE-002 holds.
- `VanillaCommands` sets `ROOT_ORDER` to the 23 literals of section "The order of registration
  and the packet", in that order. Thus the order of the root does not change.
- The owner of the order is the command set, in `vanilla_command_set`. Each host that uses
  `VanillaCommands` gets the same order, with each subset of the command plugins and with each
  order of them. A command of a host that the list does not name comes after the vanilla
  commands.

**The numbers of the nodes follow a visit of the tree.**

- `player_tree` of `mcrs_minecraft_command` gives the numbers in the order of a visit from the
  root. The visit takes a node before its children, and the children in their order. A node
  with two parents gets its number at the first visit.
- The numbers then do not depend on the order of creation of the nodes.
- The step can change the numbers of the packet once. A number changes where a build function
  makes a node after a node of another branch. The author did not compare the two orders for
  each of the 19 build functions. The pull request of step 1 states each command whose numbers
  change.
- CMDP-TREE-003 leaves the choice of the numbers unspecified. The tree that the client decodes
  does not change. Each node keeps its kind, its name, its flags, its redirect and the order of
  its children.
- Thus step 1 is not a `refactor` step. Its type is `feat`: it adds a public constant and a
  public method, and it can change bytes of the packet.

**The specification.** The glossary of `docs/spec/command-parser.md` says that the order of the
children is the order of registration. A specification author changes that line in the pull
request of step 1. The new line says that the command set gives the order of the children of
the root. Each other node keeps the order of registration. CMD-TREE-002 already lets the server
select the order. The change needs no experiment, because it states a choice of this server.

**The test.** Step 1 adds one case to `tests/it/command/commands.rs` of `mcrs_minecraft_server`:
`the_commands_packet_does_not_depend_on_the_order_of_the_command_plugins`. It starts two hosts
that add the command plugins in opposite orders. It compares the bytes of the `commands` packet
of an operator of the two hosts. It also compares the literals of the root with the 23 names in
order. The case fails when the order of the plugins moves a root literal that `ROOT_ORDER` does
not name. It runs in each step of the cut.

### The plugins

The server adds two command plugins after the cut: `VanillaCommandsPlugin` and
`ServerCommandsPlugin`. The order of the two has no effect on the tree.

A host that adds only `VanillaCommandsPlugin` no longer gets `time`, `locate`, `ban`, `op`,
`whitelist` and `list`. The server is not such a host.

### The tests

The crate has no `tests/` directory. Each test module in a file moves with its file. The cases
of `mcrs_minecraft_server` stay in that crate. A case of `tests/it` that adds only
`VanillaCommandsPlugin` and runs a moved command adds `ServerCommandsPlugin`. The cases of
`access/ban.rs`, `access/op_level.rs` and `access/whitelist.rs` are of this kind. No case is
deleted.

The step that ends `BlockView` adds no case. `command/hostile_commands.rs` of
`mcrs_minecraft_server` runs `fill` on a position that is not loaded and on a position outside
the world, and it compares both errors.

### What a user gets

- A server with its own commands takes the vanilla arguments and the three views, and no
  vanilla command.
- A server without vanilla entities takes the commands of the server and of a dimension. It
  gets no `summon` and no `damage`, and it pays for no item entity rule.
- A host gets the same `commands` packet with each order of its command plugins.
- A user can replace one group of commands: each group is one plugin.

A server with its own commands does not get the entity selector without the entity commands.
The selector has one user today. A real second user is a witness for a selector crate, and that
crate then needs a design that passes the full count.

### The texts that change

The author searched each file that is not a Rust file for the name `vanilla_command`.

- `docs/spec/command-parser.md`: the line of the glossary, in step 1.
- `docs/crates.md`: the three crates replace the line of `vanilla_command`.
- `crates/profiles.json`: the two rows of section "The witness for each pair".
- The root `Cargo.toml`: the workspace dependencies.
- `.deslop-please.allow`: the line of the crate goes in step 5 of the migration.
- `docs/damage.md`, `docs/swing.md`, `docs/inventory-design.md`: each names the crate of one
  item.
- `docs-site`: `crates/overview.mdx` in English and in Russian, `plugins/commands.mdx`,
  `plugins/players.mdx`, `plugins/damage-and-death.mdx`, `reference/commands.mdx` in English and
  in Russian, `start/faq.mdx`, `concepts/parallel-tick.mdx`, `data/facts.yml` and
  `data/status.yml`.

The published RFDs 12, 15, 16 and 26 name the crate as a fact of their date. They do not
change. The row of `vanilla_command` in RFD 26 is a direction, and this RFD replaces it. RFD 26
counts three new crates for this crate; this RFD makes two.

## Migration

Each step is one pull request. Step 1 has the type `feat`. Steps 2 to 5 have the type
`refactor`. No step of them changes a build function, so the command tree does not change. The
packet is a function of the tree after step 1, so no byte of it changes. The test of step 1
shows two facts in each step: the packet does not depend on the order of the plugins, and the
root has the 23 literals in order.

Steps 4 and 5 each move the lowest part that is left out of `vanilla_command`.
`vanilla_command` then depends on the new crate, and each user changes its `use` lines in the
same pull request. No step leaves a re-export of a moved item.

1. **The order of the root and the numbers.** Add `CommandSet::ROOT_ORDER` and the method of
   `GraphBuilder`. Order the root in `CommandPlugin`. Give the numbers of `player_tree` by a
   visit. Set `ROOT_ORDER` of `VanillaCommands`. Change the line of the glossary. Add the test.
2. **Placement.** Move `scale_text` into `data.rs` and `run_next_tick` into `world/fill.rs`.
3. **The duplicate view.** Add the method `dimension` to `DimensionView`. Change `fill.rs` to
   read `DimensionView`. Delete `world/block_view.rs`.
4. **`vanilla_command_set`.** Move its 3 files. Make the items of section "The items that become
   public" public. Add its profile row. Change the `use` lines of `mcrs_minecraft_server`.
5. **`vanilla_command_server`.** Move the 8 files of `world/`, and `time.rs`, `locate.rs`,
   `ban.rs`, `op.rs`, `whitelist.rs` and `list.rs`. Move the feature `locate` and its
   dependencies. Remove the module `world`. Register the 11 commands, their effects and the
   dimension builder of `list.rs` in `ServerCommandsPlugin`. Add it to the plugin group of the
   server and to the test hosts in place of `WorldCommandsPlugin`. Add the profile row.

   `vanilla_command` then has 14 entries. Remove its line from `.deslop-please.allow`. Change
   its description and the texts of section "The texts that change".

The checks of each step:

- `cargo nextest run -p <crate>` for each crate that the step touches, and for
  `mcrs_minecraft_server`;
- `deslop-please --lang rust --allow .deslop-please.allow` reports no new finding;
- `scripts/hooks/run-checks profiles` passes with the row that the step adds;
- the `cargo tree -i` command of section "The witness for each pair" in steps 4 and 5;
- `ls <crate>/src | wc -l` gives at most 15 for each new crate;
- in steps 4 and 5, the full count of `vanilla_command_set` by the method of this RFD gives the
  row of section "The crates".

`crates/vanilla/command` goes from 1 to 3 crates. `crates/vanilla` keeps its 4 directories.

## Options not chosen

- **`world/` first, as RFD 26 says.** `world/` names `set.rs`. A crate of `world/` then depends
  on the old crate, and the old crate cannot depend on it.
- **The selector in `vanilla_command_set`, as the first text says.** The full count fails: 22
  shown, 12 hidden, 8 things. The installed lint reported 12 shown functions and passed it.
- **A crate for the selector and `EntityView`.** The full count fails: 15 shown, 5 hidden, and
  the list of `EntityView` has 8 entries. The crate has one user, the entity commands.
- **A move of methods of `EntityView` or of `Selection` to another crate.** Each is a property
  of its type. Determination 2 of RFD 23 keeps a property on its type.
- **A crate for the administration commands.** The pair with the world commands has no witness.
  The only difference in a refused cost is behind the default feature `locate`.
- **One crate for the world commands and the access lists with `block_view.rs`.** It has 16
  entries.
- **A boundary inside the 14 files by what a command reads.** The commands of the access lists
  read the lists of `engine_shared`. `fill` and `forceload` read the columns. No file of the 14
  except `locate.rs` holds a cost that a profile refuses. A user that takes one group without
  the other does not exist, and this RFD does not invent one.
- **`dimension_view.rs` in the remainder and `block_view.rs` in the server crate.** The two
  crates then hold the same three functions. `AGENTS.md` forbids a local copy.
- **`time.rs` in the remainder.** The remainder then holds `environment` for one command that
  selects no entity. The move only lowers the count of the server crate.
- **The mob query apart from `VanillaWorld`.** `VanillaWorld` is the lookup of the command set,
  and only the selector and `summon` read its mobs. A second system parameter for the mobs
  moves `MobView` to the remainder. It changes the parameters of 8 command systems, and the
  remainder then has 15 entries. It is a change of design, and no count needs it.
- **`locate` as a crate of one file, or `locate` in the remainder.** Determination 7 of RFD 26
  refuses both.
- **A new name for the remainder, for example `vanilla_command_entity`.** A new name changes no
  build.
- **One plugin that adds the two plugins.** It needs a crate above the two, and that crate is a
  crate for one helper.
- **The order of the root from the order of the plugins.** `locate` is between two entity
  commands today. Each cut then changes the order, and each host that adds the plugins in
  another order gets another packet.
- **The order of the root by name.** It needs no list. But it changes the order of today, the
  order of the suggestions and the usage text. It is a change of behaviour that no user asked
  for.
- **The order of the root as a setting of `CommandPlugin` in `mcrs_minecraft_server`.** A host
  that adds the plugins itself then gets the order of registration. A test host and a minigame
  host are such hosts. The order is a fact of the vanilla command set, so the set owns it.
- **A fixed order of the root with the numbers of today.** The numbers follow the creation of
  the nodes. A cut changes the order of creation, so it changes the bytes of the packet with
  the same tree.
- **Numbers by the place of the root literal, then by the order of creation.** This rule keeps
  each number of today. But the graph must then keep, for each node, the registration that
  made it. A visit needs no new state, and CMDP-TREE-003 leaves the numbers free.
- **A queue of build functions that `CommandPlugin` runs in a fixed order.** The build
  functions have different types, so the queue needs a trait object. `AGENTS.md` forbids it.
- **A feature in place of a crate, a module directory, a merge of two files, a unit struct as a
  name space.** RFD 26 refuses each of them.

## Open questions

None.

## What would reopen this

- A new command in `vanilla_command_server`. The crate has 15 entries. A new command goes to
  the crate that holds its refused cost, or to `vanilla_command` when it selects an entity. A
  command with no refused cost that selects no entity makes 16 entries.
- A cut of `vanilla_command_server` then needs a witness: a command that holds a crate
  `vanilla_*` of its own, or a real user of one group. If no witness exists, step 6 of RFD 26
  applies. A count is not a reason for a cut.
- Two new files in `vanilla_command`. It has 14 entries.
- One more shown method of `MobView`, or two more of `DimensionView`. `MobView` shows 7
  functions, and the limit of a list is 7. The crate hides 5 functions and shows 20.
- A `summon.rs` that does not name `vanilla_item_entity`. The pair `vanilla_command_server`,
  `vanilla_command` then has no witness.
- A dependency from one upper crate to the other. The plugin rule of RFD 26 then refuses the
  shape.
- A dependency from `vanilla_command_set` or `vanilla_command_server` to a crate `vanilla_*`
  that its row does not name. The profile check then fails.
- A real user of the selector that is not `vanilla_command`. It is a witness for a selector
  crate.
- A full count of a new crate that differs from the table of section "The crates".
- A root literal of a vanilla command that `ROOT_ORDER` does not name. The test of step 1 fails.
- A test or a tool that reads a node of the `commands` packet by a fixed number.

## Objections

The review pass of RFD 1 did not run. No objection is recorded. A second agent that did not
write this RFD reads it. Its objections go here.

## References

- RFD 1: Requests for Discussion. `docs/rfd/0001-requests-for-discussion.md`.
- RFD 14: The crate rule and the sub-group directories of a layer.
  `docs/rfd/0014-crate-rule-and-layer-groups.md`.
- RFD 15: The command crate split. `docs/rfd/0015-command-crate-split.md`.
- RFD 23: The interfaces of the core, numeric and voxel crates.
  `docs/rfd/0023-core-numeric-voxel-interfaces.md`.
- RFD 26: The cut criteria for a crate that has no witness.
  `docs/rfd/0026-crate-cut-criteria.md`.
- RFD 27: Cut the physics kernel into eight crates. `docs/rfd/0027-physics-cut.md`.
- `AGENTS.md`, sections "Layers" and "Working discipline".
- `docs/spec/command-parser.md`, the glossary and CMD-TREE-002.
- `docs/spec/commands-packet.md`, CMDP-TREE-001 and CMDP-TREE-003.
- `crates/profiles.json` and the check `profiles` of `xtask`.

## Status

2026-12-07: first text, with the number 28. The author measured the facts at commit
`28430fc8e`. No determination existed. Two questions were open.

2026-12-07, determination: the coordinator gave the rules of four points for the maintainer.
Determinations 1 to 4 record the rulings. The RFD has the number 29. The author made the full
count by hand and read the registration code. The author measured the stand-alone trees of the
administration part and the world part with scratch crates.

The crate table changes from four crates to three. The selector stays with the entity commands.
The administration commands and the world commands are one crate. `dimension_view.rs` replaces
`world/block_view.rs` in the lower crate. Step 1 of the migration is new.

Two facts are not measured. The author did not run the lint on a scratch tree of the three
crates. The author did not compare the numbers of today with the numbers of a visit. Each is a
check of its step. The state is published. Step 1 can start.

2026-12-09, after step 3 of RFD 41. RFD 41 withdraws step 5 of this RFD. Its pair has no
witness, and the crate `vanilla_command_server` is not made. Step 3 of RFD 41 moves `ban.rs`,
`op.rs` and `whitelist.rs` to the new crate `mcrs_minecraft_vanilla_access`. That crate
registers the six root literals in `AccessCommandsPlugin`. `mcrs_minecraft_server` does not add
it, and the server binary adds it. Steps 1 to 4 of this RFD stand. Determination 3 stands for
the files that stay in `vanilla_command`: the crate has one plugin. See RFD 41, sections
"The changes to other RFDs" and "Migration".
