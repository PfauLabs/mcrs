# RFD 28: Cut the vanilla commands into four crates

- Authors: andreypfau
- State: prediscussion
- Labels: crate, command

This RFD gives the design that closes the `wide-directory` finding of
`mcrs_minecraft_vanilla_command`. It is step 7 of section "The order" of RFD 26. The crate
becomes three new crates and a remainder that keeps the name. Each crate has at most 15 entries
and no finding of `shallow-module`. No lint exception is necessary. Read this RFD before you
split the crate, move one of its files, or add a command to one of the four crates.

The state is prediscussion. Two questions are open, and section "Open questions" gives them.
Names in this RFD drop the prefix `mcrs_minecraft_`.

## Problem

`vanilla_command` has 25 files and the module directory `world/` in `src/`. The lint counts 26
entries. The limit of RFD 14 is 15. The baseline `.deslop-please.allow` holds the line of this
crate. RFD 26 refuses a module directory as a way to lower a count, and `world/` is one.

RFD 26 gives the direction: `world/` becomes a crate, the administration commands leave the
entity commands, and a shared crate holds the selector and the entity views. Four facts make the
direction incomplete.

- The crate has one user, `mcrs_minecraft_server`. Thus no production crate outside the cut is a
  witness.
- RFD 26 says that `world/` has no edge to the parent. That is not correct. Five files of
  `world/` name `VanillaCommands` and `VanillaContext` of `set.rs`.
- RFD 26 calls the selector shared. Only the entity commands name it.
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
| Functions that the lint counts | 216 | the scratch copy of the lint, see "The method of the lint counts" |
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

Thus the files make four sets. The set with `set.rs` is the lowest. The other three sets have no
edge between them.

### The costs

The profile "Minigame server" of RFD 26 refuses each crate `vanilla_*` that it does not name, and
the worldgen crates. The author searched the stand-alone tree of the crate for both.

| Cost | Where | Command |
|---|---|---|
| `vanilla_item_entity` | Only `summon.rs` names it. `cargo tree -i` gives the crate itself as the only path. | `cargo tree -i mcrs_minecraft_vanilla_item_entity -p mcrs_minecraft_vanilla_command -e normal --prefix none --config 'resolver.feature-unification="selected"'` |
| 12 worldgen crates | Only `locate.rs` names them, behind the feature `locate`. The tree with `--no-default-features` holds none of them. | the stand-alone tree of RFD 26, with and without `--no-default-features` |
| `worldgen_key` | Each tree holds it, also the tree of `engine_world`. It is a key crate. | the stand-alone tree of `engine_world` |

The stand-alone tree has 411 crates with the feature `locate` and 395 crates without it. No
other crate `vanilla_*` is in the tree. Thus the profile finds two refused costs, and each is in
one file.

### The order of registration

`docs/spec/command-parser.md`, CMD-TREE-002, says that the children of a node have one fixed
order, and that the server selects it. The `commands` packet, the parse, the suggestions and the
usage text visit the children in that order. `mcrs_command_graph` keeps the children in a `Vec`
in the order of registration.

The order of the root today is: `execute`, `gamemode`, `teleport`, `locate`, `summon`, `kill`,
`damage`, `attribute`, `data`, `time`, `ban`, `op`, `list`, `whitelist`, `fill`, `forceload`,
`gamerule`, `weather`, `tick`. The first fourteen come from `VanillaCommandsPlugin`.

### The method of the lint counts

The JSON of `deslop-please` holds counts only for a crate with a finding. Thus the author used a
scratch copy of `deslop-please` 0.2.0 that prints the counts of each module that
`src/lint/shallow.rs` judges. RFD 27 used the same method.

The lint judges a crate and a module with child modules by one rule. Thus the author put the
files of each part in one module directory of a scratch tree, with the placement of step 1 and a
plugin file for each part, and changed the paths. The scratch tree is not in a commit. `cargo
check` of the scratch tree gave one error, a double import in `fill.rs` from the placement. The
numbers are exact for the code of today, and an estimate for the new crates.

A crate is shallow when three conditions are true together: it shows more than 7 functions, one
of its lists is longer than 7, and it hides no more functions than it shows.

### Placement

Step 1 of RFD 26 comes first. Determination 22 of RFD 14 moves two functions.

| File | Lines | Moves into | Reason |
|---|---|---|---|
| `scale_text.rs` | 95 | `data.rs` | Only `data.rs` calls `scale_text`. The test module goes with it. |
| `world/landing.rs` | 22 | `world/fill.rs` | Only `fill.rs` calls `run_next_tick`. |

These files stay.

| File | Reason |
|---|---|
| `world/block_view.rs` | `fill.rs` holds `BlockView` in a field only (determination 17). `BlockView` has an `impl` block (determination 21). |
| `world/server_change.rs` | `ServerChange` is `pub` in `lib.rs`, and three files name it. |
| `world/forced_columns.rs` | `ForcedColumns` is `pub` in `lib.rs`, and three files name it. |
| `mob_hit.rs` | `HitMob` is `pub` in `lib.rs`, and two files name it. |
| `relative_move.rs` | `relative_move` is `pub` in `lib.rs`. It is the primary item of its file, and its four types are its parameters and its result. |
| `dimension_view.rs` | Two files name `DimensionView`. |

No test file and no fixture is in `src/`. The crate has no `tests/` directory. After step 1 the
crate has 24 entries.

## Proposal

### The crates

Each crate is a crate of layer 6 with Bevy. Each goes to the sub-group directory
`crates/vanilla/command/`, which holds 1 crate today and 4 after the cut. The numbers of the
lint come from the method above. The entries include `lib.rs` and the gated file `locate.rs`.

| Crate | Entries | Shown | Hidden | Longest list | Lint |
|---|---|---|---|---|---|
| `vanilla_command_set` | 5 | 12 | 22 | 8 things; `EntityView`, 7 | passes: it hides more than it shows |
| `vanilla_command_world` | 12 | 0 | 73 | none | passes: it shows at most 7 functions |
| `vanilla_command_admin` | 6 | 0 | 23 | none | passes: it shows at most 7 functions |
| `vanilla_command` | 13 | 0 | 86 | none | passes: it shows at most 7 functions |

A crate that only a plugin group uses shows no function: the build function of a plugin is a
function of a trait, and the lint does not count it.

**`mcrs_minecraft_vanilla_command_set`.** The vanilla command set, the world that its arguments
read, and the entity selector.

- Files: `set`, `mob_view`, `entity_view`, `select`.
- Public items: `VanillaCommands`, `VanillaContext`, `VanillaWorld`, `MobView`, `display_name`,
  `EntityView`, `SelectionBuffers`, `Selection`, `DeadPlayers`, `SelfSource`, `select`,
  `targets_or_self`.
- Dependencies: `bevy_ecs`, `bevy_math`, `mcrs_command_graph`, `command`, `command_argument`,
  `command_argument_vanilla`, `command_engine`, `command_registry`, `block` with the feature
  `bevy`, `core`, `damage`, `engine_entity_motion`, `engine_host`, `engine_physics`,
  `engine_shared`, `engine_world`, `entity_key`, `entity_tick`, `entity_type_key`, `game_mode`,
  `protocol`, `registries`, `resource`, `text`, `rand`, `uuid`. The dev-dependency `pose` goes
  with the tests of `select.rs`.
- Witness: `vanilla_command_world` and `vanilla_command_admin` build with this crate and
  without each other and without `vanilla_command`. The profile row of this crate refuses
  `vanilla_item_entity` and the worldgen crates.
- The profile work, as condition 2 of step 4 of RFD 26 asks: a minigame server registers its
  own commands on `VanillaCommands`, with the vanilla arguments and the selector, and takes no
  vanilla command.
- The selector is here by that sentence, not because two crates share it. `VanillaWorld` reads
  the mobs for the selector only, and `set.rs` names `MobView`. A cut between `set.rs` and
  `select.rs` has no witness: no crate takes the mob query without the selector.
- Determination 24 of RFD 14 allows this small crate: three crates share it, and it holds one
  abstraction, the command set.

**`mcrs_minecraft_vanilla_command_world`.** The commands that read or change a dimension or the
server: `fill`, `forceload`, `gamerule`, `weather`, `tick`, `time` and `locate`.

- Files: `plugin`, `block_view`, `fill`, `forced_columns`, `forceload`, `gamerule`,
  `server_change`, `tick`, `weather`, `time`, and `locate` behind the feature `locate`.
- Public items: `WorldCommandsPlugin`, `ForcedColumns`, `ServerChange`.
- Dependencies: `vanilla_command_set`, `bevy_app`, `bevy_ecs`, `mcrs_command_graph`,
  `mcrs_command_reader`, `mcrs_voxel`, `block`, `command`, `command_argument`,
  `command_argument_vanilla`, `command_coordinate`, `command_engine`, `command_registry`,
  `engine_edge`, `engine_host`, `engine_player`, `engine_shared`, `engine_world`, `environment`
  with the feature `bevy`, `environment_key`, `game_rule`, `game_rule_key`, `resource`,
  `resource_id`, `simulation`, `text`, `rand`, `tracing`. The feature `locate` is in the default
  set. It adds `bevy_math`, `keys`, `worldgen_key`, `worldgen_generator` with the feature `bevy`,
  and `worldgen_structure`.
- Witness: the profile row of this crate refuses `vanilla_item_entity` and `vanilla_command`.
- The profile work: a minigame server adds `WorldCommandsPlugin` and gets the commands of the
  world without a command that summons or hurts an entity.
- `locate` stays a feature of this crate, as determination 7 of RFD 26 says. `time.rs` moves
  here because it changes a clock of the world and names only `set.rs`. The effect that edits a
  clock moves with it from `VanillaCommandsPlugin` to `WorldCommandsPlugin`.

**`mcrs_minecraft_vanilla_command_admin`.** The commands of the access lists and the player
list: `ban`, `op`, `whitelist` and `list`.

- Files: `plugin`, `ban`, `op`, `whitelist`, `list`.
- Public items: `AdminCommandsPlugin`. It is new. It registers the four commands, their three
  effects, and the dimension builder of `list.rs`.
- Dependencies: `vanilla_command_set`, `bevy_app`, `bevy_ecs`, `mcrs_command_graph`,
  `mcrs_command_reader`, `command`, `command_argument`, `command_engine`, `engine_host`,
  `engine_server`, `engine_shared`, `engine_world`, `entity_type_key`, `network`, `protocol`,
  `resource`, `text`, `tracing`, `uuid`.
- Witness: the profile row of this crate refuses `vanilla_item_entity`, `vanilla_command`,
  `vanilla_command_world` and the worldgen crates.
- The profile work: a minigame server adds `AdminCommandsPlugin` and gets the access lists
  without worldgen and without a vanilla rule of an entity.

**`mcrs_minecraft_vanilla_command`.** The remainder. It keeps the name and holds the commands
that select an entity: `execute`, `gamemode`, `teleport`, `summon`, `kill`, `damage`,
`attribute` and `data`.

- Files: `plugin`, `attribute`, `damage`, `data`, `dimension_view`, `execute`, `gamemode`,
  `kill`, `mob_hit`, `relative_move`, `summon`, `teleport`.
- Public items: `VanillaCommandsPlugin`, `SetGameMode`, `HitMob`, `Teleport`, `TeleportPlayer`,
  `Facing`, `relative_move`, `RelativeMove`, `RelativeRotation`, `DimensionChange`, `Pose`.
- Dependencies: `vanilla_command_set` and the dependencies of today, without the ones that only
  a moved file names: `network`, `engine_server`, `engine_edge`, `simulation`, `environment`,
  `environment_key`, `game_rule`, `game_rule_key`, `command_registry`, `resource_id`, `rand`,
  and the three optional worldgen dependencies. The feature `locate` ends in this crate.
- It is the only crate of the four that holds `vanilla_item_entity`.

### The edges

| Crate | Depends on |
|---|---|
| `vanilla_command_set` | no part |
| `vanilla_command_world` | `vanilla_command_set` |
| `vanilla_command_admin` | `vanilla_command_set` |
| `vanilla_command` | `vanilla_command_set` |

The three upper crates have no edge between them. This is the shape of the plugin rule of
RFD 26: two plugins share state through the lower part only.

### The witness for each pair

Determination 15 of RFD 14 asks for a witness for each of the 6 pairs. The profile pairs come
first. A profile witness is a row of `crates/profiles.json` with the profile `minigame-server`.

| Pair | Witness | Refused cost of the other side |
|---|---|---|
| `vanilla_command_world`, `vanilla_command` | the row of `vanilla_command_world` | `vanilla_item_entity` |
| `vanilla_command_admin`, `vanilla_command` | the row of `vanilla_command_admin` | `vanilla_item_entity` |
| `vanilla_command_set`, `vanilla_command` | the row of `vanilla_command_set` | `vanilla_item_entity` |
| `vanilla_command_admin`, `vanilla_command_world` | the row of `vanilla_command_admin` | the worldgen crates, behind the default feature `locate` (open question 1) |
| `vanilla_command_set`, `vanilla_command_world` | the crate `vanilla_command_admin`; the row of `vanilla_command_set` | the worldgen crates |
| `vanilla_command_set`, `vanilla_command_admin` | the crates `vanilla_command_world` and `vanilla_command` | none; the witness is a real crate |

The rows are:

```json
{ "profile": "minigame-server", "crate": "mcrs_minecraft_vanilla_command_set",
  "refuses": ["mcrs_minecraft_vanilla_*", "mcrs_minecraft_worldgen*", "!mcrs_minecraft_worldgen_key"] },
{ "profile": "minigame-server", "crate": "mcrs_minecraft_vanilla_command_admin",
  "refuses": ["mcrs_minecraft_vanilla_*", "!mcrs_minecraft_vanilla_command_set",
              "mcrs_minecraft_worldgen*", "!mcrs_minecraft_worldgen_key"] },
{ "profile": "minigame-server", "crate": "mcrs_minecraft_vanilla_command_world",
  "refuses": ["mcrs_minecraft_vanilla_*", "!mcrs_minecraft_vanilla_command_set"] }
```

The check does not test the root of a row. `worldgen_key` is not refused, because the tree of
`engine_world` holds it. The row of `vanilla_command_world` does not refuse the worldgen crates:
a row has no field for features, and the default set holds `locate`.

The last two pairs use a new crate as a real witness. Step 5 of RFD 26 allows it: a cut makes
new crates, then the witness test of RFD 14 runs again, and the new crates are the witnesses.
Determination 13 of RFD 14 asks for a production crate that takes the lower part without the
upper part. Each of these witnesses is a part with a profile row of its own.

The check before the cut is the table of section "The costs". The checks after the cut are:

- `scripts/hooks/run-checks profiles` for the profile pairs;
- `cargo tree -i <crate> -e normal --prefix none | cut -d' ' -f1 | sort -u` for the real pairs.
  The witness is in the list of `vanilla_command_set` and not in the list of the other crate.

### The items that become public

| Crate | Items | Upper crates that use them |
|---|---|---|
| `vanilla_command_set` | `MobView` with 5 fields and 7 methods, `display_name`, `EntityView` with 7 methods, `SelectionBuffers` with `with`, `Selection` with 6 methods, `DeadPlayers`, `SelfSource`, `select`, `targets_or_self`, and `VanillaWorld::mob_by_uuid` | `vanilla_command` |

`VanillaWorld::mobs` and `VanillaWorld::mob` stay `pub(crate)`: only `select.rs` calls them. The
cuts of the three upper crates make no item public, because no upper crate names another. No
type property moves to a user crate. No free function replaces a method.

### The standard library

`AGENTS.md` says that a new library crate starts as `#![no_std]` unless a dependency forbids it.
RFD 27 reads "forbids" so: the dependency links `std`. Each of the three new crates depends on
`command_engine`, and the stand-alone tree of `command_engine` holds `tokio`. Thus each new
crate uses `std`, and the commit message of each step names `command_engine`.

### The plugins and the order of registration

The server adds three plugins after the cut: `VanillaCommandsPlugin`, `AdminCommandsPlugin` and
`WorldCommandsPlugin`, in this order. The root of the command tree then has this order:
`execute`, `gamemode`, `teleport`, `summon`, `kill`, `damage`, `attribute`, `data`, `ban`, `op`,
`list`, `whitelist`, `fill`, `forceload`, `gamerule`, `weather`, `tick`, `time`, `locate`.

Two commands change their place: `locate` goes from place 4 to place 19, and `time` goes from
place 10 to place 18. No other pair of commands changes its order. CMD-TREE-002 lets the server
select the order, so each order follows the specification. But the bytes of the `commands`
packet and the order of the suggestions change. Open question 2 asks whether a `refactor` step
can hold this change.

A host that adds only `VanillaCommandsPlugin` no longer gets `time`, `locate`, `ban`, `op`,
`whitelist` and `list`. The server is not such a host.

### The tests

The crate has no `tests/` directory. Each test module in a file moves with its file. The cases
of `mcrs_minecraft_server` stay in that crate. A case of `tests/it` that adds only
`VanillaCommandsPlugin` and runs a moved command adds the plugin of that command. The cases of
`access/ban.rs`, `access/op_level.rs` and `access/whitelist.rs` are of this kind. No case is
deleted.

### What a user gets

- A server with its own commands takes the vanilla arguments and the selector, and no vanilla
  command.
- A lobby server takes the access lists and pays for no worldgen crate and no item entity rule.
- A server without vanilla entities takes the world commands without `summon` and `damage`.
- A user can replace one group of commands: each group is one plugin.

### The texts that change

The author searched each file that is not a Rust file for the name `vanilla_command`.

- `docs/crates.md`: the four crates replace the line of `vanilla_command`.
- `crates/profiles.json`: the three rows of section "The witness for each pair".
- The root `Cargo.toml`: the workspace dependencies.
- `.deslop-please.allow`: the line of the crate goes in step 4 of the migration.
- `docs/damage.md`, `docs/swing.md`, `docs/inventory-design.md`: each names the crate of one
  item.
- `docs-site`: `crates/overview.mdx` in English and in Russian, `plugins/commands.mdx`,
  `plugins/players.mdx`, `plugins/damage-and-death.mdx`, `reference/commands.mdx` in English and
  in Russian, `start/faq.mdx`, `concepts/parallel-tick.mdx`, `data/facts.yml` and
  `data/status.yml`.

The published RFDs 12, 15, 16 and 26 name the crate as a fact of their date. They do not
change. The row of `vanilla_command` in RFD 26 is a direction, and this RFD replaces it.

## Migration

Each step is one pull request. Each step moves the lowest part that is left out of
`vanilla_command`. `vanilla_command` then depends on the new crate, and each user changes its
`use` lines in the same pull request. No step leaves a re-export of a moved item. Steps 1 and 2
are of the type `refactor`. The type of steps 3 and 4 follows the answer to open question 2.

1. **Placement.** Move `scale_text` into `data.rs` and `run_next_tick` into `world/fill.rs`.
2. **`vanilla_command_set`.** Move its 4 files. Make the items of section "The items that become
   public" public. Add its profile row. Change the `use` lines of `mcrs_minecraft_server`.
3. **`vanilla_command_world`.** Move the 9 files of `world/`, `time.rs` and `locate.rs`. Move
   the feature `locate` and its dependencies. Remove the module `world`. Register `time`,
   `locate` and the clock effect in `WorldCommandsPlugin`. Add the profile row.
4. **`vanilla_command_admin`.** Move its 4 files. Add `AdminCommandsPlugin` and add it to the
   plugin group of the server and to the test hosts. Add the profile row. `vanilla_command` then
   has 13 entries. Remove its line from `.deslop-please.allow`. Change its description and the
   texts of section "The texts that change".

The checks of each step:

- `cargo nextest run -p <crate>` for each crate that the step touches, and for
  `mcrs_minecraft_server`;
- `deslop-please --lang rust --allow .deslop-please.allow` reports no new finding;
- `scripts/hooks/run-checks profiles` passes with the row that the step adds;
- the `cargo tree -i` command of section "The witness for each pair" for each real pair that the
  step makes;
- `ls <crate>/src | wc -l` gives at most 15 for each new crate.

`crates/vanilla/command` goes from 1 to 4 crates. `crates/vanilla` keeps its 4 directories.

## Options not chosen

- **`world/` first, as RFD 26 says.** `world/` names `set.rs`. A crate of `world/` then depends
  on the old crate, and the old crate cannot depend on it.
- **The selector in the remainder.** The remainder then has 15 entries and no margin, and
  `vanilla_command_set` holds `set.rs` and `mob_view.rs` only. The lint passes: 3 shown, 11
  hidden. But a server with its own commands then takes each entity command to get the selector.
- **`dimension_view.rs` in `vanilla_command_set`.** The lint passes: 18 shown, 26 hidden. But
  only `data.rs` and `execute.rs` name the file, and `world/` has its own `BlockView`. The file
  stays with its two callers.
- **A crate for `set.rs` alone.** `set.rs` names `MobView`, so the crate needs `mob_view.rs`.
  And the pair of `set.rs` and `select.rs` has no witness.
- **`time.rs` in `vanilla_command_admin`.** The command changes a clock of the world, not an
  access list. The move also changes the order of registration.
- **`time.rs` in the remainder.** The remainder then holds `environment` for one command that
  selects no entity.
- **One crate for the world commands and the access lists.** It has 16 entries.
- **`locate` as a crate of one file, or `locate` in the remainder.** Determination 7 of RFD 26
  refuses both.
- **A new name for the remainder, for example `vanilla_command_entity`.** A new name changes no
  build. RFD 26 counts three new crates. The remainder holds `execute`, which is not a command
  of an entity.
- **One plugin that adds the three plugins.** It needs a crate above the three, and that crate
  is a crate for one helper.
- **A feature in place of a crate, a module directory, a merge of two files, a unit struct as a
  name space.** RFD 26 refuses each of them.

## Open questions

1. **Is the default feature `locate` a refused cost for the pair `vanilla_command_admin`,
   `vanilla_command_world`?** The two crates have no edge. The profile "Minigame server" refuses
   the worldgen crates, and `vanilla_command_world` holds them only with `locate`. The row of
   `vanilla_command_admin` passes the check. But a minigame server that turns `locate` off pays
   for no refused cost when it takes `vanilla_command_world`. RFD 26 says that a profile row
   that reads as a split by count reopens it.
   - If yes: the cut stands as written.
   - If no: the pair has no witness, and one crate for both parts has 16 entries. Then step 6 of
     RFD 26 applies to the 11 files of the world commands and the 5 files of the access lists,
     or `locate.rs` gets a decision other than determination 7.
2. **Is the order of the root of the command tree a behaviour that a `refactor` step keeps?**
   Determination 7 of RFD 26 puts `locate` in the crate of the world commands. Thus `locate`
   leaves place 4 with each cut that follows RFD 26, and `time` leaves place 10 with this cut.
   - If the order is free: steps 3 and 4 are `refactor` steps, and the pull request of step 3
     states the new order.
   - If the order is a behaviour: steps 3 and 4 need another type, or the command engine gets a
     rule for the order that does not depend on the plugin, for example the order of the names.
     That rule is a change of behaviour with its own issue, and it comes before step 3.

## What would reopen this

- A dependency from an upper crate to another upper crate. The plugin rule of RFD 26 then
  refuses the shape.
- A dependency from `vanilla_command_set`, `vanilla_command_world` or `vanilla_command_admin` to
  a crate `vanilla_*` that its row does not name. The profile check then fails.
- A feature `locate` that is not in the default set. The pair `vanilla_command_admin`,
  `vanilla_command_world` then has no witness.
- A second command in the remainder that needs no selector and no entity view. Then the
  remainder is not one abstraction.
- A result of the installed lint on a new crate that differs from the table of section "The
  crates". For `vanilla_command_set` the lint did not count `VanillaWorld::registry_lookup`,
  `VanillaWorld::mob_by_uuid` and the methods of `Selection` as shown, although an upper part
  calls them. The crate has 34 functions, so the result changes at 17 shown functions.
- A real user of `vanilla_command_set` that is not one of the three upper crates. This changes
  nothing; it is one more witness.

## Objections

The review pass of RFD 1 did not run. No objection is recorded. A second agent that did not
write this RFD reads it. Its objections go here.

## References

- RFD 1: Requests for Discussion. `docs/rfd/0001-requests-for-discussion.md`.
- RFD 14: The crate rule and the sub-group directories of a layer.
  `docs/rfd/0014-crate-rule-and-layer-groups.md`.
- RFD 15: The command crate split. `docs/rfd/0015-command-crate-split.md`.
- RFD 26: The cut criteria for a crate that has no witness.
  `docs/rfd/0026-crate-cut-criteria.md`.
- RFD 27: Cut the physics kernel into eight crates. `docs/rfd/0027-physics-cut.md`.
- `AGENTS.md`, sections "Layers" and "Working discipline".
- `docs/spec/command-parser.md`, CMD-TREE-002.
- `docs/spec/commands-packet.md`, the rule of the player tree.
- `crates/profiles.json` and the check `profiles` of `xtask`.

## Status

2026-12-07: first text. The author measured the facts at commit `28430fc8e`. No determination
exists. Two questions are open.
