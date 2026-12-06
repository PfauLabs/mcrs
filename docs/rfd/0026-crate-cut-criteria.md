# RFD 26: The cut criteria for a crate that has no witness

- Authors: andreypfau
- State: draft
- Labels: crate, process

This RFD gives the criteria that decide where a crate splits when the witness test of RFD 14
gives no answer. It covers 18 crates: six leaf crates, seven crates with one user, and six crates
that need more than one cut. One crate is in two of these lists. It gives one proposed cut for
each crate. Read this RFD before you write the cut RFD of one of these crates.

This RFD holds no cut table with files and no code. The RFD of each crate holds its cut table.
RFD 1 has no state `draft`. In the terms of RFD 1 this text is in prediscussion.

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

The lint counts fewer entries than `ls` for two crates. `client` has 67 files and 49 entries.
`physics` has 79 files and 75 entries. Each difference is equal to the number of modules that
`lib.rs` gates with a feature: 18 and 4. Thus a feature hides a file from the lint.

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
- `bedrock_protocol` and `bedrock_protocol_game` have four specifications, `docs/spec/bedrock-*.md`.
  No crate uses them, and no crate uses `text_bedrock`. They are not wired yet.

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
   file of 12 lines or less. Placement does not close them.
8. **Test files live in `src/`.** `client_gui` has 4 (`creative_screen_tests`,
   `creative_screen_view_tests`, `creative_item_tooltip_tests`, `menu_test_app`). `client_world`
   has 2, `client` has 2, `physics` has 2, and `tools/update` has 1. Determination 19 of RFD 14
   moves them.

## Proposal

### The principle

> **A crate boundary is a place where one named user stops paying.**
>
> A cut is valid when a user can build one part and not pay for a cost of the other part. The
> user is a production crate (RFD 14), or one of the users that `AGENTS.md` names. The cost is
> a dependency that a command can find in a dependency tree.

RFD 14 accepts only a user that exists. This RFD adds a user that `AGENTS.md` names, with a
closed list of costs. It adds no other reason for a cut. A count is never a reason.

### The steps

Apply the steps in this order to one crate. Stop when each `src/` holds at most 15 entries.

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
is one file of 235 lines. It stays behind its feature until a cut of step 4 gives it a crate.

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
| Second edge | the server with a network edge that is not the Java edge | `protocol_game`, `network` |
| Minigame server | the engine with its own rules and the vanilla plugins that it names | each crate `vanilla_*` that it does not name, the worldgen crates |
| Online world map | world data and meshing | `network`, `tokio`, each crate of layer 5 and higher |
| Model and structure viewer | layers 1, 2, 4 and 7 | `network`, `tokio`, each crate of layer 5 and 6 |
| Kernel caller | one kernel as a library call | Bevy, `tokio` |

The profiles "Second edge" and "Kernel caller" are not in the list of users of `AGENTS.md`. The
first comes from the edge core of layer 3 and from the Bedrock crates. The second comes from the
rule that a shard step is a library call on a kernel without Bevy. Open question 2 asks for a
decision on the two rows.

A part passes the profile test when each of these conditions is true.

1. The profile is a row of this table. An RFD does not invent a user.
2. The part is complete for the profile. The cut RFD states, in one sentence, the work that the
   profile does with the part and the lower crates.
3. The remainder holds a cost of the column "It refuses", and the part does not hold it.
4. Before the cut, a search of the `use` lines of the files of the part shows condition 3. After
   the cut, the stand-alone tree of the part shows it.
5. The cut RFD adds one row to the profile check (see "The checks"). The row keeps the cut true.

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
3. **A library that no crate uses yet.** The first step is to wire it to its intended user. The
   specification of the library names that user. Then the user is the witness, and RFD 14
   applies. The cut RFD states which part the intended user needs and which part it does not
   need. Step 1 applies before the wiring. A library with no specification and no intended user
   is speculative code, and it is removed.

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
| 4 | `grep` of the `use` lines of the part for each refused cost | The stand-alone tree of the part; the profile check |
| 5 | The command of RFD 14 | The command of RFD 14 |

The stand-alone tree of a crate is
`cargo tree -p <crate> -e normal --prefix none --config 'resolver.feature-unification="selected"'`.

Proposed: the profile check is a command of `xtask`, beside the layer check. It reads a table of
rows: profile, root crate, refused dependencies. For each row it reads the stand-alone tree of
the root crate, and it fails when the tree holds a refused dependency. A profile witness is
then as strong as a real user: a change that adds the cost fails the check.

### The changes to RFD 14

RFD 14 is published. This RFD keeps its rule and its 25 determinations, and proposes these
changes.

| Determination | Change |
|---|---|
| 8 | Kept. Proposed: the dependency test also reads the stand-alone tree, because the unified tree reports the features of the whole workspace (measurement 1). |
| 13 and 16 | Kept for a production user. Added: a profile of step 4 is a user for these tests when it has a row in the profile check. |
| 18 | Kept. Added: the three kinds of leaf crate and the rule of each kind. |
| 25 | Kept. A tool is not a witness. |
| Open question 9 | Proposed answer: a crate of `examples/` is not a witness. A profile row is the witness, and an example can be the root crate of a row. |

## The proposed cuts

Each line is a proposal for the RFD of that crate. The count of new crates is an estimate. Each
part must have at most 15 entries; the RFD of the crate shows the exact lists.

### Leaf crates

| Crate | Proposed cut | Criterion | New crates |
|---|---|---|---|
| `client` | The crate keeps `main`, the native and web assembly, the input and the window. Parts: the development tools (feature `dev`, 13 modules), the local server (feature `singleplayer`: `local_server`, `world_list`), the capture tools (feature `scene`: `scene_capture`, `scene_record`), the terrain stream to the renderer, the sky, the entity and name view, and the headless plugin group. The option files move to `client_options`. The three feature parts lower no count of the lint, because the lint does not see them. | Leaf rule 1; step 2 for three parts; step 4 with the profile "Bot" for the headless group | 7 |
| `bedrock_protocol_game` | Wire first. Placement gives about 19. Then one cut: the item and inventory transaction types below the other packets. | Leaf rule 3; step 1; RFD 14 after the wiring | 1 |
| `pathfind` | Wire into the brain first. Then, as a candidate: classification below, search above. Witness: the crate that fills the ground cell. | Leaf rule 3; RFD 14 with the intended user | 1, not settled |
| `bedrock_protocol` | Wire first. Placement gives about 16. Then: batch framing and compression (`flate2`, `snap`) apart from the handshake packets. The two specifications are `bedrock-batch.md` and `bedrock-handshake.md`. | Leaf rule 3; own dependency of RFD 14 after the wiring | 1 |
| `tools/probe` | A library of the scenario and trace types without `tokio`, and the runner program. | Leaf rule 2 | 1 |
| `tools/update` | The key generator becomes a second program, as determination 18 of RFD 14 says. | Leaf rule 2 | 1 |

### Crates with one user

| Crate | Proposed cut | Criterion | New crates |
|---|---|---|---|
| `client_gui` | The cut of RFD 5. Eight of its 18 crates exist; ten screen crates do not. The 4 test files leave `src/`. Step 3 gives no part today (measurement 4). | RFD 5; step 1 | 10 |
| `client_entity` | Placement gives about 20. Step 3 gives no part: `delta` is one file. No profile passes: each part holds Bevy and the client world. Wait for the cut of `client`. Candidate: the receive systems (`protocol_game`, `network`) apart from the simulation of entities. | Step 1; step 5 | 1, not settled |
| `item_tooltip` | No cut. Placement gives about 13. | Step 1 | 0 |
| `menu_geometry` | After the cut of `client_gui`: the container geometry below, the creative geometry above. The witness is the container screen crate of RFD 5. | Step 5; RFD 14 | 1 |
| `vanilla_command` | The directory `world/` becomes a crate; it has its own plugin and no edge to the parent. Then the administration commands apart from the entity commands, which hold `vanilla_item_entity`, `damage` and `engine_physics`. A shared crate holds the selector and the entity views. | Plugin rule; step 4, profile "Minigame server" | 3 |
| `inventory_server` | Placement gives about 24. Then the packet side (decode and send, with `protocol_game`) apart from the rules side (apply a click, the menu queue). `set_creative_mode_slot` needs a split of its two sides first. | Step 1; step 4, profile "Second edge" | 1 |
| `worldgen_structure_place` | No cut passes today. Placement does not help. Wait for the cut of `worldgen_generator`, which is also in the baseline. Candidate: the template placement apart from the hand-built pieces. | Step 5 | 1, not settled |

### Very large crates

| Crate | Proposed cut | Criterion | New crates |
|---|---|---|---|
| `client_gui` | See above. | | |
| `item_component` | Placement gives about 44. No cut passes after it: the enum of the builtin values names each value type, and each of the 38 users takes the enum. The crate gets a new design in its own RFD. | Step 1; step 6 | 0 in this RFD |
| `client_world` | The 2 test files leave `src/`. After the cut of `client_gui`, the session and registries stay, and the parts are: the column cache, the motion of the local player, the status of the local player, the block interaction, the chat (own dependencies `command`, `chat_client`), the world list (own dependency `save`). Each plugin part keeps its state in a lower part. The column model is one more part when `column.rs` has no Bevy. | Step 1; step 5 with the plugin rule | 6 |
| `physics` | The 4 files of the feature `testing` leave `src/`; the lint does not count them today. Then: shapes and block collision tables (witness `collision_table`); world queries and move resolution; the body grid and the push between entities; the entity tick (witness `engine_entity_motion`); the player tick (witnesses `move_predict`, `client_world`). The cut RFD shows a witness for each pair. | Step 1; step 2; RFD 14, determination 15 | 5 |
| `client_widget` | Placement gives about 55. Then: the geometry (witnesses `gui_scene`, `menu_geometry`); the edit box (witness `chat_client`). After the cut of `client_gui`: the layout and the widget kernels below the widget set. | Step 1; RFD 14; step 5 | 4 |
| `render` | The panorama moves to `gui_render`, its one user outside the client. Parts: the shader layout (step 3); the frame vocabulary below each pass; the deferred targets; the sky; the world text and name tag. The terrain pass stays. The cut RFD measures the witnesses `light_render` and `entity_render` for each pair. | Step 3; RFD 14; the plugin rule | 5 |

### The totals

The estimate is 49 new crates for the 18 crates: 12 for the leaf crates, 17 for the crates with
one user, and 20 for the other very large crates. Three of the 49 are not settled.
`item_component` adds none before its own RFD.

The directories after these cuts, with the count of today from `ls <directory> | wc -l`:

| Directory | Today | After |
|---|---|---|
| `crates/app` | 5 | 11 |
| `crates/engine/client` | 3 | 11 |
| `crates/rules/ui` | 7 | 12 |
| `crates/rules/entity` | 8 | 13 |
| `crates/render/world` | 5 | 10 |
| `crates/render/gui` | 7 | 17, if the 10 screen crates of RFD 5 go there |
| `tools` | 22, of which 15 hold a source file | 17 members with a source file |

RFD 5 does not give the directory of its screen crates. If they go to `crates/render/gui`, that
directory passes 15, and the RFD of `client_gui` gives a sub-group directory. `tools` has exactly
15 members with a Rust file today. Two more tool crates pass the limit, so the RFD of the tools
gives a sub-group directory or puts the new library part outside `tools`.

### The order

1. Step 1 for each crate. It needs no other work.
2. The feature cuts of `client` and the headless plugin group.
3. The cut of `client_gui` (RFD 5). It gives the witnesses of `client_world`, `client_widget`,
   `menu_geometry` and `item_tooltip`.
4. `client_world`, `client_widget`, `menu_geometry`, `client_entity`, `render`.
5. `physics`. It waits for nothing; its witnesses exist.
6. The server side: `vanilla_command`, `inventory_server`.
7. The wiring of `pathfind`, then its cut. The wiring of the Bedrock crates, then their cuts.
8. The new design of `item_component`. `worldgen_structure_place` after `worldgen_generator`.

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

1. **The stand-alone tree.** The maintainer corrected the check command of RFD 14 to the unified
   tree. This RFD proposes the stand-alone tree for a cost test. Which tree is the measure when
   the two disagree, as for `client_world` and `wgpu`?
2. **The profiles "Second edge" and "Kernel caller".** They are not in the list of users of
   `AGENTS.md`. Does the maintainer accept each of them as a profile?
3. **The profile check.** Is a command of `xtask` with a table of rows accepted as the proof of a
   profile witness? Without it, a profile witness is a sentence in an RFD.
4. **`item_component`.** Which design removes the closed enum over 44 builtin value types as the one
   abstraction of the crate? The types `Profile`, the trim, the banner pattern and the sound
   already come from the crates of their domains. A move of more value families to domain
   crates adds dependencies for 38 users, and the RFD must measure that.
5. **`worldgen_structure_place`.** It is one entry over, and `lib.rs` holds 127 lines of code that
   must move to a file. Is the cut of template placement from hand-built pieces a valid cut
   without a refused cost? This RFD says no, and waits for `worldgen_generator`.
6. **The Bedrock crates.** Which crate is their first user, and when? Until the answer, only
   step 1 applies to them.
7. **`locate`.** Does a command with three dependencies of its own become a crate of one file,
   or does it stay a feature of the crate of the world commands?
8. **The 42 other crates of the baseline.** This RFD tested the criteria on 18 crates. Do the same
   steps apply to the others without a change?

## What would reopen this

- A crate that no step cuts and that is one abstraction by the judgment of the maintainer.
- A profile row that passes the check and that a reader calls a split by count.
- A change of the list of users in `AGENTS.md`.
- The cut of `client_gui` gives no witness for `client_world` or `client_widget`. Then step 5 is
  wrong for those crates.

## Objections

The review pass of RFD 1 has not run. A second agent that did not write this RFD reads it before
the maintainer makes the determination. Its objections go here.

## References

- RFD 1: Requests for Discussion. `docs/rfd/0001-requests-for-discussion.md`.
- RFD 5: Split the client GUI into crates by screen. `docs/rfd/0005-gui-crates.md`.
- RFD 14: The crate rule and the sub-group directories of a layer.
  `docs/rfd/0014-crate-rule-and-layer-groups.md`.
- RFD 17: The first batch of strict crate cuts. `docs/rfd/0017-strict-cuts-batch-one.md`.
- `AGENTS.md`, sections "Layers", "ECS" and "Working discipline".
- `docs/spec/pathfinding.md`, `docs/spec/mob-goals.md`, `docs/spec/bedrock-batch.md`,
  `docs/spec/bedrock-handshake.md`.

## Status

2026-12-07: first text. The author measured the facts at commit `5b6acec9d`. No determination
exists. The counts of new crates are estimates, and the RFD of each crate replaces them. The
search of the issues for `pathfinding` and for `bedrock` gave no result.
