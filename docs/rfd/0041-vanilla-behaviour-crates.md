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
  engine reads their state, and what is left for a vanilla crate is one helper.
- The selector does not become public. It gets no second user, and it fails the full count.
- The finding does not close. After steps 1 to 4 of this RFD, `vanilla_command` has 24 files.
  The cut of step 5 gives 12 and 13 entries, but its pair has no witness in the later text of
  RFD 29. Step 5 waits for a decision of the maintainer.

Names in this RFD drop the prefix `mcrs_minecraft_`.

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
- The branch `d2-rfd-enginecore` designs the cuts of `engine_shared`, `engine_host` and
  `engine_server`. It has no text yet. Section "What this RFD needs from the engine" is the
  input for it.

### The owner of the state of each command

The author read the `use` lines of each command file and searched the workspace for each state
type.

| State | Value type lives in | Readers outside the commands |
|---|---|---|
| `BanList`, `Whitelist` | `engine_shared` | `engine_server` (`login.rs`, `server_network_plugin.rs`), `engine_host` (5 files), `vanilla_command_set` (`set.rs`, for the names of the argument), `mcrs` (`main.rs`) |
| `OpList` | `engine_shared` | `engine_player` (3 files), `engine_server` (3 files), `engine_host`, `mcrs_minecraft_server`, `mcrs_minecraft_client` (`local_server.rs`), `mcrs` |
| `GameRules` | `engine_world` | `engine_block`, `engine_physics`, `engine_player`, `engine_host`, `save`, four crates `vanilla_*` |
| `TickPace` | `engine_world` | `engine_world` (`server_loop.rs`), `engine_block`, `engine_edge`, `engine_player`, `engine_host` |
| `GameTime` | `engine_shared` | `engine_block`, `engine_columns`, `engine_player` (5 files), `engine_player_vitals`, `engine_host` |
| `WorldClocks`, `AdvanceTime` | `environment`, layer 4 | `engine_host`, the client |
| `Weather` | `engine_shared` | `engine_host` only: `server_state_host_plugin.rs` and `world_state.rs`, which saves it |
| `ForcedColumns` | `vanilla_command` | none. No system reads the set. |

- `DimInput` and `DimOutput` of `engine_host` hold one closed field for each of these values and
  one for each edit kind. A crate above the engine cannot add a field. RFD 6 gives the generic
  form, and its step 2 is not done.
- `CoordinatorPlugin` of `engine_host` adds `BanListHostPlugin`, `WhitelistHostPlugin`,
  `OpListHostPlugin`, `WorldClockHostPlugin` and `ServerStateHostPlugin`.
- `login.rs` of `engine_server` holds the gate. `Admission::admit` refuses a banned profile and a
  profile that the whitelist does not allow. The observers `enforce_bans` and `enforce_whitelist`
  end the connections of a profile that a list refuses after an edit.
- `local_server.rs` of the client names `OpList`. It names no ban list and no whitelist. `mcrs`
  reads the three lists from their files.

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

## Determination

No determination exists. The author proposes these three points for the maintainer.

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

## Proposal

### The crates

Each crate is of layer 6 and uses Bevy. The entries include `lib.rs`.

| Crate | Directory | Entries | Content |
|---|---|---|---|
| `vanilla_access`, new | `crates/vanilla/server` | 8 | the gate, the two enforce observers, the two host plugins, `ban.rs`, `whitelist.rs`, `op.rs`, one plugin file |
| `vanilla_command_server`, new, not settled | `crates/vanilla/command` | 12 | `fill`, `forced_columns`, `forceload`, `gamerule`, `server_change`, `tick`, `weather`, `time`, `list`, `locate`, `plugin` |
| `vanilla_command` | `crates/vanilla/command` | 13 | `attribute`, `damage`, `data`, `entity_view`, `execute`, `gamemode`, `kill`, `mob_hit`, `plugin`, `select`, `summon`, `teleport` |
| `vanilla_command_set` | `crates/vanilla/command` | 4 | no change |
| `player_motion_state` | `crates/rules/physics` | 5 | one file more: `relative_move.rs` |

`crates/vanilla/server` goes from 1 to 2 crates. `crates/vanilla/command` goes from 2 to 3.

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

**`mcrs_minecraft_vanilla_command_server`.** The crate of RFD 29, without the three files of the
access lists. `ServerCommandsPlugin` replaces `WorldCommandsPlugin`. The feature `locate` moves
here, as determination 7 of RFD 26 says. The directory `world/` and `world.rs` end.

### The witnesses

| Pair | Witness | Kind |
|---|---|---|
| `vanilla_access`, each other crate | `mcrs_minecraft_client` builds `mcrs_minecraft_server` and each command crate without `vanilla_access` | a production crate, RFD 14 |
| `vanilla_access`, `vanilla_command` | a row with the root `vanilla_command` that refuses `vanilla_access` | profile "Minigame server" |
| `vanilla_command_server`, `vanilla_command` | none. The later text of RFD 29 withdraws the profile row, because only `summon.rs` holds the cost. | open question 2 |
| `vanilla_command_set`, each upper crate | each other upper crate builds the set without it | a production crate, as RFD 29 |
| `relative_move` in `player_motion_state` | the stand-alone tree holds no `bevy_ecs` | layer test, RFD 26 step 3 |

The first witness is true only when `mcrs_minecraft_server` does not depend on `vanilla_access`.
The root package `mcrs` adds the two plugins. The tests of `mcrs_minecraft_server` take the
crate as a dev-dependency, and the witness command reads normal edges only.

The rows of `crates/profiles.json`:

```json
{ "profile": "minigame-server", "crate": "mcrs_minecraft_vanilla_command",
  "refuses": ["mcrs_minecraft_vanilla_access"] },
{ "profile": "minigame-server", "crate": "mcrs_minecraft_vanilla_command_server",
  "refuses": ["mcrs_minecraft_vanilla_*", "!mcrs_minecraft_vanilla_command_set"] }
```

The checks after the cut:

- `cargo tree -i mcrs_minecraft_vanilla_access -e normal --workspace --prefix none` lists `mcrs`
  and the crate itself;
- the stand-alone tree of `mcrs_minecraft_client` does not hold `mcrs_minecraft_vanilla_access`;
- `scripts/hooks/run-checks profiles` passes with the two rows.

No tree of a new crate is measured. Each is a check of its step.

### What this RFD needs from the engine

These are changes of `engine_server` and `engine_host`. The RFD of the branch
`d2-rfd-enginecore` owns the cut of those crates, and it must keep these points.

1. **A plugin point for the gate at login, in `engine_server`.** The contract:
   - a gate reads the connection with its `GameProfile` before the engine admits it;
   - a gate refuses the connection with a text, and the engine ends the connection with it;
   - with no gate, the engine admits each profile that passes its own limits;
   - the limits of the engine stay in the engine: the full server and the join rate.

   The proposed shape is a public system set between "the profile is known" and "the engine
   admits", and a component that a gate system puts on the connection. It uses no trait object
   and no stored closure. The step can change the shape, and it keeps the contract.
2. **`CoordinatorPlugin` does not add `BanListHostPlugin` and `WhitelistHostPlugin`.** The two
   files leave `engine_host`: 29 entries become 27.
3. **`ServerNetworkPlugin` loses the fields `whitelist` and `banlist`.** `AccessPlugin` takes
   them.
4. **The value types stay.** `banlist.rs`, `whitelist.rs`, `json_list.rs` and `ops.rs` of
   `engine_shared`, and the fields of `DimInput` and `DimOutput`, do not move in this RFD.

### The changes to other RFDs

- **RFD 29.** Steps 1 to 4 stand. Step 5 changes in three points: `ban.rs`, `op.rs` and
  `whitelist.rs` go to `vanilla_access`, `relative_move.rs` goes to `player_motion_state`, and
  the crates have 12 and 13 entries, not 15 and 14. Step 5 stays without a witness, as the later
  text of RFD 29 says. This RFD does not give it one.
- **RFD 26, the row of `vanilla_command`.** RFD 29 replaced it. This RFD keeps determination 7:
  `locate` stays a feature of the crate of the world commands.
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
| 5, not settled | `refactor` | `vanilla_command_server`, `vanilla_command`, `mcrs_minecraft_server` | 13 | steps 3 and 4 |

Step 2 goes first and alone: `engine_server` is a hub. Steps 3, 4 and 5 each change `lib.rs`,
`plugin.rs` and `Cargo.toml` of `vanilla_command`, so they run one after the other.

1. **The specification.** A specification author adds one rule to
   `docs/spec/command-permissions.md`: the root literals that a local server does not register.
   The experiment is a local world of the client of the game and a read of its `commands`
   packet. The rule decides `op.rs`, and it decides step 3. If a local server registers `ban`,
   `pardon`, `banlist` or `whitelist`, `mcrs_minecraft_server` must add the plugin, the client
   is no witness, and step 3 does not run.
2. **The plugin point.** Add the gate set and the refusal component to `login.rs`. Move the ban
   check and the whitelist check of `Admission::admit` into one gate system of the same crate.
   The gate reads `OpList`: an operator passes the whitelist. `JoinCheck`, `banned_reason` and
   `not_whitelisted_reason` have no caller outside `login.rs`.
   No behaviour changes. Check: `cargo nextest run -p mcrs_minecraft_engine_server` and
   `-p mcrs_minecraft_server`.
3. **`vanilla_access`.** Create the crate. Move the gate system and the two enforce observers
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
5. **`vanilla_command_server`, not settled.** Step 5 of RFD 29 with the file list of section
   "The crates". It runs only when open question 2 has an answer that gives the pair a witness.
   It then adds the second profile row and removes the line of `vanilla_command` from
   `.deslop-please.allow`. Entries: `vanilla_command` 13, `vanilla_command_server` 12.

Steps 3 and 5 change these texts: `docs/crates.md`, the root `Cargo.toml`, and the eight files of
`docs-site` of section "The other checks". Steps 2 and 3 also change `server/connections.mdx` of
`docs-site` in English and in Russian, which names the login file and the host plugins.

The checks of each step: `cargo nextest run -p <crate>` for each crate that the step touches,
`ls <crate>/src | wc -l` for each crate that gets or loses a file, and the test
`the_commands_packet_does_not_depend_on_the_order_of_the_command_plugins`.

## Options not chosen

- **A crate for the weather, the game rules, the pace and the clock today.** It takes one
  observer. Its four commands then have no witness against `vanilla_command_server`.
- **The value types of the lists in `vanilla_access` now.** `engine_host` carries them in closed
  fields, and `set.rs` reads the ban list. The move needs step 2 of RFD 6.
- **`vanilla_access` as a dependency of `mcrs_minecraft_server`.** The client then holds the
  crate, and the production witness ends.
- **A crate for the commands of `vanilla_access` apart from its behaviour.** The set is not a
  refused cost by determination 1, so the pair has no witness.
- **The selector in `vanilla_command_set`, or in a crate of its own.** See "E: the selector".
- **`ForcedColumns` in `engine_columns` now.** See "C: the forced columns".
- **`locate` in `vanilla_worldgen`.** It changes determination 7 of RFD 26 and fills a crate of 14
  entries. No count of this RFD needs it.
- **A command in the crate of the engine that owns its state.** The engine holds no vanilla
  behaviour, and each such crate is over the limit.

## Open questions

1. **Does the maintainer accept determination 1?** It reads the profile table of RFD 26.
2. **What gives the pair `vanilla_command_server`, `vanilla_command` a witness?** The later text
   of RFD 29 says that it has none. Without an answer, `vanilla_command` has 24 files after step
   4 and keeps its line in the allow file. Step 6 of RFD 26 then applies. The cause is known: 16
   command faces over state of the engine, and no profile refuses a crate of the engine. Each
   behaviour crate that is built takes its commands out, as `vanilla_access` does. The count
   reaches 15 only when 9 more files have such a home, or when the maintainer names a user for
   one part.
3. **Is change B necessary, as the brief of this RFD says?** The test says no today. A "yes"
   needs a decision that a crate with one observer is a behaviour.
4. **Which root literals does a local server not register?** Step 1 answers it.
5. **Does the cut RFD of the engine core keep the four points of section "What this RFD needs
   from the engine"?**

## What would reopen this

- A crate of layers 1 to 5 that names an item of `vanilla_access`.
- A dependency from `mcrs_minecraft_server` to `vanilla_access`.
- A rule of step 1 that says that a local server registers a command of the access lists.
- A new command without a behaviour crate, when `vanilla_command_server` has 15 entries.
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
