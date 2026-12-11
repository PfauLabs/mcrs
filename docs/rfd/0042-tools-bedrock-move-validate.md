# RFD 42: The update tool, the probe tool, the Bedrock crates and the movement checks

- Authors: andreypfau
- State: prediscussion
- Labels: crate, tools, bedrock

This RFD gives the design that removes six lines of `wide-directory` from
`.deslop-please.allow`. The crates are the update tool, the probe tool, three Bedrock crates and
`move_validate`. It is the own RFD that RFD 26 asks for in its rows of the tools and of the
Bedrock crates. Read this RFD before you move a file of one of these crates, add a crate to
`tools/`, or change the command that writes the registry keys.

This RFD holds no code. Names drop the prefix `mcrs_minecraft_`, except in a command.

## Problem

| Crate | Directory | Entries of `src/` | Lint count |
|---|---|---|---|
| `update` | `tools/` | 25, and 28 after step 4 of RFD 30 | 25 |
| `probe` | `tools/` | 22 | 22 |
| `bedrock_protocol_game` | `crates/data/protocol/` | 23 | 23 |
| `bedrock_wire` | `crates/wire/bedrock/` | 19 | 18 |
| `bedrock_protocol` | `crates/wire/bedrock/` | 17 | 17 |
| `move_validate` | `crates/network/` | 17 | 17 |

Each crate has a different cause.

- `update` is one program with six subcommands. A developer who runs one subcommand builds the
  dependencies of all six.
- `probe` holds the scenario and trace types and the `tokio` runner in one library.
- The three Bedrock crates have no user, and the maintainer plans none. RFD 26 found no profile
  cut and sent them to its step 6.
- `move_validate` holds three things that three users take apart. The brief of this work says
  that file moves alone did not close it. The author found no record of that attempt.

`tools/` had 14 members with a Rust file at the first text. Section "The directory `tools/`"
gives the count of today.

## What is known

The author read the facts on the branch `d2-rfd-tools` at commit `a8f72dfd5`. Each `cargo`
command ran with `CARGO_BUILD_RUSTC_WRAPPER=`.

- The entries: `ls <crate>/src | wc -l`.
- The lint count: `deslop-please <crate> --lang rust`.
- The users: `cargo tree -i <crate> -e normal --workspace --prefix none | cut -d' ' -f1 | sort -u`.
- The stand-alone tree:
  `cargo tree -p <crate> -e normal --prefix none --config 'resolver.feature-unification="selected"' | sed 's/ (.*//;s/ v.*//' | sort -u`.

### The users

| Crate | Crates above it, normal edges |
|---|---|
| `update` | none |
| `probe` | none; `mcrs_minecraft_server` has a dev-dependency |
| `bedrock_wire` | `bedrock_protocol`, `bedrock_protocol_game` |
| `bedrock_wire_macros` | `bedrock_wire` and the two crates above it |
| `bedrock_protocol` | none |
| `bedrock_protocol_game` | none |
| `move_validate` | 46 crates; the direct users are `network`, `move_predict` and `engine_edge` |

`text_bedrock` and `mcrs_raknet` also have no user. They have no finding, and they are not in
the scope of this RFD.

### Other checks

- `gh pr list --state open` lists 5 pull requests. None touches a crate of this RFD.
- `tools/mcrs_minecraft_update/src/owners.rs` names no crate of this RFD. Thus no crate of this
  RFD is owned by the generator, and a file move is not undone.
- `xtask/src/keys.rs` names the package `mcrs_minecraft_update`, the path prefix
  `tools/mcrs_minecraft_update/` and the file `tools/mcrs_minecraft_update/src/owners.rs`.
- A search of `docs-site` for a `sources` line that names a file of these crates gave no result.
  Pages of `docs-site` name the crates and the command `-- keys` in their text.
- The root `Cargo.toml` lists each member of `tools/` by its path. It uses no pattern for
  `tools/`.
- The branch `d2-item-step4` has no commit after `a8f72dfd5`.

### `move_validate`

The crate has three parts.

| Part | Files | Dependencies | Direct user in `src/` |
|---|---|---|---|
| The values of the serverbound movement packets | `look`, `player_move`, `accept`, `vehicle_move`, `serverbound` | `glam` | `move_predict` names `Move` only |
| The check of one packet | `check_serverbound`, `packet_id`, `verdict`, `reports`, `finding`, `disconnect` | `protocol`, the values | `network` |
| The check of the stream of one connection | `move_guard`, `acknowledged`, `action`, `change_state`, `report` | the two parts above | `engine_edge` |

Measurements:

1. The stand-alone tree of `move_predict` holds 60 crates, with `mcrs_minecraft_protocol`. The
   only path to `protocol` is `move_validate`. The author removed the line of `protocol` from
   the manifest of `move_validate` in a scratch tree and ran the same command. The tree of
   `move_predict` then holds 19 crates, without `protocol` and without `serde`. The tree of
   `move_validate` then holds `glam` only.
2. `move_predict` is a kernel of layer 4. It names one item of `move_validate`: the struct
   `Move`, in `client_tick.rs`, in its tests and in its bench.
3. `network` names `Verdict`, `check_serverbound` and `Disconnect` in `src/`. It names
   `MoveGuard` only in a test.

**File moves alone.** The author ran the placement rule of RFD 14 in a scratch tree two times.

- Determinations 9 and 17 without determination 20. `Look` and `Reports` are parameters only
  in `check_serverbound.rs`. `Serverbound` and `Verdict` are results only there. `Checked` is a
  parameter only of `MoveGuard::serverbound`. The pass moves the first four types into
  `check_serverbound.rs` and `Checked` into `move_guard.rs`. The crate then has 13 entries and
  builds. The command of the debt check,
  `deslop-please --lang rust --target x86_64-unknown-linux-gnu --allow .deslop-please.allow`,
  reports one new error. The author did not record the name of the lint. The output draws a
  cycle between `accept` and `check_serverbound`: `Accept` holds `Look`, and
  `check_serverbound.rs` names `Accept`.
- The moves that make no cycle, as determination 20 asks: `Accept`, `Move` and `VehicleMove`
  into `serverbound.rs`, and `Acknowledged`, `Action`, `ChangeState`, `ChangeView` and `Report`
  into `move_guard.rs`. The crate then has 10 entries. `deslop-please
  mcrs_minecraft_move_validate --lang rust` reports no error, and the commit check of `xtask`
  passes. The author did not run the command of the debt check on this tree.

Thus the author did not reproduce the failure. File moves close the count at 10 when the pass
obeys determination 20. They change no build: `move_predict` still pays for 41 crates to name
one struct. The cut of this RFD stands on that witness, not on the count.

### The Bedrock crates

1. **Placement by the determinations of RFD 14, exact.**

   | Crate | Entries | Move | Entries after |
   |---|---|---|---|
   | `bedrock_protocol` | 17 | `BatchCompression` into `batch_encoder.rs`: it is a parameter only of `BatchEncoder::set_compression`. `PacketList` into `batch_decoder.rs`: it is a result only of `BatchDecoder::decode`. | 15 |
   | `bedrock_wire` | 19 | The impls of `tag_conversions.rs` go into `var_int.rs` and `be_i32.rs` (determination 22). | 18 |
   | `bedrock_protocol_game` | 23 | `BlockProperty`, `ItemTableEntry`, `WorldTemplateId`, `MovementSettings` and `LevelSettings` go into `start_game.rs`, their one holder (determination 21). | 18 |

   RFD 26 moves `PacketHeader` into `packet.rs`. `packet.rs` names the type only in a body, and
   the type has an impl that a person wrote. Determinations 17 and 21 keep its file. The
   estimate of RFD 26 is wrong for that file.
2. The other files of `bedrock_protocol_game` stay. Each type has an impl that a person wrote,
   or two files name it. The author used a word search and read the signatures of the moved
   types. The implementer of a placement step reads each signature again.
3. Five files of `bedrock_wire` hold only impls of the codec traits for types of other crates:
   `primitives`, `string`, `slice`, `optional` and `glam`. Determination 22 puts an impl into
   the file of its type, and these types have no file. The Java crate `wire` keeps such impls
   in a module directory `impls/`. RFD 26 refuses a module directory. Thus no rule of today
   moves these files.
4. The author looked for a concept owner outside the group. `text.rs` is the chat packet; the
   crate `text_bedrock` holds the formatted string. `network_nbt.rs` is a codec of the Bedrock
   traits for a type of `nbt`. Neither file has another owner. The look was short.
5. The four specifications are `bedrock-wire.md`, `bedrock-batch.md`, `bedrock-handshake.md`
   and `bedrock-game-packets.md`. `bedrock_protocol_game` has one specification. Its
   dependencies `glam` and `nbt` meet in `start_game.rs`. Thus no cut by a specification or by
   a dependency divides that crate.

### The update tool

The stand-alone tree of `update` holds 105 crates, with `ureq`. The tree of `resource` holds
11 crates. The tree of `resource` with `serde_json` holds 15 crates. No crate depends on
`update`.

`update` has 28 entries at commit `2f6877e57`. Step 4 of RFD 30 added three files after the
first text.

| Subcommand | Files that it needs | Dependencies of those files |
|---|---|---|
| `keys` | `keys`, `key_module`, `key_writer`, `catalog`, `constant_name`, `crate_dirs`, `owner`, `owners`, `target`, `rustfmt`, `game_rules`, `potions`, `item_shapes`, `shape_file`, `shapes_file`, `registries`, a part of `names`, a part of `corpus`, 90 lines of `main` | `resource`, `serde`, `serde_json` |
| `<version id>`, `names`, `recapture`, `creative-tabs` | `release`, `corpus`, `blocks`, `definitions`, `names`, `registries`, `fixtures`, `gradle`, `creative_tabs` | `client_jar` with `ureq`, `core`, `block`, `creative_report`, `fixtures` |
| `block-entities` | `block_entity_assets` | `block_entity_oracle`, `fixtures` |

- `names.rs` holds the model of `names.json` with its reader and its diff, the model of
  `datapack.json`, and the scan of the client jar. Only the scan names `client_jar` and
  `resource`.
- `registries.rs` holds the model of `registries.json`. The key generator calls `read`,
  `ordered`, `check_keys` and `check_definition_keys`. Only `update` calls `diff`.
- `corpus.rs` holds `io`, `write_if_changed` and `files_below`, which `key_writer.rs` and the
  files of `update` call. It also holds `check`, `Report` and `version_from_jar`, which only
  the files of `update` use.
- `main.rs` calls the key generator in two places: the subcommand `keys`, and the end of
  `write_names`, after it writes `names.json`. The second call gives the names in memory.
- `key_fixture.rs` and `testing.rs` are test modules in `src/`. 35 unit tests in 5 files use
  `key_fixture`. Tests of two of these files also use `testing`.
- `owners.rs` has one user: `keys_files` in `main.rs`. `keys::generate` takes the owner table
  as a parameter, and the tests give tables of their own.
- The check `keys` of `xtask` runs `cargo run --locked -p mcrs_minecraft_update -- keys`. Thus
  each commit that touches a key file builds the 105 crates.
- `block_entity_oracle` has 15 users with a normal edge, among them `model` and `client`.
- `block_key` and `worldgen_key` are normal dependencies of `update`, and `item_key` is a
  development dependency. Only a test module of `key_module.rs` names the three.
- The key generator deletes each file below the `src/` of a crate whose `lib.rs` it writes,
  when it does not write that file.
- A test of `xtask` says that `xtask` depends on no workspace crate. Thus `xtask` and the
  generator share no library.
- No open pull request touches `tools/mcrs_minecraft_update` or `xtask/src/keys.rs`.

### The probe tool

The stand-alone tree of `probe` holds 242 crates, with `tokio` and `network`.

| Part | Files | Names `tokio` or `network` |
|---|---|---|
| The scenario, the trace and the readers of observed packets | `scenario`, `trace`, `known_difference`, `player_ban`, `click`, `command_tree`, `menu_packet`, `sound_played`, `swing`, `player_action_status`, `offline_player_uuid`, `host` | no |
| The runner | `run`, `client`, `frozen_ticks`, `player_ticks`, `pose`, `menu_view`, and the program files `main`, `operator`, `vanilla_server` | yes |

No file of the first part names a file of the second part. `run` names `scenario` and `swing`.

## Determination

The maintainer delegated the design rulings of this RFD. The author of the second text ruled
open question 5 on 2026-12-09.

1. **The key generator and `update` are two programs that do not link each other. The crate
   `reports` is below both.**
   - `update` runs the key generator as a command. It does not call it as a function. The
     reason is the public surface of the generator, not a build that is spared.
   - `reports` holds the models of the stored reports and their readers. It holds no diff and
     no directory function.
   - `keys_generator` is a library and a program in one package. The program is `main.rs`.
   - Section "The placement of the functions" gives the reading of determination 22 of RFD 14
     for a file that holds only functions.
   - The generator formats each file one time, in the writer.
   - Steps 5a, 5b and 5c do this. No step adds a line to the allow file.

The other open questions have no ruling in this section.

### Why the first plan did not fit

The first text left `keys_generator` at 16 or 17 entries. Five facts explain this.

1. **The count was old.** Step 4 of RFD 30 added `item_shapes.rs`, `shape_file.rs` and
   `shapes_file.rs`. `update` has 28 entries, not 25. The key generator part has 22 files with
   `lib.rs`, `main.rs`, `key_files.rs`, `report_file.rs` and `key_fixture.rs`, not 19.
2. **The generator held the shared base of the two programs.** The first text made the
   generator a library that `update` calls. Thus the generator held what `update` needs: the
   readers and the diffs of the reports, and the directory functions. The generator does not
   use the diffs.
3. **The first text tested a tool with the rule of a production crate.** It refused a crate
   for the shared base, because no build takes that crate without the generator. That is the
   test of a production user. Determination 25 of RFD 14 says that a tool is not such a
   witness. Leaf rule 2 of RFD 26 is the rule of a tool: a library part is valid when it does
   not hold a cost of a program. `probe_trace` passed by that rule in step 4, and `probe` links
   it.
4. **The fixture had no rule.** The move of `key_fixture.rs` to `tests/` needs a library whose
   items the program calls. The first text told the implementer to stop and report.
5. **Determination 22 of RFD 14 was applied to two files only.** The first text moved
   `game_rules.rs` and `potions.rs` and stated no reading for the other files.

The three candidates of open question 5 did not pass.

- **An existing crate that owns a reader of a report.** `game_registries` reads
  `registries.json` and `datapack.json` with private types that borrow the text. Its
  stand-alone tree holds 136 crates. Test modules of other crates hold private types of their
  own. No crate owns a reader that the generator can take.
- **The dependency of step 4 of RFD 30.** That step added no line to the manifest of `update`.
- **The owner table as data.** It removes `owners.rs`, one entry. It makes no boundary.

## Proposal

### What a crate group without a user means

RFD 2 gives the answer in three sentences.

- "The mission is met when other people's projects depend on these crates."
- "The server and the client in this repository are two such programs, and they prove that the
  crates are enough."
- "A claim is something that somebody can check."

No program is assembled from the Bedrock crates. Thus nothing proves that they are enough. Each
boundary inside the group is a claim that no user can check. RFD 26 measures a boundary by a
named user that stops paying, and the group has no such user. A crate of the group is not a
witness for another crate of the group: no build of a user changes. RFD 14 has no exception
for the count. `bedrock_wire` and `bedrock_protocol_game` have 18 entries after the exact
placement. Each further cut of them needs an invented witness, and the maintainer forbids it.

Two answers agree with RFD 2. The maintainer selects one.

- **A. Remove the group until a user is planned (recommended).** The crates `bedrock_wire`,
  `bedrock_wire_macros`, `bedrock_protocol` and `bedrock_protocol_game` leave the workspace.
  The four specifications stay, because a specification is the durable result. The code stays
  in the history of the repository at commit `a8f72dfd5`. RFD 2 says "a deletion is a result"
  and "A feature can be minimal. Its design cannot be wrong." A design that no user checked is
  not known to be right. Leaf rule 3 of RFD 26 removes a library that has no specification and
  no intended user. This group has specifications and no intended user. Leaf rule 3 has no
  case that closes it, so this RFD adds the case.
- **B. Plan a user now.** Leaf rule 3 of RFD 26 then asks for the wiring first. An RFD names
  the user, for example a Bedrock listener of the proxy. That user is the witness of each cut,
  and the cuts follow RFD 14. The three lines stay in the allow file until that work is done.
  Thus this answer does not give an empty allow file soon.

These answers are not valid.

- A cut of the group by its own structure. The exact placement closes `bedrock_protocol` at 15
  and leaves two crates at 18. Each further cut is a cut by a count.
- A new reading of determination 22 that puts the impls for types of other crates into the
  file of the trait. It closes `bedrock_wire` at 14. It does not close `bedrock_protocol_game`.
- The group as it is, with its three lines. It is an exception.

The change to RFD 26, with the reason: leaf rule 3 gets one sentence. "A library that has a
specification, no user and no planned user leaves the workspace; its specification stays." The
reason is measurement 1 of this RFD: the steps 1 to 5 do not close two of the three crates.

### The crates

| Old crate | New crates | Directory | Entries |
|---|---|---|---|
| `move_validate` (17) | `move_report` | `crates/wire/` | 3 |
| | `move_validate` | `crates/network/` | 8 |
| `probe` (22) | `probe_trace` | `tools/` | 13 |
| | `probe` | `tools/` | 10 |
| `update` (28) | `reports` | `tools/` | 4 |
| | `keys_generator` | `tools/` | 15 |
| | `update` | `tools/` | 12 |
| `bedrock_wire` (19), `bedrock_wire_macros`, `bedrock_protocol` (17), `bedrock_protocol_game` (23) | none: answer A removes them | | 0 |

**`mcrs_minecraft_move_report`.** The movement that a client reports: the values of the
serverbound movement packets.

- Files: `lib`, `look`, `serverbound`. `serverbound.rs` holds `Serverbound`, `Move`, `Accept`
  and `VehicleMove`. The three structs have derives only, and `Serverbound` is their one
  holder (determination 21 of RFD 14).
- Dependency: `glam`. The crate starts as `#![no_std]`.
- Layer 2. The crate holds values of packets and no game data. It has no Bevy and no `tokio`.
  Two profiles of RFD 26 refuse `network`, so the crate is not in `crates/network/`.
  `crates/wire/` goes from 13 to 14 members.
- Witness: `move_predict` builds with this crate and without `move_validate`. Its stand-alone
  tree goes from 60 to 19 crates and does not hold `protocol`.
- Determination 24 of RFD 14 allows the small crate. Three crates share it, and it holds one
  vocabulary.

**`mcrs_minecraft_move_validate`.** The remainder keeps the name. It holds the check of one
packet and the check of the stream.

- Files: `lib`, `check_serverbound`, `packet_id`, `verdict`, `reports`, `finding`,
  `disconnect`, `move_guard`. `move_guard.rs` gets `Acknowledged`, `Action`, `ChangeState`,
  `ChangeView` and `Report`. Each is a parameter or a result only of `MoveGuard`.
- `Reports`, `Verdict` and `Checked` keep their files. The move of determination 9 makes a
  cycle between `check_serverbound.rs` and `move_guard.rs`, and determination 20 then keeps
  `Checked` in the file of its holder.
- The two checks stay in one crate. `network` takes the first check without the second, so a
  witness exists. But the crate has 8 entries, and a count is not the reason for a cut.

**`mcrs_minecraft_probe_trace`.** The scenario and the trace of a probe run, with the readers
of the observed packets.

- Files: `lib` and the 12 files of the first part of section "The probe tool".
- Witness: leaf rule 2 of RFD 26. The library holds no `tokio` and no `network`, which the
  runner holds. The check after the cut is the stand-alone tree of the crate.
- `probe` keeps the runner, the program and the name. `probe` depends on `probe_trace`. The
  tests of `mcrs_minecraft_server` take the types from `probe_trace` and `run` from `probe`.

**`mcrs_minecraft_reports`.** The reports that `assets/mcrs/reports` stores, as models: the
registry report, the names report and the data pack listing. It holds the models and their
readers, and nothing else.

- Files: `lib`, `registries`, `names`, `datapack`. It has 4 entries.
- It shows three models and six functions: `Names::read`, `Datapack::read`, and `read`,
  `ordered`, `check_keys` and `check_definition_keys` of `registries`. Each has a caller that
  is not a test. A test reads a model from text with `serde_json`, so the crate has no
  `parse` function.
- The two diffs and their two row types stay in `update`, because only `update` calls them.
  The diff of the registry report is `registry_diff.rs`. The diff of the names stays in
  `names.rs` of `update`, with the scan of the jar.
- Dependencies: `serde`, `serde_json`. The tree is the tree of `serde_json`: 11 crates.
- Users: `update` and `keys_generator`.
- Witness: leaf rule 2 of RFD 26, the one test of a tool library. The library holds no
  `client_jar` and no `ureq`, which the program `update` holds. `keys_generator` builds with
  `reports` and without those costs. `probe_trace` passed by the same rule.
- Determination 24 of RFD 14 allows the small crate: two crates share it.
- The directory functions `io`, `write_if_changed` and `files_below` do not go to this crate.
  They are not a part of a report model. They stay in `corpus.rs` of `update` until step 5c.
  Section "The directory functions" gives their place after that step.
- `creative_tabs.json` has its own reader crate, `creative_report`, with production users. It
  does not move.

**`mcrs_minecraft_keys_generator`.** The program that writes the generated sources from the
stored reports, the registry definitions and the shape file. It is the second program of
determination 18 of RFD 14.

- Files: `lib`, `main`, `keys`, `key_module`, `key_writer`, `constant_name`, `crate_dirs`,
  `owner`, `owners`, `target`, `game_rules`, `potions`, `item_shapes`, `shape_file`,
  `shapes_file`. It has 15 entries.
- `main.rs` is the program. It holds `main`, `keys_files`, `write_keys`, `definitions_json`,
  `AppendedImpl`, `above_catalog` and the read of the shape file, and it declares `owners`. It gives the paths
  and the owner table of this workspace to the library.
- The library holds the generator. Each `pub` item of it has a caller in `main.rs`.
- Dependencies: `reports`, `resource`, `serde`, `serde_json`.
- Witness: a developer who runs the key generator, and the check `keys` of `xtask`. Each stops
  paying for `client_jar`, `ureq`, `block`, `block_entity_oracle`, `creative_report` and
  `fixtures`. The tree goes from 105 crates to 15.
- No cut of this crate has a witness. No part of it has a dependency that the program does
  not hold. The crate is at the limit: it closes by the cut of `reports`, by the fixture rule
  and by two placements, and it has no margin.
- The command is `cargo run -p mcrs_minecraft_keys_generator`. The subcommand `keys` of
  `update` ends, because one thing has one way.

**`mcrs_minecraft_update`.** The remainder: `main`, `release`, `corpus`, `blocks`,
`definitions`, `fixtures`, `gradle`, `creative_tabs`, `names`, `registry_diff`,
`block_entity_assets`, `testing`. It has 12 entries.
`update` does not depend on `keys_generator`. After it writes `names.json`, it runs
`cargo run --locked -p mcrs_minecraft_keys_generator` in the workspace root and stops if that
command fails. The check `keys` of `xtask` runs the same command.

### The placement of the functions

Determination 22 of RFD 14 says that a function with one caller file goes into that file.
Determination 1 of this RFD gives the reading for a file that holds only functions.

- A function that has no private type and no private function of its own is not a primary
  item. It moves into its one caller file.
- A function that has a private type or a private function of its own is a primary item. Its
  file stays.
- A function that takes a type of its own file stays with that type.

The table gives each function of the key generator part that moves. The author found the
caller files with `grep` on the 28 files.

| Function | File today | Caller files | New file |
|---|---|---|---|
| `names`, `catalog_file`, `catalog_manifest` | `catalog.rs` | `keys.rs` | `keys.rs` |
| `above_catalog` | `catalog.rs` | `main.rs` | `main.rs` |
| `definition_text`, `nameable` | `key_module.rs` | `keys.rs` | `keys.rs` |
| `read` | `item_shapes.rs` | `main.rs` | `main.rs` |
| `rustfmt` | `rustfmt.rs` | `key_writer.rs`, after the one format pass | `key_writer.rs` |

- `catalog.rs` holds no function after the move. Its constant `CATALOG_CRATE` goes to
  `target.rs`, beside `KEYS_CRATE`. The file ends.
- These functions stay, and the reason is in the reading. `key_writer::write`,
  `item_shapes::add_key_files`, `shapes_file` and `keys::generate` have private functions or a
  private type. `named_constants` has two caller files. In `target.rs`, `registry_file` and
  `registry_keys_file` take `Target`, and `lib_file` and `key_crate_lib_file` share the
  private function `module_lines`. `constant_name` has five caller files.
- The reading moves two functions of `key_module.rs` and one of `item_shapes.rs` with no
  change of a count. Thus the reading is not a tool for the count.

**One format pass.** Today four files call `rustfmt`: `keys.rs`, `item_shapes.rs`, `main.rs`
and `key_writer.rs`. The generator formats the potion file and the mob effect file two times.
After step 5b, each
part of the generator writes text that is not formatted, and `key_writer::format` formats each
file one time before the write. `rustfmt` then has one caller file.

**`game_rules.rs` and `potions.rs` stay.** The first text put their functions into the file
of `keys_files`. Each of the three functions has a private model of its definition file. By
the reading, each is a primary item, and its file stays.

### The directory functions

`corpus.rs` of `update` holds `io`, `write_if_changed` and `files_below`. `key_writer.rs` calls
the three, and so do files that stay in `update`. Step 5c moves `key_writer.rs` to a crate
that `update` does not link. A copy is forbidden, and a crate for three helpers is forbidden.
Thus step 5c removes the need.

- `io` makes the text of one error. `key_writer.rs` writes that text in place, as
  `registries.rs` does today.
- `write_if_changed`: `key_writer.rs` calls it only after its function `holds` found that the
  stored file is absent or different. It writes the file without the second comparison.
  `update` keeps the function.
- `files_below` lists a directory at each depth. In `update`, only `listing` of
  `definitions.rs` calls it. The three definition directories hold 3001 files and no
  directory. In step 5c, `listing` reads one level and stops with an error on a directory.
  Then `files_below` has one caller file, `key_writer.rs`, and moves into it.
- The change of `listing` is a change of behaviour for an input that does not exist today.
  It is the reason that step 5c is not a `refactor`.

### The test modules in `src/`

Determination 19 of RFD 14 moves a fixture out of `src/`. `key_fixture.rs` goes to
`tests/it/fixture.rs` of `keys_generator`. `testing.rs` stays in `update`, which is a program
without a library.

- 35 unit tests in `catalog.rs`, `constant_name.rs`, `key_module.rs`, `key_writer.rs` and
  `keys.rs` use `key_fixture`. The author read their `use` lines and their calls. They name
  `keys::generate`, `keys::Files`, `key_writer::write`, the types of `owner.rs`, `CrateDirs`
  and the models of `reports`. `main.rs` calls each of these items. Thus the move to
  `tests/it/` widens no item for a test.
- One item has no caller outside the tests today: the implementation of `FromIterator` for
  `CrateDirs`. Only the fixture uses it, and `CrateDirs::read` fills the map by hand. In step
  5c, `read` collects its pairs through that implementation. Then the type has one way to be
  made, and the tests use the way of the program.
- The tests name no private item. The author searched the five test modules for each
  private constant and function of their files.
- The implementer stops and reports if a test that uses the fixture names an item that
  `main.rs` does not call. Such a test stays a unit test only if it does not need the fixture.
- The two tests of `item_shapes.rs` use no fixture. They stay unit tests.
- Tests of `key_writer.rs` and `keys.rs` call the scratch directory function of `testing.rs`
  five times. `docs/crates.md` names no crate for a scratch directory, and 11 test modules of
  the workspace hold a function of their own. The
  tests of `keys_generator` get one function in `tests/it/`. `update` keeps `testing.rs`.
- The test of `key_module.rs` that names `block_key`, `item_key` and `worldgen_key` makes
  them development dependencies of `keys_generator`. No normal dependency of the generator is
  a crate that it writes.

### Step 4 of RFD 30

Step 4 of RFD 30 is merged. `-- keys` now writes `shapes.rs` of `item_shape`, and
`data_component_type_flags.rs` and `component_type.rs` of `item_component_key`.

- It added three files to `update`: `item_shapes.rs`, `shape_file.rs` and `shapes_file.rs`.
  It added no dependency.
- The three files belong to `keys_generator`. The shape part changes `lib.rs` of a key crate
  that the generator writes, so one program holds both parts.
- RFD 30 names the command `cargo run -p mcrs_minecraft_update -- keys` in one line. Step 5c
  changes it.

### The directory `tools/`

`tools/` has 11 members with a Rust file: 8 crates, `mob-bench`, `molang-corpus` and the
sub-group directory `tools/fixtures/`, which step 2 made. Steps 5a and 5c add 2 crates. Thus
`tools/` has 13 members. A new fixtures crate of another RFD goes to `tools/fixtures/`.

### The texts that change

- The root `Cargo.toml`: the members and the paths of each step.
- `xtask/src/checks.rs`: the lists of packages without Bevy and without `std` get
  `move_report`. With answer A, the lists lose the Bedrock crates.
- `xtask/src/keys.rs`: the constant `GENERATE` becomes
  `run --locked -p mcrs_minecraft_keys_generator`. The function `regenerates` names the
  prefixes `tools/mcrs_minecraft_keys_generator/` and `tools/mcrs_minecraft_reports/`, not
  `tools/mcrs_minecraft_update/`. The two messages name the new command. The fix message and
  the test table name `tools/mcrs_minecraft_keys_generator/src/owners.rs`.
- The command `-- keys` in `tools/mcrs_minecraft_update/README.md`, in one line of RFD 30,
  and in the pages `concepts/one-version`, `contributing/new-snapshot` and
  `contributing/specs-and-parity` of `docs-site` in English and in Russian. No `sources` line
  of `docs-site` names a moved file: the two lines name `README.md` of `update`, which stays.
- `docs/crates.md`, `docs/physics-architecture.md` and `docs/lag-compensation.md` for
  `move_report`. `docs-site`: `crates/overview` in both languages and `data/status.yml`.
- `crates/profiles.json`: with answer A, the row of `bedrock_protocol` ends.
- `.deslop-please.allow`: each step removes its line.
- RFD 26 gets a dated note that points to this RFD.

## Migration

Each step is one pull request and one implementer job. Steps 1, 2, 4, 5a and 5b have the type
`refactor`. Step 3 removes crates and step 5c ends a subcommand, so they have the type `build`.
The hub goes first and alone. Steps 2, 3 and 4 are merged.

1. **`move_report`.** Crates: `move_report` (new), `move_validate`, `move_predict`,
   `engine_edge`, `network`, the tests of `mcrs_minecraft_server`, `xtask`.
   - Move `look.rs` and `serverbound.rs`, with the three structs in `serverbound.rs`. Move the
     five types of the stream check into `move_guard.rs`.
   - Change `move_predict` to depend on `move_report` and not on `move_validate`.
   - Entries: `move_validate` 17 to 8; `move_report` 3.
   - Witness: the stand-alone tree of `move_predict` holds `move_report` and does not hold
     `move_validate` and `protocol`.
   - Conflicts: each step that touches the root `Cargo.toml` or `xtask/src/checks.rs`. This
     crate has 46 crates above it, so no other step runs at the same time.
2. **`tools/fixtures/`.** Move the five fixture crates. Change the members and the paths in
   the root `Cargo.toml`. Search each moved crate for a path with `../../`. Stop if the layer
   check or the crate map of `xtask` reads `tools/<crate>` at a fixed depth.
   - Entries of `tools/`: 14 to 10.
   - Conflicts: each open pull request that adds or uses a fixtures crate.
3. **The Bedrock crates, answer A.** Done. The maintainer ruled answer A. The step also removed
   `text_bedrock` and `mcrs_raknet`, which had no user.
   The code stays on the branch `archive/bedrock` at commit `a8f72dfd5`.
   - Remove the four crates, their workspace dependencies, the row of `crates/profiles.json`
     and their names in `xtask/src/checks.rs`. Change `docs/crates.md` and the pages of
     `docs-site`. Add the note to RFD 26.
   - Entries: three lines of the allow file end.
   - Conflicts: step 1 on `xtask/src/checks.rs` and the root `Cargo.toml`.
4. **`probe_trace`.** Crates: `probe_trace` (new), `probe`, the tests of
   `mcrs_minecraft_server`.
   - Move the 12 files. `probe` keeps no re-export of a moved item.
   - Entries: `probe` 22 to 10; `probe_trace` 13.
   - Witness: the stand-alone tree of `probe_trace` holds no `tokio` and no
     `mcrs_minecraft_network`.
   - Conflicts: step 2 and step 5 on the root `Cargo.toml`.
5. **The key generator.** Determination 1 divides this step into three jobs. They run in the
   order 5a, 5b, 5c, because each one changes `main.rs` and `key_writer.rs` of `update`. No
   job adds a line to the allow file. Job 5c removes the line of `update`.

   5a. **`reports`.** Type `refactor`. Crates: `reports` (new), `update`.
   - Make `tools/mcrs_minecraft_reports` with `lib.rs`. `lib.rs` shows `Datapack`, `Flags`,
     `Names` and the module `registries`.
   - Divide `registries.rs`. `Registry`, `Entry`, `Report`, `read`, `ordered`, `check_keys`,
     `check_definition_keys` and the two tests of the reader go to `reports`. `Row`, `diff`
     and the test of the diff go to the new file `registry_diff.rs` of `update`. The function
     `parse` ends.
   - Divide `names.rs`. `Names` and `read`, as `Names::read`, go to `names.rs` of `reports`
     with the test of the reader. `Datapack` and `Flags` go to `datapack.rs`, with the
     function `datapack_report` of `main.rs` as `Datapack::read`. `Datapack::parse` ends. The
     scan of the jar, `Row`, `diff` and their tests stay in `names.rs` of `update`.
   - A test that made a model from text with `parse` uses `serde_json`.
   - `corpus.rs` does not change.
   - Change the `use` lines of `update`. `update` keeps no re-export of a moved item.
   - Add the member and the workspace dependency to the root `Cargo.toml`. Add the crate to
     `docs/crates.md`. Add the prefix `tools/mcrs_minecraft_reports/` to `regenerates` in
     `xtask/src/keys.rs`, with one row of its test table.
   - Entries: `update` 28 to 28; `reports` 4. The count of `update` goes down in 5b and 5c.
   - The lint: `cargo run -p xtask -- lint-baseline` changes no line of `.deslop-please.allow`.
   - Witness: the stand-alone tree of `reports` holds `serde` and `serde_json` and no
     `mcrs_minecraft_client_jar`.
   - Conflicts: 5b and 5c.

   5b. **The placement inside `update`.** Type `refactor`. Crate: `update`.
   - One format pass. Move the function of `rustfmt.rs` into `key_writer.rs`. Add
     `key_writer::format`, which formats each `.rs` text of a file set. `write_keys` calls it
     one time, before `key_writer::write`. Remove the three other calls. `key_fixture.rs`
     calls it where a test reads formatted text.
   - Move the functions of the table in section "The placement of the functions". `catalog.rs`
     ends. Its four tests go to the test module of `keys.rs`.
   - Entries: `update` 28 to 26.
   - Stop and report if the key generator changes a file of the work tree after this job.
   - Conflicts: 5a and 5c.

   5c. **`keys_generator`.** Type `build`, because a subcommand ends. Crates:
   `keys_generator` (new), `update`, `xtask`.
   - Move the 13 files of section "The crates" to `tools/mcrs_minecraft_keys_generator/src`.
     Add `lib.rs`. Make `main.rs` from the items of `main.rs` of `update` that section "The
     crates" names. `keys_files` and `write_keys` lose the parameter `names`.
   - Apply section "The directory functions".
   - Move `key_fixture.rs` and the unit tests that use it to `tests/it/`, with `main.rs` of
     the test binary. Change `CrateDirs::read` to collect through `FromIterator`. Section "The test modules in `src/`" gives the rule and the stop
     condition.
   - In `update`: end the subcommand `keys`, remove `write_keys`, and run the command of the
     key generator at the end of `write_names`. Change the usage text.
   - Manifests. `keys_generator`: `reports`, `resource`, `serde`, `serde_json`; development
     dependencies `block_key`, `item_key`, `worldgen_key`. `update` loses `block_key`,
     `worldgen_key` and the development dependency `item_key`. It keeps `zip`.
   - Apply section "The texts that change". Add the crate to `docs/crates.md`. Remove the
     line of `update` from `.deslop-please.allow`.
   - Entries: `update` 26 to 12; `keys_generator` 15.
   - Witness: the stand-alone tree of `keys_generator` holds no `ureq`, no
     `mcrs_minecraft_client_jar` and no `mcrs_minecraft_block`. The manifest of `update`
     names `reports` and does not name `keys_generator`.
   - Conflicts: 5a and 5b. A later step of RFD 30 that changes `owners.rs`, `item_shapes.rs`
     or `xtask/src/keys.rs` rebases on this job.

The checks of each step:

- `cargo nextest run -p <crate>` for each crate that the step touches;
- `deslop-please --lang rust --allow .deslop-please.allow` reports no new finding;
- `ls <crate>/src | wc -l` gives the count that the step states;
- the stand-alone tree of the witness of the step;
- in steps 5a, 5b and 5c, the key generator changes no file of the work tree. In 5a and 5b
  the command is `cargo run -p mcrs_minecraft_update -- keys`. In 5c it is
  `cargo run -p mcrs_minecraft_keys_generator`. `git status --porcelain` is empty after it.

## Options not chosen

- **`move_validate` by file moves alone.** Section "What is known" gives the two runs. The
  moves close the count and change no build. Open question 6 gives the choice.
- **No crate for the readers of the stored reports.** The first text chose this, with the
  test of a production user. Determination 1 reverses it: leaf rule 2 of RFD 26 is the test,
  and `reports` passes it.
- **`move_report` in `crates/network/`.** `move_predict` is a kernel of layer 4, and a kernel
  caller refuses `tokio` and the network layer.
- **A crate for the stream check.** A witness exists, and no count needs the cut.
- **`block-entities` as a program in `block_entity_oracle`.** The dependencies of a program
  are dependencies of its package. The 15 users of that library then build `fixtures`.
- **`block-entities` as a crate of one file.** The count does not need it.
- **`update` calls the key generator as a function.** The first text chose this. Determination
  1 reverses it. With the call, `keys_files` and `write_keys` are items of the library, and
  `generate`, `write` and the owner types are `pub` only for the tests. With the command, that
  wiring stays in `main.rs`, and each `pub` item of the library has a caller that is not a
  test. `update <version>` and `update names` still build the generator, so the command
  spares no build.
- **The key generator as a program without a library.** The fixture of its tests then stays in
  `src/`, against determination 19 of RFD 14.
- **A program for the item shapes.** It writes two modules of `item_component_key`. The key
  generator writes `lib.rs` of that crate and deletes each file of it that it does not write.
  Thus two programs write one crate. The shape part also has no dependency of its own today.
- **The owner table as a data file.** It removes one file and makes no boundary.
- **The reader of `game_registries` for the stored reports.** That reader is private and
  borrows its text. The tree of `game_registries` holds 136 crates.
- **A copy of the three directory functions in each program.** `AGENTS.md` forbids a local
  copy of a helper.
- **The directory functions and the diffs in `reports`.** The second text chose this. The
  implementer built it, and the lint gave a new finding `shallow-module`: the crate showed 11
  of its 16 functions. Two `parse` functions were `pub` only for tests, and two types had the
  name `Row`. The third text keeps only the models and the readers in `reports`.
- **A cut of the key generator into a text part and a file part.** No dependency differs.
- **The sub-group directories `tools/update/` and `tools/probe/`.** They move two crates that
  `xtask`, the scripts and many texts name by path.
- **A cut of a Bedrock crate with another Bedrock crate as the witness.** `bedrock_protocol`
  builds without the three position types of `bedrock_wire`. No program holds
  `bedrock_protocol`, so no build changes.

## Open questions

1. **The Bedrock crates: answer A or answer B.** The author recommends A. Step 3 waits for the
   ruling.
2. **`text_bedrock` and `mcrs_raknet`.** They have no user and no finding. The reasoning of
   answer A also applies to them. This RFD does not remove them.
3. **The name `mcrs_minecraft_keys_generator` and the end of the subcommand `keys`.** The
   command is in `AGENTS.md`, so the maintainer accepts the change.
4. **The new sentence of leaf rule 3 of RFD 26.**
5. **Settled by determination 1.** The boundary is the crate `reports` below two programs
   that do not link each other. The three candidates of the first text did not pass; section
   "Why the first plan did not fit" gives the measurements.
6. **`move_validate`: the cut or the placement alone.** The placement closes the count at 10
   in one small step. The cut also frees `move_predict` from 41 crates. The author recommends
   the cut.

## What would reopen this

- A planned user of the Bedrock crates. Leaf rule 3 of RFD 26 then asks for the wiring first.
- A stand-alone tree of `keys_generator` or of `probe_trace` that holds a cost of its program.
- A second item of `move_validate` in `src/` of `move_predict`.
- Three new files in `probe_trace`. It has 13 entries.
- A third new member of `tools/` after this RFD that is not a fixtures crate. `tools/` has 13.
- A file that a later change adds to `keys_generator`. It has 15 entries, so it has no margin.
- A step that gives the key generator a normal dependency on a crate whose sources it writes.
  Step 6 of RFD 30 plans to read the item definitions through the shape table. That read is a
  second program with its own dependency set, and its RFD names it.
- A normal dependency of `reports` other than `serde` and `serde_json`.

## Objections

The review pass of RFD 1 did not run. No objection is recorded.

## References

- RFD 2: Mission, principles and values. `docs/rfd/0002-mission-principles-values.md`.
- RFD 14: The crate rule and the sub-group directories of a layer.
  `docs/rfd/0014-crate-rule-and-layer-groups.md`.
- RFD 26: The cut criteria for a crate that has no witness.
  `docs/rfd/0026-crate-cut-criteria.md`.
- RFD 27: Cut the physics kernel into eight crates. `docs/rfd/0027-physics-cut.md`.
- RFD 30: Item component shapes. `docs/rfd/0030-item-component-shapes.md`.
- `AGENTS.md`, sections "Layers" and "Working discipline".
- `docs/spec/bedrock-wire.md`, `bedrock-batch.md`, `bedrock-handshake.md`,
  `bedrock-game-packets.md`.
- `crates/profiles.json` and the check `profiles` of `xtask`.

## Status

2026-12-09: first text. The author measured the facts at commit `a8f72dfd5`. No determination
exists.

2026-12-09: determination 1 settles open question 5, at commit `2f6877e57`. Step 5 is now the
steps 5a, 5b and 5c. These facts are measured: the entries of `update` (28), the callers of each
function of section "The placement of the functions", the items that the tests of the key
generator name (calls and private names), the users of `update` (none), and the trees of `update` (105 crates),
`game_registries` (136 crates), `resource` with `serde_json` (15 crates) and `serde_json`
(11 crates).

2026-12-09: third text. Step 5a has a new layout, because the layout of the second text gave
a finding `shallow-module`. The author built the new layout in the worktree of the
implementer at base `85288f924`. There, `xtask lint-baseline` changes no line of
`.deslop-please.allow`, `clippy` reports nothing for `update` and `reports`, the key generator
changes no file, and the 4 tests that fail also fail without the change.

These facts are not measured. The tree of `keys_generator` is the union of the trees of its
dependencies, not the tree of a manifest. The lint did not run on the layout of steps 5b and
5c; their counts come from `ls` on a copy of the files. The
author did not build step 5b, so the claim that one format pass changes no output file is a
claim until the check of that step runs. The stand-alone tree of `probe_trace` in this RFD
comes from the `use` lines of its files.
