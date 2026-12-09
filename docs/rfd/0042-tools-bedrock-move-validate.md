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
| `update` | `tools/` | 25 | 25 |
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

`tools/` has 14 members with a Rust file. The new tool crates of this RFD make 16.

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
11 crates.

| Subcommand | Files that it needs | Dependencies of those files |
|---|---|---|
| `keys` | `keys`, `key_module`, `key_writer`, `catalog`, `constant_name`, `crate_dirs`, `owner`, `owners`, `target`, `rustfmt`, `game_rules`, `potions`, `registries`, a part of `names`, a part of `corpus`, 90 lines of `main` | `resource`, `serde`, `serde_json` |
| `<version id>`, `names`, `recapture`, `creative-tabs` | `release`, `corpus`, `blocks`, `definitions`, `names`, `registries`, `fixtures`, `gradle`, `creative_tabs` | `client_jar` with `ureq`, `core`, `block`, `creative_report`, `fixtures` |
| `block-entities` | `block_entity_assets` | `block_entity_oracle`, `fixtures` |

- `names.rs` holds the model of `names.json` with its reader and its diff, and the scan of
  the client jar. `corpus.rs` holds three file helpers and the read of the version from the
  jar. Each file serves two parts.
- `key_fixture.rs` and `testing.rs` are test modules in `src/`. Unit tests of 11 files use one
  of them. Tests of `key_writer.rs` and `keys.rs` use both.
- The functions of `game_rules.rs` and `potions.rs` have one caller: `keys_files` in `main.rs`.
- The check `keys` of `xtask` runs `cargo run --locked -p mcrs_minecraft_update -- keys`. Thus
  each commit that touches a key file builds the 105 crates.
- `block_entity_oracle` has 15 users with a normal edge, among them `model` and `client`.
- The files of the `keys` part, with `key_fixture.rs`, `lib.rs`, `main.rs` and the new file of
  `keys_files`, make 19 entries. Thus a second program alone does not close the count.
- `block_key` and `worldgen_key` are normal dependencies of `update`. Only a test module of
  `key_module.rs` names them.
- Files of `game_registries`, `item`, `worldgen_builtin`, `client_world` and
  `command_argument_vanilla` name one of the three report files. The author did not read
  whether one of these crates owns a reader of a report.

### The probe tool

The stand-alone tree of `probe` holds 242 crates, with `tokio` and `network`.

| Part | Files | Names `tokio` or `network` |
|---|---|---|
| The scenario, the trace and the readers of observed packets | `scenario`, `trace`, `known_difference`, `player_ban`, `click`, `command_tree`, `menu_packet`, `sound_played`, `swing`, `player_action_status`, `offline_player_uuid`, `host` | no |
| The runner | `run`, `client`, `frozen_ticks`, `player_ticks`, `pose`, `menu_view`, and the program files `main`, `operator`, `vanilla_server` | yes |

No file of the first part names a file of the second part. `run` names `scenario` and `swing`.

## Determination

None. Section "Open questions" lists the points that need a ruling.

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
| `update` (25) | `keys_generator` | `tools/` | 19 with `key_fixture`; 16 or 17 after the changes of step 5: not closed |
| | `update` | `tools/` | 11 |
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

**`mcrs_minecraft_keys_generator`.** The program that writes the registry key sources from the
stored reports. It is the second program of determination 18 of RFD 14.

- Files: `lib`, `main`, `keys`, `key_module`, `key_writer`, `catalog`, `constant_name`,
  `crate_dirs`, `owner`, `owners`, `target`, `rustfmt`, `game_rules`, `potions`, `key_files`,
  `registries`, `names`, `report_file`. `report_file.rs` holds `io`, `write_if_changed` and
  `files_below` of `corpus.rs`.
  `key_files.rs` holds `keys_files`, `definitions_json`, `AppendedImpl` and `write_keys` of
  `main.rs`.
- Dependencies: `resource`, `serde`, `serde_json`.
- Witness: a developer who runs the key generator, and the check `keys` of `xtask`. Each stops
  paying for `client_jar`, `ureq`, `block`, `block_entity_oracle`, `creative_report` and
  `fixtures`. The tree is the tree of `resource` and of `serde_json`. The author did not
  measure it with a scratch manifest. Step 5 measures it.
- The library shows `write_keys` and the readers and the diffs of the reports. `update` calls
  them.
- **The crate is not closed.** It has 16 entries after step 5, and 17 when `key_fixture.rs`
  stays in `src/`. The author found no cut of it with a witness. A crate for the report
  readers has the same dependencies as the generator, and `update` links both, so no build
  takes one without the other. Open question 5 holds the candidates.
- The command is `cargo run -p mcrs_minecraft_keys_generator`. The subcommand `keys` of
  `update` ends, because one thing has one way.

**`mcrs_minecraft_update`.** The remainder: `main`, `release`, `corpus`, `blocks`,
`definitions`, `fixtures`, `gradle`, `creative_tabs`, `names_from_jar`, `block_entity_assets`,
`testing`. `corpus.rs` keeps the read of the version from the jar. `names_from_jar.rs` holds
the scan of the jar from `names.rs`.

### The test modules in `src/`

Determination 19 of RFD 14 moves a fixture out of `src/`. `key_fixture.rs` goes with the key
generator. `testing.rs` stays in `update`.

- The tests that use `key_fixture` move to `tests/it/` only when they read the generator
  through `write_keys` or `keys::generate`. A wider API for a test is forbidden.
- If a test reads a private function, the test and `key_fixture.rs` stay in `src/`. The crate
  then has 19 entries, and 17 with the next point.
- The tests of `key_writer.rs` and `keys.rs` also use the scratch directory of `testing.rs`.
  They take it from the canonical fixtures crate that `docs/crates.md` names. A second copy is
  forbidden. If no such crate has it, the implementer stops and reports.
- The functions of `game_rules.rs` and `potions.rs` have one caller. Determination 22 of RFD 14
  puts them into `key_files.rs`. Step 5 does this, and the count goes down by 2.

### Step 4 of RFD 30

Step 4 of RFD 30 adds a generator step that writes the keys and the flags of
`item_component_key` from `docs/spec/fixtures/item-component-shapes.json`.

- The step belongs to `keys_generator`.
- It touches three files that this RFD moves: `owners.rs`, the function `keys_files`, and
  `xtask/src/keys.rs`. This is the conflict.
- The order: step 5 of this RFD merges first. The branch of step 4 of RFD 30 has no commit
  today. If that step merges first, step 5 of this RFD moves its files with the others.
- The margin: none. `keys_generator` is above the limit before the step of RFD 30 adds a file.
  If that step brings a dependency of its own, for example the crate `item_shape`, that
  dependency is a candidate for the missing boundary.
- RFD 30 names the command `cargo run -p mcrs_minecraft_update -- keys`. Step 5 changes that
  line.

### The directory `tools/`

`tools/` has 14 members with a Rust file: 12 crates, `mob-bench` and `molang-corpus`. This RFD
adds 2 crates. Other cut RFDs add fixture crates.

The five fixture crates move to the new sub-group directory `tools/fixtures/`:
`engine_physics_fixtures`, `item_stack_fixtures`, `mob_fixtures`, `physics_fixtures` and
`mcrs_molang_fixtures`. `tools/` then has 10 members, and 12 after this RFD. A new fixtures
crate of another RFD goes to `tools/fixtures/`.

### The texts that change

- The root `Cargo.toml`: the members and the paths of each step.
- `xtask/src/checks.rs`: the lists of packages without Bevy and without `std` get
  `move_report`. With answer A, the lists lose the Bedrock crates.
- `xtask/src/keys.rs`: the constant `GENERATE`, the path prefix in `regenerates`, the two
  messages and the test table.
- The command `-- keys` in `AGENTS.md`, `tools/mcrs_minecraft_update/README.md`, RFD 30, and
  the pages `concepts/one-version`, `contributing/new-snapshot` and
  `contributing/specs-and-parity` of `docs-site` in English and in Russian.
- `docs/crates.md`, `docs/physics-architecture.md` and `docs/lag-compensation.md` for
  `move_report`. `docs-site`: `crates/overview` in both languages and `data/status.yml`.
- `crates/profiles.json`: with answer A, the row of `bedrock_protocol` ends.
- `.deslop-please.allow`: each step removes its line.
- RFD 26 gets a dated note that points to this RFD.

## Migration

Each step is one pull request and one implementer job. Steps 1, 2 and 4 have the type
`refactor`. Step 3 removes crates and step 5 ends a subcommand, so they have the type `build`.
The hub goes first and alone.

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
5. **`keys_generator`.** It waits for the ruling of open question 5, because it must not add a
   line to the allow file. Crates: `keys_generator` (new), `update`, `xtask`.
   - Divide `names.rs` and `corpus.rs` as section "The crates" says. Move the files. Move
     `keys_files` and its three items out of `main.rs`. Put the functions of `game_rules.rs` and
     `potions.rs` into `key_files.rs`. Apply section "The test modules in `src/`".
   - End the subcommand `keys`. Change `xtask/src/keys.rs` and each text with the command.
   - Entries: `update` 25 to 11; `keys_generator` 16 or 17 without the ruling.
   - Witness: the stand-alone tree of `keys_generator` holds no `ureq`, no `client_jar` and no
     `block`.
   - Conflicts: step 4 of RFD 30 on `owners.rs`, `keys_files` and `xtask/src/keys.rs`; steps 2
     and 4 on the root `Cargo.toml`.

The checks of each step:

- `cargo nextest run -p <crate>` for each crate that the step touches;
- `deslop-please --lang rust --allow .deslop-please.allow` reports no new finding;
- `ls <crate>/src | wc -l` gives at most 15 for each crate of the step;
- the stand-alone tree of the witness of the step;
- in step 5, `cargo run -p mcrs_minecraft_keys_generator` changes no file of the work tree.

## Options not chosen

- **`move_validate` by file moves alone.** Section "What is known" gives the two runs. The
  moves close the count and change no build. Open question 6 gives the choice.
- **A crate for the readers of the stored reports.** It has no witness.
- **`move_report` in `crates/network/`.** `move_predict` is a kernel of layer 4, and a kernel
  caller refuses `tokio` and the network layer.
- **A crate for the stream check.** A witness exists, and no count needs the cut.
- **`block-entities` as a program in `block_entity_oracle`.** The dependencies of a program
  are dependencies of its package. The 15 users of that library then build `fixtures`.
- **`block-entities` as a crate of one file.** The count does not need it.
- **`update` starts the key generator as a process.** A function call is the simpler way, and
  `update` already holds each dependency of the generator.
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
5. **The boundary that closes `keys_generator`.** The candidates are: an existing crate that
   owns the reader of a stored report, which needs no witness; the dependency that step 4 of
   RFD 30 brings; a new design of the owner table as data. The author measured none of them.
6. **`move_validate`: the cut or the placement alone.** The placement closes the count at 10
   in one small step. The cut also frees `move_predict` from 41 crates. The author recommends
   the cut.

## What would reopen this

- A planned user of the Bedrock crates. Leaf rule 3 of RFD 26 then asks for the wiring first.
- A stand-alone tree of `keys_generator` or of `probe_trace` that holds a cost of its program.
- A second item of `move_validate` in `src/` of `move_predict`.
- Three new files in `probe_trace`. It has 13 entries.
- A fourth new member of `tools/` after this RFD that is not a fixtures crate. `tools/` has 12.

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

These facts are not measured. The stand-alone trees of `keys_generator` and `probe_trace` come from the `use` lines of their files, not from a scratch manifest. The
author did not read each unit test that uses `key_fixture` or `testing`. The author did not run the lint on
a scratch tree of the new tool crates. The entry counts of `update` and `keys_generator`
after the cut come from the file lists of this RFD.
