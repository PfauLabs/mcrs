# RFD 26: The cut criteria for a crate that has no witness

- Authors: andreypfau
- State: published
- Labels: crate, process
- Superseded by: RFD 51 (`docs/rfd/0051-crate-boundaries.md`)

This RFD gives the criteria that decide where a crate splits when the witness test of RFD 14
gives no answer. It covers 19 crates: six leaf crates, seven crates with one user, six crates
that need more than one cut, and `bedrock_wire`. One crate is in two of these lists. It gives one
cut for each crate. Read this RFD before you write the cut RFD of one of these crates.

This RFD holds no cut table with files and no code. The RFD of each crate holds its cut table.

## Problem

RFD 14 allows a cut only when each part has a dependency of its own or a user of its own. A
user is a production crate that builds with one part and without the other part. The baseline
holds 62 lines of `wide-directory`: 60 `src/` directories and 2 subdirectories. For three kinds
of crate the test finds no witness.

- **A leaf crate.** No crate depends on it, so no crate can build with one part alone.
- **A crate with one user.** The one user takes each part, so no part has a user of its own.
- **A very large crate.** One cut leaves a remainder above 15 entries, and determination 15 of
  RFD 14 asks for a witness for each pair of parts.

A cut without a witness lowers the count and gives nothing to a user. The maintainer refused
that cut in RFD 14. Thus these crates need a rule that comes from the values of the project,
and that a command can check.

`bedrock_wire` is none of the three kinds. Its only users are the two Bedrock crates, and no
crate uses them. Thus it follows leaf rule 3 together with them.

The values are in `AGENTS.md`:

- "A user takes any prefix and pays for nothing above it."
- The users are the server, the client, a proxy, a bot, a minigame server, an online world map,
  and a model and structure viewer.
- "Logic lives in crates without Bevy; Bevy crates schedule it."
- "Headless is first-class." A bot is the client with rendering off.
- A user can replace or cancel what the server does through a public message or a plugin point.

## What is known

The author read the facts on the branch `deslop` at commit `5b6acec9d`. The repository sets a
compiler wrapper for the workspace. Each `cargo tree` command below ran with
`CARGO_BUILD_RUSTC_WORKSPACE_WRAPPER=` in the environment, so that no lint driver is necessary.

### The crates

`deslop-please --lang rust --json` reports 64 findings: 62 of `wide-directory`, 1 of
`module-cycle` and 1 of `shallow-module`. The entries come from the message of each finding. The
users come from `grep -rl '^<crate>\b' --include=Cargo.toml crates tools examples`.

The lint counts fewer entries than `ls` for three crates. `client` has 67 files and 49 entries.
`physics` has 79 files and 75 entries. `bedrock_wire` has 19 files and 18 entries. Each
difference is equal to the number of modules that `lib.rs` gates with a feature: 18, 4 and 1. Thus a feature hides a file from the lint.

| Crate | Entries | Users with a normal dependency | Kind |
|---|---|---|---|
| `client` (`crates/app`) | 49 | none | leaf: binary |
| `bedrock_protocol_game` | 23 | none | leaf: library that no crate uses yet |
| `pathfind` | 23 | none | leaf: library that no crate uses yet |
| `bedrock_protocol` | 17 | none | leaf: library that no crate uses yet |
| `tools/probe` | 22 | none (`server` has a dev-dependency) | leaf: tool |
| `tools/update` | 25 | none | leaf: tool |
| `client_gui` | 138 | `client` | one user; very large |
| `client_entity` | 22 | `client` | one user |
| `item_tooltip` | 20 | `client_gui` | one user |
| `menu_geometry` | 22 | `client_gui` (`client` has a dev-dependency) | one user |
| `vanilla_command` | 26 | `server` | one user |
| `inventory_server` | 32 | `server` | one user |
| `worldgen_structure_place` | 16 | `worldgen_generator` | one user |
| `bedrock_wire` | 18 | `bedrock_protocol`, `bedrock_protocol_game` | two users that no crate uses |
| `item_component` | 105 | 38 crates | very large |
| `client_world` | 77 | `client`, `client_gui`, `client_control`, `client_entity` | very large |
| `physics` | 75 | 22 crates | very large |
| `client_widget` | 71 | `client_gui`, `gui_scene`, `gui_primitives`, `menu_geometry`, `chat_client` | very large |
| `render` | 52 | `client`, `entity_render`, `render_probe`, `gui_render`, `light_render` | very large |

Names in this RFD drop the prefix `mcrs_minecraft_`.

### Why each leaf crate has no user

- `client` is a binary and a library of 30 plugins. It is the top of layer 8.
- `tools/probe` and `tools/update` are tools. Determination 25 of RFD 14 puts them outside the
  layers.
- `pathfind` is a finished library with a specification, `docs/spec/pathfinding.md`. No crate
  uses it. Mobs move through `mcrs_engine_brain` and `mob_control` without a path search. It is
  not dead code; it is not wired yet.
  Since the follower of `mob_control` reads a `Path`, the crate `mob_control` is a user of the
  types `Node` and `Path`, and it needs no search and no classification. The files `node.rs` and
  `path.rs` move to the crate `path`. The crate `path` is the witness of that cut: the tree of
  `mob_control` holds `path` and not `pathfind`.
- `bedrock_protocol` and `bedrock_protocol_game` have four specifications, `docs/spec/bedrock-*.md`.
  No crate uses them, and no crate uses `text_bedrock`. The maintainer plans no user for them
  now. `cargo tree -i <crate> -e normal,dev,build` lists only the crate itself for each of the
  two. For `bedrock_wire` it lists only the two Bedrock crates.

### The measurements

1. **The unified tree reports a cost that a stand-alone build does not pay.** The command of
   RFD 14, `cargo tree -i wgpu -e normal --prefix none`, lists `client_world`. The only path is
   the crate `bevy`, because `.cargo/config.toml` unifies the features of the workspace. The
   stand-alone command
   `cargo tree -p mcrs_minecraft_client_world -e normal --prefix none --config 'resolver.feature-unification="selected"'`
   lists 389 crates, with `tokio` and `bevy_asset`, and without `wgpu`, `bevy_render` and
   `bevy_window`. The same command for `client_gui` lists `wgpu`.
2. **A bot pays for the renderer when it takes the client crate.** The stand-alone tree of
   `client` holds `wgpu`, `winit` and `mcrs_minecraft_server`. The plugin `HeadlessClientPlugin`
   is a file of that crate. The example `inventory_bot_click` builds from `client_world`, and its
   stand-alone tree holds no `wgpu`.
3. **A feature that gates a dependency marks a part.** `grep -rn 'cfg(.*feature = ' <crate>/src`
   gives these facts.
   - `client`, feature `dev`: `lib.rs` gates 13 modules. The feature adds 7 dependencies.
   - `client`, feature `singleplayer`: gates `local_server` and `world_list`, and adds 6
     dependencies, with `mcrs_minecraft_server`.
   - `client`, feature `scene`: gates `scene_capture` and `scene_record`.
   - `vanilla_command`, feature `locate`: gates `locate.rs`, and adds 3 worldgen dependencies.
   - `physics`, feature `testing`: gates the fixtures, and adds 3 dependencies.
4. **Few files without Bevy are free to move.** A search for `bevy` in each file, with the test
   module removed, finds files with no use. Most of them name a sibling file that uses Bevy, or
   a crate of layer 5 or higher. The author removed those files, and repeated the step until the
   set was closed.
   - `render`: `shader_layout` (1090 lines) and `shared_wgsl` stay. They use `bytemuck` only.
   - `client_world`: 14 files with 410 lines stay. Twelve of them hold one small type.
     `columns`, `neighbourhood`, `client_light` and `collision_view` have no Bevy, but they name
     `column`, and `column.rs` uses Bevy.
   - `client_gui`: 4 files with 61 lines stay. `select_world_screen` (313 lines) has no Bevy, but
     it names `client_world`. `delete_world_screen` names `gui_scene`.
   - `client_entity`: `delta` stays. `simulated_motion` names `engine_entity_motion`.
5. **Some crates with one user or many users have real witnesses for a first cut.**
   - `client_widget`: `gui_scene` names only `GuiPoint`. `menu_geometry` names only `GuiPoint`
     and `GuiRect`. `chat_client` names the edit box types and no widget set. The dependencies
     of `gui_scene` are `client_widget`, `font`, `gui_atlas` and `item_icon`.
   - `physics`: the crate `collision_table` names 16 items, all of them shapes, block tables
     and the collision world. It names no tick function. `engine_entity_motion` names no item
     of the player tick.
6. **A monolith hides the witnesses of the crates below it.** `client_gui` has 21 plugins and
   138 files. RFD 5 cuts it into 18 crates. `client_gui` is the one user of `item_tooltip` and
   `menu_geometry`. In `menu_geometry`, 12 of 22 files have the prefix `creative_`.
7. **Placement changes the count before a cut.** Determinations 9 and 19 to 23 of RFD 14 apply to
   each crate. The author counted the files of at most 40 lines that exactly one sibling file
   names. The count reads `crate::` paths through the `pub use` lines of `lib.rs`. It is an
   upper estimate, because determination 17 counts only parameters and results.

   | Crate | Entries | Such files | Entries after placement, estimate |
   |---|---|---|---|
   | `item_component` | 105 | 61 | 44 |
   | `client_widget` | 71 | 16 | 55 |
   | `inventory_server` | 32 | 8 | 24 |
   | `item_tooltip` | 20 | 7 | 13 |
   | `bedrock_protocol_game` | 23 | 4 | 19 |
   | `menu_geometry` | 22 | 4 | 18 |
   | `physics` | 79 | 4 | 75 |
   | `client_entity` | 22 | 2 | 20 |
   | `bedrock_protocol` | 17 | 1 | 16 |

   `pathfind`, `vanilla_command`, `worldgen_structure_place` and `tools/update` have at most one
   file of 12 lines or less. Placement does not close them. In `bedrock_wire`, one file passes:
   `packet_header` (40 lines), which only `packet` names. The full count goes from 19 to 18.
8. **Test files live in `src/`.** `client_gui` has 4 (`creative_screen_tests`,
   `creative_screen_view_tests`, `creative_item_tooltip_tests`, `menu_test_app`). `client_world`
   has 2, `client` has 2, `physics` has 2, and `tools/update` has 1. Determination 19 of RFD 14
   moves them.
9. **The proxy profile finds no refused cost in the Bedrock crates.** The command is
   `cargo tree -p <crate> -e normal --prefix none --config 'resolver.feature-unification="selected"' | sed 's/ (.*//' | sort -u`.
   Each count includes the root crate.

   | Crate | Crates in the tree | The tree holds |
   |---|---|---|
   | `bedrock_wire` | 6 | `bedrock_wire_macros`, `syn`, `quote`, `proc-macro2`, `unicode-ident` |
   | `bedrock_protocol` | 16 | `bedrock_wire`, `flate2`, `snap`, `thiserror`, and their dependencies |
   | `bedrock_protocol_game` | 25 | `bedrock_wire` with `glam`, `nbt`, `wire`, `serde`, `flate2` |

   No tree holds Bevy, `registries` or a crate of layer 4 or higher other than its root.
   `nbt` and `wire` are crates of layer 2. The tree of
   `bedrock_protocol` does not hold `bedrock_protocol_game`. Thus a Bedrock proxy takes the batch
   framing and the handshake, and it pays nothing for the game packets. That boundary is the
   crate boundary of today. Inside each crate, the parts differ only in costs that the proxy
   does not refuse. For example, the proxy takes `flate2` and `snap` with the batch framing. The
   three position types of `bedrock_wire` have one user, `bedrock_protocol_game`, but they hold
   no dependency.

## Determination

The maintainer decided these points.

1. **The cost of a part is measured in the stand-alone tree of the crate that the user takes.**
   The command is the stand-alone tree of "The checks", with the features that the user
   selects. `.cargo/config.toml` unifies the features of the workspace, so a plain `cargo tree`
   gives the unified tree. The unified tree is not the measure of a cost. A user pays only for what it takes.
2. **The profile "Kernel caller" is accepted.** `AGENTS.md` says that a rules crate is usable
   without the engine. **The profile "Second edge" is refused** until a real user exists.
3. **The profile check of `xtask` is the required proof of a profile witness.** It is a step of
   the work, and no profile cut merges before it.
4. **`item_component` gets its own RFD for the closed enum.** This RFD does only the placement of
   step 1 in that crate.
5. **`worldgen_structure_place` is not cut without a refused cost.** It waits for the cut of
   `worldgen_generator`.
6. **The Bedrock crates are not wired first.** No crate uses them, and the maintainer plans no
   user now. Their witness is the profile "Proxy" of the closed table. A Bedrock proxy takes
   the batch framing and the handshake, and refuses the cost of the game packets and their
   registries.
7. **`locate` stays a feature of the crate of the world commands.** It does not become a crate of
   one file.
8. **The same criteria apply without a change to the other 41 crates and the 2 subdirectories of
   the baseline.**

The author adds this finding to determination 6. Measurement 9 shows that the proxy profile
finds no refused cost inside the three Bedrock crates. The boundary that the proxy needs exists
today. Thus no profile cut passes, and each Bedrock crate gets the result of the other steps.

### The known gap of the lint

The lint does not count a module that a feature gates. Thus a cut by a feature (step 2) is
correct by this RFD, but it does not lower the count of the lint. The target is the full count
of each `src/`, from `ls <crate>/src | wc -l`. A crate with a feature can pass the lint and
still fail the target.

## Proposal

### The principle

> **A crate boundary is a place where one named user stops paying.**
>
> A cut is valid when a user can build one part and not pay for a cost of the other part. The
> user is a production crate (RFD 14), or a profile of the closed table of step 4. The cost is
> a dependency in the stand-alone tree of the crate that the user takes.

RFD 14 accepts only a user that exists. This RFD adds the profiles of step 4, each with a closed
list of costs. It adds no other reason for a cut. A count is never a reason.

### The steps

Apply the steps in this order to one crate. Stop when each `src/` holds at most 15 entries by
the full count, not by the count of the lint.

**Step 1: placement.** Apply determinations 9 and 19 to 23 of RFD 14. A test file or a fixture
leaves `src/`. A type that one file names moves into that file. Count the entries again. This
step is not new. Its position is new: it comes before each cut.

**Step 2: the feature test.** A feature that gates a dependency names a part and its witness.
The part is the set of files that the feature gates. The witness is each build with the feature
off. The part becomes a crate, and the feature of the old crate becomes an optional dependency
on it. This step uses the own-dependency test of RFD 14 without a change. The rule does not
apply to a feature `bevy` below layer 5, which `AGENTS.md` limits to derives. A new feature is
never a way to lower the count: the lint does not count a gated module, and the files stay.

The step rejects a part that is one function with a dependency. `locate.rs` of `vanilla_command`
is one file of 235 lines. It stays behind its feature (determination 7).

**Step 3: the layer test.** A set of files moves down when each of these conditions is true.

1. No file of the set uses a dependency of the layer of its crate. For a crate of layer 5 or
   higher, the dependency is Bevy. For a crate of layer 3, it is `tokio`.
2. No file of the set names an item of a file outside the set.
3. No file of the set names a workspace crate whose stand-alone tree holds that dependency.
4. The set has an entry point: a function or a type that a caller uses without the remainder.
5. The set goes to the existing crate that owns its concept. When no such crate exists, the set
   becomes a crate only if it holds one model or one kernel, not one helper.

The witness is the layer rule itself: each user below the layer of the old crate can now take
the set. No production user is necessary. The check after the cut is the stand-alone tree of the
new crate: it does not hold the dependency of condition 1.

The step accepts `shader_layout` of `render`: it is one model of 1090 lines, and it needs no
`wgpu` and no Bevy. The step rejects `tolerance.rs` of `physics`, a file of 5 lines with no
dependency: no file of its crate has Bevy, so condition 1 names no cost. The step rejects the
closed set of `client_world`: it is 12 small types without a model. The step rejects `columns`
of `client_world` by condition 2. The column model can move down only after the type of
`column.rs` loses its Bevy derive, and that is a change of design, not a move of files.

**Step 4: the profile test.** A profile is one user of the list of `AGENTS.md`, with the costs
that it refuses.

| Profile | It builds | It refuses |
|---|---|---|
| Proxy | layers 1 to 3 | Bevy, `registries`, each crate of layer 4 and higher |
| Bot | the client without rendering | `wgpu`, `bevy_render`, `bevy_window`, `winit` |
| Minigame server | the engine with its own rules, the flat generator, and the vanilla plugins that it names | each crate `vanilla_*` that it does not name; the noise generator, the features and the structures of world generation |
| Online world map | world data and meshing | `network`, `tokio`, each crate of layer 5 and higher |
| Model and structure viewer | layers 1, 2, 4 and 7 | `network`, `tokio`, each crate of layer 5 and 6 |
| Kernel caller | one kernel as a library call | Bevy, `tokio` |
| Anti-cheat | a server whose plugin reads the packets of a client, checks them, and writes the input messages itself | the stock decode crate of each packet that the plugin checks |

The profile "Kernel caller" is not in the list of users of `AGENTS.md`. It comes from the rule
that a rules crate is usable without the engine (determination 2).

A part passes the profile test when each of these conditions is true.

1. The profile is a row of this table. An RFD does not invent a user.
2. The part is complete for the profile. The cut RFD states, in one sentence, the work that the
   profile does with the part and the lower crates.
3. The remainder holds a cost of the column "It refuses", and the part does not hold it.
4. Before the cut, a search of the `use` lines of the files of the part shows condition 3. After
   the cut, the stand-alone tree of the part shows it.
5. The cut RFD adds one row to the profile check (see "The checks"). This row is necessary
   (determination 3). The row keeps the cut true.

A difference in a dependency that is not in the table does not pass. "A bot that only chats
does not need the chunk decoder" is not a profile test, because the bot refuses no cost of the
chunk decoder. Such a cut needs a real witness (step 5).

**Step 5: the order of cuts.** A crate with one user waits for the cut of that user. The cut of
the user makes new crates. Then the witness test of RFD 14 runs again, without a change, and the
new crates are the witnesses. The order is from the top of the dependency graph to the bottom.
This is an order of work. No crate keeps its line of `wide-directory` at the end.

**Step 6: a crate that no step cuts.** The crate has a defective design. It gets a new design in
its own RFD, as determination 3 of RFD 14 says.

### The plugin rule

A Bevy crate is not cut at each plugin. `client` has 30 plugins, and one of them is a file of
77 lines that reads the private state of a sibling. A plugin is a part only when it passes step
2, step 4 or the witness test of RFD 14. When it passes, the cut follows this shape:

- The components, the resources and the messages that other crates read are the lower part.
- The systems and the plugin are the upper part.
- No sibling plugin crate depends on another sibling plugin crate. Two plugins share state
  through the lower part only.

This shape follows the rule that a fact that two crates hold is one component in a shared
crate. A plugin whose systems use a private type of another plugin does not pass. That pair
stays in one crate.

### The leaf rules

A leaf crate is one of three kinds. Each kind has one rule.

1. **A program.** A binary crate holds the function `main`, the assembly of plugins, and the
   plugins that only a program can own: the window, the input devices and the process options.
   It holds no model and no plugin that a second program can use. Each other file goes to a
   library crate by steps 2 to 4.
   For the client, step 4 with the profile "Bot" gives the first cut: the headless plugin group
   lives in a crate whose stand-alone tree holds no `wgpu`.
2. **A tool.** Determination 18 of RFD 14 applies: a tool splits into programs with their own
   dependency sets. A library part of a tool is valid when it does not hold a cost that the
   program holds, for example `tokio`.
3. **A library that no crate uses yet.** Step 1 applies first. Then one of these cases applies.
   - The maintainer plans a user. The first step is to wire the library to that user. The
     specification of the library names it. Then the user is the witness, and RFD 14 applies.
     The cut RFD states which part the user needs and which part it does not need.
   - The maintainer plans no user. The maintainer names a profile of step 4 as the witness. The
     cut passes only when that profile refuses a cost of the other part. When the profile
     refuses no cost, no profile cut exists, and steps 5 and 6 apply.
   - The library has no specification and no intended user. It is speculative code, and it is
     removed.
   - A library that has a specification, no user and no planned user leaves the workspace; its
     specification stays.
     The Bedrock crates and `mcrs_raknet` left the workspace by this case; their code stays on the
     branch `archive/bedrock`, the base for a later return to Bedrock.

The Bedrock crates are in the fourth case. `pathfind` is in the first case.

For `pathfind`, the intended user is the navigation of the brain.

- The crate that fills a ground cell needs the classification only. `docs/spec/mob-goals.md`
  uses the malus of the mob path type of a position (PATH-TYP-004, PATH-MAL-001) to select a
  random position. The crate `goals` reads that malus from a cell today
  (`random_position.rs`), and it names no item of `pathfind`. The crate `brain` holds the cell.
- The navigation driver needs the search and the classification. Thus it is not the witness of
  the cut.
- `mob_control` needs neither part. Its follower reads the path intent of `mob_view`.

Thus the lower part is the classification: the path type tables, the malus table, the mob
inputs and the queries (12 files and `lib.rs`). The upper part is the search: the nodes, the
open set, the targets, the evaluator and the probe (10 files and `lib.rs`). The edges between
the two sets go one way, from the search to the classification. The prerequisite step is: wire
`pathfind` into the brain. The cut is a candidate until that step is done. It is valid when the
crate that fills the ground cell takes the classification and its tree does not hold the search.
If the same crate also runs the search, no witness exists and the crate gets step 6.

### The checks

| Step | Check before the cut | Check after the cut |
|---|---|---|
| 1 | The placement table of the cut RFD | `ls <crate>/src \| wc -l` |
| 2 | `grep -rn 'cfg(.*feature = ' <crate>/src` and the `[features]` table | The tree of the old crate with the feature off does not hold the new crate |
| 3 | `grep -L bevy` on the files of the set; `grep 'crate::'` for the edges; the stand-alone tree of each workspace crate that the set names | The stand-alone tree of the new crate does not hold `bevy_ecs` |
| 4 | `grep` of the `use` lines of the part for each refused cost | The stand-alone tree of the part; the profile check, which is necessary |
| 5 | The command of RFD 14 | The command of RFD 14 |

The stand-alone tree of a crate is
`cargo tree -p <crate> -e normal --prefix none --config 'resolver.feature-unification="selected"'`.

The profile check is a command of `xtask`, beside the layer check (determination 3). It reads a
table of rows: profile, root crate, refused dependencies. For each row it reads the stand-alone
tree of the root crate. It fails when the tree holds a refused dependency. Thus a profile
witness is as strong as a real user: a change that adds the cost fails the check.

The first rows keep the boundaries of today true. One row is the profile "Proxy" with the root
crate `bedrock_protocol`. It refuses Bevy, `registries` and `bedrock_protocol_game`.

### The changes to RFD 14

RFD 14 is published. This RFD keeps its rule and its 25 determinations, and makes these
changes. RFD 14 gets a dated note that points to this RFD, as RFD 1 says.

| Determination | Change |
|---|---|
| 8 | Kept, with a change of its check command. The third determination of RFD 14 corrected the check command to the unified tree. For a cost test, determination 1 replaces it with the stand-alone tree, because the unified tree reports the features of the whole workspace (measurement 1). |
| 13 and 16 | Kept for a production user. Added: a profile of step 4 is a user for these tests when it has a row in the profile check. |
| 18 | Kept. Added: the three kinds of leaf crate and the rule of each kind. |
| 25 | Kept. A tool is not a witness. |
| Open question 9 | Answer: a crate of `examples/` is not a witness. A profile row is the witness, and an example can be the root crate of a row. |

## The cuts

Each line is the direction for the RFD of that crate. The count of new crates is an estimate. Each
part must have at most 15 entries; the RFD of the crate shows the exact lists.

### Leaf crates

| Crate | Cut | Criterion | New crates |
|---|---|---|---|
| `client` | The crate keeps `main`, the native and web assembly, the input and the window. Parts: the development tools (feature `dev`, 13 modules), the local server (feature `singleplayer`: `local_server`, `world_list`), the capture tools (feature `scene`: `scene_capture`, `scene_record`), the terrain stream to the renderer, the sky, the entity and name view, and the headless plugin group. The option files move to `client_options`. The three feature parts lower no count of the lint, because the lint does not see them. | Leaf rule 1; step 2 for three parts; step 4 with the profile "Bot" for the headless group | 7 |
| `bedrock_protocol_game` | See "The Bedrock crates". | | |
| `pathfind` | Wire into the brain first. Then, as a candidate: classification below, search above. Witness: the crate that fills the ground cell. | Leaf rule 3; RFD 14 with the intended user | 1, not settled |
| `bedrock_protocol` | See "The Bedrock crates". | | |
| `tools/probe` | A library of the scenario and trace types without `tokio`, and the runner program. | Leaf rule 2 | 1 |
| `tools/update` | The key generator becomes a second program, as determination 18 of RFD 14 says. | Leaf rule 2 | 1 |

### Crates with one user

| Crate | Cut | Criterion | New crates |
|---|---|---|---|
| `client_gui` | The cut of RFD 5. Nine of its 18 crates exist; nine do not. The 4 test files leave `src/`. Step 3 gives no part today (measurement 4). | RFD 5; step 1 | 10 |
| `client_entity` | Placement gives about 20. Step 3 gives no part: `delta` is one file. No profile passes: each part holds Bevy and the client world. Wait for the cut of `client`. Candidate: the receive systems (`protocol_game`, `network`) apart from the simulation of entities. | Step 1; step 5 | 1, not settled |
| `item_tooltip` | No cut. Placement gives about 13. | Step 1 | 0 |
| `menu_geometry` | After the cut of `client_gui`: the container geometry below, the creative geometry above. The witness is the container screen crate of RFD 5. | Step 5; RFD 14 | 1 |
| `vanilla_command` | The directory `world/` becomes a crate; it has its own plugin and no edge to the parent. Then the administration commands apart from the entity commands, which hold `vanilla_item_entity`, `damage` and `engine_physics`. A shared crate holds the selector and the entity views. | Plugin rule; step 4, profile "Minigame server" | 3 |
| `inventory_server` | Placement gives about 24. The cut of the packet side from the rules side has no witness: the profile "Second edge" is refused. The rules side uses Bevy, so step 3 and the profile "Kernel caller" give no part. Its one user, `mcrs_minecraft_server`, is not in the baseline, so step 5 gives no witness. The crate gets a new design in its own RFD. | Step 1; step 6 | 0 in this RFD |
| `worldgen_structure_place` | RFD 48 replaces determination 5 for this crate. The crate is a part of a set that one static registry selects, so the cut needs no witness (determination 26 of RFD 14). Step 4 of RFD 48 moves the template placement and the template families to `worldgen_template_family_place`; the crate keeps the painters of the eight other families and `canvas`. | RFD 48; determination 26 of RFD 14 | 1 |

### Very large crates

| Crate | Cut | Criterion | New crates |
|---|---|---|---|
| `client_gui` | See above. | | |
| `item_component` | This RFD does only the placement, which gives about 44. No cut passes after it: the enum of the builtin values names each value type, and each of the 38 users takes the enum. The closed enum gets a new design in its own RFD (determination 4). | Step 1; step 6 | 0 in this RFD |
| `client_world` | The 2 test files leave `src/`. After the cut of `client_gui`, the session and registries stay, and the parts are: the column cache, the motion of the local player, the status of the local player, the block interaction, the chat (own dependencies `command`, `chat_client`), the world list (own dependency `save`). Each plugin part keeps its state in a lower part. The column model is one more part when `column.rs` has no Bevy. | Step 1; step 5 with the plugin rule | 6 |
| `physics` | The 4 files of the feature `testing` leave `src/`; the lint does not count them today. Then: shapes and block collision tables (witness `collision_table`); world queries and move resolution; the body grid and the push between entities; the entity tick (witness `engine_entity_motion`); the player tick (witnesses `move_predict`, `client_world`). The cut RFD shows a witness for each pair. | Step 1; step 2; RFD 14, determination 15 | 5 |
| `client_widget` | Placement gives about 55. Then: the geometry (witnesses `gui_scene`, `menu_geometry`); the edit box (witness `chat_client`). After the cut of `client_gui`: the layout and the widget kernels below the widget set. | Step 1; RFD 14; step 5 | 4 |
| `render` | The panorama moves to `gui_render`, its one user outside the client. Parts: the shader layout (step 3); the frame vocabulary below each pass; the deferred targets; the sky; the world text and name tag. The terrain pass stays. The cut RFD measures the witnesses `light_render` and `entity_render` for each pair. | Step 3; RFD 14; the plugin rule | 5 |

### The Bedrock crates

The witness is the profile "Proxy" (determination 6). Measurement 9 gives the costs.

| Crate | Cut | Criterion | New crates |
|---|---|---|---|
| `bedrock_wire` | No profile cut. The proxy takes the whole crate, because `bedrock_protocol` uses its codec. The three position types serve only the game packets, but they hold no dependency. Step 2 rejects the feature `glam`: it gates one file of 33 lines, and the lint already does not count it. Placement gives 18 by the full count. | Step 1; step 4 finds no refused cost; step 6 | 0 in this RFD |
| `bedrock_protocol` | No profile cut. The proxy takes the batch framing and the handshake together. Its tree of 16 crates holds no game packets, no `registries` and no Bevy. `flate2` and `snap` are not refused costs. Placement gives about 16. | Step 1; step 4 finds no refused cost; step 6 | 0 in this RFD |
| `bedrock_protocol_game` | No profile cut. The proxy does not take this crate, and the crate boundary already keeps its cost away from the proxy. Inside the crate, no part holds Bevy, `registries` or a crate of layer 4 or higher. Placement gives about 19. | Step 1; step 4 finds no refused cost; step 6 | 0 in this RFD |

The placement counts are estimates. If the exact placement in the RFD of a crate does not close
it, step 6 applies: the crate gets a new design in its own RFD. The profile check adds the row of "The checks" for
`bedrock_protocol`, so that the boundary of today stays true.

### The totals

The estimate is 46 new crates for the 19 crates: 10 for the leaf crates, 16 for the crates with
one user, 20 for the other very large crates, and none for `bedrock_wire`. Three of the 46 are
not settled. Five crates add none before their own RFD of step 6: `item_component`,
`inventory_server` and the three Bedrock crates.

The directories after these cuts, with the count of today from `ls <directory> | wc -l`:

| Directory | Today | After |
|---|---|---|
| `crates/app` | 6, with `gui` | 12 |
| `crates/engine/client` | 3 | 11 |
| `crates/rules/ui` | 7 | 12 |
| `crates/rules/entity` | 8 | 13 |
| `crates/render/world` | 5 | 10 |
| `crates/render/gui` | 8 | 9, with `gui_menu` of layer 6 |
| `crates/app/gui` | 1 | 9, the crates of layer 7 of RFD 5 |
| `tools` | 22, of which 15 hold a source file | 17 members with a source file |

RFD 5 puts its crates of layer 7 in the sub-group directory `crates/app/gui`. The layer check
refuses a crate in `crates/render` that depends on `network` or on a crate in `crates/engine`,
and each of these crates reads the client world. `gui_debug` is the first crate there. `tools` has exactly
15 members with a Rust file today. Two more tool crates pass the limit, so the RFD of the tools
gives a sub-group directory or puts the new library part outside `tools`.

### The order

1. Step 1 for each crate. It needs no other work.
2. The profile check of `xtask`, with the row of `bedrock_protocol`. No profile cut merges before
   it.
3. The feature cuts of `client` and the headless plugin group.
4. The cut of `client_gui` (RFD 5). It gives the witnesses of `client_world`, `client_widget`,
   `menu_geometry` and `item_tooltip`.
5. `client_world`, `client_widget`, `menu_geometry`, `client_entity`, `render`.
6. `physics`. It waits for nothing; its witnesses exist.
7. The server side: `vanilla_command`.
8. The wiring of `pathfind`, then its cut.
9. The new designs of step 6: `item_component`, `inventory_server` and the three Bedrock crates.
   `worldgen_structure_place` after `worldgen_generator`.

`AGENTS.md` allows three open migrations at a time. Each item of this list is one migration or
more.

## Criteria not chosen

- **A file subset with a smaller dependency set is a boundary.** Refused as stated. Each single
  file passes it: `tolerance.rs` of `physics` has no dependency. The result is a crate for one
  helper. Steps 3 and 4 keep the useful part: the difference must be a cost of a closed list,
  and the part must be complete for a named user.
- **Each plugin is a crate.** Refused as stated. `client` would become 30 crates, some from one
  file of less than 80 lines. A plugin is a unit of scheduling. It is a unit of cost only when
  it passes a test.
- **One specification, one crate.** Refused. `physics` has one specification and 79 files.
  `vanilla_command` implements 19 command specifications. A specification is a topic, and RFD 14
  ends
  the split by topic. A specification is used for one purpose: it names the intended user of a
  library that no crate uses yet.
- **The profile "Second edge".** Refused by the maintainer until a real user exists. A server
  with a network edge that is not the Java edge has no crate today.
- **Wire the Bedrock crates first.** Refused by the maintainer. No user is planned. The profile
  "Proxy" is their witness.
- **A cut of the Bedrock crates by a cost that the proxy does not refuse.** Refused. Batch
  framing apart from the handshake differs by `flate2` and `snap`, and the proxy takes both.
- **`locate` as a crate of one file.** Refused by the maintainer. It stays behind its feature.
- **A user that the author invents.** Refused. With a free choice of user, each subset of files
  has a witness. The profile table is closed, and a row needs a refused cost.
- **Leave a crate without a user in the baseline until it has one.** Refused. This is an
  exception. The wiring is an order of work, as determination 12 of RFD 14 is.
- **Move a property of a type into the crate of its user.** Refused by the maintainer. A type
  moves only down, to the crate that owns its concept.
- **A unit struct as a name space, a merge of files, a submodule directory.** Refused by the
  maintainer. Each lowers a count and changes no build. The directory `world/` of
  `vanilla_command` is such a directory today, and the proposal makes it a crate.

## Open questions

None in this RFD. The own RFD of `item_component` asks which design replaces the closed enum over
44 builtin value types. The types `Profile`, the trim, the banner pattern and the sound already
come from the crates of their domains. A move of more value families to domain crates adds
dependencies for 38 users, and that RFD measures it.

## What would reopen this

- A crate that no step cuts and that is one abstraction by the judgment of the maintainer.
- A profile row that passes the check and that a reader calls a split by count.
- A change of the list of users in `AGENTS.md`.
- A real user of a network edge that is not the Java edge. Then the profile "Second edge" gets a
  new decision.
- A planned user of the Bedrock crates. Then leaf rule 3 asks for the wiring first.
- The cut of `client_gui` gives no witness for `client_world` or `client_widget`. Then step 5 is
  wrong for those crates.

## Objections

The review pass of RFD 1 did not run before the determination. No objection is recorded.

## References

- RFD 1: Requests for Discussion. `docs/rfd/0001-requests-for-discussion.md`.
- RFD 5: Split the client GUI into crates by screen. `docs/rfd/0005-gui-crates.md`.
- RFD 14: The crate rule and the sub-group directories of a layer.
  `docs/rfd/0014-crate-rule-and-layer-groups.md`.
- RFD 17: The first batch of strict crate cuts. `docs/rfd/0017-strict-cuts-batch-one.md`.
- `AGENTS.md`, sections "Layers", "ECS" and "Working discipline".
- `docs/spec/pathfinding.md`, `docs/spec/mob-goals.md`, `docs/spec/bedrock-*.md`.

## Status

2026-12-07: first text. The author measured the facts at commit `5b6acec9d`. No determination
exists. The counts of new crates are estimates, and the RFD of each crate replaces them. The
search of the issues for `pathfinding` and for `bedrock` gave no result.

2026-12-07, determination: the maintainer answered the eight open questions of the first text.
Determinations 1 to 8 record the answers. The state is published. The first text did not list
`bedrock_wire`, which the baseline holds with 18 entries; this text adds it. Measurement 9 shows
that the profile "Proxy" gives no cut of a Bedrock crate. Thus the three Bedrock crates and
`inventory_server` go to step 6. The totals change from 49 to 46 new crates.

2026-12-09, note from RFD 34: the row of `client_world` and item 5 of section "The order" change.
`gui_debug` and `gui_figure` exist and are witnesses, so the cut of `client_world` does not wait
for the cut of `client_gui`. `column.rs` uses no Bevy derive now, so the column model passes the
layer test. `inventory_client` was not in the list of this RFD; RFD 34 gives its cut.

2026-12-09, note from RFD 43: the row "Minigame server" of step 4 changes. The profile builds the
flat generator, and it refuses the noise generator, the features and the structures. RFD 2 says
that a developer takes a world generator whole or writes another one, and the flat generator is a
generator that a lobby takes whole. The old row made each worldgen crate a cost, so no row was
able to be the witness of a generator plugin. The row of `crates/profiles.json` with the root
`vanilla_command_set` does not change. RFD 43 adds a row with the root `vanilla_worldgen_flat`.

2026-12-09, note from RFD 37: the table of step 4 gets the row "Anti-cheat". RFD 2 names the
anti-cheat as a user, and the first text of this RFD gave it no row. An anti-cheat must be the
one writer of an input message, because a message has no cancel. Thus it refuses the stock
decode crate of each packet that it checks. The row is the witness of the cut of
`inventory_server` into the input side and `inventory_server_decode`. The row of
`inventory_server` in section "Crates with one user" changes: the crate gets its cut in RFD 37.
The type `Profile` of the profile check gets the variant `anti-cheat` in the same step.

2026-12-11, note from RFD 48: the row of `worldgen_structure_place` changes. Determination 26 of
RFD 14 replaces determination 5 for this crate, and step 4 of RFD 48 gives the cut.

2026-12-23, note: the profile check of `xtask` and `crates/profiles.json` are removed. The
stand-alone tree of the root crate is the proof of a profile witness, as RFD 51 says.
